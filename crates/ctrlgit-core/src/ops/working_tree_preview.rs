//! What an action that deletes or rewrites files of the working tree would do, read before it runs
//! and without changing anything (step 2 of the restructuring's plan,
//! `docs/reviews/PIANO_RISTRUTTURAZIONE_PASSI_2_4.md`, phase 2). The read is the first half of the
//! action itself ([`super::working_tree_guard::Guard`]): a confirmation shows it, the action reads
//! it again before its first command and stops when it would now lose something the confirmation
//! did not name ([`WorkingTreePreview::check_still`]), and its final message comes from that read.
//!
//! [`working_tree_preview`] reads it for every action of [`WorkingTreeAction`]; the random
//! repositories of phase 3 hold every action to it: nothing the preview does not name in
//! [`WorkingTreePreview::lost`] may go.

use super::*;

/// What an action would do to the working tree ([`working_tree_preview`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkingTreePreview {
    /// What goes from the working tree or is written over, paths from the top of the repository
    /// the action runs in, sorted. Files (and links): a folder that goes whole is named by the
    /// files it holds when read, so a file saved in it since is not named. Only `deinit` and a
    /// submodule going back to a commit git could not compare name a folder, ending in `/`, that goes
    /// with all it holds; `deinit` of a submodule not checked out names each entry of its folder,
    /// a folder ending in `/`. A superset: a file given exactly is named even when it holds nothing
    /// to lose.
    pub lost: Vec<String>,
    /// Of [`Self::lost`], what *Move discarded files to the bin* puts there before git runs, as
    /// the bin is handed it (a folder without its `/`); empty with the bin off, or for an action
    /// that never uses it (*Put Back*, the checkout's autostash). For `deinit` of a submodule
    /// checked out, what of its folder neither a commit nor its clone holds (its changes, its
    /// untracked, ignored and *Assume Unchanged* files), under the folder `lost` names.
    pub to_trash: Vec<String>,
    /// Of [`Self::lost`], what stands where git writes one of its files (a folder where a file
    /// goes, ending in `/`; a file where a folder goes) and goes to the bin first: no row of a
    /// list of changes shows it.
    pub aside: Vec<String>,
    /// Of [`Self::aside`], the files the repository's ignore rules ignore, where git puts back a
    /// folder (a committed folder the user replaced with an ignored file): no list of changes
    /// ever shows them, so the note names them as ignored files (class 9 of the generator,
    /// Matteo's answer of 05/12/2026). Sorted.
    pub aside_ignored: Vec<String>,
    /// Of [`Self::lost`], the files whose deletion is staged (`git rm --cached`, an ignored `.env`
    /// say) but that are still in the folder: going back to `HEAD` writes the committed version
    /// over them, which their row (a deletion) does not say. Sorted.
    pub written_over: Vec<String>,
    /// The staged versions the action throws away that no commit and no file on disk holds: the
    /// file gone from the disk (`git add f; rm f`), back to `HEAD`'s content (`git add f`, then
    /// `f` edited back) or holding a third content. Lost whatever the bin's setting, which takes
    /// only what is on disk. Only a Hard Reset and leaving an operation name them (the discards
    /// leave such a version unnamed, as before); a file with a third content is also in [`Self::lost`], for what is on
    /// disk. Sorted.
    pub lost_staged: Vec<String>,
    /// The files marked *Assume Unchanged* with a staged change under a folder going back to
    /// `HEAD` (*Discard all changes*, a folder's discard): the action takes their staged change
    /// back to `HEAD`'s version (`git reset`) and leaves the file on disk as it is. Of those, the
    /// files in [`Self::kept`] ([`KeptWhy::AssumeUnchanged`]) are on disk. Sorted.
    pub assumed_staged: Vec<String>,
    /// Of [`Self::assumed_staged`], the files the index adds (`HEAD` has none): they leave the
    /// index without their mark and stay on disk as untracked files. Sorted.
    pub assumed_added: Vec<String>,
    /// What the action reaches and leaves as it is, and why, sorted by path.
    pub kept: Vec<KeptPath>,
    /// Why the action would be refused before it touches anything; `lost` and `to_trash` are
    /// then empty.
    pub refusal: Option<String>,
    /// Whether [`Self::refusal`] is the system's bin's, which would not keep the files: a
    /// question then no longer says they go there.
    pub refused_by_the_bin: bool,
    /// The repository's extensions CtrlGit does not know
    /// ([`crate::git::extensions::unknown_extensions`]): git may throw away what this read does
    /// not name, so the question says its list may be incomplete. Never a refusal.
    pub unknown_extensions: Vec<String>,
    /// Leaving a rebase git was stopped at before it began, or as it ended
    /// ([`crate::git::gitdir::rebase_half_made`]): *Abort* only takes away what it left, and what
    /// its autostash held goes to the stashes.
    pub half_made_rebase: bool,
    /// *Abort* of a rebase: the commits made by hand at its stops (`<short id> <subject>`, newest
    /// first), which go off the branch with those the rebase made. The reflog keeps them.
    pub commits_made: Vec<String>,
    /// Of [`Self::lost`], with the bin off, what the last commit's `.gitignore` files ignore and
    /// those on disk, which go with the discard, no longer do (a `.env`, a `node_modules/` named
    /// whole): new files for the list of changes, which only counts them. Sorted.
    pub no_longer_ignored: Vec<String>,
}

