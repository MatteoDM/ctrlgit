use thiserror::Error;

#[derive(Error, Debug)]
pub enum AppError {
    #[error("Git error: {0}")]
    GitError(String),

    #[error("I/O error: {0}")]
    IoError(#[from] std::io::Error),

    #[error("JSON serialization error: {0}")]
    SerdeError(#[from] serde_json::Error),

    #[error("Error: {0}")]
    General(String),

    /// CtrlGit refuses the action before git runs, and the message says why and what to do (a
    /// nested repository is never discarded): shown as it is, since it is not git's error.
    #[error("{0}")]
    Refused(String),
    /// git did part of the action and could not do the rest: a checkout that moved HEAD but left
    /// files it could not replace, a stash saved but not cleaned (`ops::partial`). The message
    /// says both, so it is shown as it is.
    #[error("{0}")]
    PartlyDone(String),
    /// Nothing was continued or skipped: the steps left run commands the user was not shown. The window
    /// shows them and asks ([`crate::ops::let_commands_run`]).
    #[error("{0}")]
    RunsCommands(Box<crate::ops::CommandsAhead>),
}

impl From<AppError> for String {
    fn from(err: AppError) -> Self {
        err.to_string()
    }
}

pub type AppResult<T> = Result<T, AppError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_variants_format_and_convert_to_strings() {
        let io_error = std::io::Error::new(std::io::ErrorKind::NotFound, "missing");
        let json_error =
            serde_json::from_str::<serde_json::Value>("invalid json").expect_err("invalid JSON");

        let errors = [
            (AppError::GitError("rejected".into()), "Git error: rejected"),
            (AppError::IoError(io_error), "I/O error: missing"),
            (
                AppError::SerdeError(json_error),
                "JSON serialization error: expected value at line 1 column 1",
            ),
            (AppError::General("unexpected".into()), "Error: unexpected"),
            (
                AppError::Refused("'nested/' is a Git repository: …".into()),
                "'nested/' is a Git repository: …",
            ),
            (
                AppError::PartlyDone("Switched to 'b', but …".into()),
                "Switched to 'b', but …",
            ),
        ];

        for (error, expected) in errors {
            assert_eq!(error.to_string(), expected);
            let converted: String = error.into();
            assert_eq!(converted, expected);
        }
    }
}
