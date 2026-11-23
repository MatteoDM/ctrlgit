//! Where git really fetches a submodule from, against the URL `.gitmodules` gives.
//!
//! git copies a submodule's URL out of `.gitmodules` once: `git submodule init` (or `update
//! --init`, or a clone with `--recurse-submodules`) writes `submodule.<name>.url` into the
//! parent's configuration, and the clone gets it as its remote's URL. When `.gitmodules` changes
//! afterwards (a pull brings a new URL), git keeps cloning and fetching from the old one until
//! `git submodule sync` copies the new one into both places. These functions resolve the URL
//! `.gitmodules` gives exactly as `git submodule sync` does (a relative URL against the parent's
//! default remote), so that what the repository uses can be compared with it.
//!
//! Ported from git's `relative_url` (`remote.c`), `get_up_path` and `sync_submodule`
//! (`builtin/submodule--helper.c`) and `repo_default_remote`, checked against git 2.56 by the
//! tests in `tests/submodule_management.rs`.

/// `.` then a separator: `./`, or `.\` too where git takes both (`PATH_MATCH_XPLATFORM`).
fn starts_with_dot_slash(s: &str, xplatform: bool) -> bool {
    let mut chars = s.chars();
    chars.next() == Some('.') && chars.next().is_some_and(|c| is_sep(c, xplatform))
}

/// `..` then a separator.
fn starts_with_dot_dot_slash(s: &str, xplatform: bool) -> bool {
    s.starts_with("..") && s[2..].chars().next().is_some_and(|c| is_sep(c, xplatform))
}

fn is_sep(c: char, xplatform: bool) -> bool {
    c == '/' || ((xplatform || cfg!(windows)) && c == '\\')
}

/// git's `is_dir_sep`: `/`, and `\` on Windows.
fn is_dir_sep(c: char) -> bool {
    is_sep(c, false)
}

