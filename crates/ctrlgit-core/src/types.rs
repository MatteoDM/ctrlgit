use serde::{Deserialize, Serialize};

/// Pseudo-hash of the row that stands for uncommitted changes.
pub const WORKTREE: &str = "WORKTREE";

/// Status of a cryptographic commit or tag signature (GPG / SSH).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SignatureStatus {
    #[default]
    None,
    /// Good, valid signature ('G')
    Good,
    /// Good signature with untrusted key or unknown validity ('U')
    GoodUntrusted,
    /// Bad signature ('B')
    Bad,
    /// Signature expired ('X')
    Expired,
    /// Signature made by an expired key ('Y')
    ExpiredKey,
    /// Signature made by a revoked key ('R')
    RevokedKey,
    /// Cannot be checked, e.g. missing public key ('E')
    Error,
}

impl SignatureStatus {
    pub fn from_flag(flag: char) -> Self {
        match flag {
            'G' => Self::Good,
            'U' => Self::GoodUntrusted,
            'B' => Self::Bad,
            'X' => Self::Expired,
            'Y' => Self::ExpiredKey,
            'R' => Self::RevokedKey,
            'E' => Self::Error,
            _ => Self::None,
        }
    }

    pub fn to_flag(self) -> char {
        match self {
            Self::Good => 'G',
            Self::GoodUntrusted => 'U',
            Self::Bad => 'B',
            Self::Expired => 'X',
            Self::ExpiredKey => 'Y',
            Self::RevokedKey => 'R',
            Self::Error => 'E',
            Self::None => 'N',
        }
    }

    pub fn is_signed(self) -> bool {
        self != Self::None
    }

    /// A valid signature, from a trusted key or not (`G` or `U`); only `Good` is "Verified".
    pub fn is_verified(self) -> bool {
        matches!(self, Self::Good | Self::GoodUntrusted)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Commit {
    pub hash: String,
    pub parents: Vec<String>,
    pub author: String,
    pub email: String,
    pub date: i64,
    pub subject: String,
    /// The message after the subject on one line, bounded: see [`description_preview`].
    ///
    /// [`description_preview`]: crate::git::parse::description_preview
    pub description: String,
}

/// A commit of the graph. Its lanes are laid out by the window (`graph::lanes`), not kept here.
/// The author's name and email are shared by every row of the same author (a history keeps each
/// once, `repo::Names`): the Linux kernel's 1.5 million rows have about 30 000 authors.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Row {
    pub hash: String,
    pub parents: Vec<String>,
    pub author: std::sync::Arc<str>,
    pub email: std::sync::Arc<str>,
    pub date: i64,
    pub subject: String,
    pub description: String,
    /// The committer's date, of a row the walk in process read from its object: the others are read
    /// again by every refresh ([`crate::rows`]).
    #[serde(skip)]
    pub walked_at: crate::rows::WalkedAt,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamedRef {
    pub name: String,
    pub hash: String,
}

/// What an id names that is no commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoCommit {
    /// A tree: the files of a folder, as the Linux kernel's tag `v2.6.11`.
    Folder,
    /// A blob.
    File,
    /// Nothing: the repository does not have it.
    Missing,
}

/// A tag, or a remote branch, on no commit: git lets either name any object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefOnNoCommit {
    /// The full name.
    pub name: String,
    pub names: NoCommit,
}

impl RefOnNoCommit {
    /// "The tag v2.6.11 is on no commit: it names a folder of files".
    pub fn said(&self) -> String {
        let (kind, name) = if let Some(tag) = self.name.strip_prefix("refs/tags/") {
            ("tag", tag)
        } else if let Some(branch) = self.name.strip_prefix("refs/remotes/") {
            ("remote branch", branch)
        } else {
            let name = self.name.strip_prefix("refs/heads/").unwrap_or(&self.name);
            ("branch", name)
        };
        let names = match self.names {
            NoCommit::Folder => "a folder of files",
            NoCommit::File => "a file",
            NoCommit::Missing => "nothing in this repository",
        };
        format!("The {kind} {name} is on no commit: it names {names}")
    }
}

/// A tag published on one or more remotes that does not exist locally.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct RemoteTag {
    pub name: String,
    /// The commit the tag points to (peeled for annotated tags).
    pub hash: String,
    pub remotes: Vec<String>,
}

/// Where the remotes have a tag that exists here too, as their last list said
/// (`remote_tags::remote_tags_seen`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct TagOnRemotes {
    /// The remotes whose tag of that name points at the same commit.
    #[serde(rename = "sameCommit", default)]
    pub same_commit: Vec<String>,
    /// The remotes whose tag of that name points at another commit, with that commit.
    #[serde(rename = "otherCommit", default)]
    pub other_commit: Vec<(String, String)>,
}

/// Detailed information about a configured git remote.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct RemoteDetail {
    pub name: String,
    pub fetch_url: Option<String>,
    pub push_url: Option<String>,
}

/// Detailed information about a Git tag (lightweight, annotated, or signed).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct TagDetail {
    pub name: String,
    pub hash: String,
    pub target_commit: String,
    /// What `target_commit` is when it is no commit.
    pub no_commit: Option<NoCommit>,
    pub is_annotated: bool,
    pub is_signed: bool,
    pub tagger_name: Option<String>,
    pub tagger_email: Option<String>,
    pub tagger_date: Option<String>,
    pub message: Option<String>,
    pub signature_status: SignatureStatus,
    pub signature_signer: Option<String>,
    pub signature_key: Option<String>,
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

