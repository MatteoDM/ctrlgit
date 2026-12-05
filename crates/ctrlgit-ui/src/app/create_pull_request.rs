//! The app's side of the *Create Pull Request* window (`modals/create_pull_request.rs`): opening
//! it from what the repository state already holds, the reads it needs on a thread (the
//! proposal, the account and what is known of it, the remote a new branch is pushed to), the
//! push of *Publish and Create* through the repository's own push path, and the request to the
//! service on a thread of its own. Nothing here touches the network, git or the disk on the UI
//! thread.

use super::*;
use crate::modals::create_pull_request::{
    BaseChoice, CreatePrAction, CreatePrPhase, CreatePrReading, CreatePullRequestWindow, HeadBranch,
};
use ctrlgit_core::forge::{
    BranchPublication, ForgeRemoteInfo, NewPullRequest, PublishState, PullRequestAccess,
};

/// The label of the push *Publish and Create* runs: its answer goes back to the window.
pub(super) const PUBLISH_FOR_PULL_REQUEST: &str = "Publish branch";

/// Why nothing of the pull requests runs: Settings turned them off.
pub(crate) const PULL_REQUESTS_OFF: &str =
    "Pull requests are off: turn them on in Settings → Cloud & Forge Integrations";

/// The repository on a hosting service a remote is, from its URLs (in memory: no file read).
fn forge_of(detail: &ctrlgit_core::types::RemoteDetail) -> Option<ForgeRemoteInfo> {
    [&detail.fetch_url, &detail.push_url]
        .into_iter()
        .flatten()
        .find_map(|url| ctrlgit_core::forge::parse_forge_url(url))
        .map(|(provider, host, project_path)| ForgeRemoteInfo {
            provider,
            host,
            project_path,
            remote_name: detail.name.clone(),
        })
}

impl CtrlGitApp {
    /// Opens the window for a pull request of `head` (a local branch, or a remote branch such as
    /// `origin/feature`), into `base` when given (a remote branch, or a local branch whose
    /// remote one is meant), else into the usual target.
    pub(super) fn open_create_pull_request(&mut self, head: &str, base: Option<&str>) {
        if !self.config.pull_requests_enabled {
            self.set_status(PULL_REQUESTS_OFF);
            return;
        }
        let Some(repo) = &self.repo_state else {
            return;
        };
        let head = head.trim();
        let local = repo.branches.iter().find(|b| b.name == head);
        let head_branch = match local {
            Some(branch) => {
                let mut publication = BranchPublication::of(branch);
                let (remote, name) = match &branch.upstream {
                    // A branch made from `origin/main` tracks it: its pull request is not
                    // `main` itself, and pushing there would put the commits on the main line
                    // without a review (git refuses that push by default). It is published
                    // under its own name, as a branch without an upstream.
                    Some(upstream)
                        if upstream.branch != branch.name && is_main_line(&upstream.branch) =>
                    {
                        publication = BranchPublication {
                            state: PublishState::NotPublished,
                            remote: String::new(),
                            remote_branch: String::new(),
                        };
                        (String::new(), branch.name.clone())
                    }
                    Some(upstream) => (upstream.remote.clone(), upstream.branch.clone()),
                    // The remote `git push` picks is read with the proposal.
                    None => (String::new(), branch.name.clone()),
                };
                HeadBranch {
                    local: Some(branch.name.clone()),
                    remote,
                    branch: name,
                    publication: Some(publication),
                }
            }
            None => match ctrlgit_core::ops::split_remote_branch(&repo.remotes, head) {
                Some((remote, branch)) => HeadBranch {
                    local: None,
                    remote,
                    branch,
                    publication: None,
                },
                None => {
                    self.set_status(format!("There is no branch '{head}' to propose"));
                    return;
                }
            },
        };

        // Every branch of every remote on a hosting service; the usual target first.
        let forges: Vec<ForgeRemoteInfo> =
            repo.remote_details.iter().filter_map(forge_of).collect();
        let mut bases: Vec<BaseChoice> = repo
            .remote_branches
            .iter()
            .filter_map(|r| ctrlgit_core::ops::split_remote_branch(&repo.remotes, &r.name))
            .filter(|(remote, branch)| {
                branch != "HEAD"
                    && !(*remote == head_branch.remote && *branch == head_branch.branch)
            })
            .filter_map(|(remote, branch)| {
                let info = forges.iter().find(|f| f.remote_name == remote)?.clone();
                Some(BaseChoice {
                    remote,
                    branch,
                    info,
                })
            })
            .collect();
        let remote_rank = |remote: &str| {
            if remote == "upstream" {
                0
            } else if remote == head_branch.remote {
                1
            } else if remote == "origin" {
                2
            } else {
                3
            }
        };
        let branch_rank = |branch: &str| match branch {
            "main" | "master" => 0,
            "develop" | "dev" => 1,
            _ => 2,
        };
        bases.sort_by(|a, b| {
            (
                remote_rank(&a.remote),
                branch_rank(&a.branch),
                a.label().to_lowercase(),
            )
                .cmp(&(
                    remote_rank(&b.remote),
                    branch_rank(&b.branch),
                    b.label().to_lowercase(),
                ))
        });
        let chosen = base.map(str::trim).and_then(|base| {
            let named = |label: &str| bases.iter().position(|b| b.label() == label);
            named(base).or_else(|| {
                // A local branch: its remote branch, else one of that name.
                let upstream = repo
                    .branches
                    .iter()
                    .find(|b| b.name == base)
                    .and_then(|b| b.upstream.as_ref())
                    .map(|u| format!("{}/{}", u.remote, u.branch));
                upstream
                    .and_then(|label| named(&label))
                    .or_else(|| bases.iter().position(|b| b.branch == base))
            })
        });
        let chosen = chosen.or(if bases.is_empty() { None } else { Some(0) });
        let mut window =
            CreatePullRequestWindow::new(self.repo_root.clone(), head_branch, bases, chosen);
        if let Some(kept) = self
            .create_pr_kept
            .take_if(|kept| kept.root == self.repo_root && kept.head == window.head.label())
        {
            window.title = kept.title;
            window.body = kept.body;
            window.draft = kept.draft;
            window.edited = true;
        }
        self.update_create_pr_fork(&mut window);
        self.create_pr = Some(window);
        self.read_for_create_pr();
    }

