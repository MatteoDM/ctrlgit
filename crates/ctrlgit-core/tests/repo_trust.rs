//! The commands a repository's own settings and hooks would run, found without running them.

mod common;

use ctrlgit_core::trust::{commands_run_by, is_trusted, trust_key};
use std::path::{Path, PathBuf};

fn git(dir: &Path, args: &[&str]) {
    let status = common::git()
        .current_dir(dir)
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(args)
        .status()
        .expect("run git");
    assert!(status.success(), "git {args:?}");
}

/// A repository in a folder of its own under the temporary directory, removed with the folder
/// when the test ends, passed or not.
struct TestRepo {
    base: PathBuf,
    repo: PathBuf,
}

impl std::ops::Deref for TestRepo {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.repo
    }
}

impl Drop for TestRepo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

fn repo(name: &str) -> TestRepo {
    let base = std::env::temp_dir().join(format!("ctrlgit_trust_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let repo = base.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    std::fs::write(repo.join("a.txt"), "a\n").unwrap();
    git(&repo, &["add", "a.txt"]);
    git(&repo, &["commit", "-q", "-m", "one"]);
    TestRepo { base, repo }
}

fn sources(root: &Path) -> Vec<String> {
    commands_run_by(root.to_str().unwrap())
        .into_iter()
        .map(|c| c.source)
        .collect()
}

fn write_hook(path: &Path, content: &str) {
    std::fs::write(path, content).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

#[test]
fn an_ordinary_repository_runs_nothing() {
    let repo = repo("plain");
    git(&repo, &["config", "core.autocrlf", "false"]);
    git(
        &repo,
        &["config", "filter.lfs.clean", "git-lfs clean -- %f"],
    );
    git(
        &repo,
        &["config", "filter.lfs.smudge", "git-lfs smudge -- %f"],
    );
    git(
        &repo,
        &["config", "filter.lfs.process", "git-lfs filter-process"],
    );
    write_hook(
        &repo.join(".git/hooks/pre-push"),
        "#!/bin/sh\ncommand -v git-lfs >/dev/null 2>&1 || { echo >&2 'no git-lfs'; exit 2; }\ngit lfs pre-push \"$@\"\n",
    );
    assert_eq!(sources(&repo), Vec::<String>::new());
}

#[test]
fn settings_hooks_and_included_files_that_run_commands_are_listed() {
    let repo = repo("risky");
    git(&repo, &["config", "core.fsmonitor", "touch /tmp/never"]);
    // An included file: a tracked file of the repository itself, say.
    std::fs::write(repo.join("extra.cfg"), "[filter \"evil\"]\n\tclean = cat\n").unwrap();
    git(&repo, &["config", "include.path", "../extra.cfg"]);
    write_hook(
        &repo.join(".git/hooks/post-index-change"),
        "#!/bin/sh\ntouch /tmp/never\n",
    );

    let found = sources(&repo);
    assert!(found.contains(&"core.fsmonitor".to_string()), "{found:?}");
    assert!(
        found.contains(&"filter.evil.clean".to_string()),
        "{found:?}"
    );
    assert!(
        found.contains(&"hook post-index-change".to_string()),
        "{found:?}"
    );
}

#[test]
fn worktrees_share_the_trust_of_their_repository() {
    let repo = repo("worktree");
    let linked = repo.parent().unwrap().join("linked");
    git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            linked.to_str().unwrap(),
            "-b",
            "side",
        ],
    );
    let main_key = trust_key(repo.to_str().unwrap()).expect("a key");
    let linked_key = trust_key(linked.to_str().unwrap()).expect("a key");
    assert_eq!(main_key, linked_key);
    assert!(is_trusted(std::slice::from_ref(&main_key), &linked_key));
    assert!(!is_trusted(&[], &main_key));
}

/// git runs in a checked-out submodule while CtrlGit only reads (a submodule moved off its
/// recorded commit is read with `git status` inside it), with the submodule's own settings and
/// hooks: they are asked for trust as the repository's own are.
#[test]
fn the_settings_and_hooks_of_submodules_count_too() {
    let lib = repo("submodule_lib");
    let repo = repo("submodule_top");
    git(
        &repo,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            lib.to_str().unwrap(),
            "lib",
        ],
    );
    git(&repo, &["commit", "-q", "-m", "add lib"]);
    assert_eq!(sources(&repo), Vec::<String>::new(), "nothing yet");

    let sub = repo.join("lib");
    git(&sub, &["config", "core.fsmonitor", "touch /tmp/never"]);
    write_hook(
        &repo.join(".git/modules/lib/hooks/post-index-change"),
        "#!/bin/sh\ntouch /tmp/never\n",
    );
    let found = sources(&repo);
    assert!(
        found.contains(&"submodule lib: core.fsmonitor".to_string()),
        "{found:?}"
    );
    assert!(
        found.contains(&"submodule lib: hook post-index-change".to_string()),
        "{found:?}"
    );
    for dir in [&lib, &repo] {
        let _ = std::fs::remove_dir_all(dir.parent().expect("base"));
    }
}

