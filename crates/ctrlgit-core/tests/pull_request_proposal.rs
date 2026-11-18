//! What a new pull request starts from: the title and description proposed from the commits
//! `base..head` and the repository's templates, and whether the head branch must be published
//! first — read from throwaway repositories, never from the network.

use ctrlgit_core::forge::{
    BranchPublication, ForgeProvider, PROPOSAL_MAX_COMMITS, PublishState, branch_publication,
    propose_pull_request, title_from_branch,
};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TestRepo(PathBuf);

impl TestRepo {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let nonce = format!("{nanos}_{}", NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed));
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_pr_proposal_{name}_{}_{nonce}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).expect("create temporary repository");
        Self(root)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn root(&self) -> &str {
        self.0.to_str().expect("UTF-8 temp path")
    }
}

impl Drop for TestRepo {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).expect("remove temporary repository");
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .expect("start git");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn repo(name: &str) -> TestRepo {
    let repo = TestRepo::new(name);
    git(repo.path(), &["init", "-q", "-b", "main"]);
    git(repo.path(), &["config", "user.name", "CtrlGit Test"]);
    git(
        repo.path(),
        &["config", "user.email", "ctrlgit@example.invalid"],
    );
    git(repo.path(), &["config", "core.autocrlf", "false"]);
    commit(&repo, "base.txt", "base\n", "base");
    repo
}

fn write(repo: &TestRepo, path: &str, text: &str) {
    let path = repo.path().join(path);
    std::fs::create_dir_all(path.parent().unwrap()).expect("create folder");
    std::fs::write(path, text).expect("write file");
}

fn commit(repo: &TestRepo, path: &str, text: &str, message: &str) {
    write(repo, path, text);
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-q", "-m", message]);
}

fn propose(repo: &TestRepo, provider: ForgeProvider) -> ctrlgit_core::forge::PullRequestProposal {
    propose_pull_request(
        repo.root(),
        provider,
        "main",
        "refs/heads/feature/add-login_page",
        "main",
        "feature/add-login_page",
    )
    .expect("a proposal")
}

#[test]
fn one_commit_proposes_its_subject_and_body() {
    let repo = repo("one");
    git(
        repo.path(),
        &["switch", "-q", "-c", "feature/add-login_page"],
    );
    commit(
        &repo,
        "login.rs",
        "fn login() {}\n",
        "Add the login page\n\nIt asks for a name and a password.\n\nCloses #12",
    );
    let proposal = propose(&repo, ForgeProvider::GitHub);
    assert_eq!(proposal.title, "Add the login page");
    assert_eq!(
        proposal.body,
        "It asks for a name and a password.\n\nCloses #12"
    );
    assert_eq!((proposal.commits, proposal.more_commits), (1, false));
    assert_eq!(proposal.template, None);
    assert!(proposal.templates.is_empty());
}

#[test]
fn several_commits_propose_the_branch_name_and_their_subjects_oldest_first() {
    let repo = repo("several");
    git(
        repo.path(),
        &["switch", "-q", "-c", "feature/add-login_page"],
    );
    commit(&repo, "a.txt", "a\n", "First step");
    commit(&repo, "b.txt", "b\n", "Second step\n\nwith a body");
    // The base moves on and is merged in: the merge is left out of the list.
    git(repo.path(), &["switch", "-q", "main"]);
    commit(&repo, "main.txt", "m\n", "Work on main");
    git(repo.path(), &["switch", "-q", "feature/add-login_page"]);
    git(repo.path(), &["merge", "-q", "--no-edit", "main"]);
    commit(&repo, "c.txt", "c\n", "Third step");
    let proposal = propose(&repo, ForgeProvider::GitLab);
    assert_eq!(proposal.title, "Feature/add login page");
    assert_eq!(proposal.body, "- First step\n- Second step\n- Third step");
    assert_eq!(proposal.commits, 3);

    // Nothing the base lacks: nothing to propose, said by the count.
    let empty = propose_pull_request(
        repo.root(),
        ForgeProvider::GitHub,
        "feature/add-login_page",
        "main",
        "feature/add-login_page",
        "main",
    )
    .unwrap();
    assert_eq!(empty.commits, 0);
    assert_eq!(empty.title, "Main");
    assert_eq!(empty.body, "");
}

