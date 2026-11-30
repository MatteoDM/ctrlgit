//! The environment of an app opened from the macOS Dock, the Finder or Spotlight: launchd gives it
//! the system's minimum `PATH` (`/usr/bin:/bin:/usr/sbin:/sbin`) and no `LANG`, not what the
//! user's shell has. Without help git would not find Homebrew's `git-lfs`, hooks would not find
//! Homebrew's `node` or `python3`, and the integrated terminal would start in the C locale.
//! Opened from a terminal, the app already has all of it, and nothing changes.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

/// `path` with the folders of `wanted` it lacks added **at its end**, in order and once each,
/// so that whoever started the app from a shell keeps their own order. `None` when nothing is
/// missing.
pub fn path_with(path: &OsStr, wanted: impl IntoIterator<Item = PathBuf>) -> Option<OsString> {
    let mut dirs: Vec<PathBuf> = std::env::split_paths(path)
        .filter(|dir| !dir.as_os_str().is_empty())
        .collect();
    let before = dirs.len();
    for dir in wanted {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    if dirs.len() == before {
        return None;
    }
    std::env::join_paths(dirs).ok()
}

/// The folders a login shell on macOS has on `PATH`, among those that exist: Homebrew's
/// (`<prefix>/bin`, `<prefix>/sbin` for each of `homebrew_prefixes`, as `brew shellenv` adds
/// them), then what `path_helper` reads from `<etc>/paths` and the files of `<etc>/paths.d`, in
/// name order.
pub fn shell_folders(etc: &Path, homebrew_prefixes: &[&Path]) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = homebrew_prefixes
        .iter()
        .flat_map(|prefix| [prefix.join("bin"), prefix.join("sbin")])
        .collect();
    let mut lists = vec![etc.join("paths")];
    if let Ok(entries) = std::fs::read_dir(etc.join("paths.d")) {
        let mut more: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
        more.sort();
        lists.extend(more);
    }
    for list in lists {
        let Ok(text) = std::fs::read_to_string(&list) else {
            continue;
        };
        dirs.extend(
            text.lines()
                .map(str::trim)
                .filter(|line| !line.is_empty() && !line.starts_with('#'))
                .map(PathBuf::from),
        );
    }
    dirs.retain(|dir| dir.is_dir());
    dirs
}

/// The `LANG` to set when the environment names no locale at all (`LC_ALL`, `LC_CTYPE` and
/// `LANG` all unset or empty), as Terminal.app does: UTF-8, so that a shell reads and shows
/// non-ASCII text. git's messages stay in English whatever it is
/// (`git::exec::english_messages`).
pub fn missing_lang(var: impl Fn(&str) -> Option<OsString>) -> Option<&'static str> {
    let named = ["LC_ALL", "LC_CTYPE", "LANG"]
        .iter()
        .any(|name| var(name).is_some_and(|value| !value.is_empty()));
    (!named).then_some("en_US.UTF-8")
}

/// The `HOME` to set on Windows so that CtrlGit reads the home folder git reads, `None` when
/// nothing needs to change. Git for Windows, when `HOME` is not set (Windows does not set it),
/// takes `%HOMEDRIVE%%HOMEPATH%` if that folder exists and `%USERPROFILE%` otherwise, and gives
/// that `HOME` to everything it starts (its ssh, hooks). On a machine of a domain the first is
/// often a network share (`H:\`): git's global config, its ssh's `known_hosts` and its `~` are
/// there, while CtrlGit's in-process reads (gix) and its SSH settings would look in the profile.
/// Only a home other than the profile is returned: with the same folder nothing changes.
pub fn git_home_to_set(
    var: impl Fn(&str) -> Option<OsString>,
    is_dir: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    // Git counts a `HOME` that is set, even empty, as set.
    if var("HOME").is_some() {
        return None;
    }
    let drive = var("HOMEDRIVE").filter(|value| !value.is_empty())?;
    let path = var("HOMEPATH").filter(|value| !value.is_empty())?;
    let mut home = drive;
    home.push(path);
    let home = PathBuf::from(home);
    if !is_dir(&home) {
        return None;
    }
    let normal = |path: &Path| {
        path.to_string_lossy()
            .trim_end_matches(['\\', '/'])
            .replace('/', "\\")
            .to_lowercase()
    };
    let profile = var("USERPROFILE").map(PathBuf::from);
    (profile.as_deref().map(normal) != Some(normal(&home))).then_some(home)
}