/// A stash's message in what names it and what git added around it: `On main: fix` is the
/// title `fix`, after `On main`; without a message of its own, `WIP on main: 1a2b3c subject` is
/// `WIP on main`, after which comes the commit it was saved on. Any other message, from
/// `git stash store` for one, is all title.
pub fn split_stash_message(message: &str) -> (&str, &str) {
    if let Some((place, typed)) = message.split_once(": ") {
        let branch = place
            .strip_prefix("On ")
            .filter(|branch| !branch.contains(' '));
        if branch.is_some() {
            return (typed, place);
        }
        if place.starts_with("WIP on ") {
            return (place, typed);
        }
    }
    (message, "")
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
    /// The local branches a rebase or a bisect in progress there holds while its HEAD is
    /// detached (the current one's too; a prunable one's, whose folder is gone, as well): git
    /// counts them as checked out there ([`HeldBy`] says for what).
    #[serde(default)]
    pub held_branches: Vec<HeldBranch>,
}

/// A local branch a rebase or a bisect in progress in a worktree holds. `git worktree list`
/// says that worktree is detached, but git counts the branch as checked out there
/// (`die_if_checked_out`): it refuses to check it out in another worktree, to move it (`git
/// branch -f`, a fetch into it), to rename it and to delete it until the operation ends ("branch
/// refs/heads/a is being rebased at …"). Checked with git 2.56.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeldBranch {
    /// Its short name, `a` for `refs/heads/a`.
    pub name: String,
    pub by: HeldBy,
}

/// What holds a [`HeldBranch`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HeldBy {
    Rebase,
    Bisect,
    /// A branch a rebase with `--update-refs` moves at its end (`rebase-merge/update-refs`): git
    /// refuses to move it (`branch -f`, a fetch into it) or to delete it meanwhile ("used by
    /// worktree at …"), but checks it out, rebases it or merges into it elsewhere.
    UpdateRefs,
}

impl HeldBy {
    /// What the branch is being, as the notes say it: "being rebased", "being bisected",
    /// "being moved by a rebase".
    pub fn being(self) -> &'static str {
        match self {
            HeldBy::Rebase => "being rebased",
            HeldBy::Bisect => "being bisected",
            HeldBy::UpdateRefs => "being moved by a rebase",
        }
    }

    /// The operation, as the notes name it: "rebase", "bisect".
    pub fn operation(self) -> &'static str {
        match self {
            HeldBy::Rebase | HeldBy::UpdateRefs => "rebase",
            HeldBy::Bisect => "bisect",
        }
    }

    /// Whether git refuses to check the branch out in another worktree too, as it refuses a
    /// branch checked out there: not one [`HeldBy::UpdateRefs`] holds.
    pub fn refuses_checkout(self) -> bool {
        !matches!(self, HeldBy::UpdateRefs)
    }
}

/// A submodule whose commits, recorded by the commits a push sends, are on none of its
/// remote-tracking branches: whoever clones or pulls the parent could not check it out
/// (`ops::unpushed_submodules`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnpushedSubmodule {
    /// Its folder in the parent.
    pub path: String,
    /// Full ids of those commits; the one the pushed branch records now first.
    pub commits: Vec<String>,
    /// The submodule's local branch that holds all of them, which *Push Submodules First*
    /// pushes: its checked-out branch when that does, else the only one that does. `None` when
    /// none does (a commit made on a detached HEAD) or several do.
    pub branch: Option<String>,
    /// Where that branch pushes, as `git push` there would choose.
    pub remote: Option<String>,
    /// Why the submodule could not be checked (its repository can't be read, as when its clone
    /// is gone): it is listed with no commits, so that the question names it, and passed as
    /// `git push --recurse-submodules=check` passes it (code review 2026-11-26, A2).
    #[serde(default)]
    pub unchecked: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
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
    /// Commits the submodule's HEAD has that the commit recorded in the parent's HEAD has not.
    pub ahead: Option<i32>,
    /// Commits the recorded commit has that the submodule's HEAD has not.
    pub behind: Option<i32>,
    /// Tracked files changed inside the submodule (staged or not), `None` when its working
    /// tree is not looked at (not checked out, `submodule.<name>.ignore`, or the setting off).
    pub changes: Option<i32>,
    /// Untracked files inside the submodule, `None` when not looked at (also with
    /// `submodule.<name>.ignore=untracked`).
    #[serde(default)]
    pub untracked: Option<i32>,
    /// Checked out: the submodule has its own repository in its folder.
    #[serde(default)]
    pub initialized: bool,
    /// The commit the parent records is not in the submodule's repository (a fetch there
    /// brings it): ahead and behind can't be counted.
    #[serde(default, rename = "recordedMissing")]
    pub recorded_missing: bool,
    /// `submodule.<name>.ignore`, from the parent's `.git/config` or else `.gitmodules`, or else
    /// the parent's `diff.ignoreSubmodules` ([`Submodule::ignore_is_default`]).
    #[serde(default)]
    pub ignore: Option<String>,
    /// `ignore` comes from `diff.ignoreSubmodules`, not from the submodule's own setting.
    #[serde(default, rename = "ignoreIsDefault")]
    pub ignore_is_default: bool,
    #[serde(default)]
    pub conflicted: bool,
    /// A merge, rebase, cherry-pick or revert in progress inside the submodule.
    #[serde(default)]
    pub operation: Option<String>,
    /// Git still clones or fetches it from another URL than `.gitmodules` gives (changed by a
    /// pull, say), until `git submodule sync`.
    #[serde(default, rename = "urlDrift")]
    pub url_drift: Option<SubmoduleUrlDrift>,
}

