//! The question before an action that resets the working tree after saving the changes (the
//! restructuring's residues, phase 4): git's own autostash (a pull with *Pull with autostash*
//! on, the interactive rebase and cherry-pick, a drop that replays commits, *Squash* and
//! *Fixup*; and with `merge.autoStash` or `rebase.autoStash` in the git configuration, a pull
//! without it, a merge, a fast-forward, *Rebase onto*, the checkout of a remote branch that
//! fast-forwards its local branch and of a pull request: the release review of 2026-12-07, I2,
//! [`Autostashes`]) and a stash of the whole working tree (*Stash* of the toolbar and of the graph,
//! *Quick stash all changes*, *Stash Changes…* of everything). The reset deletes, unsaved, what
//! stands where the last commit has a file, and a stash writes over the changes of a file marked
//! *Assume Unchanged* ([`ctrlgit_core::ops::git_autostash_preview`],
//! [`ctrlgit_core::ops::stash_preview`]). When something would go, a question names it, with
//! *Stash Anyway* (it goes to the Trash first) and *Cancel*; a repository in the way is refused.
//! When nothing would, nothing more is asked.
//!
//! For git's autostash, what may stand in the way comes from the list of changes the window
//! already read, while that list is fresh ([`CtrlGitApp::shown_list_may_be_old`]): a file
//! deleted, or of another type. With none listed (nearly always) the action starts as before,
//! with no read and no git process; an action git autostashes only by its configuration reads
//! it on the thread first, in process, and asks nothing when it is off; with some, a `stat` of each on a thread, and no git process
//! unless a file of another type is not a submodule (one `git diff`). A list that may be old (the
//! window without the focus, a refresh on its way, the focus back since it was read, or read more
//! than [`FRESH_LIST`] ago) is not trusted: one `git diff` on the thread reads it (the release
//! review of 2026-12-07, I1: the click that brings the window back from a terminal came before
//! the list, and git's autostash deleted what the question was for). A stash reads on a thread
//! first (ignored files and the marks are in no list): two git processes, against the stash's own
//! (the numbers are in the plan, phase 4, and `bench_stash_read`). *Stash Anyway* reads again
//! before the first command and stops when something the question did not name would now go.

use super::*;
use std::sync::Arc;

/// What resets the working tree after saving the changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resets {
    /// git's own autostash (`--autostash`).
    GitAutostash,
    /// `git stash push` of the whole working tree, `--include-untracked` with
    /// `include_untracked`.
    Stash { include_untracked: bool },
}

/// When an action runs git's autostash.
#[derive(Debug, Clone)]
pub enum Autostashes {
    /// It asks for it (`--autostash`): always.
    Always,
    /// A pull: as [`ctrlgit_core::ops::pull_autostashes`] says (with *Pull with autostash* off,
    /// still when `rebase.autoStash` or `merge.autoStash` says so: the counter-review of phase
    /// 4).
    Pull(ctrlgit_core::ops::PullMode, ctrlgit_core::ops::PullOptions),
    /// `git merge` of `target` into `into` (the branch checked out when `None`), `--ff-only`
    /// with `fast_forward_only`: as [`ctrlgit_core::ops::merge_autostashes`] says
    /// (`merge.autoStash`; the release review of 2026-12-07, I2).
    Merge {
        target: String,
        into: Option<String>,
        fast_forward_only: bool,
    },
    /// When the git configuration turns `setting` on ([`ctrlgit_core::ops::setting_autostashes`]):
    /// `git rebase` (`rebase.autoStash`, which stashes even when the branch is up to date).
    Setting(ctrlgit_core::ops::AutostashSetting),
    /// The checkout of `target`, a remote branch: [`ctrlgit_core::ops::checkout`] fast-forwards
    /// its local branch when that branch tracks it and is behind, with `git merge --ff-only`;
    /// decided as the checkout decides, with the branches as they are when it is asked
    /// ([`ctrlgit_core::ops::checkout_autostashes`]; the release review of 0.30.1, minor 4).
    Checkout { target: String },
    /// The `git merge --ff-only` of a pull request's checkout, whose target is known only after
    /// its fetch: when `git merge` into the branch checked out, or into the local branch of the
    /// pull request's source branch `head`, would autostash
    /// ([`ctrlgit_core::ops::merge_autostash_on`]; I2).
    PullRequest { head: String },
}

impl Autostashes {
    /// Whether git's autostash runs for the action in the repository at `root`. No git process
    /// but for a merge with `merge.autoStash` on (its history).
    fn in_repository(&self, root: &str) -> bool {
        match self {
            Autostashes::Always => true,
            Autostashes::Pull(mode, options) => {
                ctrlgit_core::ops::pull_autostashes(root, *mode, *options)
            }
            Autostashes::Merge {
                target,
                into,
                fast_forward_only,
            } => ctrlgit_core::ops::merge_autostashes(
                root,
                target,
                into.as_deref(),
                *fast_forward_only,
            ),
            Autostashes::Setting(setting) => ctrlgit_core::ops::setting_autostashes(root, *setting),
            Autostashes::Checkout { target } => {
                ctrlgit_core::ops::checkout_autostashes(root, target)
            }
            Autostashes::PullRequest { head } => {
                ctrlgit_core::ops::merge_autostash_on(root, None)
                    || (!head.is_empty() && ctrlgit_core::ops::merge_autostash_on(root, Some(head)))
            }
        }
    }

