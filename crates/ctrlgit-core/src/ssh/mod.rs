//! How the git CtrlGit starts reaches a remote over SSH (*Settings → SSH*), the key pairs CtrlGit
//! makes and reads ([`keys`]) and the hosts ssh knows ([`known_hosts`]).
//!
//! Three modes, set from the settings by [`set_ssh`] and given to every git through
//! `GIT_SSH_COMMAND` by [`apply`]:
//! - **System**: nothing is touched. `core.sshCommand`, `~/.ssh/config` and a `GIT_SSH_COMMAND`
//!   CtrlGit was started with work as with git in a terminal.
//! - **Local agent**: the keys of the running SSH agent. On Windows that is the system's
//!   `OpenSSH\ssh.exe`, the only ssh that talks to Windows' `ssh-agent` service (the ssh of Git
//!   for Windows does not see it); elsewhere the `ssh` on PATH with its `SSH_AUTH_SOCK`.
//! - **CtrlGit key**: the key chosen in Settings and that one only (`-i <key> -o
//!   IdentitiesOnly=yes`). Its passphrase is asked by ssh, through askpass, in CtrlGit's dialog.
//!
//! In the last two `GIT_SSH_COMMAND` wins over a repository's `core.sshCommand`, as it does in
//! git: choosing a mode in CtrlGit is choosing it for every repository. Both also pass
//! `StrictHostKeyChecking` as chosen, and `BatchMode=yes` to what runs without the user asking
//! (the background fetch), so that ssh fails there instead of asking — unless the passphrase of
//! CtrlGit's key is kept ([`passphrase`]): then that ssh may ask askpass, which answers the
//! passphrase of that key and refuses everything else.

pub mod keys;
pub mod known_hosts;
pub mod passphrase;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::RwLock;

/// How git reaches SSH remotes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SshMode {
    /// As git in a terminal would: nothing is changed.
    #[default]
    System,
    /// The keys of the running SSH agent.
    LocalAgent,
    /// The key chosen in Settings, and only that one.
    CtrlGitKey,
}

impl SshMode {
    /// The mode a `ctrlgit.ssh.mode` value names; anything else is [`SshMode::System`].
    pub fn from_setting(value: &str) -> Self {
        match value {
            "localAgent" => SshMode::LocalAgent,
            "ctrlgitKey" => SshMode::CtrlGitKey,
            _ => SshMode::System,
        }
    }

    /// The value saved in `ctrlgit.ssh.mode`.
    pub fn setting(self) -> &'static str {
        match self {
            SshMode::System => "system",
            SshMode::LocalAgent => "localAgent",
            SshMode::CtrlGitKey => "ctrlgitKey",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SshMode::System => "System (ssh as configured)",
            SshMode::LocalAgent => "Local SSH agent",
            SshMode::CtrlGitKey => "CtrlGit's key",
        }
    }
}

/// What ssh does with a host whose key it doesn't know yet (`StrictHostKeyChecking`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HostKeyChecking {
    /// Ask, in CtrlGit's dialog, before trusting a new host; refuse a changed key.
    #[default]
    Ask,
    /// Trust a new host's key and remember it; refuse a changed key.
    AcceptNew,
    /// Connect only to hosts already in `known_hosts`.
    Strict,
}

impl HostKeyChecking {
    /// The choice a `ctrlgit.ssh.strictHostKeyChecking` value names; anything else is
    /// [`HostKeyChecking::Ask`].
    pub fn from_setting(value: &str) -> Self {
        match value {
            "acceptNew" => HostKeyChecking::AcceptNew,
            "yes" => HostKeyChecking::Strict,
            _ => HostKeyChecking::Ask,
        }
    }

    /// The value saved in `ctrlgit.ssh.strictHostKeyChecking`.
    pub fn setting(self) -> &'static str {
        match self {
            HostKeyChecking::Ask => "ask",
            HostKeyChecking::AcceptNew => "acceptNew",
            HostKeyChecking::Strict => "yes",
        }
    }

    /// The value of ssh's own option.
    fn ssh_value(self) -> &'static str {
        match self {
            HostKeyChecking::Ask => "ask",
            HostKeyChecking::AcceptNew => "accept-new",
            HostKeyChecking::Strict => "yes",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            HostKeyChecking::Ask => "Ask before trusting a new host",
            HostKeyChecking::AcceptNew => "Trust new hosts, refuse changed keys",
            HostKeyChecking::Strict => "Only hosts already known",
        }
    }
}