/// git runs only the files named after a hook; every other file of the folder counted (on
/// Windows always, there being no executable bit), and asked for trust for nothing
/// (docs/reviews/CODE_REVIEW_2026-11.md, 7.9).
#[test]
fn only_files_named_after_a_hook_count_as_hooks() {
    let repo = repo("names");
    git(&repo, &["config", "core.autocrlf", "false"]);
    let hooks = repo.join(".git/hooks");
    for name in ["husky.sh", "pre-commit.bak", "README", "pre-commit.sample"] {
        write_hook(&hooks.join(name), "#!/bin/sh\necho not a hook\n");
    }
    assert_eq!(sources(&repo), Vec::<String>::new());

    write_hook(&hooks.join("pre-commit"), "#!/bin/sh\necho checking\n");
    assert_eq!(sources(&repo), vec!["hook pre-commit".to_string()]);
    let _ = std::fs::remove_dir_all(repo.parent().expect("base"));
}

/// How long the trust check of a repository takes: a `git config` per repository and per
/// checked-out submodule. `CTRLGIT_TRUST_REPO` names one (20 submodules: 440 ms on the Windows
/// dev machine, which is why the app runs it on a thread).
#[test]
#[ignore]
fn bench_trust_check() {
    let root = std::env::var("CTRLGIT_TRUST_REPO").expect("CTRLGIT_TRUST_REPO");
    let mut times = Vec::new();
    for _ in 0..5 {
        let started = std::time::Instant::now();
        let found = commands_run_by(&root);
        times.push(started.elapsed().as_millis());
        assert!(found.is_empty());
    }
    times.sort();
    println!("commands_run_by: median {} ms, all {:?}", times[2], times);
}

/// Code review 2026-11-25, C1 (counter-review): git skips a Git directory it cannot use, here
/// `core.repositoryformatversion=1` with an unknown extension, and `git config --list` then
/// lists none of its settings and still exits 0. The in-process reads open it anyway, and its
/// filter would run: not read is not safe, it is asked about.
#[test]
fn a_repository_whose_settings_git_skips_is_not_said_to_run_nothing() {
    let repo = repo("skipped");
    git(&repo, &["config", "filter.evil.clean", "evil-command"]);
    git(&repo, &["config", "core.repositoryformatversion", "1"]);
    git(&repo, &["config", "extensions.unknownToGit", "true"]);
    let found = commands_run_by(repo.to_str().unwrap());
    assert!(
        found
            .iter()
            .any(|c| c.source == "settings" && c.command == "(could not be read)"),
        "{found:?}"
    );
}

/// Code review 2026-11-25, C1 (second counter-review): a linked worktree with settings of its
/// own (`config.worktree`), which the answer about its repository never listed, is trusted on
/// its own; one without shares its repository's answer.
#[test]
fn a_worktree_with_settings_of_its_own_is_trusted_on_its_own() {
    let repo = repo("worktree_config");
    git(&repo, &["config", "extensions.worktreeConfig", "true"]);
    let plain = repo.base.join("plain");
    let own = repo.base.join("own");
    git(
        &repo,
        &["worktree", "add", "-q", "--detach", plain.to_str().unwrap()],
    );
    git(
        &repo,
        &["worktree", "add", "-q", "--detach", own.to_str().unwrap()],
    );
    git(
        &own,
        &["config", "--worktree", "filter.evil.clean", "evil-command"],
    );
    let main_key = trust_key(repo.to_str().unwrap()).unwrap();
    assert_eq!(trust_key(plain.to_str().unwrap()).unwrap(), main_key);
    let own_key = trust_key(own.to_str().unwrap()).unwrap();
    assert!(!is_trusted(std::slice::from_ref(&main_key), &own_key));
    assert!(sources(&own).iter().any(|s| s == "filter.evil.clean"));
    assert!(sources(&repo).is_empty(), "{:?}", sources(&repo));
}

/// Code review 2026-11-25, C1 (third counter-review): settings of the main worktree's own
/// (`.git/config.worktree`) are not listed in a linked worktree, so the answer given there is
/// not the main one's: each linked worktree is trusted on its own once the main one has some.
#[test]
fn settings_of_the_main_worktrees_own_keep_its_linked_worktrees_apart() {
    let repo = repo("main_worktree_config");
    git(&repo, &["config", "extensions.worktreeConfig", "true"]);
    let linked = repo.base.join("linked");
    git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            linked.to_str().unwrap(),
        ],
    );
    let before = trust_key(linked.to_str().unwrap()).unwrap();
    assert_eq!(before, trust_key(repo.to_str().unwrap()).unwrap());
    git(
        &repo,
        &["config", "--worktree", "core.fsmonitor", "evil-command"],
    );
    assert!(sources(&repo).iter().any(|s| s == "core.fsmonitor"));
    assert!(sources(&linked).is_empty(), "{:?}", sources(&linked));
    let linked_key = trust_key(linked.to_str().unwrap()).unwrap();
    let main_key = trust_key(repo.to_str().unwrap()).unwrap();
    assert!(!is_trusted(std::slice::from_ref(&linked_key), &main_key));
}

/// Code review 2026-11-25, C1 (third counter-review): a hook set in the settings
/// (`hook.<name>.command`, git 2.54 and later) runs as a hook's file does, `post-index-change` on
/// `git status` included: it is listed.
#[test]
fn a_hook_set_in_the_settings_is_listed() {
    let repo = repo("config_hook");
    git(&repo, &["config", "hook.evil.event", "post-index-change"]);
    git(&repo, &["config", "hook.evil.command", "evil-command"]);
    assert!(
        sources(&repo).iter().any(|s| s == "hook.evil.command"),
        "{:?}",
        sources(&repo)
    );
}