    /// The head's repository when it is a fork of the base's, from the remotes in memory.
    fn update_create_pr_fork(&self, window: &mut CreatePullRequestWindow) {
        let head_info = self.repo_state.as_ref().and_then(|repo| {
            repo.remote_details
                .iter()
                .find(|d| d.name == window.head.remote)
                .and_then(forge_of)
        });
        window.head_repo = window.head_repo_for(head_info.as_ref());
    }

    /// Reads, on a thread, what the window needs for the base chosen: the account and what is
    /// known of it, the proposed title and description, the remote of a branch to publish.
    fn read_for_create_pr(&mut self) {
        let Some(window) = self.create_pr.as_mut() else {
            return;
        };
        // Numbered across every window of the session: a window closed while it was reading
        // must not have its answer taken by the next one, whose first reading would otherwise
        // have the same number.
        static NEXT_READING: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        window.epoch = NEXT_READING.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        window.problem = None;
        window.access = None;
        let Some(base) = window.chosen_base().cloned() else {
            window.reading = false;
            return;
        };
        window.reading = true;
        let epoch = window.epoch;
        let head = window.head.clone();
        let head_rev = match &head.local {
            Some(local) => format!("refs/heads/{local}"),
            None => format!("refs/remotes/{}/{}", head.remote, head.branch),
        };
        let base_rev = format!("refs/remotes/{}/{}", base.remote, base.branch);
        self.read_then(
            "pull request proposal",
            move |root| {
                let access = PullRequestAccess::for_remote(&base.info);
                let problem = ctrlgit_core::forge::known_problem(&access);
                let proposal = ctrlgit_core::forge::propose_pull_request(
                    root,
                    base.info.provider,
                    &base_rev,
                    &head_rev,
                    &base.branch,
                    &head.branch,
                )
                .map_err(|e| e.to_string());
                let push_remote = match &head.local {
                    Some(local) if head.remote.is_empty() => {
                        ctrlgit_core::ops::push_remote(root, Some(local)).ok()
                    }
                    _ => None,
                };
                CreatePrReading {
                    epoch,
                    access,
                    problem,
                    proposal,
                    push_remote,
                }
            },
            |app, reading| {
                let Some(mut window) = app.create_pr.take() else {
                    return;
                };
                window.set_reading(reading);
                app.update_create_pr_fork(&mut window);
                app.create_pr = Some(window);
            },
        );
    }