/// Something an action reaches and leaves as it is ([`WorkingTreePreview::kept`]).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct KeptPath {
    /// From the top of the repository; a folder ends in `/`.
    pub path: String,
    pub why: KeptWhy,
}

/// Why [`KeptPath`] stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum KeptWhy {
    /// A repository of its own in an untracked folder, which `git clean -fd` keeps.
    Repository,
    /// A linked worktree in an untracked folder (`git worktree add`), kept as a repository.
    Worktree,
    /// A folder whose `.git` git does not open (a broken or half-copied clone), which `git
    /// clean -fd` would delete with its history: CtrlGit keeps it.
    BrokenRepository,
    /// A bare repository (a local remote), which `git clean -fd` would delete: CtrlGit keeps it.
    BareRepository,
    /// A submodule or an embedded repository (a gitlink): nothing inside it is discarded. One at
    /// another commit may be checked out at the commit recorded, only when that costs nothing no
    /// commit holds: no uncommitted changes, no commits on no branch, no ignored file it writes
    /// over, no repository in its way, and the commit fetched (`why_a_submodule_stays`); its
    /// tracked files are then those of a commit.
    Submodule,
    /// Marked *Assume Unchanged*, in a folder the action rewrites: left out of it.
    AssumeUnchanged,
    /// Marked *Skip Worktree* (not by a sparse checkout): git leaves it out.
    SkipWorktree,
    /// Ignored, in an untracked folder that goes otherwise: `git clean -fd` keeps it, and the
    /// folder with it.
    Ignored,
    /// In conflict, left as it is.
    Conflict,
    /// A folder or a file where git writes one of its files, which holds a repository.
    InTheWayRepository,
    /// A folder or a file where git writes one of its files, kept with the bin off.
    InTheWay,
    /// Changed since: not what the action would take back (*Put Back*, *Undo Stash Apply*).
    ChangedSince,
    /// Leaves the index and stays on disk as an untracked file (*Undo Stash Apply*).
    LeftUntracked,
}

impl WorkingTreePreview {
    /// A preview of an action refused before it touches anything.
    pub fn refused(why: impl Into<String>) -> Self {
        Self {
            refusal: Some(why.into()),
            ..Self::default()
        }
    }

    /// Whether the action, as read, goes away with `path` (a file or a folder ending in `/`, from
    /// the top): it is in [`Self::lost`] or under a folder there.
    pub fn loses(&self, path: &str) -> bool {
        covered_by(&self.lost, path)
    }

    /// The paths of `now`, the same action read again, lost that this preview, the one a
    /// confirmation showed, does not name: a new untracked file, a repository no longer kept.
    pub fn unnamed_in(&self, now: &WorkingTreePreview) -> Vec<String> {
        // A set of what this preview names, then a look per path and per folder above it: the
        // same answer as `loses` for each, without a pass over every path for each (50 000 paths
        // took 5.8 s that way; counter-review of phase 2).
        let named = PathCover::new(&self.lost, false);
        now.lost
            .iter()
            .filter(|path| !named.covers(path))
            .cloned()
            .collect()
    }

    /// What this preview loses that `listed` (the rows of the list of changes the action was asked
    /// from: files, `dir/`, a tracked folder by its name) does not show, neither as a row nor under
    /// one: a file saved since the list was read, untracked files a `status.showUntrackedFiles=no`
    /// hides. Not what stands in git's way ([`Self::aside`], which the note names), nor a folder
    /// that holds no file (its empty folders go, nothing in them). A confirmation names these
    /// (counter-review of phase 2: the check after the question compares with this read, so what
    /// it loses must have been said). One walk of each lost folder no row covers, of `root`.
    pub fn beyond(&self, root: &str, listed: &[String]) -> Vec<String> {
        let rows = PathCover::new(listed, true);
        let aside = PathCover::new(&self.aside, false);
        self.lost
            .iter()
            .filter(|path| !rows.covers(path) && !aside.covers(path))
            .filter(|path| {
                !path.ends_with('/')
                    || super::working_tree_guard::holds_anything_but_folders(
                        &Path::new(root).join(path.as_str()),
                    )
            })
            .cloned()
            .collect()
    }

