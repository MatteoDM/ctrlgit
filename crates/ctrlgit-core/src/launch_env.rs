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
}