/// The SSH settings, as [`set_ssh`] reads them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SshSettings {
    pub mode: SshMode,
    /// The private key of [`SshMode::CtrlGitKey`]; none means ssh's own keys.
    pub private_key: Option<PathBuf>,
    pub host_key_checking: HostKeyChecking,
}

/// The `GIT_SSH_COMMAND` of `settings`, `None` in [`SshMode::System`]. `windows_ssh` is the
/// system's `OpenSSH\ssh.exe` when it exists (Windows only); without it the local agent mode
/// runs the `ssh` git finds.
pub fn ssh_command(settings: &SshSettings, windows_ssh: Option<&Path>) -> Option<String> {
    let mut command = match settings.mode {
        SshMode::System => return None,
        SshMode::LocalAgent => windows_ssh.map_or_else(|| "ssh".to_string(), shell_quote),
        SshMode::CtrlGitKey => match &settings.private_key {
            Some(key) => format!("ssh -i {} -o IdentitiesOnly=yes", shell_quote(key)),
            None => "ssh".to_string(),
        },
    };
    command.push_str(" -o StrictHostKeyChecking=");
    command.push_str(settings.host_key_checking.ssh_value());
    Some(command)
}

/// `path` quoted for the shell git runs `GIT_SSH_COMMAND` with (Git for Windows' own `sh` on
/// Windows, where it is written with forward slashes).
fn shell_quote(path: &Path) -> String {
    let path = path.to_string_lossy();
    #[cfg(windows)]
    let path = path.replace('\\', "/");
    format!("'{}'", path.replace('\'', r"'\''"))
}

/// The settings as they were last given to [`set_ssh`], and the command they make.
struct Applied {
    given: (String, String, String),
    command: Option<String>,
    /// The key of the CtrlGit key mode, when that is the mode.
    ctrlgit_key: Option<PathBuf>,
    /// Whether git runs the system's `OpenSSH\ssh.exe` (the local agent mode on Windows), which
    /// reads the profile's `.ssh`, not the one of git's home.
    windows_ssh: bool,
}

static APPLIED: RwLock<Option<Applied>> = RwLock::new(None);

/// Applies the SSH settings (`ctrlgit.ssh.mode`, `ctrlgit.ssh.privateKeyPath`,
/// `ctrlgit.ssh.strictHostKeyChecking`) to every git started from now on. Cheap to call every
/// frame: only a change takes the write lock and looks for the system's ssh.
pub fn set_ssh(mode: &str, private_key_path: &str, host_key_checking: &str) {
    let unchanged = APPLIED
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
        .is_some_and(|applied| {
            applied.given.0 == mode
                && applied.given.1 == private_key_path
                && applied.given.2 == host_key_checking
        });
    if unchanged {
        return;
    }
    let settings = settings_of(mode, private_key_path, host_key_checking);
    let windows_ssh = if settings.mode == SshMode::LocalAgent {
        windows_openssh()
    } else {
        None
    };
    let command = ssh_command(&settings, windows_ssh.as_deref());
    let ctrlgit_key = (settings.mode == SshMode::CtrlGitKey)
        .then_some(settings.private_key)
        .flatten();
    let windows_ssh = windows_ssh.is_some();
    *APPLIED
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Applied {
        given: (
            mode.to_string(),
            private_key_path.to_string(),
            host_key_checking.to_string(),
        ),
        command,
        ctrlgit_key,
        windows_ssh,
    });
}

/// The private key git connects with in the CtrlGit key mode; `None` in the other modes.
pub fn ctrlgit_key() -> Option<PathBuf> {
    APPLIED
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
        .and_then(|applied| applied.ctrlgit_key.clone())
}

/// The settings the three saved values name; a key path starting with `~` is in the home folder.
pub fn settings_of(mode: &str, private_key_path: &str, host_key_checking: &str) -> SshSettings {
    let key = private_key_path.trim();
    SshSettings {
        mode: SshMode::from_setting(mode),
        private_key: (!key.is_empty()).then(|| expand_home(key)),
        host_key_checking: HostKeyChecking::from_setting(host_key_checking),
    }
}