    /// The action read again (`now`) against the preview its confirmation showed (`self`): its
    /// refusal, or a refusal starting with `nothing_done` when it would now lose what the
    /// question did not name (*changed since the question*); `Ok` when it may go on.
    pub fn check_still(&self, now: &WorkingTreePreview, nothing_done: &str) -> AppResult<()> {
        if let Some(refusal) = &now.refusal {
            return Err(AppError::Refused(refusal.clone()));
        }
        let mut unnamed = self.unnamed_in(now);
        // A version only the index holds that the question did not name (a Hard Reset's), its
        // file named or not: named for what is on disk, the bin then took the staged version
        // with it, and it no longer does (the file deleted or edited since).
        unnamed.extend(
            now.lost_staged
                .iter()
                .filter(|path| self.lost_staged.binary_search(path).is_err())
                .cloned(),
        );
        if unnamed.is_empty() {
            return Ok(());
        }
        // A folder whose files the question named one by one, which would now go whole:
        // something in it changed (an ignored file gone, say), said as such.
        let named_inside = |folder: &String| {
            folder.ends_with('/') && {
                let at = self
                    .lost
                    .partition_point(|path| path.as_str() < folder.as_str());
                self.lost
                    .get(at)
                    .is_some_and(|path| path.starts_with(folder.as_str()))
            }
        };
        let (whole, new): (Vec<&String>, Vec<&String>) =
            unnamed.iter().partition(|path| named_inside(path));
        let mut sentences = Vec::new();
        if !new.is_empty() {
            let (it, was) = if new.len() == 1 {
                ("it", "it was")
            } else {
                ("they", "they were")
            };
            sentences.push(format!(
                "{} would go too, and {was} not in what the question named; {it} may be new.",
                super::working_tree_guard::quoted_names(&new)
            ));
        }
        if !whole.is_empty() {
            let (go, its) = if whole.len() == 1 {
                ("would now go whole", "its")
            } else {
                ("would now go whole", "their")
            };
            sentences.push(format!(
                "{} {go}, where the question named {its} files one by one: something in {} \
                 changed.",
                super::working_tree_guard::quoted_names(&whole),
                if whole.len() == 1 { "it" } else { "them" }
            ));
        }
        Err(AppError::Refused(format!(
            "{nothing_done}: the working tree changed since the question. {} Look at the list \
             again, then ask again.",
            sentences.join(" ")
        )))
    }

    /// Whether a question that showed this preview said files go to the bin: the action it
    /// confirms then moves them there even if the setting was turned off since (code review
    /// 2026-12-01, B2).
    pub fn said_the_bin(&self) -> bool {
        !self.to_trash.is_empty()
    }

    /// The kept paths for one reason.
    pub fn kept_for(&self, why: KeptWhy) -> Vec<&str> {
        self.kept
            .iter()
            .filter(|kept| kept.why == why)
            .map(|kept| kept.path.as_str())
            .collect()
    }

    /// What a confirmation adds to its question from this read: what stays and why, what goes
    /// that a list of changes does not show, and where the files go. `None` when there is
    /// nothing to add. Submodules are said by the question itself, from the sidebar.
    pub fn note(&self) -> Option<String> {
        self.note_besides(&[])
    }

    /// [`Self::note`] without the repositories of `named` (paths ending in `/`), which the
    /// question already names from the list on screen.
    pub fn note_besides(&self, named: &[String]) -> Option<String> {
        if let Some(refusal) = &self.refusal {
            return Some(refusal.clone());
        }
        let notes: Vec<String> = self
            .no_longer_ignored_note()
            .into_iter()
            .chain(self.kept_note(named))
            .chain(self.extensions_note())
            .collect();
        (!notes.is_empty()).then(|| notes.join(" "))
    }

    /// The sentence that names [`Self::no_longer_ignored`]; `None` with nothing there.
    fn no_longer_ignored_note(&self) -> Option<String> {
        if self.no_longer_ignored.is_empty() {
            return None;
        }
        let names: Vec<&String> = self.no_longer_ignored.iter().collect();
        let one = names.len() == 1;
        Some(format!(
            "Lost for good too, with the {} off: {}, which the last commit's .gitignore ignores \
             and the changed one does not. To keep {}, take the .gitignore back first.",
            crate::trash::bin_name(),
            super::working_tree_guard::quoted_names(&names),
            if one { "it" } else { "them" },
        ))
    }