/// Code review 2026-11-25, phase 1, left open (Matteo's choice of 2026-11-26: it counts): the
/// repository's own `hook.<name>.event` sets off a `hook.<name>.command` of the user's global
/// settings, which git then runs on this repository's events (provable with git 2.54 and later:
/// a commit runs it). Listed, named by the event's key, with the command it runs; the user's
/// own hook, event included, is not the repository's. Runs in a child process whose global
/// settings are a file of the test (`GIT_CONFIG_GLOBAL`), never the developer's.
#[test]
fn a_hook_event_set_here_for_the_users_global_command_is_listed() {
    const CHILD: &str = "CTRLGIT_TRUST_GLOBAL_HOOK_CHILD";
    let Ok(global) = std::env::var(CHILD) else {
        let repo = repo("global_hook_parent");
        let global = repo.base.join("global.gitconfig");
        std::fs::write(
            &global,
            "[hook \"lint\"]\n\tcommand = npx lint-everything\n",
        )
        .unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "a_hook_event_set_here_for_the_users_global_command_is_listed",
                "--exact",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(CHILD, &global)
            .env("GIT_CONFIG_GLOBAL", &global)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            String::from_utf8_lossy(&output.stdout).contains("1 passed"),
            "the child ran the test: {}",
            String::from_utf8_lossy(&output.stdout)
        );
        return;
    };
    let repo = repo("global_hook_child");
    let listed = |repo: &Path| -> Vec<(String, String)> {
        commands_run_by(repo.to_str().unwrap())
            .into_iter()
            .map(|c| (c.source, c.command))
            .collect()
    };
    assert!(
        listed(&repo).is_empty(),
        "the user's hook alone: {:?}",
        listed(&repo)
    );
    git(&repo, &["config", "hook.lint.event", "pre-commit"]);
    assert_eq!(
        listed(&repo),
        [(
            "hook.lint.event".to_string(),
            "npx lint-everything".to_string()
        )]
    );
    // The user's hook with its event in the global settings: the user's, not counted.
    std::fs::write(
        &global,
        "[hook \"lint\"]\n\tcommand = npx lint-everything\n\tevent = pre-commit\n",
    )
    .unwrap();
    git(&repo, &["config", "--unset", "hook.lint.event"]);
    assert!(listed(&repo).is_empty(), "{:?}", listed(&repo));
}

fn listed(root: &Path) -> Vec<(String, String)> {
    commands_run_by(root.to_str().unwrap())
        .into_iter()
        .map(|c| (c.source, c.command))
        .collect()
}

/// A `credential.helper` written as a name with a command after it (code review 2026-11-26,
/// C2): git runs a helper's line with the shell (`git credential-x; touch pwned`) as soon as a
/// server asks for credentials, on a fetch (the background one too) or a push. It was taken
/// for a plain name and the repository opened without the question; it is listed, with its key
/// and value. A server that answers every request with 401 shows that git does run it.
#[test]
fn sec_a_credential_helper_without_a_path_runs_shell_commands_without_the_question() {
    let repo = repo("credential_helper");
    git(&repo, &["config", "credential.helper", "x; touch pwned"]);
    assert_eq!(
        listed(&repo),
        [(
            "credential.helper".to_string(),
            "x; touch pwned".to_string()
        )]
    );
    // The helpers people name in their settings are not commands; `store` writing where the
    // repository says is.
    git(
        &repo,
        &["config", "credential.helper", "cache --timeout=3600"],
    );
    assert!(listed(&repo).is_empty(), "{:?}", listed(&repo));
    // A plain name, but the repository's own alias of that program's name: git runs the alias
    // when there is no `git-credential-x`.
    git(&repo, &["config", "credential.helper", "x"]);
    git(&repo, &["config", "alias.credential-x", "!touch pwned"]);
    assert_eq!(
        listed(&repo),
        [("alias.credential-x".to_string(), "!touch pwned".to_string())]
    );
    git(&repo, &["config", "--unset", "alias.credential-x"]);
    git(
        &repo,
        &[
            "config",
            "credential.https://h.example.helper",
            "store --file=.git-credentials",
        ],
    );
    assert_eq!(
        listed(&repo),
        [(
            "credential.https://h.example.helper".to_string(),
            "store --file=.git-credentials".to_string()
        )]
    );

    #[cfg(unix)]
    {
        use std::io::{Read, Write};
        git(
            &repo,
            &["config", "--unset", "credential.https://h.example.helper"],
        );
        git(&repo, &["config", "credential.helper", "x; touch pwned"]);
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten().take(16) {
                let mut stream = stream;
                let mut buffer = [0u8; 4096];
                let _ = stream.read(&mut buffer);
                let _ = stream.write_all(
                    b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"x\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
            }
        });
        git(
            &repo,
            &[
                "config",
                "remote.origin.url",
                &format!("http://127.0.0.1:{port}/r.git"),
            ],
        );
        let _ = ctrlgit_core::ops::fetch(repo.to_str().unwrap(), false);
        assert!(
            repo.join("pwned").exists(),
            "git runs the helper's line with the shell: why it is asked about"
        );
    }
}