    /// The setting that turns git's autostash on, which the question names: the action does
    /// not ask for it. Without reading the repository's configuration.
    fn setting(&self) -> Option<String> {
        match self {
            Autostashes::Always | Autostashes::Pull(..) => None,
            Autostashes::Merge { .. }
            | Autostashes::Checkout { .. }
            | Autostashes::PullRequest { .. } => {
                Some(ctrlgit_core::ops::AutostashSetting::Merge.key().to_string())
            }
            Autostashes::Setting(setting) => Some(setting.key().to_string()),
        }
    }

    /// [`Autostashes::setting`] as the repository at `root` says it: a merge's may be its
    /// branch's `mergeOptions`. On the read's thread, in process, when the question will show.
    fn said_in(&self, root: &str) -> Option<String> {
        let merge = ctrlgit_core::ops::AutostashSetting::Merge.key();
        match self {
            Autostashes::Merge { into, .. } => Some(ctrlgit_core::ops::merge_autostash_said(
                root,
                into.as_deref(),
            )),
            Autostashes::Checkout { target } => Some(ctrlgit_core::ops::merge_autostash_said(
                root,
                Some(ctrlgit_core::ops::local_name_of_remote_branch(target)),
            )),
            Autostashes::PullRequest { head } => {
                let said = ctrlgit_core::ops::merge_autostash_said(root, None);
                if said != merge || head.is_empty() {
                    return Some(said);
                }
                Some(ctrlgit_core::ops::merge_autostash_said(root, Some(head)))
            }
            Autostashes::Pull(mode, options) => {
                ctrlgit_core::ops::pull_autostash_said(root, *mode, *options)
            }
            _ => self.setting(),
        }
    }
}

/// An action that runs git's autostash or a stash, asked about before it starts.
#[derive(Clone)]
pub struct GitAutostashRun {
    pub resets: Resets,
    /// The job's label ("Pull", "Interactive rebase", "Dropping 2 commit(s)").
    pub label: String,
    /// The action, as the question names it: "pull", "rebase", "drop", "squash", "fixup",
    /// "cherry-pick", "stash".
    pub what: &'static str,
    /// What a refusal starts with: "Nothing was pulled".
    pub nothing_done: &'static str,
    /// Kept to run it again without hooks when one refuses it
    /// ([`CtrlGitApp::queue_retryable_job_in`]).
    pub retryable: bool,
    /// When git's autostash runs, read on the thread before the question.
    pub autostashes: Autostashes,
    /// A checkout's target: after *Stash Anyway* the job is followed up as a checkout is
    /// (`JobFollowUp::Checkout`, the submodules updated).
    pub checkout: Option<super::half_done::CheckingOut>,
    /// The setting the question names, read when it is asked ([`Autostashes::said_in`]).
    pub said: Option<String>,
    /// This request, told apart from another one alike (two squashes waiting behind a dialog):
    /// `offer_modal` drops a question the same as one waiting, by its `Debug`. 0 for an action
    /// whose second click is the same request ([`GitAutostashRun::same_as_alike`]).
    pub id: u64,
    pub job: super::hooks::JobAction,
    /// The branch it is for ([`GitAutostashRun::only_on`]).
    pub only_on: Option<OnlyOn>,
}

/// The branch on screen at the click, and the words of the refusal once another one is checked
/// out ("merged", "merge": `submodule_push::still_shown`).
#[derive(Clone)]
pub struct OnlyOn {
    branch: String,
    done: &'static str,
    again: &'static str,
}

impl OnlyOn {
    fn check(&self, root: &str) -> Result<(), String> {
        super::submodule_push::still_shown(Some(&self.branch), root, self.done, self.again)
    }
}

impl std::fmt::Debug for GitAutostashRun {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GitAutostashRun")
            .field("resets", &self.resets)
            .field("label", &self.label)
            .field("what", &self.what)
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

impl GitAutostashRun {
    /// `job`, named `label`, for the action `what`, which runs git's autostash.
    pub(crate) fn new(
        label: impl Into<String>,
        what: &'static str,
        nothing_done: &'static str,
        retryable: bool,
        job: impl Fn(&str) -> Result<String, String> + Send + Sync + 'static,
    ) -> Self {
        Self {
            resets: Resets::GitAutostash,
            label: label.into(),
            what,
            nothing_done,
            retryable,
            autostashes: Autostashes::Always,
            checkout: None,
            said: None,
            id: next_run_id(),
            job: Arc::new(job),
            only_on: None,
        }
    }

    /// This run going on only while `branch`, the one on screen at the click, is checked out: looked
    /// at when the job starts, and before *Stash Anyway* puts anything in the Trash.
    pub(crate) fn only_on(
        self,
        branch: Option<String>,
        done: &'static str,
        again: &'static str,
    ) -> Self {
        let Some(branch) = branch else {
            return self;
        };
        let on = OnlyOn {
            branch,
            done,
            again,
        };
        let (job, checked) = (self.job.clone(), on.clone());
        Self {
            job: Arc::new(move |root: &str| {
                checked.check(root)?;
                job(root)
            }),
            only_on: Some(on),
            ..self
        }
    }