    /// The sentence a question adds when the repository has extensions CtrlGit does not know
    /// ([`Self::unknown_extensions`]); `None` otherwise. What git does with one (git 2.35 to
    /// 2.56, `read_repository_format`): one it knows changes how it stores or reads the
    /// repository, one it does not know refuses every command at format version 1.
    pub fn extensions_note(&self) -> Option<String> {
        if self.unknown_extensions.is_empty() {
            return None;
        }
        if self.unknown_extensions == [crate::git::extensions::UNREAD] {
            return Some(
                "CtrlGit could not look for the extensions this repository uses: its \
                 configuration is larger than 16 MiB. If one of them changes how git handles \
                 files, git may throw away files this question does not name."
                    .to_string(),
            );
        }
        let one = self.unknown_extensions.len() == 1;
        let names: Vec<String> = self
            .unknown_extensions
            .iter()
            .map(|name| format!("'{name}'"))
            .collect();
        Some(format!(
            "This repository uses {} CtrlGit does not know ({}): if your git knows {}, it may \
             throw away files this question does not name, so what it says may be incomplete; if \
             it does not, git refuses to run here.",
            if one { "an extension" } else { "extensions" },
            names.join(", "),
            if one { "it" } else { "them" },
        ))
    }

    /// [`Self::note_besides`] without the extensions: what stays and why, what goes that a list
    /// of changes does not show, and where the files go.
    fn kept_note(&self, named: &[String]) -> Option<String> {
        let quoted = |paths: &[&str]| {
            let owned: Vec<String> = paths.iter().map(|path| path.to_string()).collect();
            let list: Vec<&String> = owned.iter().collect();
            super::working_tree_guard::quoted_names(&list)
        };
        let one = |paths: &[&str], single: &'static str, many: &'static str| {
            if paths.len() == 1 { single } else { many }
        };
        let mut sentences = Vec::new();
        let repositories: Vec<&str> = [
            KeptWhy::Repository,
            KeptWhy::Worktree,
            KeptWhy::BrokenRepository,
            KeptWhy::BareRepository,
            KeptWhy::InTheWayRepository,
        ]
        .into_iter()
        .flat_map(|why| self.kept_for(why))
        .filter(|path| !named.iter().any(|named| named == path))
        .collect();
        if !repositories.is_empty() {
            let broken: Vec<&str> = self
                .kept_for(KeptWhy::BrokenRepository)
                .into_iter()
                .filter(|path| repositories.contains(path))
                .collect();
            let bare: Vec<&str> = self
                .kept_for(KeptWhy::BareRepository)
                .into_iter()
                .filter(|path| repositories.contains(path))
                .collect();
            let mut kinds = Vec::new();
            if !broken.is_empty() {
                kinds.push(format!(
                    "{} {} a .git git cannot open (a broken or half-copied clone)",
                    quoted(&broken),
                    one(&broken, "holds", "hold")
                ));
            }
            if !bare.is_empty() {
                kinds.push(format!(
                    "{} {} bare",
                    quoted(&bare),
                    one(&bare, "is", "are")
                ));
            }
            let detail = if kinds.is_empty() {
                String::new()
            } else {
                format!(" ({}, which git would delete)", kinds.join("; "))
            };
            sentences.push(format!(
                "{} {} and {}{detail}: CtrlGit does not delete repositories.",
                quoted(&repositories),
                one(&repositories, "is a Git repository", "are Git repositories"),
                one(&repositories, "stays", "stay"),
            ));
        }
        // Staged as new: out of the index, untracked, its mark gone with its entry.
        let (added, assumed): (Vec<&str>, Vec<&str>) = self
            .kept_for(KeptWhy::AssumeUnchanged)
            .into_iter()
            .partition(|path| self.assumed_added.iter().any(|added| added == *path));
        if !added.is_empty() {
            sentences.push(format!(
                "{} {} staged as new and marked Assume Unchanged: {} the index and {} on disk as \
                 {}.",
                quoted(&added),
                one(&added, "is", "are"),
                one(&added, "it leaves", "they leave"),
                one(&added, "stays", "stay"),
                one(&added, "an untracked file", "untracked files"),
            ));
        }
        if !assumed.is_empty() {
            // The file on disk stays; a staged change of it goes back to `HEAD` (the `git reset`
            // of *Discard all changes*), which the sentence says (release review of 2026-12-06,
            // minor 10: "it stays as it is" said nothing of it).
            let (staged, clean): (Vec<&str>, Vec<&str>) = assumed
                .iter()
                .partition(|path| self.assumed_staged.iter().any(|staged| staged == *path));
            let what = match (staged.is_empty(), clean.is_empty()) {
                (true, _) => format!(
                    "{} as {}",
                    one(&assumed, "it stays", "they stay"),
                    one(&assumed, "it is", "they are"),
                ),
                (false, true) => format!(
                    "{} discarded, the {} on disk {} as {}",
                    one(&staged, "its staged change is", "their staged changes are"),
                    one(&staged, "file", "files"),
                    one(&staged, "stays", "stay"),
                    one(&staged, "it is", "they are"),
                ),
                (false, false) => format!(
                    "{} {} as {}; the staged {} of {} {} discarded, the {} on disk {} as {}",
                    quoted(&clean),
                    one(&clean, "stays", "stay"),
                    one(&clean, "it is", "they are"),
                    one(&staged, "change", "changes"),
                    quoted(&staged),
                    one(&staged, "is", "are"),
                    one(&staged, "file", "files"),
                    one(&staged, "stays", "stay"),
                    one(&staged, "it is", "they are"),
                ),
            };
            // "so no list of changes shows its changes on disk": a staged change of it is in
            // *Staged* (the release review of 2026-12-07, minor 5: "which no list of changes
            // shows" was said of a file listed there).
            sentences.push(format!(
                "{} {} marked Assume Unchanged, so no list of changes shows {} changes on disk: \
                 {what} (Locally Ignored Files lists {}).",
                quoted(&assumed),
                one(&assumed, "is", "are"),
                one(&assumed, "its", "their"),
                one(&assumed, "it", "them"),
            ));
        }
        let skipped = self.kept_for(KeptWhy::SkipWorktree);
        if !skipped.is_empty() {
            sentences.push(format!(
                "{} {} marked Skip Worktree: git leaves {} as {}.",
                quoted(&skipped),
                one(&skipped, "is", "are"),
                one(&skipped, "it", "them"),
                one(&skipped, "it is", "they are"),
            ));
        }
        let ignored = self.kept_for(KeptWhy::Ignored);
        if !ignored.is_empty() {
            sentences.push(format!(
                "Ignored {} {} {}, and so {} the folder{} holding {}.",
                one(&ignored, "file", "files"),
                quoted(&ignored),
                one(&ignored, "stays", "stay"),
                one(&ignored, "does", "do"),
                one(&ignored, "", "s"),
                one(&ignored, "it", "them"),
            ));
        }
        let in_the_way = self.kept_for(KeptWhy::InTheWay);
        if !in_the_way.is_empty() {
            sentences.push(format!(
                "{} {} where git puts back what it has, and {} with the bin off: the list \
                 of changes may not show all {}.",
                quoted(&in_the_way),
                one(&in_the_way, "stands", "stand"),
                one(&in_the_way, "stays", "stay"),
                one(&in_the_way, "it holds", "they hold"),
            ));
        }
        let conflicts = self.kept_for(KeptWhy::Conflict);
        if !conflicts.is_empty() {
            sentences.push(format!(
                "{} {} in conflict and {} as {}.",
                quoted(&conflicts),
                one(&conflicts, "is", "are"),
                one(&conflicts, "stays", "stay"),
                one(&conflicts, "it is", "they are"),
            ));
        }
        // A file whose row is a staged deletion, still in the folder: its row does not say that
        // the committed version is written over it (the screen tests of 2026-12-01).
        // The bin takes it as itself or with a folder above it (a folder the clean takes whole).
        let in_the_bin = PathCover::new(&self.to_trash, true);
        let (binned, lost): (Vec<&str>, Vec<&str>) = self
            .written_over
            .iter()
            .map(String::as_str)
            .partition(|file| in_the_bin.covers(file));
        for (files, fate) in [(binned.as_slice(), true), (lost.as_slice(), false)] {
            if files.is_empty() {
                continue;
            }
            let many = files.len() > 1;
            let fate = match (fate, many) {
                (true, false) => format!("it goes to the {} first", crate::trash::bin_name()),
                (true, true) => format!("they go to the {} first", crate::trash::bin_name()),
                (false, false) => "what it holds now is lost".to_string(),
                (false, true) => "what they hold now is lost".to_string(),
            };
            sentences.push(format!(
                "{} {} still in the folder though {} deletion is staged: the committed {} {} \
                 written over {}, and {fate}.",
                quoted(files),
                one(files, "is", "are"),
                one(files, "its", "their"),
                one(files, "version", "versions"),
                one(files, "is", "are"),
                one(files, "it", "them"),
            ));
        }
        // What goes that no row of the list is: a folder or a file in git's way, to the bin; an
        // ignored file, which no list ever shows, said as one.
        let (ignored, aside): (Vec<&str>, Vec<&str>) = self
            .aside
            .iter()
            .map(String::as_str)
            .partition(|path| self.aside_ignored.iter().any(|ignored| ignored == path));
        if !ignored.is_empty() {
            sentences.push(format!(
                "{} {} where git puts back {}, and no list of changes shows {}: {} to the {} \
                 first.",
                quoted(&ignored),
                one(&ignored, "is an ignored file", "are ignored files"),
                one(&ignored, "a folder", "folders"),
                one(&ignored, "it", "them"),
                one(&ignored, "it goes", "they go"),
                crate::trash::bin_name()
            ));
        }
        if !aside.is_empty() {
            sentences.push(format!(
                "{} {} where git puts back what it has, and {} to the {} first.",
                quoted(&aside),
                one(&aside, "stands", "stand"),
                one(&aside, "goes", "go"),
                crate::trash::bin_name()
            ));
        }
        (!sentences.is_empty()).then(|| sentences.join(" "))
    }
}