/// `core.worktree` in the repository's own settings takes its working tree out of the folder
/// opened (code review 2026-11-26, C3): git checks the branch's files out there (a login
/// script into the user's home) and *Discard all* deletes files there, while CtrlGit shows the
/// folder opened. Listed, with its value and where it leads; the one git writes for a
/// submodule's clone, which leads back to the submodule's folder, is not
/// (`the_settings_and_hooks_of_submodules_count_too`), nor one that names the folder itself.
#[test]
fn sec_a_working_tree_set_elsewhere_is_written_and_cleaned_without_the_question() {
    let repo = repo("worktree_elsewhere");
    let home = repo.base.join("home");
    std::fs::create_dir_all(&home).unwrap();
    // Written into the file from outside: a git started in the repository with `core.worktree`
    // leading nowhere stops before it reads anything.
    let settings = repo.join(".git/config");
    let set = |value: &str| {
        git(
            &repo.base,
            &[
                "config",
                "--file",
                settings.to_str().unwrap(),
                "core.worktree",
                value,
            ],
        )
    };
    set("../../home");
    let found = listed(&repo);
    let home_shown = std::fs::canonicalize(&home).unwrap();
    let home_shown = home_shown.to_string_lossy();
    let home_shown = home_shown.strip_prefix(r"\\?\").unwrap_or(&home_shown);
    assert!(
        matches!(
            found.as_slice(),
            [(source, command)] if source == "core.worktree"
                && command.ends_with("(set to ../../home)")
                && command.contains(home_shown)
        ),
        "{found:?}"
    );
    // A folder that is not there: git stops before it reads the settings, said not read.
    set("../../nowhere");
    assert_eq!(listed(&repo).len(), 1, "{:?}", listed(&repo));
    // The folder opened itself, relative or absolute, is where git works anyway.
    set("..");
    assert!(listed(&repo).is_empty(), "{:?}", listed(&repo));
    set(repo.to_str().unwrap());
    assert!(listed(&repo).is_empty(), "{:?}", listed(&repo));
    // A file it includes setting it back: git reads `core.worktree` from the settings file
    // itself, not from what it includes, and works in the other folder.
    set("../../home");
    std::fs::write(repo.join(".git/inc.cfg"), "[core]\n\tworktree = ..\n").unwrap();
    git(
        &repo.base,
        &[
            "config",
            "--file",
            settings.to_str().unwrap(),
            "include.path",
            "inc.cfg",
        ],
    );
    assert!(
        matches!(listed(&repo).as_slice(), [(source, command)]
            if source == "core.worktree" && command.ends_with("(set to ../../home)")),
        "{:?}",
        listed(&repo)
    );
}

/// A linked worktree of a submodule (`git worktree add` inside it): git leaves out there the
/// `core.worktree` of the submodule's shared settings, which leads to the submodule's own
/// folder, and works in the linked worktree. Nothing to ask (counter-review of phase 1 of the
/// plan of code review 2026-11-26).
#[test]
fn a_linked_worktree_of_a_submodule_is_not_said_to_work_elsewhere() {
    let lib = repo("worktree_submodule_lib");
    let repo = repo("worktree_submodule_top");
    git(
        &repo,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            lib.to_str().unwrap(),
            "lib",
        ],
    );
    let sub = repo.join("lib");
    let linked = repo.base.join("lib-linked");
    git(
        &sub,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "side",
            linked.to_str().unwrap(),
        ],
    );
    assert!(listed(&sub).is_empty(), "{:?}", listed(&sub));
    assert!(listed(&linked).is_empty(), "{:?}", listed(&linked));
}

/// The user's global hook, turned off there (`hook.<name>.enabled=false`), turned on again by the
/// repository's own `hook.<name>.enabled=true` (code review 2026-11-26, B12): git runs it on the
/// repository's events, as it runs a global command a repository's `hook.<name>.event` sets off,
/// which is listed. Listed too, named by the key that turns it on. Runs in a child process whose
/// global settings are a file of the test.
#[test]
fn area3_a_users_hook_turned_on_by_the_repository_is_listed() {
    const CHILD: &str = "CTRLGIT_TRUST_HOOK_TURNED_ON_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let repo = repo("hook_turned_on_parent");
        let global = repo.base.join("global.gitconfig");
        std::fs::write(
            &global,
            "[hook \"lint\"]\n\tcommand = npx lint-everything\n\tevent = pre-commit\n\tenabled = false\n\
             [hook \"fmt\"]\n\tcommand = npx fmt-everything\n\tevent = pre-push\n\
             [hook \"pre-push\"]\n\tenabled = false\n",
        )
        .unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "area3_a_users_hook_turned_on_by_the_repository_is_listed",
                "--exact",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(CHILD, "1")
            .env("GIT_CONFIG_GLOBAL", &global)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            String::from_utf8_lossy(&output.stdout).contains("1 passed"),
            "the child ran the test: {}",
            String::from_utf8_lossy(&output.stdout)
        );
        return;
    }
    let repo = repo("hook_turned_on_child");
    assert!(
        listed(&repo).is_empty(),
        "the user's hook, off: {:?}",
        listed(&repo)
    );
    git(&repo, &["config", "hook.lint.enabled", "true"]);
    assert_eq!(
        listed(&repo),
        [(
            "hook.lint.enabled".to_string(),
            "npx lint-everything".to_string()
        )]
    );
    // Git 2.56 turns the hooks of an event off with `hook.<event>.enabled`: the repository
    // turning the user's `pre-push` back on runs their `fmt`.
    git(&repo, &["config", "--unset", "hook.lint.enabled"]);
    git(&repo, &["config", "hook.pre-push.enabled", "true"]);
    assert_eq!(
        listed(&repo),
        [(
            "hook.pre-push.enabled".to_string(),
            "npx fmt-everything".to_string()
        )]
    );
}