/// The URLs git uses for a submodule that differ from the one `.gitmodules` gives, which
/// `git submodule sync` would write in their place.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubmoduleUrlDrift {
    /// The URL of `.gitmodules`, a relative one resolved as git does: what sync writes.
    pub declared: String,
    /// The parent's `submodule.<name>.url`, when it differs: what `git submodule update`
    /// clones from.
    #[serde(default)]
    pub configured: Option<String>,
    /// The submodule's remote and its URL, when it differs: what a fetch inside it uses.
    #[serde(default)]
    pub remote: Option<(String, String)>,
}

impl SubmoduleUrlDrift {
    /// This repository's own URL differs, as a change of `.gitmodules` (a pull) leaves it: to
    /// warn about. The submodule's remote alone is nearly always set so on purpose (a fork to
    /// push to), and is only said.
    pub fn needs_sync(&self) -> bool {
        self.configured.is_some()
    }
}

impl Submodule {
    /// Uncommitted work inside the submodule: changed or untracked files.
    pub fn is_dirty(&self) -> bool {
        self.changes.unwrap_or(0) > 0 || self.untracked.unwrap_or(0) > 0
    }

    /// What `git status` says of the work inside the submodule: "modified content",
    /// "untracked content" or both (a nested submodule with work of its own counts as it does
    /// there, as modified or untracked content). `None` without any, or when not looked at.
    pub fn work_inside_words(&self) -> Option<&'static str> {
        match (
            self.changes.unwrap_or(0) > 0,
            self.untracked.unwrap_or(0) > 0,
        ) {
            (true, true) => Some("modified content, untracked content"),
            (true, false) => Some("modified content"),
            (false, true) => Some("untracked content"),
            (false, false) => None,
        }
    }

    /// What `git status` says after the submodule's path when it lists it: "new commits" (at
    /// another commit than the index records), "modified content", "untracked content", joined
    /// by commas as git joins them. `None` when it says nothing.
    pub fn git_status_words(&self) -> Option<&'static str> {
        let moved = self.is_moved();
        Some(match (moved, self.work_inside_words()) {
            (false, None) => return None,
            (true, None) => "new commits",
            (false, Some(words)) => words,
            (true, Some("modified content")) => "new commits, modified content",
            (true, Some("untracked content")) => "new commits, untracked content",
            (true, Some(_)) => "new commits, modified content, untracked content",
        })
    }

    /// The commit `git submodule update` checks out: the one staged in the parent's index,
    /// or else the one its HEAD records.
    pub fn target(&self) -> Option<&str> {
        self.staged.as_deref().or(self.recorded.as_deref())
    }

    /// The submodule's HEAD is not the commit the parent's index records.
    pub fn is_moved(&self) -> bool {
        self.initialized
            && (self.recorded_missing
                || matches!((self.head.as_deref(), self.target()), (Some(head), Some(target)) if head != target))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileChange {
    pub status: String,
    pub path: String,
    #[serde(rename = "oldPath", skip_serializing_if = "Option::is_none")]
    pub old_path: Option<String>,
}

/// Orders names as people read them: runs of digits by their value (`m2` before `m10`), the rest
/// ignoring case; names that only differ there keep a fixed order.
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let take = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut digits = String::new();
                    while let Some(c) = it.peek().copied().filter(char::is_ascii_digit) {
                        digits.push(c);
                        it.next();
                    }
                    digits
                };
                let (n, m) = (take(&mut x), take(&mut y));
                let (n, m) = (n.trim_start_matches('0'), m.trim_start_matches('0'));
                let order = n.len().cmp(&m.len()).then_with(|| n.cmp(m));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(c), Some(d)) => {
                let order = c.to_lowercase().cmp(d.to_lowercase());
                if order != Ordering::Equal {
                    return order;
                }
                x.next();
                y.next();
            }
        }
    }
}

/// Paths folder by folder, the order a tree of them is drawn in: at each level the folders
/// before the files, as a file manager lists them, then names in [`natural_cmp`] order.
pub fn natural_path_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let (xs, ys): (Vec<&str>, Vec<&str>) = (a.split('/').collect(), b.split('/').collect());
    for (i, (x, y)) in xs.iter().zip(&ys).enumerate() {
        // A name with more after it is a folder at this level.
        let (x_folder, y_folder) = (i + 1 < xs.len(), i + 1 < ys.len());
        let order = y_folder.cmp(&x_folder).then_with(|| natural_cmp(x, y));
        if order != std::cmp::Ordering::Equal {
            return order;
        }
    }
    xs.len().cmp(&ys.len())
}

/// Puts files in the order their tree shows them, so a flat list, a tree and stepping through
/// them with the keyboard agree.
pub fn sort_files_naturally(files: &mut [FileChange]) {
    files.sort_by(|a, b| natural_path_cmp(&a.path, &b.path));
}