/// `C:` at the start, on Windows only (git's `has_dos_drive_prefix`).
fn has_dos_drive_prefix(s: &str) -> bool {
    let bytes = s.as_bytes();
    cfg!(windows) && bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn is_absolute_path(s: &str) -> bool {
    s.chars().next().is_some_and(is_dir_sep) || has_dos_drive_prefix(s)
}

/// A path rather than `host:path` or `scheme://` (git's `url_is_local_not_ssh`).
fn url_is_local_not_ssh(url: &str) -> bool {
    match (url.find(':'), url.find('/')) {
        (None, _) => true,
        (Some(colon), Some(slash)) if slash < colon => true,
        _ => has_dos_drive_prefix(url),
    }
}

/// Whether `git submodule sync` takes a `.gitmodules` URL for relative: `./` or `../`.
pub fn is_relative_url(url: &str) -> bool {
    starts_with_dot_slash(url, true) || starts_with_dot_dot_slash(url, true)
}

/// git's `chop_last_dir`: drops the last path component of `remote_url`, or its `:path` part;
/// whether a `:` must join what follows. `None` where git stops with "cannot strip one component
/// off url".
fn chop_last_dir(remote_url: &mut String, is_relative: bool) -> Option<bool> {
    if let Some(at) = remote_url.rfind(is_dir_sep) {
        remote_url.truncate(at);
        return Some(false);
    }
    if let Some(at) = remote_url.rfind(':') {
        remote_url.truncate(at);
        return Some(true);
    }
    if is_relative || remote_url == "." {
        return None;
    }
    *remote_url = ".".to_string();
    Some(false)
}

/// git's `relative_url`: `url` (`./x`, `../x`) taken relative to `remote_url`, with `up_path`
/// before it when `remote_url` is itself a relative path (the submodule's remote is then
/// relative to the submodule's folder). Any other `url` is given back as it is; `None` where git
/// would stop with an error.
pub fn relative_url(remote_url: &str, url: &str, up_path: Option<&str>) -> Option<String> {
    if !url_is_local_not_ssh(url) || is_absolute_path(url) {
        return Some(url.to_string());
    }
    if remote_url.is_empty() {
        return None;
    }
    let mut remote = remote_url.to_string();
    if remote.chars().next_back().is_some_and(is_dir_sep) {
        remote.pop();
    }
    let is_relative = url_is_local_not_ssh(&remote) && !is_absolute_path(&remote);
    if is_relative
        && !starts_with_dot_slash(&remote, false)
        && !starts_with_dot_dot_slash(&remote, false)
    {
        remote = format!("./{remote}");
    }
    let mut rest = url;
    let mut colon_separated = false;
    loop {
        if starts_with_dot_dot_slash(rest, false) {
            rest = &rest[3..];
            colon_separated |= chop_last_dir(&mut remote, is_relative)?;
        } else if starts_with_dot_slash(rest, false) {
            rest = &rest[2..];
        } else {
            break;
        }
    }
    let mut out = format!("{remote}{}{rest}", if colon_separated { ":" } else { "/" });
    if rest.ends_with('/') {
        out.pop();
    }
    let out = if starts_with_dot_slash(&out, false) {
        out[2..].to_string()
    } else {
        out
    };
    Some(match up_path {
        Some(up) if is_relative => format!("{up}{out}"),
        _ => out,
    })
}

/// git's `get_up_path`: a `../` for each component of the submodule's path, from its folder back
/// to the parent's.
pub fn up_path(path: &str) -> String {
    let mut up = "../".repeat(path.matches('/').count());
    if !path.chars().next_back().is_some_and(is_dir_sep) {
        up.push_str("../");
    }
    up
}

/// The remote git takes when none is named (`repo_default_remote`): the one the branch checked
/// out follows (`branch.<name>.remote`), else the only remote there is, else `origin`.
pub fn default_remote_name(branch_remote: Option<&str>, remotes: &[String]) -> String {
    match (branch_remote, remotes) {
        (Some(remote), _) if !remote.is_empty() => remote.to_string(),
        (_, [only]) => only.clone(),
        _ => "origin".to_string(),
    }
}

/// What `git submodule sync` writes for a submodule whose `.gitmodules` URL is `url`, at `path`:
/// `(the parent's submodule.<name>.url, the submodule's remote URL)`, one pair for each base a
/// relative URL may be taken against. `parent_remote_url` is the parent's default remote URL;
/// without one git takes the parent's folder (its current directory), given in `root_dirs` as
/// it may be spelled (as opened, and canonical). Empty when git would refuse it.
pub fn synced_urls(
    url: &str,
    path: &str,
    parent_remote_url: Option<&str>,
    root_dirs: &[String],
) -> Vec<(String, String)> {
    if !is_relative_url(url) {
        return vec![(url.to_string(), url.to_string())];
    }
    let bases: Vec<&str> = match parent_remote_url {
        Some(remote) => vec![remote],
        None => root_dirs.iter().map(String::as_str).collect(),
    };
    let up = up_path(path);
    bases
        .into_iter()
        .filter_map(|base| {
            Some((
                relative_url(base, url, None)?,
                relative_url(base, url, Some(&up))?,
            ))
        })
        .collect()
}

/// The spellings of the parent's folder git may give as its current directory: as opened and
/// canonical, with `/` on Windows as git writes it there.
/// The canonical one first: git's current directory has its links resolved
/// (`/private/var/…` on macOS), so that is the URL it writes.
pub fn root_spellings(root: &str) -> Vec<String> {
    let mut spellings = Vec::new();
    if let Ok(canonical) = std::path::Path::new(root).canonicalize() {
        spellings.push(clean_spelling(&canonical.to_string_lossy(), cfg!(windows)));
    }
    let opened = clean_spelling(root, cfg!(windows));
    if !spellings.contains(&opened) {
        spellings.push(opened);
    }
    spellings
}

/// A folder as git for Windows' `getcwd` spells it (`windows`): no `\\?\` prefix, a network
/// share as `//server/share`, `/` between components; never a trailing `/`.
fn clean_spelling(path: &str, windows: bool) -> String {
    let path = if windows {
        let path = match path.strip_prefix(r"\\?\UNC\") {
            Some(share) => format!(r"\\{share}"),
            None => path.strip_prefix(r"\\?\").unwrap_or(path).to_string(),
        };
        path.replace('\\', "/")
    } else {
        path.to_string()
    };
    match path.trim_end_matches('/') {
        "" => path,
        trimmed => trimmed.to_string(),
    }
}

/// Whether git takes the submodule at `path` for active, as `git submodule sync` asks before
/// syncing it (`is_submodule_active`): its `submodule.<name>.active` (`name_active`), else the
/// pathspecs of `submodule.active` (`specs`), else yes (it has a URL here). `None` when CtrlGit
/// can't tell (a value that is no boolean, a pathspec with magic or wildcards): then nothing is
/// said of it.
pub fn is_active(name_active: Option<&str>, specs: &[String], path: &str) -> Option<bool> {
    if let Some(value) = name_active {
        return git_bool(value);
    }
    if specs.is_empty() {
        return Some(true);
    }
    for spec in specs {
        if matches!(spec.as_str(), "." | ":/" | ":(top)" | "*") {
            return Some(true);
        }
        if spec.starts_with(':') || spec.contains(['*', '?', '[', '\\']) {
            return None;
        }
        let spec = spec.trim_start_matches("./").trim_end_matches('/');
        if path == spec
            || path
                .strip_prefix(spec)
                .is_some_and(|rest| rest.starts_with('/'))
        {
            return Some(true);
        }
    }
    Some(false)
}

/// A boolean as git reads one, `None` when it is none.
fn git_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "yes" | "on" => Some(true),
        "false" | "no" | "off" | "" => Some(false),
        number => number.parse::<i64>().ok().map(|n| n != 0),
    }
}