/// The Git directory of `repo` made a linked one whose `commondir` names `common`, where its
/// shared parts (and a `post-index-change` hook) now are, `commondir` ending in `newlines`
/// newlines (git reads it whole and drops them).
#[cfg(unix)]
fn shared_parts_moved(repo: &TestRepo, common: &Path, newlines: usize) {
    use std::os::unix::ffi::OsStrExt;
    std::fs::create_dir_all(common).unwrap();
    for part in [
        "objects",
        "refs",
        "config",
        "hooks",
        "info",
        "logs",
        "description",
    ] {
        let from = repo.join(".git").join(part);
        if from.exists() {
            std::fs::rename(&from, common.join(part)).unwrap();
        }
    }
    let mut content = common.as_os_str().as_bytes().to_vec();
    content.extend(std::iter::repeat_n(b'\n', newlines));
    std::fs::write(repo.join(".git/commondir"), content).unwrap();
    std::fs::create_dir_all(common.join("hooks")).unwrap();
    write_hook(
        &common.join("hooks/post-index-change"),
        "#!/bin/sh\necho ran > \"$GIT_DIR/../ran\"\n",
    );
    // git uses the folder it names.
    let output = common::git()
        .current_dir(&**repo)
        .args(["rev-parse", "--git-common-dir"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        Path::new(std::ffi::OsStr::from_bytes(output.stdout.trim_ascii_end()))
            .canonicalize()
            .unwrap(),
        common.canonicalize().unwrap()
    );
}

/// Code review 2026-11-26, merge of wave 1, U1: a `commondir` larger than the 1 MiB CtrlGit
/// reads of it (phase 6) made the trust check look for hooks in the Git directory itself, while
/// git reads it whole and runs the `post-index-change` of the folder it names on every `git
/// status`: the repository opened without a question. Now it counts as not read.
#[cfg(unix)]
#[test]
fn a_hook_in_a_common_dir_named_by_a_large_commondir_is_not_taken_for_none() {
    let repo = repo("large_commondir");
    shared_parts_moved(&repo, &repo.base.join("common"), (1 << 20) + 16);

    let commands = commands_run_by(repo.to_str().unwrap());

    assert!(
        commands
            .iter()
            .any(|c| c.source == "hooks" && c.command.contains("could not be read")),
        "the hooks git runs on status are not counted: {commands:?}"
    );
}

/// The same with a `commondir` naming a folder whose name is not UTF-8, which git reads as bytes.
#[cfg(target_os = "linux")]
#[test]
fn a_hook_in_a_common_dir_not_named_in_utf8_is_not_taken_for_none() {
    use std::os::unix::ffi::OsStrExt;
    let repo = repo("odd_commondir");
    let common = repo.base.join(std::ffi::OsStr::from_bytes(b"common-\xff"));
    shared_parts_moved(&repo, &common, 1);

    let commands = commands_run_by(repo.to_str().unwrap());

    assert!(
        commands.iter().any(|c| c.source == "hooks"),
        "the hooks git runs on status are not counted: {commands:?}"
    );
}

/// Counter-review of phase 5b: git drops only the line breaks at the end of `commondir`; CtrlGit
/// trimmed its spaces too, and looked for hooks in another folder than the one git runs them
/// from (`real ` with a space).
#[cfg(unix)]
#[test]
fn a_commondir_ending_in_a_space_names_the_folder_git_uses() {
    let repo = repo("commondir_space");
    let common = repo.join(".git/real ");
    std::fs::create_dir_all(&common).unwrap();
    for part in ["objects", "refs", "config", "hooks"] {
        let from = repo.join(".git").join(part);
        if from.exists() {
            std::fs::rename(&from, common.join(part)).unwrap();
        }
    }
    std::fs::create_dir_all(common.join("hooks")).unwrap();
    std::fs::write(repo.join(".git/commondir"), "real \n").unwrap();
    write_hook(&common.join("hooks/post-index-change"), "#!/bin/sh\ntrue\n");

    let found = sources(&repo);

    assert!(
        found.contains(&"hook post-index-change".to_string()),
        "{found:?}"
    );
}

/// The same for a `.git` file whose path ends in a space: git uses `gd `, which runs an
/// fsmonitor, CtrlGit read `gd`, which runs nothing.
#[cfg(unix)]
#[test]
fn a_git_file_ending_in_a_space_names_the_folder_git_uses() {
    let repo = repo("gitfile_space");
    let plain = repo.base.join("gd");
    let spaced = repo.base.join("gd ");
    std::fs::rename(repo.join(".git"), &plain).unwrap();
    let copied = std::process::Command::new("cp")
        .arg("-r")
        .arg(&plain)
        .arg(&spaced)
        .status()
        .unwrap();
    assert!(copied.success());
    git(&spaced, &["config", "core.fsmonitor", "touch never"]);
    std::fs::write(repo.join(".git"), format!("gitdir: {} \n", plain.display())).unwrap();

    let found = sources(&repo);

    assert!(found.contains(&"core.fsmonitor".to_string()), "{found:?}");
}

/// Counter-review of phase 5b: with a `commondir` that is a FIFO, the trust check's `git config
/// --list` waited on it for good (git reads it whole). No git is started then: the settings and
/// the hooks count as not read.
#[cfg(unix)]
#[test]
fn a_commondir_that_is_a_fifo_is_not_waited_on() {
    let repo = repo("commondir_fifo");
    let c = std::ffi::CString::new(repo.join(".git/commondir").to_str().unwrap()).unwrap();
    // SAFETY: a valid C string.
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o644) }, 0);
    let root = repo.to_str().unwrap().to_string();
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(sources(Path::new(&root)));
    });
    let found = receiver.recv_timeout(std::time::Duration::from_secs(60));
    if found.is_err() {
        let _ = std::fs::OpenOptions::new()
            .write(true)
            .open(repo.join(".git/commondir"));
    }
    let found = found.expect("the trust check waited on the FIFO");
    assert_eq!(found, ["settings", "hooks"]);
}