impl FileChange {
    /// The path as the file lists show it: `old → new` for a rename or a copy.
    pub fn display_path(&self) -> std::borrow::Cow<'_, str> {
        match &self.old_path {
            Some(old) => format!("{old} → {}", self.path).into(),
            None => self.path.as_str().into(),
        }
    }
}

/// Git's empty tree (SHA-1): what a root commit is compared against.
pub const EMPTY_TREE_SHA1: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LocalIgnoreKind {
    AssumeUnchanged,
    SkipWorktree,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalIgnoredFile {
    pub path: String,
    pub kind: LocalIgnoreKind,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WorkingState {
    pub staged: Vec<FileChange>,
    pub unstaged: Vec<FileChange>,
    pub conflicts: Vec<FileChange>,
    #[serde(rename = "assumeUnchanged", default)]
    pub assume_unchanged: Vec<String>,
    #[serde(rename = "skipWorktree", default)]
    pub skip_worktree: Vec<String>,
    /// `git status` was found to disagree with the files (its untracked cache missed changes,
    /// `git::status_choice`): CtrlGit shows the files as they are, and says git's view is out
    /// of date.
    #[serde(rename = "gitViewOutOfDate", default)]
    pub git_view_out_of_date: bool,
    /// Submodules listed among the unstaged changes only for the uncommitted work inside them
    /// (changed or untracked files, theirs or a nested submodule's), as `git status` lists them
    /// (` M <path>`, "modified content" / "untracked content"): their commit is the one
    /// recorded here, so there is nothing of theirs to stage or discard in this repository.
    /// Sorted: the list of changes asks for each of its rows.
    #[serde(rename = "workInsideSubmodules", default)]
    pub work_inside_submodules: Vec<String>,
    /// Submodules whose `ignore` is `all`: their change in the working tree (another commit) is
    /// not listed, as `git status` doesn't list it, and Stage leaves them out (`git add -A`
    /// would stage their new commit unseen).
    #[serde(rename = "hiddenSubmodules", default)]
    pub hidden_submodules: Vec<String>,
    /// Untracked folders that are Git repositories of their own but not submodules, as listed
    /// (`nested/`, with the slash): `git status` lists one as `?? nested/` and never looks
    /// inside. `git add` would record it as an embedded repository (its commit only), `git
    /// clean -fd` keeps it. Found once per refresh (a probe of `<folder>/.git` per untracked
    /// folder), never per row drawn.
    #[serde(rename = "nestedRepositories", default)]
    pub nested_repositories: Vec<String>,
    /// The ones of [`WorkingState::nested_repositories`] with no commit yet, which git can
    /// neither stage nor add as a submodule: found with them, from their files (code review
    /// 2026-11-25, phase 8). A commit made in one since is seen by the next read of its panel.
    #[serde(rename = "nestedWithoutCommit", default)]
    pub nested_without_commit: Vec<String>,
    /// Git repositories standing where a file of the index was (a clone made where a committed
    /// file `f` stood), as listed (`f`): `git status` lists ` T f`, never `?? f/`, and `git add f`
    /// records the repository's commit (a gitlink with no `.gitmodules` entry), as for a nested
    /// repository. A Stage covering one asks first as for those (the targeted review of 0.33,
    /// I2). Found with them, a probe of `<path>/.git` per type-changed row, only when the status
    /// changed.
    #[serde(rename = "nestedWhereFilesWere", default)]
    pub nested_where_files_were: Vec<String>,
    /// The size and modification time of the index when the status was read (`None` when it
    /// could not be read): the refresh hashes it, and the Files tab lists the files of the index
    /// again when it changes (a commit, checkout, pull or `git rm` adding or removing files).
    #[serde(skip)]
    pub index_stamp: Option<(u64, Option<std::time::SystemTime>)>,
}

impl WorkingState {
    /// Whether `path` is listed only for the uncommitted work inside its submodule
    /// ([`WorkingState::work_inside_submodules`]).
    pub fn is_work_inside_submodule(&self, path: &str) -> bool {
        self.work_inside_submodules
            .binary_search_by(|p| p.as_str().cmp(path))
            .is_ok()
    }

    /// Whether `path` (as listed, `nested/`) is an untracked folder that is a Git repository of
    /// its own ([`WorkingState::nested_repositories`]).
    pub fn is_nested_repository(&self, path: &str) -> bool {
        self.nested_repositories.iter().any(|p| p == path)
    }

    /// The repositories a Stage asks about before `git add` records their commit: the nested
    /// ones and those standing where a file was ([`WorkingState::nested_where_files_were`]).
    pub fn repositories_staged_as_commits(&self) -> Vec<String> {
        self.nested_repositories
            .iter()
            .chain(&self.nested_where_files_were)
            .cloned()
            .collect()
    }

    /// Whether `path` (as listed) is one of [`WorkingState::repositories_staged_as_commits`].
    pub fn is_repository_staged_as_a_commit(&self, path: &str) -> bool {
        self.is_nested_repository(path) || self.nested_where_files_were.iter().any(|p| p == path)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
    /// The commits a question of the graph's search box finds ([`crate::commit_search`]), among
    /// those that changed `path` when there is one.
    #[serde(rename = "message")]
    Message {
        query: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
    },
    #[serde(rename = "author")]
    Author { query: String },
    #[serde(rename = "pickaxe")]
    Pickaxe { query: String },
    #[serde(rename = "regex")]
    Regex { query: String },
}

/// Where a search of the whole history is, besides the commits it lists: kept by the window, which
/// runs it ([`crate::history_search`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchEnd {
    /// Part of the history could not be read, and this is why: there may be more.
    pub error: Option<String>,
    /// How many of the commits found are not among those the graph shows: a hash was asked for.
    pub outside: usize,
    /// All those found, of which the rows are the first.
    pub found: usize,
    /// The commits looked at.
    pub walked: usize,
    /// It goes on: there may be more.
    pub running: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum Scope {
    #[serde(rename = "current")]
    Current,
    #[serde(rename = "local")]
    Local,
    #[serde(rename = "refs")]
    Refs { refs: Vec<String> },
    /// One commit (a full id) and what comes before it, whatever branch has it, if any.
    #[serde(rename = "from")]
    From { commit: String },
    #[serde(rename = "muted")]
    Muted {
        /// The branches walked; the refresh fills it from the refs it reads, every branch
        /// but the muted ones.
        #[serde(default)]
        visible_refs: Vec<String>,
        muted_branches: Vec<String>,
        /// The tags hidden one by one; with `hide_tags`, the ones shown again instead.
        #[serde(default)]
        muted_tags: Vec<String>,
        /// The stashes hidden one by one (by `stash@{n}` or commit); with `hide_stashes`, the
        /// ones shown again instead.
        #[serde(default)]
        muted_stashes: Vec<String>,
        #[serde(default)]
        hide_tags: bool,
        #[serde(default)]
        hide_stashes: bool,
    },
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
    /// `user.signingKey`: the key commits are signed with; empty, git's default (the GPG key
    /// matching the committer's email; SSH signing has none).
    #[serde(default, rename = "signingKey")]
    pub signing_key: String,
    /// `gpg.format`: `openpgp` (also when empty, git's default), `ssh` or `x509`.
    #[serde(default, rename = "signingFormat")]
    pub signing_format: String,
    /// `commit.gpgSign`: git signs every commit unless told `--no-gpg-sign`.
    #[serde(default, rename = "signCommits")]
    pub sign_commits: bool,
    /// `commit.template` as configured: the file a new message starts from; empty, none.
    #[serde(default, rename = "commitTemplatePath")]
    pub commit_template_path: String,
    /// `core.commentString`, else `core.commentChar`: what starts a comment line of a message;
    /// empty, git's `#`.
    #[serde(default, rename = "commentString")]
    pub comment_string: String,
    /// The template [`Self::commit_template_path`] names, read with the identity
    /// ([`crate::commit_message::read_template`]).
    #[serde(default, rename = "commitTemplate")]
    pub commit_template: Option<crate::commit_message::CommitTemplate>,
    /// `core.hooksPath` as configured: where git looks for the hooks; empty, `.git/hooks`.
    #[serde(default, rename = "hooksPath")]
    pub hooks_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConflictFile {
    pub path: String,
    pub conflicts: usize,
    pub resolvable: Vec<String>,
}

/// Where a rebase was cut, not stopped by git itself ([`OperationDetail::cut_at`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CutAt {
    /// On its way to the commit it goes on, the branch still checked out: no step was begun.
    TheBase,
    /// Applying this commit (its short id), which is not in the branch: *Continue* applies it again.
    Commit(String),
    /// In a step that cannot be done again for sure (`squash`, `fixup`, `merge`, `reset`): the command. Empty:
    /// between two steps, one of them in neither list.
    Step(String),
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
    /// Current commit step (1-based) in a multi-step operation (rebase, cherry-pick, revert), or the patch of a `git am`.
    #[serde(
        default,
        rename = "currentStep",
        skip_serializing_if = "Option::is_none"
    )]
    pub current_step: Option<usize>,
    /// Total number of commit steps in the operation.
    #[serde(
        default,
        rename = "totalSteps",
        skip_serializing_if = "Option::is_none"
    )]
    pub total_steps: Option<usize>,
    /// The rebase is a drop of commits started from the graph
    /// (`interactive_rebase::drop_commits`), stopped on a conflict.
    #[serde(default)]
    pub dropping: bool,
    /// The rebase is a cherry-pick of the graph (`git rebase -i HEAD`, decision D27), stopped
    /// on a conflict or a hook: the window calls it a cherry-pick
    /// (`interactive_rebase::is_cherry_pick_in_progress`).
    #[serde(default)]
    pub picking: bool,
    /// With nothing in conflict, whether the staged files of the step are conflicts resolved
    /// (git's resolve-undo records, `ops::has_resolutions`), which *Restart Conflicts* can put
    /// back. Else they are the commit's own changes, as when a hook stopped a step that never
    /// conflicted. Read by the refresh only when that can matter; with nothing staged, at a
    /// rebase that waits for the user: its conflicts resolved keeping the current side.
    #[serde(default)]
    pub staged_are_resolutions: bool,
    /// A series of cherry-picks or reverts waits between two of its commits
    /// (`ops::between_two_picks`): a stash runs there.
    #[serde(default)]
    pub between_two_picks: bool,
    /// The commit the rebase stopped at is already in the branch (`ops::step_applied`: an `edit`, a
    /// `break`, an `exec` that failed): there is nothing to skip.
    #[serde(default)]
    pub step_applied: bool,
    /// A rebase stopped at a commit with nothing left in conflict and nothing staged, the commit not
    /// made by hand either: going on leaves it out of the branch, and git says nothing.
    #[serde(default)]
    pub leaves_commit_out: bool,
    /// At an `edit`, `HEAD` is no longer the commit stopped at (it was taken apart, amended or
    /// followed by another): staged changes are committed before the rebase goes on.
    #[serde(default)]
    pub commit_split: bool,
    /// A rebase that waits for the user: stopped at an `edit` (git left `rebase-merge/amend`), at
    /// a `break` (the last command done), at a step git could not commit (`stopped-sha`, which a
    /// conflict stop has too, or a step put back on the todo list) or at a reword CtrlGit could
    /// not finish. Not between two steps of a rebase still running in a terminal (a `reword` in
    /// its editor, an `exec`, one that failed). With nothing in conflict and no resolutions
    /// (`staged_are_resolutions`), nothing was there to resolve.
    #[serde(default)]
    pub waits_for_user: bool,
    /// The bisect in progress goes on beside it, as when it was stopped before the bisect began
    /// (in a terminal): the bisect's answers and its end are not off (`bisect::step_off`).
    #[serde(default)]
    pub leaves_the_bisect_on: bool,
    /// A rebase git was stopped at before it began, or as it ended: only *Abort* ends it
    /// (`git::gitdir::rebase_half_made`).
    #[serde(default)]
    pub half_made: bool,
    /// Where git was stopped in the rebase, when it did not stop by itself (*Cancel*, CtrlGit closed,
    /// a crash): its *Continue* then leaves a step out and says nothing.
    #[serde(rename = "cutAt", default)]
    pub cut_at: Option<CutAt>,
    /// Git had merged the commit of [`CutAt::Commit`] when it was stopped: *Continue* commits what is
    /// staged of it. Otherwise what is there may be a part, and is to be discarded first.
    #[serde(rename = "cutMerged", default)]
    pub cut_merged: bool,
    /// A merge or a rebase git had done, and was stopped in as it cleaned up: *Continue* only ends it.
    #[serde(default)]
    pub done: bool,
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
    /// Those of the remote branches and tags that are on no commit: seldom any.
    #[serde(
        rename = "refsOnNoCommit",
        default,
        skip_serializing_if = "Vec::is_empty"
    )]
    pub refs_on_no_commit: Vec<RefOnNoCommit>,
    /// Two branches, or two tags, whose names differ only by case are one file here (Windows and macOS):
    /// a new name is checked for it as it is typed (`ops::taken_in_another_case`).
    #[serde(rename = "refsIgnoreCase", default)]
    pub refs_ignore_case: bool,
    /// Tags on a remote but not local (e.g. deleted locally), from the last fetch.
    #[serde(rename = "remoteOnlyTags", default)]
    pub remote_only_tags: Vec<RemoteTag>,
    /// The local tags a remote has, by name, from the same list (a cloud on their label).
    #[serde(rename = "tagsOnRemotes", default)]
    pub tags_on_remotes: std::collections::BTreeMap<String, TagOnRemotes>,
    /// The remotes whose tag list was read at least once: for the others, whether they have a
    /// tag is not known.
    #[serde(rename = "remoteTagListsRead", default)]
    pub remote_tag_lists_read: Vec<String>,
    pub stashes: Vec<Stash>,
    pub worktrees: Vec<Worktree>,
    /// The parts of this state that could not be read ([`UnreadPart`]), in the order of
    /// [`RepoPart`]: what they hold is what was shown before, or nothing, never a fact.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unread: Vec<UnreadPart>,
    pub submodules: Vec<Submodule>,
    pub remotes: Vec<String>,
    #[serde(rename = "remoteDetails", default)]
    pub remote_details: Vec<RemoteDetail>,
    /// Shared with the reads before and after: a commit's row is made once.
    pub rows: crate::rows::Rows,
    #[serde(rename = "hasMore")]
    pub has_more: bool,
    /// Where `rows` end, to load the next ones ([`crate::repo::load_more_history`]); `None`
    /// when there are no more, or when they can only be read again whole (a message search).
    #[serde(skip)]
    pub history: Option<crate::repo::HistoryCursor>,
    pub changes: usize,
    pub working: WorkingState,
    #[serde(rename = "conflictFiles")]
    pub conflict_files: Vec<ConflictFile>,
    pub operation: Option<String>,
    #[serde(rename = "operationDetail", default)]
    pub operation_detail: Option<OperationDetail>,
    /// A pull or a merge was stopped before it began and git keeps the uncommitted changes it had
    /// set aside where no list shows them (`MERGE_AUTOSTASH` with no merge in progress).
    #[serde(rename = "changesSetAside", default)]
    pub changes_set_aside: bool,
    pub bisect: Option<Bisect>,
    pub identity: Identity,
    pub filter: Option<Filter>,
    /// The search that finds `rows` ([`Filter::Message`]).
    #[serde(skip)]
    pub search: Option<SearchEnd>,
    /// The other names of the authors, for a search among `rows`.
    #[serde(skip)]
    pub mailmap: crate::git::mailmap::Mailmap,
    /// The references git walks with the remote branches and no list shows (a remote's `HEAD`).
    #[serde(skip)]
    pub unlisted_tips: Vec<NamedRef>,
    /// What makes git see another history than the commits record (a shallow clone, grafts,
    /// replaced objects), in a number.
    #[serde(skip)]
    pub cuts: u64,
    pub scope: Option<Scope>,
    /// `rows` follow only each commit's first parent (`git log --first-parent`,
    /// `ctrlgit.graph.firstParent`); a merge's other parents are not walked.
    #[serde(rename = "firstParent", default)]
    pub first_parent: bool,
    pub favorites: Vec<String>,
    #[serde(rename = "defaultPull")]
    pub default_pull: String,
    pub repos: Vec<RepoInfo>,
    #[serde(rename = "agentsWindow")]
    pub agents_window: bool,
    #[serde(rename = "worktreesRoot")]
    pub worktrees_root: Option<String>,
    #[serde(rename = "openBranches")]
    pub open_branches: String,
    pub home: Option<RepoInfo>,
    #[serde(rename = "parentRepo", skip_serializing_if = "Option::is_none")]
    pub parent_repo: Option<RepoInfo>,
    /// The branch checked out was rewritten here after it was pushed, and its remote branch
    /// still has the old version: what replacing it removes, as a refused push would explain it
    /// (`ops::rewritten_here`). The toolbar's Push becomes *Force Push* then.
    #[serde(skip)]
    pub rewritten_here: Option<crate::ops::PushRefusal>,
    /// A stash CtrlGit applied whose files git left in conflict, which *Undo Stash Apply* takes
    /// back (`ops::stash_applied_with`). Read only while files are in conflict and no operation
    /// is in progress.
    #[serde(skip)]
    pub stash_applied: Option<crate::ops::StashApplied>,
    /// The hooks git runs here, read with the state (`hooks::active_hooks_with`).
    #[serde(default)]
    pub hooks: crate::hooks::RepoHooks,
}

