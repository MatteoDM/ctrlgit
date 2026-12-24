//! *Check Out Pull Request* where the pull request has a file and `HEAD` a submodule (review of
//! the 0.34, I5): the service's CLI runs git, which deletes the submodule's folder with the work
//! in it. CtrlGit refuses before the CLI runs, as every checkout of its does
//! (`checkout_over_a_gitlink.rs`). The CLIs here are scripts that run the git commands the real
//! ones run; no service is called.
#![cfg(unix)]
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::forge::{
    CLI_PATH_ENV, ForgeProvider, checkout_pull_request, checkout_pull_request_with_git,
};
use ctrlgit_core::get_git_command_log;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

const CLIS: [(ForgeProvider, &str); 3] = [
    (ForgeProvider::GitHub, "gh"),
    (ForgeProvider::GitLab, "glab"),
    (ForgeProvider::AzureDevOps, "az"),
];

/// The branch of the pull request, number 7, in every test.
const BRANCH: &str = "feature";

/// `gh pr view`, which answers as the test says, and `gh pr checkout` (its
/// `cmdsForExistingRemote`), from the remote `upstream` when there is one, as it does when it may
/// not ask.
const GH: &str = r#"#!/bin/sh
[ "$2" = view ] && exec cat ../view.json
echo "gh $*" >> ../cli.log
remote=origin
git remote | grep -qx upstream && remote=upstream
git fetch -q $remote "+refs/heads/feature:refs/remotes/$remote/feature" --no-tags || exit 1
if git show-ref -q --verify refs/heads/feature; then
  git checkout -q feature && git merge -q --ff-only "refs/remotes/$remote/feature"
else
  git checkout -q -b feature --track "$remote/feature"
fi
"#;

/// `glab mr checkout`.
const GLAB: &str = r#"#!/bin/sh
[ "$2" = view ] && exec cat ../view.json
echo "glab $*" >> ../cli.log
git fetch -q origin refs/merge-requests/7/head:feature && git checkout -q feature
"#;

/// `az repos pr checkout`.
const AZ: &str = r#"#!/bin/sh
[ "$3" = show ] && exec cat ../view.json
echo "az $*" >> ../cli.log
git fetch -q origin refs/heads/feature && git checkout -q feature && git pull -q origin feature
"#;

struct Area(PathBuf);

impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn area(name: &str) -> Area {
    // SAFETY: every test calls this before it starts any process, and `call_once` holds the
    // others until the variables are set; nothing reads the environment meanwhile.
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let bin = std::env::temp_dir().join(format!("ctrlgit_pr_clis_{}", std::process::id()));
        fs::create_dir_all(&bin).unwrap();
        for (name, script) in [("gh", GH), ("glab", GLAB), ("az", AZ)] {
            let file = bin.join(name);
            fs::write(&file, script).unwrap();
            fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        }
        unsafe {
            std::env::set_var(CLI_PATH_ENV, &bin);
            for (at, (key, value)) in [
                ("protocol.file.allow", "always"),
                ("user.name", "CtrlGit Tests"),
                ("user.email", "tests@example.invalid"),
                ("commit.gpgsign", "false"),
            ]
            .iter()
            .enumerate()
            {
                std::env::set_var(format!("GIT_CONFIG_KEY_{at}"), key);
                std::env::set_var(format!("GIT_CONFIG_VALUE_{at}"), value);
            }
            std::env::set_var("GIT_CONFIG_COUNT", "4");
        }
    });
    let path = std::env::temp_dir().join(format!(
        "ctrlgit_pr_gitlink_{name}_{}_{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    Area(ctrlgit_core::git::discover::canonical_path(&path).unwrap())
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = common::git().args(args).current_dir(dir).output().unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn s(path: &Path) -> &str {
    path.to_str().unwrap()
}

fn commit(repo: &Path, file: &str, message: &str) -> String {
    fs::write(repo.join(file), format!("{message}\n")).unwrap();
    git(repo, &["add", file]);
    git(repo, &["commit", "-qm", message]);
    git(repo, &["rev-parse", "HEAD"])
}

fn repo(area: &Area, name: &str) -> PathBuf {
    let repo = area.0.join(name);
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    commit(&repo, "base.txt", "base");
    repo
}

/// `server` has the submodule `lib` on `main`, and on the pull request's branch a file `lib`
/// (`over`), or the submodule and one file more; `local` is a clone, on `main`, with work in `lib`.
struct Fixture {
    area: Area,
    server: PathBuf,
    local: PathBuf,
}

impl Fixture {
    fn new(name: &str, over: bool) -> Self {
        let area = area(name);
        let lib = repo(&area, "lib-source");
        let server = repo(&area, "server");
        git(&server, &["submodule", "--quiet", "add", s(&lib), "lib"]);
        git(&server, &["commit", "-qm", "with a submodule"]);
        // Cloned before the pull request is there.
        git(&area.0, &["clone", "-q", s(&server), "local"]);
        let local = area.0.join("local");
        git(&local, &["submodule", "--quiet", "update", "--init"]);
        git(&server, &["checkout", "-q", "-b", BRANCH]);
        if over {
            git(&server, &["rm", "-q", "-f", "lib"]);
            commit(&server, "lib", "a file");
        } else {
            commit(&server, "other.txt", "other");
        }
        let fixture = Self {
            area,
            server,
            local,
        };
        fixture.serve(&fixture.server, BRANCH);
        let commit = git(&fixture.server, &["rev-parse", BRANCH]);
        fixture.say(&commit, true, s(&fixture.server), false);
        git(&fixture.server, &["checkout", "-q", "-f", "main"]);
        fs::write(fixture.local.join("lib/base.txt"), "work\n").unwrap();
        fs::write(fixture.local.join("lib/new.txt"), "untracked\n").unwrap();
        fixture
    }

    /// The service's references of pull request 7, at `commit`.
    fn serve(&self, server: &Path, commit: &str) {
        for name in ["refs/pull/7/head", "refs/merge-requests/7/head"] {
            git(server, &["update-ref", name, commit]);
        }
    }

    /// What the service's CLI says of the pull request: `commit` of the branch, in the repository
    /// at `repository`, or in a fork of it.
    fn say(&self, commit: &str, open: bool, repository: &str, fork: bool) {
        let state =
            |open_word: &str, closed: &str| if open { open_word } else { closed }.to_string();
        let said = serde_json::json!({
            "headRefOid": commit, "headRefName": BRANCH, "isCrossRepository": fork,
            "headRepositoryOwner": {"login": "someone"},
            "url": format!("{repository}/pull/7"),
            "sha": commit, "source_branch": BRANCH,
            "source_project_id": u8::from(fork), "target_project_id": 0,
            "web_url": format!("{repository}/-/merge_requests/7"),
            "lastMergeSourceCommit": {"commitId": commit},
            "sourceRefName": format!("refs/heads/{BRANCH}"),
            "repository": {"remoteUrl": repository},
            "status": if open { "active" } else { "completed" },
        });
        for (cli, state) in [
            ("gh", state("OPEN", "MERGED")),
            ("glab", state("opened", "merged")),
        ] {
            let mut said = said.clone();
            said["state"] = state.into();
            fs::write(
                self.area.0.join(format!("view-{cli}.json")),
                said.to_string(),
            )
            .unwrap();
        }
    }

    fn check_out(&self, provider: ForgeProvider) -> Result<String, String> {
        let said = match provider {
            ForgeProvider::GitLab => "view-glab.json",
            _ => "view-gh.json",
        };
        let _ = fs::copy(self.area.0.join(said), self.area.0.join("view.json"));
        checkout_pull_request(s(&self.local), provider, 7, Some(BRANCH), Some(""))
    }

    /// [`Self::check_out`], done by the CLI and not by git after it failed.
    fn check_out_with(&self, provider: ForgeProvider, cli: &str) {
        self.check_out(provider)
            .unwrap_or_else(|e| panic!("{cli}: {e}"));
        assert!(self.clis().starts_with(cli), "{}", self.clis());
        assert_eq!(git(&self.local, &["branch", "--show-current"]), BRANCH);
    }

    /// The lines of the CLIs that ran.
    fn clis(&self) -> String {
        fs::read_to_string(self.area.0.join("cli.log")).unwrap_or_default()
    }

    fn assert_kept(&self) {
        let read = |file: &str| fs::read_to_string(self.local.join(file)).unwrap_or_default();
        assert!(self.local.join("lib/.git").exists(), "lib went");
        assert_eq!(read("lib/base.txt"), "work\n");
        assert_eq!(read("lib/new.txt"), "untracked\n");
    }

    fn assert_refused(&self, provider: ForgeProvider) -> String {
        let before = git(&self.local, &["rev-parse", "HEAD"]);
        let message = self.check_out(provider).expect_err("refused");
        assert_eq!(self.clis(), "", "a CLI ran: {message}");
        self.assert_kept();
        assert_eq!(git(&self.local, &["rev-parse", "HEAD"]), before);
        message
    }
}

fn assert_says_what_to_do(message: &str, commit: &str) {
    for words in [
        &format!("'lib/' is a Git repository where {commit} has a file: git would delete it"),
        "CtrlGit does not delete repositories",
        "Deinitialize it first if it is a submodule",
    ] {
        assert!(message.contains(words), "{words:?} is not in {message:?}");
    }
}

#[test]
fn pr_checkout__refuses_before_the_cli_runs_where_a_repository_is_in_the_way() {
    for (provider, cli) in CLIS {
        let f = Fixture::new(cli, true);
        let message = f.assert_refused(provider);
        let request = format!("'{} {}'", provider.item_name(), provider.numbered(7));
        assert_says_what_to_do(&message, &request);
        assert_eq!(
            git(&f.local, &["branch", "--format=%(refname:short)"]),
            "main"
        );
        // Deinitialized, as the message says, the CLI checks it out.
        git(&f.local, &["submodule", "--quiet", "deinit", "-f", "lib"]);
        f.check_out(provider)
            .unwrap_or_else(|e| panic!("{cli}: {e}"));
        assert!(f.clis().starts_with(cli), "{}", f.clis());
        assert!(f.local.join("lib").is_file(), "{cli}");
    }
}

/// Already on the pull request's branch, only a fast-forward is left to do.
#[test]
fn pr_checkout__refuses_to_bring_the_branch_checked_out_over_a_repository() {
    for (provider, cli) in CLIS {
        let f = Fixture::new(&format!("{cli}_on_it"), true);
        git(&f.local, &["checkout", "-q", "-b", BRANCH]);
        f.assert_refused(provider);
    }
    // With git alone, on the branch it names after the number.
    for (provider, branch) in [
        (ForgeProvider::GitHub, "pr-7"),
        (ForgeProvider::GitLab, "mr-7"),
    ] {
        let f = Fixture::new(branch, true);
        git(&f.local, &["checkout", "-q", "-b", branch]);
        let before = git(&f.local, &["rev-parse", "HEAD"]);
        let message = checkout_pull_request_with_git(s(&f.local), provider, 7, Some(BRANCH), None)
            .expect_err("refused");
        assert!(
            message.starts_with(&format!("'{branch}' was not updated: ")),
            "{message}"
        );
        let request = format!("'{} {}'", provider.item_name(), provider.numbered(7));
        assert_says_what_to_do(&message, &request);
        f.assert_kept();
        assert_eq!(git(&f.local, &["rev-parse", "HEAD"]), before);
    }
}

/// `gh` and `az` check out the local branch of that name as it is, then bring it up to date: the
/// file may be in what it was.
#[test]
fn pr_checkout__looks_at_the_local_branch_the_cli_checks_out_first() {
    let f = Fixture::new("local_branch", false);
    git(&f.server, &["checkout", "-q", "-B", "old", "main"]);
    git(&f.server, &["rm", "-q", "-f", "lib"]);
    let with_file = commit(&f.server, "lib", "a file for a while");
    git(&f.local, &["fetch", "-q", "origin", "old"]);
    git(&f.local, &["branch", BRANCH, &with_file]);
    let message = f.assert_refused(ForgeProvider::GitHub);
    assert_says_what_to_do(&message, &format!("'{BRANCH}'"));
}

/// Merged, a pull request keeps its commit; its branch, which `gh` checks out, may have moved on.
#[test]
fn pr_checkout__looks_at_the_tip_of_the_branch_that_moved_on() {
    let f = Fixture::new("moved_on", true);
    f.serve(&f.server, "main");
    let main = git(&f.server, &["rev-parse", "main"]);
    f.say(&main, false, s(&f.server), false);
    let message = f.assert_refused(ForgeProvider::GitHub);
    assert_says_what_to_do(&message, "'Pull Request #7'");
    // The commit Azure DevOps names may be older than the branch, open too.
    f.say(&main, true, s(&f.server), false);
    let message = f.assert_refused(ForgeProvider::AzureDevOps);
    assert_says_what_to_do(&message, "'Pull Request !7'");
}

/// `gh` takes the pull request from `upstream`, in a clone of a fork whose own branch of that name
/// has no file there; and from a repository no remote is, that of `gh repo set-default`.
#[test]
fn pr_checkout__looks_at_the_commit_the_cli_says_wherever_it_is() {
    for upstream in [true, false] {
        let f = Fixture::new("fork", true);
        let fork = f.area.0.join("fork");
        git(
            &f.area.0,
            &["clone", "-q", "-b", "main", s(&f.server), "fork"],
        );
        git(&fork, &["branch", "-f", BRANCH, "main"]);
        if upstream {
            git(&f.local, &["remote", "rename", "origin", "upstream"]);
            git(&f.local, &["remote", "add", "origin", s(&fork)]);
        } else {
            git(&f.local, &["remote", "set-url", "origin", s(&fork)]);
        }
        let message = f.assert_refused(ForgeProvider::GitHub);
        assert_says_what_to_do(&message, "'Pull Request #7'");
    }
}

/// From a fork that is no remote, `gh` never checks out the local branch of that name.
#[test]
fn pr_checkout__does_not_look_at_a_local_branch_the_cli_leaves() {
    let f = Fixture::new("other_branch", false);
    git(&f.server, &["checkout", "-q", "-B", "old", "main"]);
    git(&f.server, &["rm", "-q", "-f", "lib"]);
    let with_file = commit(&f.server, "lib", "a file");
    git(&f.local, &["fetch", "-q", "origin", "old"]);
    git(&f.local, &["branch", BRANCH, &with_file]);
    let commit = git(&f.server, &["rev-parse", BRANCH]);
    f.say(&commit, true, s(&f.server), true);
    let _ = f.check_out(ForgeProvider::GitHub);
    assert!(f.clis().starts_with("gh"), "{}", f.clis());
}

/// Where the CLI does not say the commit, or it cannot be fetched, git does the checkout, which
/// looks once it has fetched.
#[test]
fn pr_checkout__does_not_run_the_cli_on_a_commit_it_cannot_look_at() {
    let f = Fixture::new("unknown", true);
    let nowhere = "1".repeat(40);
    for said in [Some(nowhere.as_str()), None] {
        match said {
            Some(commit) => f.say(commit, true, s(&f.server), false),
            None => {
                for cli in ["gh", "glab"] {
                    fs::write(f.area.0.join(format!("view-{cli}.json")), "not json").unwrap();
                }
            }
        }
        let message = f.assert_refused(ForgeProvider::GitHub);
        assert_says_what_to_do(&message, "'pr-7'");
    }
    // The same where nothing is in the way: git's branch, and the work stays.
    let f = Fixture::new("unknown_ordinary", false);
    f.say(&nowhere, true, s(&f.server), false);
    f.check_out(ForgeProvider::GitHub).unwrap();
    assert_eq!(f.clis(), "");
    assert_eq!(git(&f.local, &["branch", "--show-current"]), "pr-7");
    f.assert_kept();
    // Of a repository git cannot reach, not the one `origin` is: never that one's number 7.
    git(&f.local, &["checkout", "-q", "main"]);
    f.say(&nowhere, true, "/nowhere/parent", false);
    let message = f.check_out(ForgeProvider::GitHub).expect_err("another's");
    assert!(
        message.contains("Pull Request #7 is of '/nowhere/parent', which no remote here is"),
        "{message}"
    );
    assert_eq!(git(&f.local, &["branch", "--show-current"]), "main");
    f.say(&nowhere, true, s(&f.server), false);
    fs::rename(&f.server, f.area.0.join("gone")).unwrap();
    git(&f.local, &["checkout", "-q", "main"]);
    f.assert_refused(ForgeProvider::GitHub);
}

/// With `submodule.recurse` on, the checkout goes into `lib`, whose new commit is not here: the
/// CLI's own fetch would bring it.
#[test]
fn pr_checkout__does_not_run_the_cli_where_a_submodule_moves_to_a_commit_not_here() {
    let f = Fixture::new("recurse", false);
    let lib_source = f.area.0.join("lib-source");
    let inner = repo(&f.area, "inner");
    let lib = f.local.join("lib");
    git(&lib, &["clone", "-q", s(&inner), "inner"]);
    git(&lib, &["add", "inner"]);
    git(&lib, &["commit", "-qm", "inner"]);
    let with_inner = git(&lib, &["rev-parse", "HEAD"]);
    fs::write(lib.join("inner/new.txt"), "work\n").unwrap();
    git(&f.local, &["add", "lib"]);
    git(&f.local, &["commit", "-qm", "lib"]);
    git(&f.local, &["config", "submodule.recurse", "true"]);
    let later = commit(&lib_source, "inner", "a file");
    git(&f.server, &["checkout", "-q", BRANCH]);
    let info = format!("160000,{later},lib");
    git(&f.server, &["update-index", "--cacheinfo", &info]);
    git(&f.server, &["commit", "-qm", "another lib"]);
    f.serve(&f.server, BRANCH);
    let commit = git(&f.server, &["rev-parse", BRANCH]);
    f.say(&commit, true, s(&f.server), false);
    let message = f.check_out(ForgeProvider::GitHub).expect_err("refused");
    assert_eq!(f.clis(), "", "{message}");
    assert_eq!(git(&lib, &["rev-parse", "HEAD"]), with_inner);
    assert_eq!(
        fs::read_to_string(lib.join("inner/new.txt")).unwrap(),
        "work\n"
    );
}

#[test]
fn pr_checkout__runs_the_cli_where_nothing_is_in_the_way() {
    for (provider, cli) in CLIS {
        let f = Fixture::new(&format!("{cli}_ordinary"), false);
        f.check_out(provider)
            .unwrap_or_else(|e| panic!("{cli}: {e}"));
        assert!(f.clis().starts_with(cli), "{}", f.clis());
        assert!(f.local.join("other.txt").is_file(), "{cli}");
        f.assert_kept();
    }
    // Without a submodule checked out no git asks anything first.
    let f = Fixture::new("no_submodule", true);
    git(&f.local, &["submodule", "--quiet", "deinit", "-f", "lib"]);
    f.check_out_with(ForgeProvider::GitHub, "gh");
    let asked: Vec<String> = get_git_command_log()
        .into_iter()
        .filter(|entry| Path::new(&entry.repo_path) == f.local)
        .map(|entry| entry.command)
        .filter(|command| !command.contains("for-each-ref"))
        .collect();
    assert_eq!(asked, Vec::<String>::new());
}