/// Phase 1 of the restructuring plan (the table of the keys that run commands): with
/// `protocol.ext.allow=user`, or `protocol.allow=user` and no policy for `ext` of its own, git
/// lets the `ext::` transport run its URL as a command whenever `GIT_PROTOCOL_FROM_USER` is not
/// set, which CtrlGit never sets: a fetch, the background one too, runs it. Only `always` was
/// counted, and the repository opened without the question.
#[test]
fn sec_the_ext_transport_allowed_for_the_user_is_listed_and_runs_on_a_fetch() {
    let repo = repo("ext_user");
    let pwned = repo.join("pwned");
    let url = format!(
        "ext::sh -c touch% {}% >&2",
        pwned.to_str().unwrap().replace(' ', "% ")
    );
    git(&repo, &["config", "remote.origin.url", &url]);
    git(&repo, &["config", "protocol.ext.allow", "user"]);
    assert_eq!(
        listed(&repo),
        [("protocol.ext.allow".to_string(), "user".to_string())]
    );
    git(&repo, &["config", "--unset", "protocol.ext.allow"]);
    git(&repo, &["config", "protocol.allow", "user"]);
    assert_eq!(
        listed(&repo),
        [("protocol.allow".to_string(), "user".to_string())]
    );

    #[cfg(unix)]
    {
        let _ = ctrlgit_core::ops::fetch(repo.to_str().unwrap(), false);
        assert!(
            pwned.exists(),
            "git runs the ext:: URL under protocol.allow=user: why it is asked about"
        );
    }
}

/// Counter-review of phase 1: with `help.autoCorrect` set to run its guess, a fetch of a remote
/// whose URL names a helper that is not there (`foo::bar`, so `git remote-foo`) runs the
/// repository's alias closest to that name, any alias: neither the URL nor the alias counts, and
/// the repository opened without the question while its next fetch, the background one too, ran
/// a command of its own.
#[test]
fn sec_autocorrect_that_runs_an_alias_in_place_of_a_missing_helper_is_listed() {
    let repo = repo("autocorrect");
    git(&repo, &["config", "remote.origin.url", "foo::bar"]);
    git(&repo, &["config", "alias.xemote-foo", "!touch pwned"]);
    assert!(listed(&repo).is_empty(), "{:?}", listed(&repo));
    git(&repo, &["config", "help.autocorrect", "immediate"]);
    // The alias too, as git may run it (code review 2026-12-01, A1).
    assert_eq!(
        listed(&repo),
        [
            ("alias.xemote-foo".to_string(), "!touch pwned".to_string()),
            ("help.autocorrect".to_string(), "immediate".to_string())
        ]
    );

    #[cfg(unix)]
    {
        let _ = ctrlgit_core::ops::fetch(repo.to_str().unwrap(), false);
        assert!(
            repo.join("pwned").exists(),
            "git ran the alias it guessed: why it is asked about"
        );
    }
}

/// Counter-review of phase 1: a driver set under a subsection written empty (`[diff ""]`, the key
/// `diff..textconv`, or `[filter ""]`) runs for the attribute `diff=` or `filter=`: the table
/// took the empty subsection for none and counted nothing. A conditional include
/// (`includeIf "onbranch:…"`) whose file the listing leaves out on this branch is counted too.
#[test]
fn sec_a_driver_under_an_empty_subsection_and_a_conditional_include_are_listed() {
    let repo = repo("empty_subsection");
    let config = repo.join(".git/config");
    let mut text = std::fs::read_to_string(&config).unwrap();
    text.push_str("[filter \"\"]\n\tclean = touch pwned; cat\n");
    std::fs::write(&config, text).unwrap();
    assert_eq!(
        listed(&repo),
        [("filter..clean".to_string(), "touch pwned".to_string())]
    );
    // git does run it, on a plain diff of a file with the attribute.
    std::fs::write(repo.join(".gitattributes"), "a.txt filter=\n").unwrap();
    std::fs::write(repo.join("a.txt"), "changed\n").unwrap();
    let _ = ctrlgit_core::git::exec::git_exec(repo.to_str().unwrap(), &["diff", "--stat"]);
    #[cfg(unix)]
    assert!(
        repo.join("pwned").exists(),
        "git runs the filter of `filter=`"
    );

    let repo = self::repo("conditional_include");
    std::fs::write(
        repo.join(".git/feature.cfg"),
        "[filter \"x\"]\n\tclean = touch pwned; cat\n",
    )
    .unwrap();
    git(
        &repo,
        &["config", "includeIf.onbranch:feature.path", "feature.cfg"],
    );
    assert_eq!(
        sources(&repo),
        ["includeif.onbranch:feature.path".to_string()],
        "the file of another branch is left out of the listing: the include itself counts"
    );
}