impl RepoState {
    /// What the tag or remote branch `full` (`refs/tags/v1`) is on, when that is no commit.
    pub fn on_no_commit(&self, full: &str) -> Option<&RefOnNoCommit> {
        self.refs_on_no_commit.iter().find(|r| r.name == full)
    }
}

/// A part of the repository the window shows, read by itself by a refresh: when it can't be read, the
/// others still are ([`RepoState::unread`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum RepoPart {
    /// The commit checked out, and the branch.
    Commit,
    /// The branches, the remote branches and the tags.
    Branches,
    History,
    /// The working tree's status: staged, unstaged, in conflict.
    Changes,
    /// The merge, rebase or bisect in progress.
    Operation,
    Stashes,
    Worktrees,
    Submodules,
    Remotes,
    /// What the window shows of git's settings: the name and email, the signature, the hooks.
    Settings,
}

impl RepoPart {
    /// The part in a sentence: "the stashes".
    pub fn name(self) -> &'static str {
        match self {
            Self::Commit => "the commit checked out",
            Self::Branches => "the branches and tags",
            Self::History => "the history",
            Self::Changes => "the changes",
            Self::Operation => "the operation in progress",
            Self::Stashes => "the stashes",
            Self::Worktrees => "the worktrees",
            Self::Submodules => "the submodules",
            Self::Remotes => "the remotes",
            Self::Settings => "Git's settings",
        }
    }
}