/// A repository's remotes as git picks its default one from them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RemoteSetup {
    /// Each remote with its `remote.<name>.url`, `None` without one.
    pub remotes: Vec<(String, Option<String>)>,
    /// `branch.<name>.remote` of the branch checked out.
    pub branch_remote: Option<String>,
}

impl RemoteSetup {
    /// The default remote ([`default_remote_name`]) and its URL.
    pub fn default_remote(&self) -> (String, Option<&str>) {
        let names: Vec<String> = self.remotes.iter().map(|(name, _)| name.clone()).collect();
        let name = default_remote_name(self.branch_remote.as_deref(), &names);
        let url = self
            .remotes
            .iter()
            .find(|(remote, _)| *remote == name)
            .and_then(|(_, url)| url.as_deref());
        (name, url)
    }
}

/// How a submodule's URLs in use differ from what `git submodule sync` would write
/// ([`crate::types::SubmoduleUrlDrift`]), `None` when they don't or git would not sync it:
/// no URL in `.gitmodules`, none in the parent's configuration (not initialized: `init` copies
/// it then), or a relative one git can't resolve. `configured` is the parent's
/// `submodule.<name>.url`; `parent` its remotes; `submodule` the checked-out submodule's.
///
/// The submodule's own side counts only when none of its remotes has the URL already (git 2.51
/// and later sync that one) and its default remote has a URL: git would add a remote there,
/// which is said by nothing else and left alone.
pub fn url_drift(
    url: &str,
    path: &str,
    configured: Option<&str>,
    parent: &RemoteSetup,
    root_dirs: &[String],
    submodule: Option<&RemoteSetup>,
) -> Option<crate::types::SubmoduleUrlDrift> {
    let configured = configured?;
    if url.is_empty() {
        return None;
    }
    let pairs = synced_urls(url, path, parent.default_remote().1, root_dirs);
    let (declared, _) = pairs.first()?.clone();
    let matches = |candidate: &str| {
        pairs
            .iter()
            .any(|(parent_url, own_url)| candidate == parent_url || candidate == own_url)
    };
    let configured_drift = pairs
        .iter()
        .all(|(parent_url, _)| parent_url != configured)
        .then(|| configured.to_string());
    let remote_drift = submodule.and_then(|submodule| {
        if submodule
            .remotes
            .iter()
            .any(|(_, url)| url.as_deref().is_some_and(matches))
        {
            return None;
        }
        let (name, url) = submodule.default_remote();
        let url = url?;
        pairs
            .iter()
            .all(|(_, own_url)| own_url != url)
            .then(|| (name, url.to_string()))
    });
    (configured_drift.is_some() || remote_drift.is_some()).then_some(
        crate::types::SubmoduleUrlDrift {
            declared,
            configured: configured_drift,
            remote: remote_drift,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cases of git's own `t0060-path-utils.sh` (`test_submodule_relative_url`), up path
    /// `(null)` as `None`.
    #[test]
    fn relative_urls_resolve_as_git_resolves_them() {
        let cases: &[(Option<&str>, &str, &str, &str)] = &[
            (Some("../"), "../foo", "../submodule", "../../submodule"),
            (
                Some("../"),
                "../foo/bar",
                "../submodule",
                "../../foo/submodule",
            ),
            (
                Some("../"),
                "../foo/submodule",
                "../submodule",
                "../../foo/submodule",
            ),
            (Some("../"), "./foo", "../submodule", "../submodule"),
            (Some("../"), "./foo/bar", "../submodule", "../foo/submodule"),
            (
                Some("../../../"),
                "../foo/bar",
                "../sub/a/b/c",
                "../../../../foo/sub/a/b/c",
            ),
            (Some("../"), "/abs/addtest", "../repo", "/abs/repo"),
            (Some("../"), "foo/bar", "../submodule", "../foo/submodule"),
            (Some("../"), "foo", "../submodule", "../submodule"),
            (None, "../foo/bar", "../sub/a/b/c", "../foo/sub/a/b/c"),
            (None, "../foo/bar", "../sub/a/b/c/", "../foo/sub/a/b/c"),
            (None, "../foo/bar/", "../sub/a/b/c", "../foo/sub/a/b/c"),
            (None, "../foo/bar", "../submodule", "../foo/submodule"),
            (None, "../foo/submodule", "../submodule", "../foo/submodule"),
            (None, "../foo", "../submodule", "../submodule"),
            (None, "./foo/bar", "../submodule", "foo/submodule"),
            (None, "./foo", "../submodule", "submodule"),
            (
                None,
                "//somewhere else/repo",
                "../subrepo",
                "//somewhere else/subrepo",
            ),
            (None, "//somewhere else/repo", "../../subrepo", "//subrepo"),
            (
                None,
                "//somewhere else/repo",
                "../../../subrepo",
                "/subrepo",
            ),
            (
                None,
                "//somewhere else/repo",
                "../../../../subrepo",
                "subrepo",
            ),
            (None, "/abs/addtest", "../repo", "/abs/repo"),
            (
                None,
                "/abs",
                "./\u{e5}\u{e4}\u{f6}",
                "/abs/\u{e5}\u{e4}\u{f6}",
            ),
            (None, "/abs/.", "../submodule", "/abs/submodule"),
            (None, "/abs/.", "../.", "/abs/."),
            (None, "/abs", "./.", "/abs/."),
            (
                None,
                "file:///tmp/repo",
                "../subrepo",
                "file:///tmp/subrepo",
            ),
            (None, "foo/bar", "../submodule", "foo/submodule"),
            (None, "foo", "../submodule", "submodule"),
            (
                None,
                "helper:://hostname/repo",
                "../subrepo",
                "helper:://hostname/subrepo",
            ),
            (
                None,
                "helper:://hostname/repo",
                "../../subrepo",
                "helper:://subrepo",
            ),
            (
                None,
                "helper:://hostname/repo",
                "../../../subrepo",
                "helper::/subrepo",
            ),
            (
                None,
                "helper:://hostname/repo",
                "../../../../subrepo",
                "helper::subrepo",
            ),
            (
                None,
                "helper:://hostname/repo",
                "../../../../../subrepo",
                "helper:subrepo",
            ),
            (
                None,
                "helper:://hostname/repo",
                "../../../../../../subrepo",
                ".:subrepo",
            ),
            (
                None,
                "ssh://hostname/repo",
                "../subrepo",
                "ssh://hostname/subrepo",
            ),
            (
                None,
                "ssh://hostname/repo",
                "../../subrepo",
                "ssh://subrepo",
            ),
            (
                None,
                "ssh://hostname/repo",
                "../../../subrepo",
                "ssh:/subrepo",
            ),
            (
                None,
                "ssh://hostname/repo",
                "../../../../subrepo",
                "ssh:subrepo",
            ),
            (
                None,
                "ssh://hostname/repo",
                "../../../../../subrepo",
                ".:subrepo",
            ),
            (
                None,
                "ssh://hostname:22/repo",
                "../subrepo",
                "ssh://hostname:22/subrepo",
            ),
            (
                None,
                "user@host:path/to/repo",
                "../subrepo",
                "user@host:path/to/subrepo",
            ),
            (None, "user@host:repo", "../subrepo", "user@host:subrepo"),
            (None, "user@host:repo", "../../subrepo", ".:subrepo"),
        ];
        for (up, remote, url, expected) in cases {
            assert_eq!(
                relative_url(remote, url, *up).as_deref(),
                Some(*expected),
                "relative_url({remote:?}, {url:?}, {up:?})"
            );
        }
    }

    #[test]
    fn urls_git_cannot_shorten_resolve_to_nothing() {
        // "cannot strip one component off url".
        assert_eq!(relative_url("foo", "../../submodule", None), None);
        assert_eq!(relative_url("", "../submodule", None), None);
    }

    #[test]
    fn up_paths_and_default_remotes_are_gits() {
        assert_eq!(up_path("sub"), "../");
        assert_eq!(up_path("deps/sub"), "../../");
        assert_eq!(up_path("deps/sub/"), "../../");
        let remotes = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        assert_eq!(default_remote_name(None, &remotes(&[])), "origin");
        assert_eq!(
            default_remote_name(None, &remotes(&["upstream"])),
            "upstream"
        );
        assert_eq!(
            default_remote_name(None, &remotes(&["a", "origin"])),
            "origin"
        );
        assert_eq!(
            default_remote_name(Some("a"), &remotes(&["a", "origin"])),
            "a"
        );
        assert!(is_relative_url("./x") && is_relative_url("../x") && is_relative_url(".\\x"));
        assert!(!is_relative_url("x") && !is_relative_url("https://h/x") && !is_relative_url(".x"));
    }

    #[test]
    fn folders_are_spelled_as_git_for_windows_spells_its_directory() {
        assert_eq!(clean_spelling(r"C:\w\app\", true), "C:/w/app");
        assert_eq!(clean_spelling(r"\\?\C:\w\app", true), "C:/w/app");
        assert_eq!(
            clean_spelling(r"\\?\UNC\srv\share\app", true),
            "//srv/share/app"
        );
        assert_eq!(clean_spelling("/w/app/", false), "/w/app");
        assert_eq!(clean_spelling("/", false), "/");
    }

    #[test]
    fn a_submodule_is_active_as_git_takes_it() {
        let specs = |values: &[&str]| values.iter().map(|v| v.to_string()).collect::<Vec<_>>();
        assert_eq!(is_active(None, &[], "deps/lib"), Some(true));
        assert_eq!(
            is_active(Some("false"), &specs(&["."]), "deps/lib"),
            Some(false)
        );
        assert_eq!(is_active(Some("0"), &[], "deps/lib"), Some(false));
        assert_eq!(is_active(Some("on"), &[], "deps/lib"), Some(true));
        assert_eq!(is_active(Some("maybe"), &[], "deps/lib"), None);
        assert_eq!(is_active(None, &specs(&["."]), "deps/lib"), Some(true));
        assert_eq!(is_active(None, &specs(&["deps"]), "deps/lib"), Some(true));
        assert_eq!(is_active(None, &specs(&["deps/"]), "deps/lib"), Some(true));
        assert_eq!(is_active(None, &specs(&["dep"]), "deps/lib"), Some(false));
        assert_eq!(is_active(None, &specs(&["other"]), "deps/lib"), Some(false));
        assert_eq!(
            is_active(None, &specs(&[":(exclude)deps/*"]), "deps/lib"),
            None
        );
        assert_eq!(is_active(None, &specs(&["deps/*"]), "deps/lib"), None);
    }

    #[test]
    fn a_relative_url_is_taken_against_the_parents_remote_or_its_folder() {
        assert_eq!(
            synced_urls("../lib.git", "deps/lib", Some("ssh://h/org/app.git"), &[]),
            vec![("ssh://h/org/lib.git".into(), "ssh://h/org/lib.git".into())]
        );
        // A relative remote: the submodule's own remote is taken from its folder.
        assert_eq!(
            synced_urls("../lib.git", "deps/lib", Some("../up/app"), &[]),
            vec![("../up/lib.git".into(), "../../../up/lib.git".into())]
        );
        assert_eq!(
            synced_urls("../lib.git", "lib", None, &["/w/app".into()]),
            vec![("/w/lib.git".into(), "/w/lib.git".into())]
        );
        assert_eq!(
            synced_urls("https://h/lib", "lib", None, &[]),
            vec![("https://h/lib".into(), "https://h/lib".into())]
        );
    }
}