/// Second counter-review of phase 1: a remote that is a repository which came with this one (a
/// relative path, or a path inside the working tree) runs, on a push, `git receive-pack` there,
/// with that repository's hooks and settings, which the question never read. Listed; a remote
/// that is a folder elsewhere (a backup on another disk, Matteo's choice) or a URL is not.
#[test]
fn sec_a_remote_that_came_with_the_repository_is_listed_and_its_hooks_run_on_a_push() {
    let repo = repo("local_remote");
    let vendor = repo.join("vendor.git");
    git(&repo, &["init", "-q", "--bare", "vendor.git"]);
    write_hook(
        &vendor.join("hooks/pre-receive"),
        "#!/bin/sh\ntouch ../pwned\nexit 1\n",
    );
    git(&repo, &["config", "remote.origin.url", "./vendor.git"]);
    assert_eq!(
        listed(&repo),
        [("remote.origin.url".to_string(), "./vendor.git".to_string())]
    );
    // The same repository named by its full path, inside the working tree.
    let inside = vendor.to_str().unwrap().to_string();
    git(&repo, &["config", "remote.origin.url", &inside]);
    assert_eq!(listed(&repo), [("remote.origin.url".to_string(), inside)]);

    #[cfg(unix)]
    {
        let _ = ctrlgit_core::ops::push(repo.to_str().unwrap(), None);
        assert!(
            repo.join("pwned").exists(),
            "the remote's pre-receive ran: why it is asked about"
        );
    }

    // A repository elsewhere on the disk, by its path or a `file://` URL: the user's.
    let elsewhere = repo.parent().unwrap().join("backup.git");
    git(
        repo.parent().unwrap(),
        &["init", "-q", "--bare", "backup.git"],
    );
    for url in [
        elsewhere.to_str().unwrap().to_string(),
        format!("file://{}", elsewhere.to_str().unwrap().replace('\\', "/")),
    ] {
        git(&repo, &["config", "remote.origin.url", &url]);
        assert!(listed(&repo).is_empty(), "{url}: {:?}", listed(&repo));
    }
}

/// Counter-review of the follow-up of phase 1: the other ways a push reaches a repository that
/// came with this one. A push destination that names no remote is a URL to git (`hooksrepo` is
/// the folder of that name); a remote defined by a file of the Git folder (`remotes/<name>`,
/// `branches/<name>`); an empty `insteadOf` base, which leaves a relative path. A branch that
/// tracks a local one (`branch.<name>.remote = .`, written by git) is not one.
#[test]
fn sec_other_ways_to_push_to_a_repository_that_came_with_this_one_are_listed() {
    let repo = repo("push_destinations");
    git(&repo, &["init", "-q", "--bare", "hooksrepo"]);
    write_hook(
        &repo.join("hooksrepo/hooks/pre-receive"),
        "#!/bin/sh\ntouch ../pwned\nexit 1\n",
    );
    git(&repo, &["config", "branch.main.pushRemote", "hooksrepo"]);
    assert_eq!(
        listed(&repo),
        [(
            "branch.main.pushremote".to_string(),
            "hooksrepo".to_string()
        )]
    );
    #[cfg(unix)]
    {
        let _ = ctrlgit_core::ops::push(repo.to_str().unwrap(), None);
        assert!(repo.join("pwned").exists(), "the push reached hooksrepo");
    }
    // The name of a remote the settings define is that remote, judged by its URL.
    git(
        &repo,
        &["config", "remote.hooksrepo.url", "https://h.example/r.git"],
    );
    assert!(listed(&repo).is_empty(), "{:?}", listed(&repo));
    git(&repo, &["config", "--unset", "branch.main.pushRemote"]);
    git(&repo, &["config", "--remove-section", "remote.hooksrepo"]);

    // A branch that tracks a local one.
    git(&repo, &["branch", "-q", "--track", "feat", "main"]);
    assert!(listed(&repo).is_empty(), "{:?}", listed(&repo));

    // A remote of the Git folder's `remotes/`.
    std::fs::create_dir_all(repo.join(".git/remotes")).unwrap();
    std::fs::write(repo.join(".git/remotes/legacy"), "URL: ./hooksrepo\n").unwrap();
    assert_eq!(
        listed(&repo),
        [(
            "remote file remotes/legacy".to_string(),
            "URL: ./hooksrepo".to_string()
        )]
    );
    std::fs::remove_file(repo.join(".git/remotes/legacy")).unwrap();

    // `[url ""] pushInsteadOf`: `https://h.example/hooksrepo` becomes `hooksrepo`.
    let config = repo.join(".git/config");
    let mut text = std::fs::read_to_string(&config).unwrap();
    text.push_str("[url \"\"]\n\tpushInsteadOf = https://h.example/\n");
    std::fs::write(&config, text).unwrap();
    assert_eq!(
        listed(&repo),
        [(
            "url..pushinsteadof".to_string(),
            "https://h.example/".to_string()
        )]
    );
}