    /// A pull in `mode` named `label`: with `options.autostash` (`--autostash`) git's autostash
    /// runs; without, only when the git configuration turns it on for that kind of pull
    /// ([`ctrlgit_core::ops::pull_autostashes`]).
    pub(crate) fn pull(
        label: impl Into<String>,
        mode: ctrlgit_core::ops::PullMode,
        options: ctrlgit_core::ops::PullOptions,
        retryable: bool,
        job: impl Fn(&str) -> Result<String, String> + Send + Sync + 'static,
    ) -> Self {
        Self {
            autostashes: Autostashes::Pull(mode, options),
            ..Self::new(label, "pull", "Nothing was pulled", retryable, job)
        }
    }

    /// `job`, named `label`, for the action `what` ("merge", "rebase", "fast-forward",
    /// "checkout"), which runs git without `--autostash`: git's autostash runs when
    /// `autostashes` says so (the git configuration: the release review of 2026-12-07, I2).
    pub(crate) fn when(
        autostashes: Autostashes,
        label: impl Into<String>,
        what: &'static str,
        nothing_done: &'static str,
        retryable: bool,
        job: impl Fn(&str) -> Result<String, String> + Send + Sync + 'static,
    ) -> Self {
        Self {
            autostashes,
            ..Self::new(label, what, nothing_done, retryable, job)
        }
    }

    /// This run, the same request as any other alike: the toolbar's *Pull* or *Stash* clicked
    /// twice asks once (`offer_modal` drops the second question, as for the actions before
    /// they asked: the release review of 2026-12-07, minor 7).
    pub(crate) fn same_as_alike(self) -> Self {
        Self { id: 0, ..self }
    }

    /// `job`, a stash of the whole working tree named `label`.
    pub(crate) fn stash(
        label: impl Into<String>,
        include_untracked: bool,
        job: impl Fn(&str) -> Result<String, String> + Send + Sync + 'static,
    ) -> Self {
        Self {
            resets: Resets::Stash { include_untracked },
            ..Self::new(label, "stash", "Nothing was stashed", false, job)
        }
    }

    /// The job *Stash Anyway* runs: what the question named read again and put in the Trash
    /// ([`ctrlgit_core::ops::git_autostash_asked`], [`ctrlgit_core::ops::stash_asked`]), then
    /// the action; its message says what the Trash took, also when the action fails after it.
    pub(crate) fn asked(&self, shown: ctrlgit_core::ops::WorkingTreePreview) -> Self {
        let (job, label, nothing_done) = (self.job.clone(), self.label.clone(), self.nothing_done);
        let (resets, only_on) = (self.resets, self.only_on.clone());
        Self {
            job: Arc::new(move |root: &str| {
                if let Some(on) = &only_on {
                    on.check(root)?;
                }
                let binned = match resets {
                    Resets::GitAutostash => {
                        ctrlgit_core::ops::git_autostash_asked(root, &shown, nothing_done)
                    }
                    Resets::Stash { include_untracked } => ctrlgit_core::ops::stash_asked(
                        root,
                        include_untracked,
                        &shown,
                        nothing_done,
                    ),
                }
                .map_err(|error| failed(&format!("{label} failed"), error))?;
                with_the_bin_note(job(root), &in_the_bin_note(&binned))
            }),
            ..self.clone()
        }
    }
}

/// The action's `result` with `note` ([`in_the_bin_note`]) after its last word, the message's as
/// the error's: "…may need a force push; 'x/' is in the Trash", not "push.;" (the release
/// review of 0.30.1, minor 1).
fn with_the_bin_note(result: Result<String, String>, note: &str) -> Result<String, String> {
    if note.is_empty() {
        return result;
    }
    let noted = |text: String| format!("{}{note}", text.trim_end_matches('.'));
    result.map(noted).map_err(noted)
}

/// A new [`GitAutostashRun::id`].
fn next_run_id() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// "; 'x/' is in the Trash", what *Stash Anyway* put there; nothing when it took nothing.
pub(super) fn in_the_bin_note(binned: &[String]) -> String {
    if binned.is_empty() {
        return String::new();
    }
    let names: Vec<String> = binned.iter().map(|path| format!("'{path}'")).collect();
    let is = if binned.len() == 1 { "is" } else { "are" };
    format!(
        "; {} {is} in the {}",
        names.join(", "),
        ctrlgit_core::trash::bin_name()
    )
}

/// Whether a stash of the whole working tree saves something, from the list as the window read
/// it: a staged change, a change of a tracked file (not only work inside a submodule, which the
/// stash leaves), or, with `include_untracked`, an untracked file. Without any, `git stash push`
/// says "No local changes to save" and resets nothing.
pub(super) fn the_stash_saves_something(repo: &RepoState, include_untracked: bool) -> bool {
    let working = &repo.working;
    !working.staged.is_empty()
        || !working.conflicts.is_empty()
        || working.unstaged.iter().any(|file| {
            if file.status == "?" {
                include_untracked
            } else {
                !working.is_work_inside_submodule(&file.path)
            }
        })
}

/// How long after its read started the list of changes on screen is trusted to tell what git's
/// autostash may delete, the window focused all along: the periodic refresh reads it every 5 s
/// by default, and a change made on disk in that time by another program is seen only by git.
pub(super) const FRESH_LIST: std::time::Duration = std::time::Duration::from_secs(3);

/// What the list of changes says may stand where the autostash's reset writes a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum InTheWayRead {
    /// No file deleted nor of another type: nothing can be in the way, nothing to read.
    Nothing,
    /// These paths (`true` for a submodule), read with a `stat` each.
    Listed(Vec<(String, bool)>),
    /// A file of another type that is not a submodule (a gitlink of no `.gitmodules`, or a file
    /// become a link): read with git, which knows.
    WithGit,
}