/// Sets `HOME` to git's home folder when it is not the profile ([`git_home_to_set`]). Called
/// first thing in `main`, before any thread starts.
#[cfg(windows)]
pub fn use_git_s_home_folder() {
    if let Some(home) = git_home_to_set(|name| std::env::var_os(name), Path::is_dir) {
        // SAFETY: called by `main` before it starts any thread; nothing reads the environment
        // at the same time.
        unsafe { std::env::set_var("HOME", home) };
    }
}

/// Completes the environment of an app opened from the Dock ([`shell_folders`] at the end of
/// `PATH`, [`missing_lang`]). Called first thing in `main`, before any thread starts.
#[cfg(target_os = "macos")]
pub fn complete_for_an_app_opened_from_the_dock() {
    let folders = shell_folders(
        Path::new("/etc"),
        &[Path::new("/opt/homebrew"), Path::new("/usr/local")],
    );
    let path = std::env::var_os("PATH").unwrap_or_default();
    if let Some(path) = path_with(&path, folders) {
        // SAFETY: called by `main` before it starts any thread; nothing reads the environment
        // at the same time.
        unsafe { std::env::set_var("PATH", path) };
    }
    if let Some(lang) = missing_lang(|name| std::env::var_os(name)) {
        // SAFETY: as above.
        unsafe { std::env::set_var("LANG", lang) };
    }
}

/// The environment variables that tell git which repository to work in, or what it holds,
/// whatever folder it runs in: the Git folder, the working tree, the index, the object store and
/// its alternates, the shared Git folder of a worktree, the namespace of the refs, and the rest of
/// what `git rev-parse --local-env-vars` lists (the grafts, the shallow file, the replace refs,
/// the prefix git gives an alias). Set by a shell, a hook or a tool that started CtrlGit (a `git`
/// alias, an IDE's terminal), they would send every git CtrlGit starts to that repository while
/// the in-process reads open the one shown: a discard read in one and run in the other.
/// `GIT_CONFIG` too, which git never sets: it adds no setting, it makes `git config` read and
/// write that file alone, so the trust check would find none of a repository's own settings
/// (every repository asked about as "could not be read") and CtrlGit's writes would go there
/// (second counter-review of phase 1). Not the variables that add settings
/// (`GIT_CONFIG_PARAMETERS`, `GIT_CONFIG_COUNT`, which that list has too), the program
/// (`GIT_EXEC_PATH`, `GIT_SSH_COMMAND`) or the search (`GIT_CEILING_DIRECTORIES`), which the user
/// may want for every repository.
pub const REPOSITORY_VARIABLES: &[&str] = &[
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_NAMESPACE",
    "GIT_IMPLICIT_WORK_TREE",
    "GIT_GRAFT_FILE",
    "GIT_SHALLOW_FILE",
    "GIT_NO_REPLACE_OBJECTS",
    "GIT_REPLACE_REF_BASE",
    "GIT_PREFIX",
    "GIT_INTERNAL_SUPER_PREFIX",
    "GIT_CONFIG",
];

