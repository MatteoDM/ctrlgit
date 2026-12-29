//! *Run the Commands of This Rebase?*: a *Continue* or a *Skip* that the core refused because the
//! steps left run commands nobody typed in CtrlGit (`ops::commands_ahead`, decision D33). The job says
//! which ones, the question shows them all, and its answer does the same action again, the commands
//! allowed.

use super::*;
use ctrlgit_core::AppError;
use ctrlgit_core::ops::{CommandsAhead, WorkingTreePreview};

/// The action to do again once its commands are allowed.
#[derive(Debug, Clone)]
pub enum GoOn {
    Continue {
        operation: String,
        message: Option<String>,
        skip_hooks: bool,
    },
    Skip {
        operation: String,
        what: String,
        label: String,
        shown: Box<WorkingTreePreview>,
    },
}

/// The commands to ask about, by repository, left by the jobs that were refused.
pub(crate) type CommandsToAsk =
    std::sync::Arc<std::sync::Mutex<HashMap<String, (CommandsAhead, GoOn)>>>;

/// Lets the commands the user `allowed` run, then goes on in `root` with `go_on`; refused for
/// commands nobody allowed, they are left in `to_ask`, with what to do `again`.
pub(super) fn asking<T>(
    root: &str,
    to_ask: &CommandsToAsk,
    again: GoOn,
    allowed: Option<&CommandsAhead>,
    go_on: impl FnOnce() -> Result<T, AppError>,
) -> Result<T, AppError> {
    let gone_on = match allowed {
        Some(allowed) => ctrlgit_core::ops::let_commands_run(root, allowed).and_then(|()| go_on()),
        None => go_on(),
    };
    if let Err(AppError::RunsCommands(ahead)) = &gone_on {
        to_ask
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(root.to_string(), ((**ahead).clone(), again));
    }
    gone_on
}

/// The question's first sentence.
pub(super) fn question(ahead: &CommandsAhead) -> String {
    format!(
        "The steps left of this {} run {}, not typed in CtrlGit:",
        ahead.kind(),
        match ahead.commands.len() {
            1 => "this command".to_string(),
            count => format!("these {count} commands"),
        }
    )
}

/// Each command on a line of its own and never cut, what draws as nothing shown as its escape.
pub(super) fn lines(ahead: &CommandsAhead) -> impl Iterator<Item = String> + '_ {
    ahead.commands.iter().map(|command| {
        format!(
            "{}   {}",
            prompt_modal::one_line(&command.source),
            prompt_modal::one_line(&command.command)
        )
    })
}

impl CtrlGitApp {
    /// Asks about the commands a job of `root` that just ended was refused for, if it was: whether it
    /// did. Called as each job ends: in a repository no longer shown nothing opens, the job's error is
    /// said, and the next *Continue* there asks.
    pub(super) fn ask_about_commands(&mut self, root: &str) -> bool {
        let asked = (self.commands_to_ask.lock())
            .unwrap_or_else(|e| e.into_inner())
            .remove(root);
        let Some((ahead, again)) = asked.filter(|_| root == self.repo_root) else {
            return false;
        };
        // The message typed in the panel is still the stopped step's: *Cancel* leaves it there.
        if let GoOn::Continue {
            operation,
            message: Some(message),
            ..
        } = &again
            && let Some(repo) = &self.repo_state
        {
            let key = crate::inspector::operation_panel::operation_message_key(repo, operation);
            let state = &mut self.inspector_state;
            (state.operation_summary, state.operation_description) =
                crate::inspector::panel_kit::split_message(message);
            state.operation_message_key = Some(key);
        }
        self.offer_modal(
            root.to_string(),
            PromptModal::RunCommandsAhead {
                ahead: Box::new(ahead),
                again,
            },
        );
        true
    }

    /// The commands `allowed` run: what was refused is done again in `root`.
    pub(super) fn go_on_with_commands(&mut self, root: &str, allowed: CommandsAhead, again: GoOn) {
        match again {
            GoOn::Continue {
                operation,
                message,
                skip_hooks,
            } => self.continue_operation_in(root, operation, message, skip_hooks, Some(allowed)),
            GoOn::Skip {
                operation,
                what,
                label,
                shown,
            } => self.skip_commit_in(root, operation, what, &label, *shown, Some(allowed)),
        }
    }
}