/// [`InTheWayRead`] from the working tree as the window read it.
pub(super) fn in_the_way_read(repo: Option<&RepoState>) -> InTheWayRead {
    let Some(repo) = repo else {
        return InTheWayRead::WithGit;
    };
    let working = &repo.working;
    // A submodule whose `ignore` is `all` is not listed when its folder became a file: git's
    // reset would still write it back. A `stat` of each (rare), at the click.
    if working.hidden_submodules.iter().any(|path| {
        std::fs::symlink_metadata(std::path::Path::new(&repo.root).join(path))
            .is_ok_and(|meta| !meta.is_dir())
    }) {
        return InTheWayRead::WithGit;
    }
    // A deletion of a submodule's entry (`git rm --cached sub`): its folder, a repository, stays
    // through git's reset, which a `stat` can't tell; `git diff` knows it was a gitlink.
    let a_submodule = |path: &str| {
        repo.submodules.iter().any(|sub| sub.path == path)
            || working.is_nested_repository(&format!("{path}/"))
    };
    let mut listed: Vec<(String, bool)> = Vec::new();
    for file in working.staged.iter().chain(&working.unstaged) {
        match file.status.as_str() {
            "D" if a_submodule(&file.path) => return InTheWayRead::WithGit,
            "D" => listed.push((file.path.clone(), false)),
            "T" => {
                if repo.submodules.iter().any(|sub| sub.path == file.path) {
                    listed.push((file.path.clone(), true));
                } else {
                    return InTheWayRead::WithGit;
                }
            }
            // A rename's old path is a deletion: the reset writes it back.
            "R" => {
                if let Some(old) = &file.old_path {
                    if a_submodule(old) {
                        return InTheWayRead::WithGit;
                    }
                    listed.push((old.clone(), false));
                }
            }
            _ => {}
        }
    }
    listed.sort();
    listed.dedup();
    if listed.is_empty() {
        InTheWayRead::Nothing
    } else {
        InTheWayRead::Listed(listed)
    }
}

/// " (merge.autoStash is on in the git configuration)": what turns git's autostash on, as the
/// question names it. The dialog shows the option and the key in the monospace font
/// ([`git_autostash_question_job`]): in the app's font `--autostash` looks like a dash and a
/// word, in quotes too (the release reviews of 0.30.1, minor 16, and of 0.31, minor 6).
fn autostash_said_by(setting: &str) -> String {
    if setting.ends_with(".mergeOptions") {
        format!(" (--autostash is in {setting} of the git configuration)")
    } else {
        format!(" ({setting} is on in the git configuration)")
    }
}

/// [`git_autostash_question`] as the dialog shows it, in `color`: `--autostash` and the key of
/// the setting it names in the monospace font, the rest in the text's.
pub(super) fn git_autostash_question_job(
    run: &GitAutostashRun,
    preview: &ctrlgit_core::ops::WorkingTreePreview,
    style: &egui::Style,
    color: egui::Color32,
) -> egui::text::LayoutJob {
    let text = git_autostash_question(run, preview);
    let mut code = vec!["--autostash".to_string()];
    code.extend(run.said.clone().or_else(|| run.autostashes.setting()));
    let mut job = egui::text::LayoutJob::default();
    let mut add = |part: &str, monospace: bool| {
        let rich = egui::RichText::new(part).color(color);
        let rich = if monospace { rich.monospace() } else { rich };
        rich.append_to(
            &mut job,
            style,
            egui::FontSelection::Default,
            egui::Align::Center,
        );
    };
    let mut rest = text.as_str();
    while let Some((at, word)) = code
        .iter()
        .filter(|word| !word.is_empty())
        .filter_map(|word| rest.find(word.as_str()).map(|at| (at, word)))
        .min_by_key(|(at, word)| (*at, std::cmp::Reverse(word.len())))
    {
        if at > 0 {
            add(&rest[..at], false);
        }
        add(word, true);
        rest = &rest[at + word.len()..];
    }
    if !rest.is_empty() {
        add(rest, false);
    }
    job
}