/// A part of the repository that could not be read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnreadPart {
    pub part: RepoPart,
    /// Why, in git's words or CtrlGit's.
    pub why: String,
    /// The branches git leaves out of the list because it can't read them, by full name: the others
    /// were read. Empty when the whole part could not be.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub only: Vec<String>,
    /// The part is shown as it was when it was last read ([`RepoState::keep_what_was_read`]).
    #[serde(default)]
    pub kept: bool,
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
    #[serde(default)]
    pub signature_status: SignatureStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

impl CommitDetail {
    /// Whether `file` is one of a stash's untracked files and not one of its changed files.
    /// The status tells them apart when a path is in both lists: a file taken out of the index
    /// (`D` among the changes) can be saved again as an untracked one (`A`).
    pub fn is_untracked_file(&self, file: &FileChange) -> bool {
        let same = |f: &FileChange| f.path == file.path && f.status == file.status;
        !self.files.iter().any(same)
            && self
                .untracked
                .as_ref()
                .is_some_and(|u| u.files.iter().any(same))
    }

    /// The diff that shows `file` as this commit has it: a stash's untracked file is shown as
    /// git saved it in the stash's third parent (a commit without parents), against nothing.
    pub fn diff_source_for(&self, file: &FileChange) -> DiffSource {
        match self.parents.get(2) {
            Some(snapshot) if self.is_untracked_file(file) => DiffSource::Commit {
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

/// Where a file's history is read from (`ops::file_history_start`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileHistoryStart {
    /// `HEAD`, a full reference name, or a commit that no branch holds.
    pub rev: String,
    /// Off `HEAD`, the branches that hold the commit on screen, as full reference names, `rev`
    /// among them: the ones it could as well be read from.
    pub branches: Vec<String>,
}

/// A commit that changed a file, from its history (`ops::file_history`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileHistoryEntry {
    pub hash: String,
    pub parents: Vec<String>,
    pub author: String,
    pub email: String,
    pub date: i64,
    pub subject: String,
    /// What the commit did to the file (`M`, `A`, `D`, `R`, `C`; empty for a merge, which
    /// git lists without its changes), and the file's path then, and before a rename.
    pub status: String,
    pub path: String,
    pub old_path: Option<String>,
}

impl FileHistoryEntry {
    /// The change to read for the file's diff in this commit. A merge is diffed against its
    /// first parent. A copy leaves its original out: that file stays where it was, and diffing
    /// the two names would bring in whatever else the commit changed in it.
    pub fn file_change(&self) -> FileChange {
        FileChange {
            status: if self.status.is_empty() {
                "M".to_string()
            } else {
                self.status.clone()
            },
            path: self.path.clone(),
            old_path: self.old_path.clone().filter(|_| self.status != "C"),
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn change(status: &str, path: &str) -> FileChange {
        FileChange {
            status: status.into(),
            path: path.into(),
            old_path: None,
        }
    }

    #[test]
    fn a_stash_untracked_file_is_told_apart_from_a_change_to_the_same_path() {
        let detail = CommitDetail {
            hash: "w".into(),
            parents: vec!["base".into(), "index".into(), "untracked".into()],
            author: String::new(),
            email: String::new(),
            date: 0,
            subject: String::new(),
            committer: String::new(),
            committer_email: String::new(),
            commit_date: 0,
            body: String::new(),
            files: vec![change("D", "x.txt")],
            untracked: Some(UntrackedFiles {
                hash: "w^3".into(),
                files: vec![change("A", "x.txt"), change("A", "y.txt")],
            }),
            signature_status: SignatureStatus::None,
            signer: None,
            key: None,
        };
        assert!(!detail.is_untracked_file(&change("D", "x.txt")));
        assert!(detail.is_untracked_file(&change("A", "x.txt")));
        assert!(detail.is_untracked_file(&change("A", "y.txt")));
        let saved = detail.diff_source_for(&change("A", "x.txt"));
        assert!(
            matches!(saved, DiffSource::Commit { ref hash, parent: None } if hash == "untracked")
        );
        let deleted = detail.diff_source_for(&change("D", "x.txt"));
        assert!(matches!(deleted, DiffSource::Commit { ref hash, parent: Some(_) } if hash == "w"));
    }

    #[test]
    fn a_rename_shows_both_names() {
        let mut file = change("R", "new.txt");
        assert_eq!(file.display_path(), "new.txt");
        file.old_path = Some("old.txt".into());
        assert_eq!(file.display_path(), "old.txt → new.txt");
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReflogEntry {
    pub selector: String,
    pub short_hash: String,
    pub full_hash: String,
    pub action: String,
    pub message: String,
    /// When the reference moved (the reflog entry's time, not the commit's), in seconds.
    pub timestamp: i64,
    /// Who moved it: the reflog's identity (`%gn`), not the commit's author.
    pub author_name: String,
}

#[cfg(test)]
mod stash_message_tests {
    use super::split_stash_message;

    #[test]
    fn a_typed_message_is_the_title() {
        assert_eq!(
            split_stash_message("On main: fix: the login"),
            ("fix: the login", "On main")
        );
        assert_eq!(
            split_stash_message("On (no branch): try"),
            ("On (no branch): try", "")
        );
    }

    #[test]
    fn git_s_own_message_names_the_commit_after_the_title() {
        assert_eq!(
            split_stash_message("WIP on feature/x: 1a2b3c4 Add it"),
            ("WIP on feature/x", "1a2b3c4 Add it")
        );
        assert_eq!(
            split_stash_message("WIP on (no branch): 1a2b3c4 Add it"),
            ("WIP on (no branch)", "1a2b3c4 Add it")
        );
    }

    #[test]
    fn any_other_message_is_all_title() {
        assert_eq!(split_stash_message("autostash"), ("autostash", ""));
        assert_eq!(
            split_stash_message("On the road: again"),
            ("On the road: again", "")
        );
    }
}

#[cfg(test)]
mod natural_order_tests {
    use super::*;

    #[test]
    fn numbers_go_by_value_and_letters_ignore_case() {
        let mut names = vec!["m10.txt", "m2.txt", "M1.txt", "m1.txt", "a", "B", "m02.txt"];
        names.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(
            names,
            ["a", "B", "M1.txt", "m1.txt", "m02.txt", "m2.txt", "m10.txt"]
        );
    }

    #[test]
    fn paths_follow_their_tree() {
        let mut paths = vec![
            "src/ui/u2.rs",
            "src/f10.rs",
            "a-b.txt",
            "a/x.txt",
            "src/f2.rs",
        ];
        paths.sort_by(|a, b| natural_path_cmp(a, b));
        // Folders before files at every level, as the tree draws them.
        assert_eq!(
            paths,
            [
                "a/x.txt",
                "src/ui/u2.rs",
                "src/f2.rs",
                "src/f10.rs",
                "a-b.txt"
            ]
        );
        let mut paths = vec!["README.md", "docs/guide.md", "a.txt", "Zeta/z.txt"];
        paths.sort_by(|a, b| natural_path_cmp(a, b));
        assert_eq!(paths, ["docs/guide.md", "Zeta/z.txt", "a.txt", "README.md"]);
    }
}
