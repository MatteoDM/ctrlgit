//! A commit on its service: its page opened in the browser or its address copied (GitKraken,
//! Fork, GitLens), from the graph's menu, the commit's card and the palette; and the links of
//! the commit messages (`#123`, `!45`, Jira keys) opened from the card.

use super::*;

impl CtrlGitApp {
    /// The address of commit `hash`'s page on the repository's service, or why there is none.
    /// From the remotes and the servers of the accounts of Settings: in memory, no process.
    pub(crate) fn commit_web_url(&self, hash: &str) -> Result<String, String> {
        let repo = self
            .repo_state
            .as_ref()
            .ok_or_else(|| "Open a repository first".to_string())?;
        let info = ctrlgit_core::forge::forge_remote_from_remotes(&repo.remote_details)
            .ok_or_else(|| {
                "No remote on GitHub, GitLab, Bitbucket or Azure DevOps: add the server's account in Settings → Cloud & Forge Integrations".to_string()
            })?;
        ctrlgit_core::autolinks::commit_url(&info, hash)
            .ok_or_else(|| format!("{} has no page for commits", info.provider.name()))
    }

    /// *Open Commit on GitHub* (or the repository's service).
    pub(crate) fn open_commit_on_service(&mut self, hash: &str) {
        match self.commit_web_url(hash) {
            Ok(url) => self.open_web_link(url),
            Err(reason) => self.set_status(reason),
        }
    }

    /// *Copy Commit Link*.
    pub(crate) fn copy_commit_link(&mut self, ctx: &egui::Context, hash: &str) {
        match self.commit_web_url(hash) {
            Ok(url) => {
                ctx.copy_text(url.clone());
                self.set_status(format!("Copied {url}"));
            }
            Err(reason) => self.set_status(reason),
        }
    }

    /// Opens `url` in the browser, if it is a web address.
    pub(crate) fn open_web_link(&mut self, url: String) {
        if !ctrlgit_core::forge::is_web_url(&url) {
            self.set_status(format!("Not opened: '{url}' is not a web address"));
            return;
        }
        let shown = url.clone();
        crate::external::open(&self.repaint, url, move |e| {
            format!("Could not open the browser for {shown}: {e}")
        });
    }

    /// The commit the palette's *Open Commit on Service* and *Copy Commit Link* act on: the one
    /// selected in the graph, else HEAD.
    pub(crate) fn commit_for_links(&self) -> Option<String> {
        let selected = self
            .selected_hashes
            .iter()
            .find(|hash| hash.as_str() != "WORKTREE" && self.selected_hashes.len() == 1)
            .cloned();
        selected.or_else(|| self.repo_state.as_ref()?.head.clone())
    }
}