#[test]
fn a_branch_far_from_its_base_is_counted_up_to_the_bound_and_titled_by_its_name() {
    let repo = repo("far");
    git(
        repo.path(),
        &["switch", "-q", "-c", "feature/add-login_page"],
    );
    // `git fast-import` writes the long history in one process.
    let mut stream = String::new();
    let base = git(repo.path(), &["rev-parse", "HEAD"]);
    for n in 0..=PROPOSAL_MAX_COMMITS {
        let message = format!("step {n}");
        stream.push_str(&format!(
            "commit refs/heads/feature/add-login_page\ncommitter CtrlGit Test <ctrlgit@example.invalid> {} +0000\ndata {}\n{message}\n",
            1_700_000_000 + n,
            message.len()
        ));
        if n == 0 {
            stream.push_str(&format!("from {base}\n"));
        }
        stream.push('\n');
    }
    let mut child = Command::new("git")
        .args(["fast-import", "--quiet", "--force"])
        .current_dir(repo.path())
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("start git fast-import");
    use std::io::Write;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stream.as_bytes())
        .unwrap();
    assert!(child.wait().unwrap().success());
    let proposal = propose(&repo, ForgeProvider::GitHub);
    assert!(proposal.more_commits);
    assert_eq!(proposal.commits, PROPOSAL_MAX_COMMITS);
    assert_eq!(proposal.title, "Feature/add login page");
    assert_eq!(proposal.body, "");
}

#[test]
fn branch_names_become_titles_as_github_writes_them() {
    assert_eq!(title_from_branch("fix-login_page"), "Fix login page");
    assert_eq!(title_from_branch("feature/über-cool"), "Feature/über cool");
    assert_eq!(title_from_branch(""), "");
}

#[test]
fn github_takes_its_template_from_the_base_and_lists_the_others() {
    let repo = repo("github");
    write(
        &repo,
        ".github/PULL_REQUEST_TEMPLATE.md",
        "## What\n\n## Why\n",
    );
    write(&repo, "docs/pull_request_template.md", "from docs\n");
    write(&repo, ".github/pull_request_template/bug.md", "## Bug\n");
    write(
        &repo,
        ".github/pull_request_template/feature.MD",
        "## Feature\n",
    );
    write(
        &repo,
        ".github/pull_request_template/notes.txt",
        "not a template\n",
    );
    commit(&repo, "README.md", "readme\n", "templates");
    git(
        repo.path(),
        &["switch", "-q", "-c", "feature/add-login_page"],
    );
    // Changed on the head only: GitHub reads the base's.
    write(
        &repo,
        ".github/PULL_REQUEST_TEMPLATE.md",
        "changed on the branch\n",
    );
    commit(
        &repo,
        "login.rs",
        "fn login() {}\n",
        "Add login\n\nWith a body",
    );
    let proposal = propose(&repo, ForgeProvider::GitHub);
    assert_eq!(proposal.title, "Add login");
    assert_eq!(
        proposal.body, "## What\n\n## Why",
        "the template wins over the body"
    );
    assert_eq!(
        proposal.template.as_deref(),
        Some(".github/PULL_REQUEST_TEMPLATE.md")
    );
    let names: Vec<(&str, &str)> = proposal
        .templates
        .iter()
        .map(|t| (t.path.as_str(), t.name.as_str()))
        .collect();
    assert_eq!(
        names,
        [
            (".github/PULL_REQUEST_TEMPLATE.md", "PULL_REQUEST_TEMPLATE"),
            (".github/pull_request_template/bug.md", "bug"),
            (".github/pull_request_template/feature.MD", "feature"),
        ]
    );

    // Without one in `.github`, the root's comes before `docs/`.
    let repo = repo_with(&[
        ("pull_request_template.md", "from the root"),
        ("docs/pull_request_template.md", "from docs"),
    ]);
    assert_eq!(propose(&repo, ForgeProvider::GitHub).body, "from the root");
    let repo = repo_with(&[("docs/pull_request_template.md", "from docs")]);
    assert_eq!(propose(&repo, ForgeProvider::GitHub).body, "from docs");
}

/// A repository whose base has `files`, and a feature branch of one commit.
fn repo_with(files: &[(&str, &str)]) -> TestRepo {
    let repo = repo("with");
    for (path, text) in files {
        write(&repo, path, text);
    }
    commit(&repo, "README.md", "readme\n", "templates");
    git(
        repo.path(),
        &["switch", "-q", "-c", "feature/add-login_page"],
    );
    commit(&repo, "login.rs", "fn login() {}\n", "Add login");
    repo
}

