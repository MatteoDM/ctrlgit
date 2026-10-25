use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Pseudo-hash of the row that stands for uncommitted changes.
pub const WORKTREE: &str = "WORKTREE";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphLine {
    pub from: i32,
    pub to: i32,
    pub color: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphRow {
    pub col: i32,
    pub color: i32,
    pub top: Vec<GraphLine>,
    pub bottom: Vec<GraphLine>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Commit {
    pub hash: String,
    pub parents: Vec<String>,
    pub author: String,
    pub email: String,
    pub date: i64,
    pub subject: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Row {
    pub hash: String,
    pub parents: Vec<String>,
    pub author: String,
    pub email: String,
    pub date: i64,
    pub subject: String,
    pub graph: GraphRow,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Upstream {
    pub name: String,
    pub remote: String,
    pub branch: String,
    pub ahead: i32,
    pub behind: i32,
    pub gone: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Branch {
    pub name: String,
    pub hash: String,
    pub current: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upstream: Option<Upstream>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NamedRef {
    pub name: String,
    pub hash: String,
}

/// A tag published on one or more remotes that does not exist locally.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct RemoteTag {
    pub name: String,
    /// The commit the tag points to (peeled for annotated tags).
    pub hash: String,
    pub remotes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Stash {
    #[serde(rename = "ref")]
    pub r#ref: String,
    pub hash: String,
    #[serde(default)]
    pub parent_hash: Option<String>,
    /// Git's synthetic index and untracked-file snapshot commits (parents after the first).
    #[serde(rename = "snapshotParents", default)]
    pub snapshot_parents: Vec<String>,
    pub message: String,
    pub date: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Worktree {
    pub path: String,
    pub hash: String,
    pub branch: Option<String>,
    pub current: bool,
    pub main: bool,
    pub prunable: bool,
    pub changes: Option<i32>,
    #[serde(default)]
    pub locked: Option<String>,
    /// A merge, rebase, cherry-pick or revert in progress there (not read for the current one,
    /// whose operation is `RepoState::operation`).
    #[serde(default)]
    pub operation: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Submodule {
    pub path: String,
    pub parent: String,
    pub name: String,
    pub url: String,
    pub branch: Option<String>,
    pub recorded: Option<String>,
    pub staged: Option<String>,
    pub head: Option<String>,
    #[serde(rename = "headBranch")]
    pub head_branch: Option<String>,
    pub ahead: Option<i32>,
    pub behind: Option<i32>,
    pub changes: Option<i32>,
    #[serde(default)]
    pub conflicted: bool,
    /// A merge, rebase, cherry-pick or revert in progress inside the submodule.
    #[serde(default)]
    pub operation: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileChange {
    pub status: String,
    pub path: String,
    #[serde(rename = "oldPath", skip_serializing_if = "Option::is_none")]
    pub old_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WorkingState {
    pub staged: Vec<FileChange>,
    pub unstaged: Vec<FileChange>,
    pub conflicts: Vec<FileChange>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum Filter {
    #[serde(rename = "path")]
    Path {
        path: String,
        #[serde(rename = "renamedFrom", default, skip_serializing_if = "Vec::is_empty")]
        renamed_from: Vec<String>,
    },
    #[serde(rename = "ref")]
    Ref {
        #[serde(rename = "ref")]
        r#ref: String,
        #[serde(default)]
        lost: bool,
    },
    #[serde(rename = "message")]
    Message { query: String },
    #[serde(rename = "author")]
    Author { query: String },
    #[serde(rename = "pickaxe")]
    Pickaxe { query: String },
    #[serde(rename = "regex")]
    Regex { query: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum Scope {
    #[serde(rename = "current")]
    Current,
    #[serde(rename = "local")]
    Local,
    #[serde(rename = "refs")]
    Refs { refs: Vec<String> },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum Search {
    #[serde(rename = "message")]
    Message { query: String },
    #[serde(rename = "author")]
    Author { query: String },
    #[serde(rename = "pickaxe")]
    Pickaxe { query: String },
    #[serde(rename = "regex")]
    Regex { query: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bisect {
    pub good: Vec<String>,
    pub bad: Option<String>,
    pub skipped: Vec<String>,
    pub suspects: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoInfo {
    pub root: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Identity {
    pub name: String,
    pub email: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PullRequest {
    pub number: u64,
    pub title: String,
    pub url: String,
    pub draft: bool,
    pub checks: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConflictFile {
    pub path: String,
    pub conflicts: usize,
    pub resolvable: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitHubInfo {
    pub owner: String,
    pub repo: String,
}

/// What an in-progress merge, rebase, cherry-pick or revert is doing, for the conflict panel.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct OperationDetail {
    /// "merge", "rebase", "cherry-pick" or "revert".
    pub kind: String,
    /// What is brought in: the merged branch, the branch being rebased, the picked commit.
    pub source: String,
    /// Where it goes: the checked-out branch, or the branch a rebase replays onto.
    pub target: String,
    /// The message git will use: the merge message, or the message of the commit a rebase,
    /// cherry-pick or revert stopped at. Comment lines are removed.
    pub message: Option<String>,
    /// The commit a rebase, cherry-pick or revert stopped at (short hash).
    #[serde(default)]
    pub commit: Option<String>,
    /// Current commit step (1-based) in a multi-step operation (rebase, cherry-pick, revert).
    #[serde(default, rename = "currentStep", skip_serializing_if = "Option::is_none")]
    pub current_step: Option<usize>,
    /// Total number of commit steps in the operation.
    #[serde(default, rename = "totalSteps", skip_serializing_if = "Option::is_none")]
    pub total_steps: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RepoState {
    pub root: String,
    pub name: String,
    pub head: Option<String>,
    pub branch: Option<String>,
    pub branches: Vec<Branch>,
    #[serde(rename = "remoteBranches")]
    pub remote_branches: Vec<NamedRef>,
    pub tags: Vec<NamedRef>,
    /// Tags on a remote but not local (e.g. deleted locally), from the last fetch.
    #[serde(rename = "remoteOnlyTags", default)]
    pub remote_only_tags: Vec<RemoteTag>,
    pub stashes: Vec<Stash>,
    pub worktrees: Vec<Worktree>,
    pub submodules: Vec<Submodule>,
    pub remotes: Vec<String>,
    pub rows: Vec<Row>,
    #[serde(rename = "hasMore")]
    pub has_more: bool,
    pub changes: usize,
    pub working: WorkingState,
    #[serde(rename = "conflictFiles")]
    pub conflict_files: Vec<ConflictFile>,
    pub operation: Option<String>,
    #[serde(rename = "operationDetail", default)]
    pub operation_detail: Option<OperationDetail>,
    pub bisect: Option<Bisect>,
    pub identity: Identity,
    pub filter: Option<Filter>,
    pub scope: Option<Scope>,
    #[serde(rename = "recentBranches")]
    pub recent_branches: Vec<String>,
    pub favorites: Vec<String>,
    #[serde(rename = "defaultPull")]
    pub default_pull: String,
    pub repos: Vec<RepoInfo>,
    pub github: Option<GitHubInfo>,
    pub pulls: HashMap<String, PullRequest>,
    #[serde(rename = "agentsWindow")]
    pub agents_window: bool,
    #[serde(rename = "worktreesRoot")]
    pub worktrees_root: Option<String>,
    #[serde(rename = "openBranches")]
    pub open_branches: String,
    pub home: Option<RepoInfo>,
    #[serde(rename = "parentRepo", skip_serializing_if = "Option::is_none")]
    pub parent_repo: Option<RepoInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchLog {
    pub root: String,
    pub commits: Vec<Commit>,
    #[serde(rename = "hasMore")]
    pub has_more: bool,
    pub unpushed: Option<Vec<String>>,
    pub upstream: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UntrackedFiles {
    pub hash: String,
    pub files: Vec<FileChange>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommitDetail {
    pub hash: String,
    pub parents: Vec<String>,
    pub author: String,
    pub email: String,
    pub date: i64,
    pub subject: String,
    pub committer: String,
    #[serde(rename = "committerEmail")]
    pub committer_email: String,
    #[serde(rename = "commitDate")]
    pub commit_date: i64,
    pub body: String,
    pub files: Vec<FileChange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub untracked: Option<UntrackedFiles>,
}

impl CommitDetail {
    /// Whether `path` is one of a stash's untracked files and not one of its changed files.
    pub fn is_untracked_file(&self, path: &str) -> bool {
        !self.files.iter().any(|f| f.path == path)
            && self.untracked.as_ref().is_some_and(|u| u.files.iter().any(|f| f.path == path))
    }

    /// The diff that shows `path` as this commit has it: a stash's untracked file is shown as
    /// git saved it in the stash's third parent (a commit without parents), against nothing.
    pub fn diff_source_for(&self, path: &str) -> DiffSource {
        match self.parents.get(2) {
            Some(snapshot) if self.is_untracked_file(path) => DiffSource::Commit {
                hash: snapshot.clone(),
                parent: None,
            },
            _ => DiffSource::Commit {
                hash: self.hash.clone(),
                parent: self.parents.first().cloned(),
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Comparison {
    pub from: String,
    pub to: String,
    pub files: Vec<FileChange>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Comparing {
    pub from: String,
    pub to: String,
    #[serde(rename = "fromName")]
    pub from_name: String,
    #[serde(rename = "toName")]
    pub to_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComparedRef {
    pub name: String,
    pub hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompareSide {
    pub name: String,
    pub hash: String,
    pub live: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gone: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompareCommit {
    pub hash: String,
    pub subject: String,
    pub author: String,
    pub date: i64,
    pub side: String,
    pub equivalent: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompareView {
    pub from: CompareSide,
    pub to: CompareSide,
    pub mode: String,
    pub base: Option<String>,
    pub since: String,
    pub ahead: i32,
    pub behind: i32,
    pub commits: Vec<CompareCommit>,
    pub matched: bool,
    pub conflicts: Option<Vec<String>>,
    pub path: Option<String>,
    pub files: Vec<FileChange>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hunk {
    pub header: String,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileHunks {
    pub prelude: String,
    pub hunks: Vec<Hunk>,
    pub binary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilePatch {
    pub file: FileChange,
    pub added: usize,
    pub removed: usize,
    pub binary: bool,
    pub hunks: Option<Vec<Hunk>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RebaseStep {
    pub action: String,
    pub hash: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(rename = "keepBody", skip_serializing_if = "Option::is_none")]
    pub keep_body: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum DiffSource {
    #[serde(rename = "commit")]
    Commit {
        hash: String,
        #[serde(default)]
        parent: Option<String>,
    },
    #[serde(rename = "worktree")]
    Worktree,
    #[serde(rename = "staged")]
    Staged,
    #[serde(rename = "unstaged")]
    Unstaged,
    #[serde(rename = "conflict")]
    Conflict,
    #[serde(rename = "compare")]
    Compare { from: String, to: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileBlameResult {
    pub path: String,
    pub revision: Option<String>,
    pub lines: Vec<BlameLine>,
    pub content: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlamePrevious {
    pub hash: String,
    pub file: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlameLine {
    pub hash: String,
    pub author: String,
    pub date: i64,
    pub summary: String,
    pub committed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous: Option<BlamePrevious>,
}
