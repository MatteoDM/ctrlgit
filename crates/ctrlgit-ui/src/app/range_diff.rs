//! *Range-Diff* (`git range-diff`): two versions of a branch compared commit by commit, opened
//! from a branch's menu (its previous version, its upstream) or the palette.

use super::*;
use crate::modals::range_diff::{RangeDiffAction, RangeDiffWindow};

/// The window, the repository it is for and the comparison it waits for.
pub(crate) struct RangeDiff {
    pub root: String,
    pub window: RangeDiffWindow,
    /// The comparison asked last: an older answer is dropped.
    request: u64,
}

impl CtrlGitApp {
    /// What two versions of a branch are compared since, when not chosen: the repository's main
    /// line (a local `main`, `master`, `trunk` or `develop`, else the same on a remote), so the
    /// commits a rebase went over are not counted as new. Empty when there is none, or the branch
    /// is that line itself: then since where the two versions part.
    pub(crate) fn range_diff_base(&self, branch: &str) -> String {
        let Some(repo) = self.repo_state.as_ref() else {
            return String::new();
        };
        let short = branch.rsplit('/').next().unwrap_or(branch);
        for name in ["main", "master", "trunk", "develop"] {
            if name == branch {
                continue;
            }
            if let Some(local) = repo.branches.iter().find(|b| b.name == name) {
                // A local main line behind its remote one (not pulled for a while) would count
                // the commits a rebase onto `origin/main` went over as new: the remote one is
                // the newer line.
                // A remote branch in full beside a local branch of its name (`origin/main`),
                // which git takes first; a local one is named by `ops::range_diff` as it runs.
                return match &local.upstream {
                    Some(upstream) if upstream.behind > 0 && !upstream.gone => {
                        let remote = format!("{}/{}", upstream.remote, upstream.branch);
                        crate::branch_menu::branch_revision(repo, &remote, true)
                    }
                    _ => name.to_string(),
                };
            }
        }
        for name in ["main", "master", "trunk", "develop"] {
            if name == short {
                continue;
            }
            if let Some(remote) = repo
                .remote_branches
                .iter()
                .find(|b| b.name.split_once('/').is_some_and(|(_, n)| n == name))
            {
                return crate::branch_menu::branch_revision(repo, &remote.name, true);
            }
        }
        String::new()
    }

    /// Opens *Range-Diff* on `old` and `new` (revisions) since `base`, and compares them.
    pub(crate) fn open_range_diff(&mut self, old: String, new: String, base: String) {
        let root = self.repo_root.clone();
        self.open_range_diff_in(&root, old, new, base);
    }

    /// [`Self::open_range_diff`] in the repository at `root`.
    pub(crate) fn open_range_diff_in(
        &mut self,
        root: &str,
        old: String,
        new: String,
        base: String,
    ) {
        self.range_diff = Some(RangeDiff {
            root: root.to_string(),
            window: RangeDiffWindow::new(old, new, base),
            request: 0,
        });
        self.compare_range_diff();
    }

    /// The branch checked out against its version before the last change of its tip
    /// (`<branch>@{1}`: before a rebase, an amend, a reset or a pull).
    pub(crate) fn open_range_diff_of_previous_version(&mut self, branch: &str) {
        let base = self.range_diff_base(branch);
        self.open_range_diff(format!("{branch}@{{1}}"), branch.to_string(), base);
    }

    /// Draws *Range-Diff* when it is open.
    pub(super) fn render_range_diff(&mut self, ctx: &egui::Context) {
        let Some(range) = self.range_diff.as_mut() else {
            return;
        };
        if range.root != self.repo_root {
            self.range_diff = None;
            return;
        }
        let (action, close) = range.window.render(ctx);
        if let Some(action) = action {
            self.range_diff_action(action);
        }
        if close {
            self.range_diff = None;
        }
    }

    pub(super) fn range_diff_action(&mut self, action: RangeDiffAction) {
        match action {
            RangeDiffAction::Compare => self.compare_range_diff(),
            // The window stays while the merge tool has picks not saved, which is said.
            RangeDiffAction::ShowCommit(hash) => {
                if !self.merge_picks_stay() {
                    self.range_diff = None;
                    self.show_in_graph(hash);
                }
            }
        }
    }

    /// Reads the comparison the window asks for, on a thread.
    fn compare_range_diff(&mut self) {
        let Some(range) = self.range_diff.as_mut() else {
            return;
        };
        // Numbered across every window of the session: one closed while it read must not have
        // its answer taken by the next, whose first request would have the same number.
        static NEXT_REQUEST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        range.request = NEXT_REQUEST.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        range.window.reading = true;
        let request = range.request;
        let old = range.window.old.trim().to_string();
        let new = range.window.new.trim().to_string();
        let base = range.window.base.trim().to_string();
        let root = range.root.clone();
        self.read_then_in(
            &root,
            "range-diff",
            move |root| {
                let base = (!base.is_empty()).then_some(base.as_str());
                ctrlgit_core::ops::range_diff(root, base, &old, &new).map_err(|e| {
                    // A branch nothing moved here yet has no `@{1}`: say so before git's words.
                    match old.strip_suffix("@{1}") {
                        Some(branch) => {
                            format!("'{branch}' has no earlier version in its reflog here ({e})")
                        }
                        None => e.to_string(),
                    }
                })
            },
            move |app, pairs| {
                if let Some(range) = app.range_diff.as_mut()
                    && range.request == request
                {
                    range.window.set_pairs(pairs);
                }
            },
        );
    }
}