impl WorkingTreePreview {
    /// Takes out of [`Self::kept`] the files marked *Assume Unchanged* that the action deletes all
    /// the same: one the index adds, which *Discard all changes* deletes with its reset (the
    /// counter-review of 2026-12-06: its question said "it stays as it is"). [`Self::lost`] names
    /// them.
    pub(super) fn without_assumed_that_go(mut self) -> Self {
        let lost = PathCover::new(&self.lost, false);
        self.kept
            .retain(|kept| kept.why != KeptWhy::AssumeUnchanged || !lost.covers(&kept.path));
        self
    }
}

/// A set of paths to ask whether a path is one of them or under a folder of them, each answer a
/// few hash lookups (one per folder above the path).
struct PathCover<'a> {
    /// Every path, without its `/` at the end.
    entries: std::collections::HashSet<&'a str>,
    /// The paths that stand for a folder and all it holds, without their `/`.
    folders: std::collections::HashSet<&'a str>,
    /// `.` or `./`: everything.
    whole: bool,
}

impl<'a> PathCover<'a> {
    /// The paths `paths`; a folder is one ending in `/`, or with `any_folder` any path (the rows
    /// of a list of changes, where a tracked folder is named without its `/`).
    fn new(paths: &'a [String], any_folder: bool) -> Self {
        let mut cover = Self {
            entries: Default::default(),
            folders: Default::default(),
            whole: false,
        };
        for path in paths {
            let trimmed = path.trim_end_matches('/');
            if trimmed == "." || trimmed.is_empty() {
                cover.whole = true;
                continue;
            }
            cover.entries.insert(trimmed);
            if any_folder || path.ends_with('/') {
                cover.folders.insert(trimmed);
            }
        }
        cover
    }