/// `path` with a leading `~` (`~`, `~/.ssh/id_ed25519`, and `~\…` as Git for Windows reads it)
/// in git's home folder ([`home_dir`]), as git expands a path of its config: the one place
/// CtrlGit reads a `~` (key paths, `init.templateDir`, the folder of a clone or a new repository).
pub fn expand_home(path: &str) -> PathBuf {
    let rest = path
        .strip_prefix("~/")
        .or_else(|| path.strip_prefix("~\\"))
        .or_else(|| (path == "~").then_some(""));
    match (rest, home_dir()) {
        (Some(""), Some(home)) => home,
        (Some(rest), Some(home)) => home.join(rest),
        _ => PathBuf::from(path),
    }
}

/// The command [`apply`] gives git now, if any: for Settings to show, and for tests.
pub fn current_command() -> Option<String> {
    APPLIED
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
        .and_then(|applied| applied.command.clone())
}

/// Gives the git started by `cmd` the SSH command of the settings, if they have one; with
/// `prompts` off (nobody asked for this git) ssh runs in batch mode and asks nothing.
pub(crate) fn apply(cmd: &mut Command, prompts: bool) {
    let guard = APPLIED
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(command) = guard
        .as_ref()
        .and_then(|applied| applied.command.as_deref())
    else {
        return;
    };
    if prompts {
        cmd.env("GIT_SSH_COMMAND", command);
    } else {
        cmd.env("GIT_SSH_COMMAND", format!("{command} -o BatchMode=yes"));
    }
}

/// The system's own ssh on Windows (`%SystemRoot%\System32\OpenSSH\ssh.exe`), when installed.
fn windows_openssh() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let ssh = PathBuf::from(root)
            .join("System32")
            .join("OpenSSH")
            .join("ssh.exe");
        ssh.is_file().then_some(ssh)
    }
    #[cfg(not(windows))]
    None
}

/// Git's home folder: `HOME`, as git and the ssh it runs read it, or the user's profile when
/// `HOME` is not set. On Windows `main` sets `HOME` to Git for Windows' home when that is not the
/// profile (`launch_env::use_git_s_home_folder`).
pub fn home_dir() -> Option<PathBuf> {
    home_of(false, std::env::var_os("HOME"), profile_dir())
}

/// The user's profile (`%USERPROFILE%` on Windows), whatever `HOME` says.
fn profile_dir() -> Option<PathBuf> {
    directories::BaseDirs::new().map(|dirs| dirs.home_dir().to_path_buf())
}

/// The home folder of the ssh git runs: the profile for the system's ssh on Windows, which does
/// not read `HOME`; `home` (`HOME`) for every other ssh, the profile without one.
fn home_of(
    windows_ssh: bool,
    home: Option<std::ffi::OsString>,
    profile: Option<PathBuf>,
) -> Option<PathBuf> {
    if windows_ssh {
        return profile;
    }
    home.filter(|home| !home.is_empty())
        .map(PathBuf::from)
        .or(profile)
}

/// The home folder of the ssh git runs in the mode set now ([`home_of`]): where its `~` and its
/// `.ssh` are.
pub(crate) fn ssh_home() -> Option<PathBuf> {
    let windows_ssh = APPLIED
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
        .is_some_and(|applied| applied.windows_ssh);
    home_of(windows_ssh, std::env::var_os("HOME"), profile_dir())
}

/// Environment variable naming the folder CtrlGit lists `known_hosts` from and makes keys in, in
/// place of `~/.ssh`. Tests set it, so that none writes in the user's real `.ssh` (the local agent
/// mode on Windows reads the profile whatever `HOME` says). ssh itself still reads `~/.ssh`.
pub const SSH_DIR_ENV: &str = "CTRLGIT_SSH_DIR";

/// `~/.ssh` of the ssh git runs ([`ssh_home`]), or the folder of [`SSH_DIR_ENV`].
pub fn ssh_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os(SSH_DIR_ENV).filter(|dir| !dir.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    ssh_home().map(|home| home.join(".ssh"))
}

/// Where *Generate* puts a new key: `~/.ssh/ctrlgit_ed25519`, which never replaces the
/// `id_ed25519` ssh uses by itself and which the system's ssh can use too.
pub fn default_private_key_path() -> Option<PathBuf> {
    ssh_dir().map(|dir| dir.join("ctrlgit_ed25519"))
}