/// The question's text: what the action would delete and where it goes, or why it can't run.
pub(super) fn git_autostash_question(
    run: &GitAutostashRun,
    preview: &ctrlgit_core::ops::WorkingTreePreview,
) -> String {
    if let Some(refusal) = &preview.refusal {
        return refusal.clone();
    }
    let what = run.what;
    const SHOWN: usize = 8;
    let mut names: Vec<String> = preview
        .lost
        .iter()
        .take(SHOWN)
        .map(|path| format!("  {path}"))
        .collect();
    if preview.lost.len() > SHOWN {
        names.push(format!("  and {} more", preview.lost.len() - SHOWN));
    }
    let bin = ctrlgit_core::trash::bin_name();
    let one = preview.lost.len() == 1;
    let (they, go, them) = if one {
        ("It", "goes", "it")
    } else {
        ("They", "go", "them")
    };
    // The checkout of a remote branch autostashes in the fast-forward of its local branch that
    // follows it, not before the checkout (the release review of 0.30.1, minor 17).
    let before = match &run.autostashes {
        Autostashes::Checkout { target } => {
            let remote = target.strip_prefix("refs/remotes/").unwrap_or(target);
            format!(
                "After the checkout, before '{}' is fast-forwarded to '{remote}'",
                ctrlgit_core::ops::local_name_of_remote_branch(remote)
            )
        }
        _ => format!("Before the {what}"),
    };
    let how = match run.resets {
        Resets::GitAutostash => format!(
            "{before}, git's autostash{} saves your changes and resets the working tree. \
             It saves no untracked or ignored file and no repository, and the reset deletes what \
             stands where the last commit has a file",
            run.said
                .clone()
                .or_else(|| run.autostashes.setting())
                .map(|setting| autostash_said_by(&setting))
                .unwrap_or_default()
        ),
        Resets::Stash { include_untracked } => format!(
            "The stash saves your changes, then resets the working tree, which deletes what it \
             does not save: {} where the last commit has a file or a folder, and the changes of \
             a file marked Assume Unchanged",
            if include_untracked {
                "ignored files"
            } else {
                "untracked and ignored files"
            }
        ),
    };
    let then = match run.resets {
        Resets::GitAutostash => format!("then the {what} runs and puts your changes back"),
        Resets::Stash { .. } => "then the stash runs".to_string(),
    };
    // Files git takes in no stash for their name (`aux.h` on Windows): the bin takes none either.
    let unsaved: Vec<&String> = match run.resets {
        Resets::GitAutostash => Vec::new(),
        Resets::Stash { .. } => preview
            .lost
            .iter()
            .filter(|path| ctrlgit_core::ops::git_refuses_the_name(path))
            .collect(),
    };
    let how = match unsaved.first() {
        Some(name) => {
            format!("{how}. Nor does it save a file with a name git refuses, as '{name}'")
        }
        None => how,
    };
    let fate = if !unsaved.is_empty() && unsaved.len() == preview.lost.len() {
        format!(
            "{they} would be lost for good, whatever the {bin} setting: rename {them} to stash {them}."
        )
    } else if preview.said_the_bin() && !unsaved.is_empty() {
        format!(
            "Those with a name git refuses would be lost for good; the others go to the {bin} first; {then}."
        )
    } else if preview.said_the_bin() {
        format!("{they} {go} to the {bin} first; {then}.")
    } else {
        format!(
            "{they} would be lost for good: Move discarded files to the {bin} is off \
             (Settings → General → Discarded Files)."
        )
    };
    // Only a stash takes a file marked Assume Unchanged for unchanged: git's autostash keeps it.
    let assumed = match run.resets {
        Resets::GitAutostash => "",
        Resets::Stash { .. } => " (or turn Assume Unchanged off)",
    };
    // The action named as a verb: "check out again", not "checkout again".
    let again = if what == "checkout" {
        "check out"
    } else {
        what
    };
    let question = format!(
        "{how} ({} file{}):\n{}\n{fate} To keep {them}, cancel, move {them} out of the \
         way{assumed}, and {again} again.",
        preview.lost.len(),
        if one { "" } else { "s" },
        names.join("\n"),
    );
    // An extension CtrlGit does not know: the list may be incomplete (criterion 2 of the 1.0).
    match preview.extensions_note() {
        Some(note) => format!("{question}\n\n{note}"),
        None => question,
    }
}

impl CtrlGitApp {
    /// Whether the list of changes of `root` on screen may miss what was done on disk since it
    /// was read, so that what an autostash or a stash would delete is read with git instead
    /// (the release review of 2026-12-07, I1): it is another repository's, or none; the window
    /// has no focus (a terminal or a build may be at work, and the list is read every 30 s
    /// then); a refresh is on its way (it was asked because something changed, or because the
    /// focus came back: the click that brings the window back lands before it); the list was
    /// read before the focus came back; or its read started more than [`FRESH_LIST`] ago. No
    /// git process and no file system call.
    pub(super) fn shown_list_may_be_old(&self, root: &str) -> bool {
        let shown = self
            .repo_state
            .as_ref()
            .is_some_and(|repo| repo.root == root && self.repo_root == root);
        let Some(read_at) = self.working_read_at.filter(|_| shown) else {
            return true;
        };
        !self.window_focused
            || self.is_refreshing
            || self.focus_regained_at.is_some_and(|back| read_at < back)
            || read_at.elapsed() > FRESH_LIST
    }