    /// Whether `path` (a file, or a folder ending in `/`) is one of the paths or under a folder
    /// of them.
    fn covers(&self, path: &str) -> bool {
        let trimmed = path.trim_end_matches('/');
        self.whole
            || self.entries.contains(trimmed)
            || trimmed
                .match_indices('/')
                .any(|(at, _)| self.folders.contains(&trimmed[..at]))
    }
}

/// Whether `path` (a file, or a folder ending in `/`) is one of `paths` or under a folder of them.
fn covered_by(paths: &[String], path: &str) -> bool {
    let trimmed = path.trim_end_matches('/');
    paths.iter().any(|lost| {
        let lost_trimmed = lost.trim_end_matches('/');
        lost_trimmed == trimmed
            || lost == "./"
            || (lost.ends_with('/')
                && trimmed
                    .strip_prefix(lost_trimmed)
                    .is_some_and(|rest| rest.starts_with('/')))
    })
}

/// An action that deletes or rewrites files of the working tree, for [`working_tree_preview`].
/// Paths are from the top of the repository, as the list of changes shows them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkingTreeAction {
    /// [`super::discard_files`]: back to `HEAD`, untracked ones deleted.
    DiscardFiles(Vec<String>),
    /// [`super::discard_unstaged_files`]: back to the index, untracked ones deleted.
    DiscardUnstagedFiles(Vec<String>),
    /// [`super::discard_unstaged_changes`]: *Discard All Unstaged*, the list as it was.
    DiscardUnstagedChanges(Vec<FileChange>),
    /// [`super::discard_all`]: every change, back to `HEAD`.
    DiscardAll,
    /// [`super::put_back_half_done`]: the files a stopped checkout to `target` wrote.
    PutBack { target: String, paths: Vec<String> },
    /// [`super::undo_stash_apply`].
    UndoStashApply,
    /// [`super::restore_files_from`] (and [`super::restore_file_from`], one path).
    Restore {
        rev: String,
        paths: Vec<String>,
        remove_if_absent: bool,
    },
    /// The autostash of [`super::checkout_with_autostash`]: `git stash push --include-untracked`.
    CheckoutWithAutostash,
    /// [`super::discard_submodule_changes`] of the submodule at `path`.
    DiscardSubmodule {
        path: String,
        remove_untracked: bool,
    },
    /// [`super::deinit_submodule`] of the submodule at `path`.
    Deinit { path: String, force: bool },
    /// [`super::hard_reset`] to `commit`: the branch, the index and the working tree moved there.
    HardReset { commit: String },
    /// [`super::abort_operation_asked`] of the operation `kind` in progress, or
    /// [`super::skip_operation_asked`] of the commit it stopped at.
    LeaveOperation { kind: String, skip: bool },
}