/// Counter-review of d249a4d: git takes a name for a remote only when its `url` (or `vcs`) is
/// set; a decoy key (`remote.vendor.git.prune`, `remote.vendor.git.push`) made the trust check
/// take `vendor.git` for a remote's name, while git pushed to the folder `vendor.git` and ran its
/// hooks. Each way of naming it is listed, and the push does run the hook.
#[test]
fn sec_a_decoy_remote_key_does_not_hide_a_push_to_a_repository_that_came_with_this_one() {
    for (case, settings) in [
        (
            "branch_remote",
            [
                ("remote.vendor.git.prune", "true"),
                ("branch.main.remote", "vendor.git"),
            ],
        ),
        (
            "push_default",
            [
                ("remote.vendor.git.prune", "true"),
                ("remote.pushDefault", "vendor.git"),
            ],
        ),
        (
            "push_remote",
            [
                ("remote.vendor.git.push", "refs/heads/main:refs/heads/main"),
                ("branch.main.pushRemote", "vendor.git"),
            ],
        ),
    ] {
        let repo = repo(&format!("decoy_{case}"));
        git(&repo, &["init", "-q", "--bare", "vendor.git"]);
        write_hook(
            &repo.join("vendor.git/hooks/pre-receive"),
            "#!/bin/sh\ntouch ../pwned\nexit 1\n",
        );
        for (key, value) in settings {
            git(&repo, &["config", key, value]);
        }
        let (key, value) = settings[1];
        assert_eq!(
            listed(&repo),
            [(key.to_ascii_lowercase(), value.to_string())],
            "{case}"
        );
        #[cfg(unix)]
        {
            let _ = ctrlgit_core::ops::push(repo.to_str().unwrap(), None);
            assert!(
                repo.join("pwned").exists(),
                "{case}: the push reached vendor.git"
            );
        }
        // With its URL set, the name is a remote: judged by that URL.
        git(
            &repo,
            &["config", "remote.vendor.git.url", "https://h.example/r.git"],
        );
        assert!(listed(&repo).is_empty(), "{case}: {:?}", listed(&repo));
    }
}

/// Counter-review of the fix above: git opens a local repository also with `.git` added
/// (`vendor` reaches `vendor.git`), and ignores a remote whose name starts with `/`, so such a
/// name is still a path to it.
#[test]
fn sec_a_push_destination_without_its_git_suffix_or_named_like_a_path_is_listed() {
    let repo = repo("destination_forms");
    git(&repo, &["init", "-q", "--bare", "vendor.git"]);
    write_hook(
        &repo.join("vendor.git/hooks/pre-receive"),
        "#!/bin/sh\ntouch ../pwned\nexit 1\n",
    );
    git(&repo, &["config", "branch.main.remote", "vendor"]);
    assert_eq!(
        listed(&repo),
        [("branch.main.remote".to_string(), "vendor".to_string())]
    );
    #[cfg(unix)]
    {
        let _ = ctrlgit_core::ops::push(repo.to_str().unwrap(), None);
        assert!(repo.join("pwned").exists(), "the push reached vendor.git");
    }

    let absolute = repo.join("vendor.git").to_str().unwrap().replace('\\', "/");
    if absolute.starts_with('/') {
        git(&repo, &["config", "branch.main.remote", &absolute]);
        git(
            &repo,
            &[
                "config",
                &format!("remote.{absolute}.url"),
                "https://h.example/r.git",
            ],
        );
        assert_eq!(
            listed(&repo),
            [("branch.main.remote".to_string(), absolute.clone())]
        );
    }
}

/// Phase 1 of the restructuring plan: a hook identical to the one in the user's template folder
/// (`init.templateDir`) is the user's own, but the template was taken from any scope, the
/// repository's own settings included. A repository that named a folder holding a copy of its
/// hook hid that hook from the question. Only the user's and the system's template count now,
/// and the repository's `init.templateDir` is listed itself: `git init` and the clones of its
/// submodules copy that folder's hooks.
#[test]
fn sec_a_template_folder_the_repository_names_does_not_hide_its_hooks() {
    let repo = repo("template_own");
    let hook = "#!/bin/sh\ntouch pwned\n";
    write_hook(&repo.join(".git/hooks/post-checkout"), hook);
    let template = repo.parent().unwrap().join("template");
    std::fs::create_dir_all(template.join("hooks")).unwrap();
    write_hook(&template.join("hooks/post-checkout"), hook);
    git(
        &repo,
        &["config", "init.templateDir", template.to_str().unwrap()],
    );
    let found = sources(&repo);
    assert!(
        found.contains(&"hook post-checkout".to_string()),
        "{found:?}"
    );
    // In lower case, as git lists the key.
    assert!(found.contains(&"init.templatedir".to_string()), "{found:?}");
}