/// Removes [`REPOSITORY_VARIABLES`] from this process's environment, so that neither git nor
/// the in-process reads, nor the integrated terminal, inherit them. Called first thing in `main`
/// once the app knows it opens a window, before any thread starts.
pub fn forget_the_repository_of_the_environment() {
    for name in REPOSITORY_VARIABLES {
        if std::env::var_os(name).is_some() {
            // SAFETY: called by `main` before it starts any thread; nothing reads the
            // environment at the same time.
            unsafe { std::env::remove_var(name) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit-launch-env-{name}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("scratch folder");
        dir
    }

    #[test]
    fn missing_folders_go_at_the_end_once_and_the_order_already_there_stays() {
        let join = |dirs: &[&str]| std::env::join_paths(dirs).expect("join");
        let dock = join(&["/usr/bin", "/bin", "/usr/sbin", "/sbin"]);
        let wanted = || {
            [
                "/opt/homebrew/bin",
                "/usr/local/bin",
                "/usr/bin",
                "/opt/homebrew/bin",
            ]
            .map(PathBuf::from)
        };
        assert_eq!(
            path_with(&dock, wanted()),
            Some(join(&[
                "/usr/bin",
                "/bin",
                "/usr/sbin",
                "/sbin",
                "/opt/homebrew/bin",
                "/usr/local/bin"
            ]))
        );
        // Started from a shell that has them already, in its own order: nothing changes.
        let shell = join(&["/usr/local/bin", "/opt/homebrew/bin", "/usr/bin"]);
        assert_eq!(path_with(&shell, wanted()), None);
        assert_eq!(
            path_with(OsStr::new(""), [PathBuf::from("/opt/homebrew/bin")]),
            Some(join(&["/opt/homebrew/bin"]))
        );
    }

    #[test]
    fn shell_folders_are_homebrew_then_path_helper_lists_among_those_that_exist() {
        let root = scratch("folders");
        let dir = |name: &str| {
            let dir = root.join(name);
            std::fs::create_dir_all(&dir).expect("folder");
            dir
        };
        let brew = dir("brew");
        let brew_bin = dir("brew/bin");
        let local_bin = dir("local/bin");
        let tex = dir("tex/bin");
        let wireshark = dir("wireshark/bin");
        let etc = dir("etc");
        std::fs::write(
            etc.join("paths"),
            format!(
                "{}\n# comment\n\n{}\n",
                local_bin.display(),
                root.join("gone").display()
            ),
        )
        .expect("paths");
        let paths_d = dir("etc/paths.d");
        std::fs::write(
            paths_d.join("20-wireshark"),
            format!("{}\n", wireshark.display()),
        )
        .expect("paths.d");
        std::fs::write(paths_d.join("10-tex"), format!("{}\n", tex.display())).expect("paths.d");

        assert_eq!(
            shell_folders(&etc, &[&brew, &root.join("no-brew")]),
            vec![brew_bin, local_bin, tex, wireshark],
            "brew's sbin, the missing folder and the missing prefix are left out"
        );
        std::fs::remove_dir_all(&root).expect("remove scratch folder");
    }

    #[test]
    fn lang_is_set_only_when_no_locale_is_named() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| OsString::from(value))
            }
        };
        assert_eq!(missing_lang(env(&[])), Some("en_US.UTF-8"));
        assert_eq!(missing_lang(env(&[("LANG", "")])), Some("en_US.UTF-8"));
        assert_eq!(missing_lang(env(&[("LANG", "it_IT.UTF-8")])), None);
        assert_eq!(missing_lang(env(&[("LC_CTYPE", "UTF-8")])), None);
        assert_eq!(missing_lang(env(&[("LC_ALL", "C")])), None);
    }

    #[test]
    fn git_s_home_is_the_home_drive_and_path_when_home_is_unset_and_that_folder_exists() {
        let vars = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| OsString::from(value))
            }
        };
        let exists = |_: &Path| true;
        let share = &[
            ("HOMEDRIVE", "H:"),
            ("HOMEPATH", "\\"),
            ("USERPROFILE", r"C:\Users\me"),
        ];
        assert_eq!(
            git_home_to_set(vars(share), exists),
            Some(PathBuf::from("H:\\"))
        );
        // The share is not there (offline): git takes the profile, as CtrlGit already does.
        assert_eq!(git_home_to_set(vars(share), |_: &Path| false), None);
        // `HOME` set, even empty, is git's home.
        let home = &[("HOME", ""), ("HOMEDRIVE", "H:"), ("HOMEPATH", "\\")];
        assert_eq!(git_home_to_set(vars(home), exists), None);
        // The same folder as the profile: nothing to change.
        let same = &[
            ("HOMEDRIVE", "C:"),
            ("HOMEPATH", r"\Users\Me"),
            ("USERPROFILE", r"c:\users\me\"),
        ];
        assert_eq!(git_home_to_set(vars(same), exists), None);
    }

    /// The home folder [`git_home_to_set`] names is the one Git for Windows reads its global
    /// config from.
    #[cfg(windows)]
    #[test]
    fn git_for_windows_reads_its_global_config_in_the_home_named() {
        let root = scratch("git-home");
        let (share, profile) = (root.join("share"), root.join("profile"));
        for (dir, name) in [(&share, "share"), (&profile, "profile")] {
            std::fs::create_dir_all(dir).expect("folder");
            std::fs::write(dir.join(".gitconfig"), format!("[user]\n\tname = {name}\n"))
                .expect("config");
        }
        let text = share.to_string_lossy().into_owned();
        let (drive, path) = text.split_at(2);
        let env = [
            ("HOMEDRIVE", drive.to_string()),
            ("HOMEPATH", path.to_string()),
            ("USERPROFILE", profile.to_string_lossy().into_owned()),
        ];
        let home = git_home_to_set(
            |name| {
                env.iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| OsString::from(value))
            },
            Path::is_dir,
        );
        assert_eq!(home, Some(share.clone()));
        let output = std::process::Command::new("git")
            .args(["config", "--global", "user.name"])
            .env_remove("HOME")
            .env_remove("GIT_CONFIG_GLOBAL")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .envs(env.iter().map(|(key, value)| (key, value)))
            .output()
            .expect("git");
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "share");
        let _ = std::fs::remove_dir_all(root);
    }
}