    /// Runs `run` in the repository at `root` (the one shown), asking first when it would
    /// delete something ([`ctrlgit_core::ops::git_autostash_preview`],
    /// [`ctrlgit_core::ops::stash_preview`]); when nothing would go, `unasked` starts the action
    /// as it always did.
    pub(crate) fn ask_git_autostash_then(
        &mut self,
        root: &str,
        run: GitAutostashRun,
        unasked: impl FnOnce(&mut CtrlGitApp) + Send + 'static,
    ) {
        let nothing_done = run.nothing_done;
        // The setting the question names, read on the thread with the rest.
        let said: Arc<std::sync::Mutex<Option<String>>> = Arc::default();
        let said_on_the_thread = Arc::clone(&said);
        type Read = Box<
            dyn FnOnce(&str) -> ctrlgit_core::AppResult<ctrlgit_core::ops::WorkingTreePreview>
                + Send,
        >;
        let read: Read = match run.resets {
            Resets::GitAutostash => {
                let shown = self.repo_state.as_ref().filter(|repo| repo.root == root);
                // A list that may be old is not trusted: git reads what is on disk now.
                let read = if self.shown_list_may_be_old(root) {
                    InTheWayRead::WithGit
                } else {
                    in_the_way_read(shown)
                };
                let written = match read {
                    InTheWayRead::Nothing => return unasked(self),
                    InTheWayRead::Listed(listed) => Some(listed),
                    InTheWayRead::WithGit => None,
                };
                let autostashes = run.autostashes.clone();
                Box::new(move |root| {
                    if !autostashes.in_repository(root) {
                        return Ok(ctrlgit_core::ops::WorkingTreePreview::default());
                    }
                    let preview = ctrlgit_core::ops::git_autostash_preview(
                        root,
                        written.as_deref(),
                        nothing_done,
                    )?;
                    if !preview.lost.is_empty() || preview.refusal.is_some() {
                        *said_on_the_thread
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner()) =
                            autostashes.said_in(root);
                    }
                    Ok(preview)
                })
            }
            Resets::Stash { include_untracked } => {
                // A stash with nothing to save resets nothing ("No local changes to save"):
                // asking, and binning a file marked Assume Unchanged on *Stash Anyway*, would
                // take it from the disk for nothing (counter-review of phase 4).
                // From the list only while it is fresh; one that may be old is asked of git on
                // the thread (one `git status`): a change made since (a tracked file and one
                // marked Assume Unchanged edited in a terminal) is stashed, and the reset writes
                // over the marked file (the release review of 2026-12-07, minor 9).
                let shown = self.repo_state.as_ref().filter(|repo| repo.root == root);
                let old = self.shown_list_may_be_old(root);
                if !old
                    && shown.is_some_and(|repo| !the_stash_saves_something(repo, include_untracked))
                {
                    return unasked(self);
                }
                Box::new(move |root| {
                    if old && !ctrlgit_core::ops::stash_saves_something(root, include_untracked)? {
                        return Ok(ctrlgit_core::ops::WorkingTreePreview::default());
                    }
                    ctrlgit_core::ops::stash_preview(root, include_untracked, nothing_done)
                })
            }
        };
        let asked_in = root.to_string();
        self.read_then_in(root, "working tree", read, move |app, read| match read {
            Ok(preview) if preview.refusal.is_none() && preview.lost.is_empty() => unasked(app),
            // Never in place of a dialog opened while the read ran: after it.
            Ok(preview) => {
                let said = said
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .take();
                app.offer_modal(
                    asked_in,
                    PromptModal::GitAutostashConfirm {
                        run: GitAutostashRun { said, ..run },
                        preview: Box::new(preview),
                    },
                )
            }
            Err(error) => app.set_status(failed(
                &format!(
                    "{}: could not read what the {} would delete",
                    run.nothing_done, run.what
                ),
                error,
            )),
        });
    }

    /// Queues `run` in the repository at `root`, asking nothing: what the action did before the
    /// question existed.
    pub(crate) fn queue_git_autostash_run(&mut self, root: &str, run: GitAutostashRun) {
        let job = run.job;
        if run.retryable {
            self.queue_retryable_job_in(root, &run.label, None, move |root| job(root));
        } else {
            let follow_up = run.checkout.map(JobFollowUp::Checkout);
            self.queue_local_job_in(root, &run.label, follow_up, move |root| job(root));
        }
    }

    /// [`Self::ask_git_autostash_then`] for an action that runs as a queued job either way.
    pub(crate) fn queue_asking_git_autostash(&mut self, root: &str, run: GitAutostashRun) {
        let (queued, at) = (run.clone(), root.to_string());
        self.ask_git_autostash_then(root, run, move |app| {
            app.queue_git_autostash_run(&at, queued)
        });
    }

    /// *Stash* of the toolbar and of the graph, *Quick stash all changes*: `git stash push
    /// --include-untracked` of everything, asked about first when it would delete something.
    pub(crate) fn quick_stash(&mut self) {
        const MESSAGE: &str = crate::labels::QUICK_STASH_MESSAGE;
        if self.refused_unread(super::unread::of_command(PaletteCommand::StashSave)) {
            return;
        }
        let run = GitAutostashRun::stash("Stash", true, |root| {
            ctrlgit_core::ops::stash_push(root, None, false, Some(MESSAGE))
                .map(|()| "Stash completed".to_string())
                .map_err(|e| failed("Stash failed", e))
        })
        .same_as_alike();
        let root = self.repo_root.clone();
        self.ask_git_autostash_then(&root, run, |app| {
            app.run_git_action_async("Stash", |root| {
                ctrlgit_core::ops::stash_push(&root, None, false, Some(MESSAGE))
                    .map_err(|error| error.to_string())
            })
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ctrlgit_core::ops::WorkingTreePreview;

    #[test]
    fn the_question_names_what_goes_and_where() {
        let preview = WorkingTreePreview {
            lost: vec!["x/keep.log".into()],
            to_trash: vec!["x".into()],
            aside: vec!["x/".into()],
            ..WorkingTreePreview::default()
        };
        let pull = GitAutostashRun::new("Pull", "pull", "Nothing was pulled", true, |_| {
            Ok(String::new())
        });
        let text = git_autostash_question(&pull, &preview);
        assert!(
            text.starts_with("Before the pull, git's autostash saves your changes"),
            "{text}"
        );
        assert!(text.contains("(1 file):\n  x/keep.log\n"), "{text}");
        assert!(text.contains("It goes to the "), "{text}");
        assert!(text.contains("puts your changes back."), "{text}");
        assert!(text.ends_with("and pull again."), "{text}");

        let preview = WorkingTreePreview {
            lost: (0..10).map(|i| format!("x/f{i}")).collect(),
            ..WorkingTreePreview::default()
        };
        let rebase = GitAutostashRun {
            what: "rebase",
            ..pull.clone()
        };
        let text = git_autostash_question(&rebase, &preview);
        assert!(text.starts_with("Before the rebase,"), "{text}");
        assert!(text.contains("(10 files)"), "{text}");
        assert!(text.contains("  and 2 more\n"), "{text}");
        assert!(text.contains("They would be lost for good"), "{text}");

        // An action git autostashes by its configuration names the setting (I2 of the release
        // review of 2026-12-07); a checkout is said as a verb at the end.
        let one = WorkingTreePreview {
            lost: vec!["x/keep.log".into()],
            ..WorkingTreePreview::default()
        };
        let merge = GitAutostashRun::when(
            Autostashes::Merge {
                target: "feature".into(),
                into: None,
                fast_forward_only: false,
            },
            "Merging 'feature'",
            "merge",
            "Nothing was merged",
            false,
            |_| Ok(String::new()),
        );
        let text = git_autostash_question(&merge, &one);
        assert!(
            text.starts_with(
                "Before the merge, git's autostash (merge.autoStash is on in the git \
                 configuration) saves your changes"
            ) && text.ends_with("and merge again."),
            "{text}"
        );
        let checkout = GitAutostashRun::when(
            Autostashes::Setting(ctrlgit_core::ops::AutostashSetting::Rebase),
            "Checking out",
            "checkout",
            "Nothing was checked out",
            false,
            |_| Ok(String::new()),
        );
        let text = git_autostash_question(&checkout, &one);
        assert!(
            text.starts_with("Before the checkout, git's autostash (rebase.autoStash is on")
                && text.ends_with("and check out again."),
            "{text}"
        );
        let by_the_branch = GitAutostashRun {
            said: Some("branch.main.mergeOptions".into()),
            ..merge.clone()
        };
        let text = git_autostash_question(&by_the_branch, &one);
        assert!(
            text.starts_with(
                "Before the merge, git's autostash (--autostash is in branch.main.mergeOptions \
                 of the git configuration) saves your changes"
            ),
            "{text}"
        );
        // The release review of 0.31, minor 6: in the app's font, in quotes too, `--autostash`
        // looked like a dash and a word. The option and the key in the monospace font, the rest
        // of the text as it was.
        let job = git_autostash_question_job(
            &by_the_branch,
            &one,
            &egui::Style::default(),
            egui::Color32::GRAY,
        );
        assert_eq!(job.text, text);
        let monospace: Vec<&str> = job
            .sections
            .iter()
            .filter(|section| section.format.font_id.family == egui::FontFamily::Monospace)
            .map(|section| &job.text[section.byte_range.start.0..section.byte_range.end.0])
            .collect();
        assert_eq!(monospace, ["--autostash", "branch.main.mergeOptions"]);
        assert!(
            job.sections
                .iter()
                .filter(|section| section.format.font_id.family != egui::FontFamily::Monospace)
                .all(
                    |section| !job.text[section.byte_range.start.0..section.byte_range.end.0]
                        .contains("--")
                ),
            "{:?}",
            job.sections
        );
        // Minor 17: the checkout of a remote branch autostashes in the fast-forward after it.
        let remote_checkout = GitAutostashRun::when(
            Autostashes::Checkout {
                target: "refs/remotes/origin/feature".into(),
            },
            "Checking out 'origin/feature'",
            "checkout",
            "Nothing was checked out",
            false,
            |_| Ok(String::new()),
        );
        let text = git_autostash_question(&remote_checkout, &one);
        assert!(
            text.starts_with(
                "After the checkout, before 'feature' is fast-forwarded to 'origin/feature', \
                 git's autostash (merge.autoStash is on in the git configuration) saves"
            ) && text.ends_with("and check out again."),
            "{text}"
        );
        // A pull without --autostash names what the git configuration turned on, read on the
        // thread (the counter-review of the fixes of 0.30.1).
        let configured_pull = GitAutostashRun {
            said: Some("pull.autoStash".into()),
            ..GitAutostashRun::pull(
                "Pull",
                ctrlgit_core::ops::PullMode::Merge,
                ctrlgit_core::ops::PullOptions::default(),
                true,
                |_| Ok(String::new()),
            )
        };
        let text = git_autostash_question(&configured_pull, &one);
        assert!(
            text.starts_with(
                "Before the pull, git's autostash (pull.autoStash is on in the git \
                 configuration) saves"
            ),
            "{text}"
        );
        assert!(
            !git_autostash_question(&pull, &one).contains("is on in the git configuration"),
            "a pull asked with --autostash names no setting"
        );

        let refused =
            WorkingTreePreview::refused("Nothing was pulled: 'x/' holds a Git repository");
        assert_eq!(
            git_autostash_question(&pull, &refused),
            "Nothing was pulled: 'x/' holds a Git repository"
        );

        let stash = GitAutostashRun::stash("Stash", true, |_| Ok(String::new()));
        assert_eq!(stash.nothing_done, "Nothing was stashed");
        let preview = WorkingTreePreview {
            lost: vec!["a.txt".into()],
            to_trash: vec!["a.txt".into()],
            ..WorkingTreePreview::default()
        };
        let text = git_autostash_question(&stash, &preview);
        assert!(
            text.starts_with("The stash saves your changes, then resets"),
            "{text}"
        );
        assert!(text.contains(": ignored files where"), "{text}");
        assert!(text.contains("first; then the stash runs."), "{text}");
        assert!(text.ends_with("and stash again."), "{text}");
    }

    /// A file whose name git refuses is lost whatever the bin's setting, and the question says so
    /// (WINDOWS-W1 of the search for lost work).
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn stash_save__the_question_says_the_bin_takes_no_file_git_refuses_by_name() {
        let stash = GitAutostashRun::stash("Stash", true, |_| Ok(String::new()));
        let mut preview = WorkingTreePreview {
            lost: vec!["git~1".into()],
            ..WorkingTreePreview::default()
        };
        let text = git_autostash_question(&stash, &preview);
        assert!(text.contains("as 'git~1'"), "{text}");
        assert!(
            text.contains("It would be lost for good, whatever the"),
            "{text}"
        );
        preview.lost.push("x/keep.log".into());
        preview.to_trash.push("x".into());
        let text = git_autostash_question(&stash, &preview);
        assert!(
            text.contains("Those with a name git refuses would be lost for good; the others go"),
            "{text}"
        );
    }

    #[test]
    fn the_list_of_changes_says_what_to_read() {
        let file = |status: &str, path: &str, old: Option<&str>| FileChange {
            status: status.into(),
            path: path.into(),
            old_path: old.map(str::to_string),
        };
        let mut repo = RepoState::default();
        repo.working.unstaged = vec![file("M", "a", None), file("?", "b", None)];
        assert_eq!(in_the_way_read(Some(&repo)), InTheWayRead::Nothing);
        repo.working.unstaged.push(file("D", "x", None));
        repo.working.staged = vec![file("R", "new", Some("old"))];
        assert_eq!(
            in_the_way_read(Some(&repo)),
            InTheWayRead::Listed(vec![("old".into(), false), ("x".into(), false)])
        );
        repo.working.unstaged.push(file("T", "link", None));
        assert_eq!(in_the_way_read(Some(&repo)), InTheWayRead::WithGit);
        assert_eq!(in_the_way_read(None), InTheWayRead::WithGit);

        // `git rm --cached sub`: a staged deletion and the repository as an untracked folder,
        // which git's reset keeps: read with git, which knows it was a gitlink.
        let mut repo = RepoState::default();
        repo.working.staged = vec![file("D", "sub", None)];
        repo.working.unstaged = vec![file("?", "sub/", None)];
        repo.working.nested_repositories = vec!["sub/".into()];
        assert_eq!(in_the_way_read(Some(&repo)), InTheWayRead::WithGit);
    }

    #[test]
    fn a_stash_with_nothing_to_save_is_known_from_the_list() {
        let file = |status: &str, path: &str| FileChange {
            status: status.into(),
            path: path.into(),
            old_path: None,
        };
        let mut repo = RepoState::default();
        assert!(!the_stash_saves_something(&repo, true));
        repo.working.unstaged = vec![file("?", "new.txt")];
        assert!(the_stash_saves_something(&repo, true));
        assert!(!the_stash_saves_something(&repo, false));
        repo.working.unstaged.push(file("M", "sub"));
        repo.working.work_inside_submodules = vec!["sub".into()];
        assert!(!the_stash_saves_something(&repo, false));
        repo.working.unstaged.push(file("D", "a.txt"));
        assert!(the_stash_saves_something(&repo, false));
        let mut repo = RepoState::default();
        repo.working.staged = vec![file("A", "b.txt")];
        assert!(the_stash_saves_something(&repo, false));
    }

    #[test]
    fn the_bin_note_names_what_the_bin_took() {
        assert_eq!(in_the_bin_note(&[]), "");
        let bin = ctrlgit_core::trash::bin_name();
        assert_eq!(
            in_the_bin_note(&["x/".into(), "d".into()]),
            format!("; 'x/', 'd' are in the {bin}")
        );
    }

    /// The note after the message's last word, a period there or not, as after the error's
    /// (the release review of 0.30.1, minor 1: "…force push.; 'x/' is in the Trash").
    #[test]
    fn the_bin_note_follows_the_last_word_of_the_message() {
        let note = "; 'x/' is in the Trash";
        assert_eq!(
            with_the_bin_note(
                Ok("Rebased onto 'old'. The remote branch may need a force push.".into()),
                note
            ),
            Ok(
                "Rebased onto 'old'. The remote branch may need a force push; 'x/' is in the \
                Trash"
                    .to_string()
            )
        );
        assert_eq!(
            with_the_bin_note(Ok("Pull (merge) completed".into()), note),
            Ok("Pull (merge) completed; 'x/' is in the Trash".to_string())
        );
        assert_eq!(
            with_the_bin_note(Err("Rebase failed: conflicts.".into()), note),
            Err("Rebase failed: conflicts; 'x/' is in the Trash".to_string())
        );
        // Nothing in the bin: the message as the action said it.
        assert_eq!(
            with_the_bin_note(Ok("Rebased onto 'old'.".into()), ""),
            Ok("Rebased onto 'old'.".to_string())
        );
        assert_eq!(
            with_the_bin_note(Err("Merge failed.".into()), ""),
            Err("Merge failed.".to_string())
        );
    }
}