#[test]
fn gitlab_fills_in_its_variables_in_the_default_template() {
    let repo = repo_with(&[
        (
            ".gitlab/merge_request_templates/Default.md",
            "From %{source_branch} into %{target_branch}\n\n%{all_commits}\n\nFirst: %{first_commit}\n",
        ),
        (".gitlab/merge_request_templates/Bug.md", "## Bug\n"),
        (".gitlab/merge_request_templates/readme.txt", "not one\n"),
    ]);
    commit(&repo, "two.rs", "\n", "Second change\n\nIts body");
    let proposal = propose(&repo, ForgeProvider::GitLab);
    assert_eq!(proposal.title, "Feature/add login page");
    assert_eq!(
        proposal.body,
        "From feature/add-login_page into main\n\nAdd login\n\nSecond change\n\nIts body\n\nFirst: Add login"
    );
    let paths: Vec<&str> = proposal.templates.iter().map(|t| t.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            ".gitlab/merge_request_templates/Default.md",
            ".gitlab/merge_request_templates/Bug.md"
        ]
    );

    // Without Default.md the templates are offered and the description stays the commits'.
    let repo = repo_with(&[(".gitlab/merge_request_templates/Bug.md", "## Bug\n")]);
    let proposal = propose(&repo, ForgeProvider::GitLab);
    assert_eq!(proposal.body, "");
    assert_eq!(proposal.template, None);
    assert_eq!(proposal.templates.len(), 1);
}

#[test]
fn azure_devops_takes_the_target_branchs_template_then_the_default_in_its_order() {
    let repo = repo_with(&[
        (".vsts/pull_request_template.md", "from vsts"),
        ("docs/pull_request_template.txt", "from docs"),
        (
            ".azuredevops/pull_request_template/branches/main.md",
            "for main",
        ),
        (
            ".azuredevops/pull_request_template/branches/release.md",
            "for release",
        ),
        (".azuredevops/pull_request_template/hotfix.md", "hotfix"),
    ]);
    let proposal = propose(&repo, ForgeProvider::AzureDevOps);
    assert_eq!(proposal.body, "for main");
    let paths: Vec<&str> = proposal.templates.iter().map(|t| t.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            ".azuredevops/pull_request_template/branches/main.md",
            ".vsts/pull_request_template.md",
            ".azuredevops/pull_request_template/hotfix.md"
        ],
        "the default the branch's template replaces is still offered (review 2026-11-18, M39)"
    );
    let repo = repo_with(&[
        (".vsts/pull_request_template.md", "from vsts"),
        ("Pull_Request_Template.md", "from the root"),
    ]);
    assert_eq!(propose(&repo, ForgeProvider::AzureDevOps).body, "from vsts");
    let repo = repo_with(&[("Pull_Request_Template.md", "from the root")]);
    assert_eq!(
        propose(&repo, ForgeProvider::AzureDevOps).body,
        "from the root"
    );
}

#[test]
fn bitbucket_cloud_reads_the_source_branchs_template_and_data_center_none() {
    let repo = repo_with(&[(".bitbucket/pull_request_template.md", "from the base")]);
    assert_eq!(
        propose(&repo, ForgeProvider::Bitbucket).body,
        "from the base"
    );
    commit(
        &repo,
        ".bitbucket/pull_request_template.md",
        "from the source branch\n",
        "Template",
    );
    let proposal = propose(&repo, ForgeProvider::Bitbucket);
    assert_eq!(proposal.body, "from the source branch");
    // Data Center's description templates are settings of the server, not files.
    let proposal = propose(&repo, ForgeProvider::BitbucketDataCenter);
    assert_eq!(proposal.template, None);
    assert_eq!(proposal.body, "- Add login\n- Template");
}

#[test]
fn a_template_too_long_for_a_description_is_left_out() {
    let long = "x".repeat(ctrlgit_core::forge::TEMPLATE_MAX_BYTES + 1);
    let repo = repo_with(&[(".github/pull_request_template.md", long.as_str())]);
    let proposal = propose(&repo, ForgeProvider::GitHub);
    assert_eq!(proposal.template, None);
    assert_eq!(proposal.body, "");
}