/// What `action` would do in the repository at `root`, read now without changing anything: the
/// reads the action itself makes before its first command, and nothing after. A refusal the
/// action would meet before touching anything is [`WorkingTreePreview::refusal`]; a read that
/// fails is an error, as the action's would be.
pub fn working_tree_preview(
    root: &str,
    action: &WorkingTreeAction,
) -> AppResult<WorkingTreePreview> {
    let previewed = match action {
        WorkingTreeAction::DiscardFiles(paths) => super::index::discard_files_preview(root, paths),
        WorkingTreeAction::DiscardUnstagedFiles(paths) => {
            super::index::discard_unstaged_files_preview(root, paths)
        }
        WorkingTreeAction::DiscardUnstagedChanges(files) => {
            super::index::discard_unstaged_changes_preview(root, files)
        }
        WorkingTreeAction::DiscardAll => super::working_tree_guard::discard_all_preview(root),
        WorkingTreeAction::PutBack { target, paths } => {
            super::index::put_back_preview(root, target, paths)
        }
        WorkingTreeAction::UndoStashApply => super::stash::undo_stash_apply_preview(root),
        WorkingTreeAction::Restore {
            rev,
            paths,
            remove_if_absent,
        } => super::restore::restore_preview(root, rev, paths, *remove_if_absent),
        WorkingTreeAction::CheckoutWithAutostash => {
            super::working_tree_guard::autostash_preview(root)
        }
        WorkingTreeAction::DiscardSubmodule {
            path,
            remove_untracked,
        } => super::submodule::discard_submodule_preview(root, path, *remove_untracked),
        WorkingTreeAction::Deinit { path, force } => {
            super::submodule::deinit_preview(root, path, *force)
        }
        WorkingTreeAction::HardReset { commit } => {
            super::working_tree_guard::hard_reset_preview(root, commit)
        }
        WorkingTreeAction::LeaveOperation { kind, skip } => {
            super::operation::leave_operation_preview(root, kind, *skip)
        }
    };
    let discards = matches!(
        action,
        WorkingTreeAction::DiscardAll
            | WorkingTreeAction::DiscardFiles(_)
            | WorkingTreeAction::DiscardUnstagedFiles(_)
            | WorkingTreeAction::DiscardUnstagedChanges(_)
    );
    as_preview(previewed).map(|mut preview| {
        if discards && preview.refusal.is_none() && preview.to_trash.is_empty() {
            preview.no_longer_ignored =
                super::working_tree_guard::no_longer_ignored(root, &preview.lost);
        }
        with_unknown_extensions(root, refused_by_the_bin(root, preview))
    })
}

/// `preview` with the extensions of the repository at `root` CtrlGit does not know
/// ([`WorkingTreePreview::unknown_extensions`]), which its question names: read in process (the
/// `.git` file, `commondir`, `config`), once per question, never a refusal. A submodule's own
/// extensions are not read: the questions of the submodules have their own reads.
pub(crate) fn with_unknown_extensions(
    root: &str,
    preview: WorkingTreePreview,
) -> WorkingTreePreview {
    WorkingTreePreview {
        unknown_extensions: crate::git::extensions::unknown_extensions(Path::new(root)),
        ..preview
    }
}

/// `preview`, refused when the system's bin would not keep what it puts there
/// ([`crate::trash::why_the_bin_would_not_keep_them`]): the action would stop at the bin with
/// nothing touched, and its question says so before the click instead of promising the bin
/// (Windows verification of 2026-12-02).
pub(crate) fn refused_by_the_bin(root: &str, preview: WorkingTreePreview) -> WorkingTreePreview {
    if preview.refusal.is_some() || preview.to_trash.is_empty() {
        return preview;
    }
    let full: Vec<std::path::PathBuf> = preview
        .to_trash
        .iter()
        .map(|path| Path::new(root).join(path))
        .collect();
    match crate::trash::why_the_bin_would_not_keep_them(&full) {
        Some(why) => WorkingTreePreview {
            refused_by_the_bin: true,
            ..WorkingTreePreview::refused(the_bin_refuses(&why))
        },
        None => preview,
    }
}