/// [`default_private_key_path`], or `ctrlgit_ed25519_2`, `_3`, … when a key (or its `.pub`)
/// already has that name. Probes the file system: call it on a click, not in a frame.
pub fn free_private_key_path() -> Option<PathBuf> {
    let first = default_private_key_path()?;
    let taken = |path: &Path| path.exists() || keys::public_path_for(path).exists();
    if !taken(&first) {
        return Some(first);
    }
    (2..100)
        .map(|n| first.with_file_name(format!("ctrlgit_ed25519_{n}")))
        .find(|path| !taken(path))
}

/// The `known_hosts` the ssh git runs reads: `~/.ssh/known_hosts` of [`ssh_dir`]. It changes
/// with the mode on Windows when git's home is not the profile.
pub fn known_hosts_path() -> Option<PathBuf> {
    ssh_dir().map(|dir| dir.join("known_hosts"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(mode: SshMode, key: Option<&str>, checking: HostKeyChecking) -> SshSettings {
        SshSettings {
            mode,
            private_key: key.map(PathBuf::from),
            host_key_checking: checking,
        }
    }

    #[test]
    fn the_system_mode_gives_git_no_ssh_command() {
        let system = settings(SshMode::System, Some("/k"), HostKeyChecking::Strict);
        assert_eq!(ssh_command(&system, None), None);
    }

    #[test]
    fn the_ctrlgit_key_is_the_only_one_ssh_offers() {
        let key = settings(
            SshMode::CtrlGitKey,
            Some("/home/me/.ssh/it's key"),
            HostKeyChecking::AcceptNew,
        );
        assert_eq!(
            ssh_command(&key, None).as_deref(),
            Some(
                r"ssh -i '/home/me/.ssh/it'\''s key' -o IdentitiesOnly=yes -o StrictHostKeyChecking=accept-new"
            )
        );
    }

    #[test]
    fn the_local_agent_uses_the_system_ssh_when_there_is_one() {
        let agent = settings(SshMode::LocalAgent, Some("/ignored"), HostKeyChecking::Ask);
        assert_eq!(
            ssh_command(&agent, None).as_deref(),
            Some("ssh -o StrictHostKeyChecking=ask")
        );
        let windows = ssh_command(&agent, Some(Path::new("/sys/OpenSSH/ssh.exe"))).unwrap();
        assert_eq!(
            windows,
            "'/sys/OpenSSH/ssh.exe' -o StrictHostKeyChecking=ask"
        );
    }

    #[test]
    fn saved_values_read_back_and_unknown_ones_are_the_defaults() {
        for mode in [SshMode::System, SshMode::LocalAgent, SshMode::CtrlGitKey] {
            assert_eq!(SshMode::from_setting(mode.setting()), mode);
        }
        for checking in [
            HostKeyChecking::Ask,
            HostKeyChecking::AcceptNew,
            HostKeyChecking::Strict,
        ] {
            assert_eq!(HostKeyChecking::from_setting(checking.setting()), checking);
        }
        assert_eq!(SshMode::from_setting("pageant"), SshMode::System);
        assert_eq!(HostKeyChecking::from_setting("no"), HostKeyChecking::Ask);
    }

    #[test]
    fn a_key_in_the_home_folder_is_found_from_a_tilde() {
        let Some(home) = home_dir() else { return };
        assert_eq!(
            expand_home("~/.ssh/id_ed25519"),
            home.join(".ssh/id_ed25519")
        );
        assert_eq!(expand_home("/abs/key"), PathBuf::from("/abs/key"));
        assert_eq!(expand_home("~"), home);
        assert_eq!(settings_of("ctrlgitKey", "  ", "ask").private_key, None);
    }

    #[test]
    fn the_home_of_ssh_is_git_s_home_but_for_the_system_s_ssh_on_windows() {
        let profile = Some(PathBuf::from(r"C:\Users\me"));
        let share = Some(std::ffi::OsString::from(r"H:\"));
        // Git's ssh (System and CtrlGit key modes) reads git's HOME, here a network share.
        assert_eq!(
            home_of(false, share.clone(), profile.clone()),
            Some(PathBuf::from(r"H:\"))
        );
        // The system's ssh on Windows (local agent mode) reads the profile.
        assert_eq!(home_of(true, share, profile.clone()), profile);
        // No HOME, or an empty one: the profile.
        assert_eq!(home_of(false, None, profile.clone()), profile);
        assert_eq!(
            home_of(false, Some(std::ffi::OsString::new()), profile.clone()),
            profile
        );
    }
}