#[test]
fn a_branch_must_be_published_when_it_has_no_upstream_or_is_ahead() {
    let server = TestRepo::new("server");
    git(server.path(), &["init", "--bare", "-q", "-b", "main"]);
    let repo = repo("publish");
    git(repo.path(), &["remote", "add", "origin", server.root()]);
    git(repo.path(), &["push", "-q", "-u", "origin", "main"]);
    git(repo.path(), &["switch", "-q", "-c", "feature"]);
    commit(&repo, "a.txt", "a\n", "A");
    let publication = branch_publication(repo.root(), "feature").unwrap();
    assert_eq!(publication.state, PublishState::NotPublished);
    assert!(publication.state.needs_push());

    // Pushed under another name: the pull request's head is the remote's name.
    git(
        repo.path(),
        &["push", "-q", "-u", "origin", "feature:remote-feature"],
    );
    assert_eq!(
        branch_publication(repo.root(), "feature").unwrap(),
        BranchPublication {
            state: PublishState::Published { behind: 0 },
            remote: "origin".into(),
            remote_branch: "remote-feature".into(),
        }
    );
    commit(&repo, "b.txt", "b\n", "B");
    commit(&repo, "c.txt", "c\n", "C");
    let publication = branch_publication(repo.root(), "feature").unwrap();
    assert_eq!(
        publication.state,
        PublishState::Ahead {
            ahead: 2,
            behind: 0
        }
    );
    assert!(publication.state.needs_push());

    // Behind only: the server has every commit of it.
    git(
        repo.path(),
        &["push", "-q", "origin", "feature:remote-feature"],
    );
    git(repo.path(), &["reset", "-q", "--hard", "HEAD~1"]);
    let publication = branch_publication(repo.root(), "feature").unwrap();
    assert_eq!(publication.state, PublishState::Published { behind: 1 });
    assert!(!publication.state.needs_push());
    commit(&repo, "d.txt", "d\n", "D");
    assert_eq!(
        branch_publication(repo.root(), "feature").unwrap().state,
        PublishState::Ahead {
            ahead: 1,
            behind: 1
        }
    );

    // Deleted on the server and pruned: published again by a push.
    git(
        repo.path(),
        &["push", "-q", "origin", "--delete", "remote-feature"],
    );
    git(repo.path(), &["fetch", "-q", "--prune", "origin"]);
    assert_eq!(
        branch_publication(repo.root(), "feature").unwrap().state,
        PublishState::UpstreamGone
    );
    assert!(branch_publication(repo.root(), "missing").is_err());
}

/// Review 2026-11-18, M39: with a template for the target branch
/// (`pull_request_template/branches/main.md`), Azure DevOps starts the description from it, and
/// `.azuredevops/pull_request_template.md` stays among the templates, right after it.
#[test]
fn azure_devops_lists_its_default_template_beside_the_target_branch_s() {
    let repo = repo_with(&[
        (".azuredevops/pull_request_template.md", "default"),
        (".azuredevops/pull_request_template/bug.md", "bug"),
        (
            ".azuredevops/pull_request_template/branches/main.md",
            "for main",
        ),
    ]);
    let proposal = propose(&repo, ForgeProvider::AzureDevOps);
    assert_eq!(
        proposal.body, "for main",
        "the target branch's template starts it"
    );
    let paths: Vec<&str> = proposal.templates.iter().map(|t| t.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            ".azuredevops/pull_request_template/branches/main.md",
            ".azuredevops/pull_request_template.md",
            ".azuredevops/pull_request_template/bug.md",
        ],
        "the branch's template first, then the default, then the others"
    );
    assert_eq!(
        proposal.template.as_deref(),
        Some(".azuredevops/pull_request_template/branches/main.md")
    );
    assert_eq!(proposal.templates[0].for_branch.as_deref(), Some("main"));
    assert!(
        proposal.templates[1..]
            .iter()
            .all(|t| t.for_branch.is_none())
    );

    // Without a template for the target branch, only the default is a candidate, as before.
    let repo = repo_with(&[
        (".azuredevops/pull_request_template.md", "default"),
        (
            ".azuredevops/pull_request_template/branches/develop.md",
            "for develop",
        ),
    ]);
    let proposal = propose(&repo, ForgeProvider::AzureDevOps);
    assert_eq!(proposal.body, "default");
    let paths: Vec<&str> = proposal.templates.iter().map(|t| t.path.as_str()).collect();
    assert_eq!(paths, [".azuredevops/pull_request_template.md"]);
}