/// What a question says when the system's bin would not keep what the action gives it (`why`,
/// [`crate::trash::why_the_bin_would_not_keep_them`]): nothing can run with the bin, and where
/// to turn it off.
fn the_bin_refuses(why: &str) -> String {
    let bin = crate::trash::bin_name();
    format!(
        "This can't run with the {bin}: it would not keep the files it throws away ({why}). To \
         go on without the {bin}, turn off Settings → General → Discarded Files → Move discarded \
         files to the {bin} (the palette's Preferences: General)."
    )
}

/// What the system's bin would make of what an action gives it ([`bin_read`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BinRead {
    /// What the action moves to the bin before git runs, absolute: the preview's
    /// [`WorkingTreePreview::to_trash`] and anything given with it. Empty with the bin off, or
    /// when the action is refused.
    pub to_trash: Vec<std::path::PathBuf>,
    /// Why the bin would not keep them, as a question says it: the action then stops at the bin
    /// with nothing touched, and its question says so before the click instead of promising the
    /// bin.
    pub refusal: Option<String>,
    /// The refusal is a read that failed ([`BinRead::not_checked`]), not the bin's: a question
    /// says it could not check, never that the bin would not keep them.
    pub not_checked: bool,
}

impl BinRead {
    /// The read that failed with `error`: the button stays off, as when the bin refuses.
    pub fn not_checked(error: &str) -> BinRead {
        let bin = crate::trash::bin_name();
        BinRead {
            to_trash: Vec::new(),
            refusal: Some(format!(
                "Could not check what the {bin} would keep ({error}). Close this and open it again to \
                 read it once more."
            )),
            not_checked: true,
        }
    }

    /// This read with `also` (absolute: *Delete Submodule*'s clone, which the same deletion moves
    /// there after its files) given to the bin as well, checked again as a whole: an action whose
    /// pieces the bin each keeps may still be more than it keeps. Nothing more with the bin off.
    pub fn with_also(&self, also: &[std::path::PathBuf]) -> BinRead {
        if self.refusal.is_some() || also.is_empty() || !the_bin_is_read() {
            return self.clone();
        }
        let mut to_trash = self.to_trash.clone();
        to_trash.extend(also.iter().cloned());
        match crate::trash::why_the_bin_would_not_keep_them(&to_trash) {
            Some(why) => BinRead {
                to_trash: Vec::new(),
                refusal: Some(the_bin_refuses(&why)),
                not_checked: false,
            },
            None => BinRead {
                to_trash,
                refusal: None,
                not_checked: false,
            },
        }
    }
}

/// What the system's bin would make of what `action` gives it in the repository at `root`, read
/// now without changing anything: for the questions that read their own plan and not the whole
/// preview (a restore, *Undo Stash Apply*, the submodule dialogs: Windows verification of
/// 2026-12-02, sections 5 and 9), so that they say a refusal of the bin, and how long it takes,
/// before the click as a discard's does. With the bin off, or one that never refuses (the Trash of
/// macOS and Linux), nothing is read; an action refused for another reason says its own refusal,
/// so the read says nothing then. A read that fails is a refusal: what was not checked is not
/// promised to the bin.
pub fn bin_read(root: &str, action: &WorkingTreeAction) -> BinRead {
    if !the_bin_is_read() {
        return BinRead::default();
    }
    match working_tree_preview(root, action) {
        Ok(preview) => bin_read_of(root, preview),
        Err(error) => BinRead::not_checked(&error.to_string()),
    }
}

/// Whether a question reads what the bin would make of its files: the bin is on, and may refuse.
pub fn the_bin_is_read() -> bool {
    crate::trash::discards_go_to_trash() && crate::trash::the_bin_may_refuse()
}

/// [`BinRead`] of `preview`, read in `root` and already through [`refused_by_the_bin`].
pub(crate) fn bin_read_of(root: &str, preview: WorkingTreePreview) -> BinRead {
    if preview.refused_by_the_bin {
        return BinRead {
            to_trash: Vec::new(),
            refusal: preview.refusal,
            not_checked: false,
        };
    }
    if preview.refusal.is_some() {
        return BinRead::default();
    }
    BinRead {
        to_trash: preview
            .to_trash
            .iter()
            .map(|path| Path::new(root).join(path))
            .collect(),
        refusal: None,
        not_checked: false,
    }
}

/// A read that the action would refuse as [`WorkingTreePreview::refused`]; any other error stays.
pub(crate) fn as_preview(read: AppResult<WorkingTreePreview>) -> AppResult<WorkingTreePreview> {
    match read {
        Err(AppError::Refused(why)) => Ok(WorkingTreePreview::refused(why)),
        other => other,
    }
}
