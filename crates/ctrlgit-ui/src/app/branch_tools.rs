//! Work on local branches reached from their menu and the palette alike: the upstream set,
//! changed or taken away without a push (Fork, Tower, GitKraken).

use super::*;

impl CtrlGitApp {
    /// The remote branches local branch `branch` can track: the one with its name first, then
    /// the others, its upstream now named as such. No `origin/HEAD`.
    pub(super) fn upstream_pick_items(&self, branch: &str) -> Vec<PickItem> {
        let Some(repo) = self.repo_state.as_ref() else {
            return Vec::new();
        };
        let upstream = repo
            .branches
            .iter()
            .find(|b| b.name == branch)
            .and_then(|b| b.upstream.as_ref())
            .map(|u| u.name.as_str());
        let mut items: Vec<PickItem> = repo
            .remote_branches
            .iter()
            .filter(|b| !b.name.ends_with("/HEAD"))
            .map(|b| PickItem {
                label: b.name.clone(),
                detail: if upstream == Some(b.name.as_str()) {
                    "upstream now".to_string()
                } else {
                    "remote".to_string()
                },
                value: b.name.clone(),
            })
            .collect();
        // Stable: the remotes keep their order among the branches named like this one.
        items.sort_by_key(|item| {
            ctrlgit_core::ops::local_name_of_remote_branch(&item.value) != branch
        });
        items
    }

    /// *Set Upstream…* of local branch `branch`: the remote branch is the palette's second
    /// step, answered in `handle_palette_pick`. What is missing is said instead.
    pub(crate) fn set_upstream_prompt(&mut self, branch: String) {
        let Some(repo) = self.repo_state.as_ref() else {
            return;
        };
        if repo.remotes.is_empty() {
            self.set_status("This repository has no remote: add one first (Remotes → Add Remote…)");
            return;
        }
        let items = self.upstream_pick_items(&branch);
        if items.is_empty() {
            self.set_status(format!(
                "No remote branch to track yet: push '{branch}' and set its upstream, or fetch"
            ));
            return;
        }
        let title = format!("Upstream of '{branch}' (nothing is pushed)");
        self.upstream_of = Some(branch);
        self.command_palette
            .open_pick(PickKind::SetUpstream, title, items);
    }

    /// The second step of *Set Upstream…* chose remote branch `upstream`.
    pub(super) fn set_upstream_to(&mut self, upstream: String) {
        let Some(branch) = self.upstream_of.take() else {
            return;
        };
        self.queue_local_job(
            &format!("Setting the upstream of '{branch}'"),
            None,
            move |root| {
                ctrlgit_core::ops::set_upstream(root, &branch, &upstream)
                    .map(|()| format!("'{branch}' now tracks '{upstream}'"))
                    .map_err(|e| format!("Could not set the upstream of '{branch}': {e}"))
            },
        );
    }

    /// *Unset Upstream* of local branch `branch`: both branches stay where they are.
    pub(super) fn unset_upstream_of(&mut self, branch: String) {
        let upstream = self
            .repo_state
            .as_ref()
            .and_then(|repo| repo.branches.iter().find(|b| b.name == branch))
            .and_then(|b| b.upstream.as_ref())
            .map(|u| u.name.clone());
        self.queue_local_job(
            &format!("Unsetting the upstream of '{branch}'"),
            None,
            move |root| {
                ctrlgit_core::ops::unset_upstream(root, &branch)
                    .map(|()| match upstream {
                        Some(upstream) => format!("'{branch}' no longer tracks '{upstream}'"),
                        None => format!("'{branch}' no longer tracks a remote branch"),
                    })
                    .map_err(|e| format!("Could not unset the upstream of '{branch}': {e}"))
            },
        );
    }
}