    /// Draws the window when open, takes the answer of its request, and runs what it asks.
    pub(super) fn render_create_pr_window(&mut self, ctx: &egui::Context) {
        let Some(window) = self.create_pr.as_mut() else {
            return;
        };
        if window.root != self.repo_root {
            window
                .cancel
                .store(true, std::sync::atomic::Ordering::Relaxed);
            self.close_create_pr_keeping_text();
            return;
        }
        if let Some(answer) = window.answer.as_ref().and_then(|rx| rx.try_recv().ok()) {
            window.answer = None;
            match answer {
                Ok(created) => {
                    let sign = if window.provider() == ctrlgit_core::ForgeProvider::GitLab {
                        "!"
                    } else {
                        "#"
                    };
                    let status = if created.already_open {
                        format!(
                            "{} {sign}{} was already open for these branches",
                            window.item_name(),
                            created.number
                        )
                    } else {
                        format!(
                            "Created {} {sign}{}",
                            window.item_name().to_lowercase(),
                            created.number
                        )
                    };
                    window.phase = CreatePrPhase::Done(created);
                    self.set_status(status);
                    // The sidebar's list shows it, if the list was read.
                    if self.sidebar_state.pull_requests_loaded {
                        self.load_pull_requests_async();
                    } else {
                        self.auto_load_pull_requests();
                    }
                }
                Err(error) => {
                    window.phase = CreatePrPhase::Editing;
                    if matches!(
                        error,
                        ctrlgit_core::forge::CreatePullRequestError::NeedsAccount(_)
                            | ctrlgit_core::forge::CreatePullRequestError::NoPermission(_)
                    ) {
                        window.problem = Some(error.clone());
                    }
                    window.error = Some(error.message().to_string());
                }
            }
        }
        let Some(window) = self.create_pr.as_mut() else {
            return;
        };
        let (action, close) = window.render(ctx);
        if close {
            if let Some(window) = self.create_pr.as_ref() {
                window
                    .cancel
                    .store(true, std::sync::atomic::Ordering::Relaxed);
            }
            self.close_create_pr_keeping_text();
        }
        match action {
            None => {}
            Some(CreatePrAction::BaseChanged) => {
                if let Some(mut window) = self.create_pr.take() {
                    window.error = None;
                    window.commits = None;
                    self.update_create_pr_fork(&mut window);
                    self.create_pr = Some(window);
                }
                self.read_for_create_pr();
            }
            Some(CreatePrAction::Create) => self.create_pull_request_now(),
            Some(CreatePrAction::OpenOnWeb) => {
                if let Some(window) = &self.create_pr
                    && let Some(url) = window.web_url()
                {
                    self.set_status(format!(
                        "Opened the browser to create a {}: {}",
                        window.item_name().to_lowercase(),
                        window.head.label()
                    ));
                    let shown = url.clone();
                    crate::external::open(&self.repaint, url, move |e| {
                        format!("Could not open the browser for {shown}: {e}")
                    });
                }
            }
            Some(CreatePrAction::OpenUrl(url)) => {
                let shown = url.clone();
                crate::external::open(&self.repaint, url, move |e| {
                    format!("Could not open the browser for {shown}: {e}")
                });
            }
            Some(CreatePrAction::OpenAccounts) => {
                self.close_create_pr_keeping_text();
                self.open_settings_page(crate::settings::SettingsCategory::Integrations);
            }
            Some(CreatePrAction::Cancel) => {
                let publishing = self
                    .create_pr
                    .as_ref()
                    .is_some_and(|w| w.phase == CreatePrPhase::Publishing);
                if publishing {
                    self.cancel_repo_work();
                } else if let Some(window) = &self.create_pr {
                    window
                        .cancel
                        .store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
        }
    }

    /// *Create* (or *Publish and Create*): pushes the head first when the server lacks it or its
    /// commits, through the repository's push, then asks the service.
    fn create_pull_request_now(&mut self) {
        let Some(window) = self.create_pr.as_ref() else {
            return;
        };
        if window.blocker().is_some() {
            return;
        }
        let Some((local, remote, branch, set_upstream)) = window.head.push() else {
            self.send_pull_request_request();
            return;
        };
        if self.git_action_running() {
            if let Some(window) = self.create_pr.as_mut() {
                window.error = Some(
                    "Another Git operation is running in this repository: wait for it, then try again"
                        .to_string(),
                );
            }
            return;
        }
        if let Some(window) = self.create_pr.as_mut() {
            window.error = None;
            window.phase = CreatePrPhase::Publishing;
        }
        self.start_push(
            PushRequest::PullRequestHead {
                local,
                remote,
                target: branch,
                set_upstream,
            },
            SubmodulesFirst::Check,
        );
    }

    /// What the push of *Publish and Create* ended with: on success the request goes; a failure
    /// or a cancel is said in the window, which stays open.
    pub(super) fn create_pr_published(&mut self, result: &Result<(), String>) {
        let Some(window) = self.create_pr.as_mut() else {
            return;
        };
        if window.phase != CreatePrPhase::Publishing {
            return;
        }
        match result {
            Ok(()) => {
                if let Some(publication) = window.head.publication.as_mut() {
                    publication.state = PublishState::Published { behind: 0 };
                    publication.remote = window.head.remote.clone();
                    publication.remote_branch = window.head.branch.clone();
                }
                self.send_pull_request_request();
            }
            Err(error) => {
                window.phase = CreatePrPhase::Editing;
                window.error = Some(if ctrlgit_core::git::exec::is_cancelled(error) {
                    "The push was cancelled: nothing was created".to_string()
                } else if super::submodule_push::is_question(error) {
                    format!(
                        "{}. Push the submodule first (Push on the branch, from its menu or the toolbar, offers to), then create the pull request.",
                        super::submodule_push::readable(error)
                    )
                } else if ctrlgit_core::ops::is_submodule_push_failure(error) {
                    format!("The push failed, so nothing was created: {error}")
                } else if is_push_rejection(error) {
                    format!(
                        "The server refused the push of '{}': it has commits this branch lacks. Pull them, then try again.",
                        window.head.label()
                    )
                } else {
                    format!("The push failed, so nothing was created: {error}")
                });
            }
        }
    }

    /// Asks the service on a thread; the answer comes back to the window.
    fn send_pull_request_request(&mut self) {
        let Some(window) = self.create_pr.as_mut() else {
            return;
        };
        let (Some(access), Some(base)) = (window.access.clone(), window.chosen_base().cloned())
        else {
            return;
        };
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        window.cancel = cancel.clone();
        let access =
            PullRequestAccess::new(access.api.with_cancel(cancel), access.credential_manager);
        let request = NewPullRequest {
            title: window.title.trim().to_string(),
            body: window.body.clone(),
            head: window.head.branch.clone(),
            base: base.branch.clone(),
            draft: window.draft,
            head_repo: window.head_repo.clone(),
        };
        let (tx, rx) = crossbeam_channel::bounded(1);
        window.answer = Some(rx);
        window.phase = CreatePrPhase::Creating;
        window.error = None;
        let repaint = self.repaint.clone();
        let spawned = std::thread::Builder::new()
            .name("ctrlgit-create-pull-request".into())
            .spawn(move || {
                let result =
                    ctrlgit_core::forge::create_pull_request(&access, &base.info, &request);
                let _ = tx.send(result);
                repaint.request_repaint();
            });
        if let Err(error) = spawned {
            window.answer = None;
            window.phase = CreatePrPhase::Editing;
            window.error = Some(format!("Could not start the request: {error}"));
        }
    }
}

/// A branch a pull request goes into rather than comes from: the main line of a project.
fn is_main_line(branch: &str) -> bool {
    matches!(
        branch,
        "main" | "master" | "develop" | "development" | "dev" | "trunk"
    ) || branch.starts_with("release/")
}

/// What was typed in a *Create Pull Request* window, kept when it closed without creating.
#[derive(Debug, Clone)]
pub(crate) struct KeptPullRequestText {
    pub root: String,
    /// The head branch, as the window names it.
    pub head: String,
    pub title: String,
    pub body: String,
    pub draft: bool,
}

impl CtrlGitApp {
    /// Pull requests turned off while the *Create Pull Request* window is open: it closes, as
    /// the *Pull Requests* dialog does, so that *Create* sends nothing (Matteo's choice of
    /// 2026-11-26). What was typed is kept, as when it is closed; a request already on its way
    /// is stopped where it can be, and said otherwise. Returns the sentence to say, `None` when
    /// it was not open or had done its work.
    pub(super) fn close_create_pr_turned_off(&mut self) -> Option<String> {
        let window = self.create_pr.as_ref()?;
        window
            .cancel
            .store(true, std::sync::atomic::Ordering::Relaxed);
        let title = format!("Create {}", window.item_name());
        let item = window.item_name().to_lowercase();
        let kept = if window.edited {
            " (what was typed in it is kept for when they are on again)"
        } else {
            ""
        };
        let said = match &window.phase {
            CreatePrPhase::Done(_) => None,
            CreatePrPhase::Creating => Some(format!(
                "{title} was closed while its request was on its way: the server may still \
                 create the {item}, so look for it there{kept}."
            )),
            CreatePrPhase::Publishing => Some(format!(
                "{title} was closed: the push of '{}' goes on, but no {item} will be \
                 created{kept}.",
                window.head.label()
            )),
            CreatePrPhase::Editing => {
                Some(format!("{title} was closed: nothing was created{kept}."))
            }
        };
        self.close_create_pr_keeping_text();
        said
    }

    /// Closes the *Create Pull Request* window; what was typed in it (and not yet sent) is
    /// kept for the next time it opens for the same branch.
    pub(super) fn close_create_pr_keeping_text(&mut self) {
        if let Some(window) = self.create_pr.take() {
            keep_text(window, &mut self.create_pr_kept);
        }
    }
}

/// Keeps in `kept` what was typed in `window`, closed before it created anything.
pub(super) fn keep_text(window: CreatePullRequestWindow, kept: &mut Option<KeptPullRequestText>) {
    if window.edited && !matches!(window.phase, CreatePrPhase::Done(_)) {
        *kept = Some(KeptPullRequestText {
            root: window.root.clone(),
            head: window.head.label(),
            title: window.title,
            body: window.body,
            draft: window.draft,
        });
    }
}
