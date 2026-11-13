//! The hosts ssh knows (`~/.ssh/known_hosts`): listed, and removed as `ssh-keygen -R` does, inside
//! CtrlGit.
//!
//! A line is `[@marker] patterns keytype key [comment]`, the patterns separated by commas: a
//! host name, `[host]:port` for another port than 22, a wildcard, or a hashed name
//! (`|1|<salt>|<hash>`, the HMAC-SHA1 of the name with the salt, written by `HashKnownHosts`).
//! Removing a host takes away every line one of whose patterns is that host, hashed or not, and
//! leaves every other byte of the file as it was (comments, blank lines, line endings); the file
//! is replaced at once, never left half written. Patterns with wildcards are written by hand and
//! are left alone.

use std::path::Path;

use base64ct::{Base64, Encoding};
use hmac::{Hmac, KeyInit, Mac};
use ssh_key::{HashAlg, PublicKey};

/// One key line of `known_hosts`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownHost {
    /// The line it is on, from 1.
    pub line: usize,
    /// The patterns as written, a hashed one as `(hashed)`: its name can't be read back.
    pub patterns: Vec<String>,
    /// Whether every pattern is hashed.
    pub hashed: bool,
    /// `@cert-authority` or `@revoked`, if the line has one.
    pub marker: Option<String>,
    pub key_type: String,
    /// `SHA256:…`; empty for a key that can't be read.
    pub fingerprint: String,
}

/// The name a host is looked up by: `host`, or `[host]:port` for another port than 22, in lower
/// case as ssh writes them.
pub fn lookup_name(host: &str, port: Option<u16>) -> String {
    let host = host.trim().to_ascii_lowercase();
    match port {
        Some(port) if port != 22 => format!("[{host}]:{port}"),
        _ => host,
    }
}

/// The lookup name of what the user typed: `host`, `host:port`, `[host]:port`, or
/// `user@host` (an SSH remote's address, whose user is not part of it).
pub fn lookup_name_of(typed: &str) -> String {
    let typed = typed.trim();
    let typed = typed.rsplit_once('@').map_or(typed, |(_, host)| host);
    if let Some(rest) = typed.strip_prefix('[')
        && let Some((host, port)) = rest.split_once("]:")
    {
        return lookup_name(host, port.parse().ok());
    }
    match typed.rsplit_once(':') {
        // One colon: `host:port`; more is an IPv6 address.
        Some((host, port)) if !host.contains(':') => match port.parse() {
            Ok(port) => lookup_name(host, Some(port)),
            Err(_) => lookup_name(host, None),
        },
        _ => lookup_name(typed, None),
    }
}

/// The hosts of `path`, in order; none when the file doesn't exist.
pub fn list(path: &Path) -> Result<Vec<KnownHost>, String> {
    let text = match std::fs::read(path) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("'{}' could not be read: {e}", path.display())),
    };
    Ok(text
        .lines()
        .enumerate()
        .filter_map(|(index, line)| parse_line(line).map(|entry| (index, entry)))
        .map(|(index, entry)| {
            let fingerprint = PublicKey::from_openssh(&format!("{} {}", entry.key_type, entry.key))
                .map(|key| key.fingerprint(HashAlg::Sha256).to_string())
                .unwrap_or_default();
            let patterns: Vec<String> = entry
                .patterns
                .split(',')
                .map(|pattern| {
                    if pattern.starts_with("|1|") {
                        "(hashed)".to_string()
                    } else {
                        pattern.to_string()
                    }
                })
                .collect();
            KnownHost {
                line: index + 1,
                hashed: entry.patterns.split(',').all(|p| p.starts_with("|1|")),
                patterns,
                marker: entry.marker.map(str::to_string),
                key_type: entry.key_type.to_string(),
                fingerprint,
            }
        })
        .collect())
}

/// The fields of a key line; `None` for a comment, a blank line or one that isn't a key.
struct Line<'a> {
    marker: Option<&'a str>,
    patterns: &'a str,
    key_type: &'a str,
    key: &'a str,
}

fn parse_line(line: &str) -> Option<Line<'_>> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let mut fields = line.split_whitespace();
    let mut first = fields.next()?;
    let marker = if first.starts_with('@') {
        let marker = first;
        first = fields.next()?;
        Some(marker)
    } else {
        None
    };
    Some(Line {
        marker,
        patterns: first,
        key_type: fields.next()?,
        key: fields.next()?,
    })
}

/// Whether one of `patterns` (a line's comma-separated list) is `name` (a [`lookup_name`]),
/// written as it is or hashed. Negated and wildcard patterns never are.
fn names(patterns: &str, name: &str) -> bool {
    patterns.split(',').any(|pattern| {
        if let Some(hashed) = pattern.strip_prefix("|1|") {
            hashed_is(hashed, name)
        } else {
            !pattern.starts_with('!')
                && !pattern.contains(['*', '?'])
                && pattern.eq_ignore_ascii_case(name)
        }
    })
}

/// Whether `salt|hash` (both base64) is the hash of `name`.
fn hashed_is(salt_and_hash: &str, name: &str) -> bool {
    let Some((salt, hash)) = salt_and_hash.split_once('|') else {
        return false;
    };
    let (Ok(salt), Ok(hash)) = (Base64::decode_vec(salt), Base64::decode_vec(hash)) else {
        return false;
    };
    let Ok(mut mac) = <Hmac<sha1::Sha1> as KeyInit>::new_from_slice(&salt) else {
        return false;
    };
    mac.update(name.as_bytes());
    mac.verify_slice(&hash).is_ok()
}

/// Whether `path` has a line for `host` (as [`lookup_name_of`] reads it).
pub fn knows(path: &Path, host: &str) -> Result<bool, String> {
    let name = lookup_name_of(host);
    let text = match std::fs::read(path) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(format!("'{}' could not be read: {e}", path.display())),
    };
    Ok(text
        .lines()
        .filter_map(parse_line)
        .any(|line| line.marker.is_none() && names(line.patterns, &name)))
}

/// Removes the key lines of `host` (as [`lookup_name_of`] reads it) from `path`, as
/// `ssh-keygen -R` does, and says how many went; `@revoked` and `@cert-authority` lines stay. Everything else stays byte for byte; the file
/// is replaced in one step (a new file renamed over it), and left untouched when nothing goes.
pub fn remove_host(path: &Path, host: &str) -> Result<usize, String> {
    let name = lookup_name_of(host);
    if name.is_empty() {
        return Err("No host to remove".to_string());
    }
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(format!("'{}' could not be read: {e}", path.display())),
    };
    let mut kept = Vec::with_capacity(bytes.len());
    let mut removed = 0;
    for line in bytes.split_inclusive(|&b| b == b'\n') {
        let text = String::from_utf8_lossy(line);
        // A revoked key (`@revoked`) or a certificate authority (`@cert-authority`) stays, as
        // `ssh-keygen -R` keeps them: removing the host must not trust a revoked key again.
        if parse_line(&text)
            .is_some_and(|line| line.marker.is_none() && names(line.patterns, &name))
        {
            removed += 1;
        } else {
            kept.extend_from_slice(line);
        }
    }
    if removed == 0 {
        return Ok(0);
    }
    replace_file(path, &kept)
        .map_err(|e| format!("'{}' could not be written: {e}", path.display()))?;
    Ok(removed)
}

/// Writes `contents` to a new file next to `path` and renames it over `path`, keeping its
/// permissions: a reader sees the old file or the new one, never half of it. A `known_hosts`
/// that is a link (to a dotfiles folder) stays one: the file it points to is the one replaced.
fn replace_file(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let target = if std::fs::symlink_metadata(path)?.file_type().is_symlink() {
        std::fs::canonicalize(path)?
    } else {
        path.to_path_buf()
    };
    let path = target.as_path();
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temp = dir.join(format!(".{name}.ctrlgit-{}", std::process::id()));
    let written = (|| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        file.write_all(contents)?;
        file.sync_all()?;
        drop(file);
        #[cfg(unix)]
        std::fs::set_permissions(&temp, std::fs::metadata(path)?.permissions())?;
        std::fs::rename(&temp, path)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    const ED25519: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
    const ECDSA: &str = "ecdsa-sha2-nistp256 AAAAE2VjZHNhLXNoYTItbmlzdHAyNTYAAAAIbmlzdHAyNTYAAABBBEmKSENjQEezOmxkZMy7opKgwFB9nkt5YRrYMjNuG5N87uRgg6CLrbo5wAdT/y6v0mKV0U2w0WZ2YB/++Tpockg=";

    /// The hashed name of `name` with `salt`, as `ssh-keygen -H` writes it.
    fn hashed(name: &str, salt: &[u8]) -> String {
        let mut mac = <Hmac<sha1::Sha1> as KeyInit>::new_from_slice(salt).unwrap();
        mac.update(name.as_bytes());
        format!(
            "|1|{}|{}",
            Base64::encode_string(salt),
            Base64::encode_string(&mac.finalize().into_bytes())
        )
    }

    fn file(name: &str, text: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ctrlgit-known-hosts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("known_hosts");
        std::fs::write(&path, text).unwrap();
        path
    }

    #[test]
    fn typed_hosts_are_looked_up_as_ssh_writes_them() {
        assert_eq!(lookup_name_of("GitHub.com"), "github.com");
        assert_eq!(lookup_name_of("git@github.com"), "github.com");
        assert_eq!(lookup_name_of("git.corp:2222"), "[git.corp]:2222");
        assert_eq!(lookup_name_of("[git.corp]:2222"), "[git.corp]:2222");
        assert_eq!(lookup_name_of("git.corp:22"), "git.corp");
        assert_eq!(lookup_name_of("::1"), "::1");
    }

    #[test]
    fn hosts_are_listed_with_their_fingerprints_and_hashed_names_hidden() {
        let text = format!(
            "# a comment\n\ngithub.com,140.82.121.4 {ED25519}\n{} {ECDSA} added by ssh\n@cert-authority *.corp {ED25519}\n",
            hashed("[git.corp]:2222", b"0123456789abcdefghij")
        );
        let path = file("list", &text);
        let hosts = list(&path).unwrap();
        assert_eq!(hosts.len(), 3);
        assert_eq!(hosts[0].line, 3);
        assert_eq!(hosts[0].patterns, ["github.com", "140.82.121.4"]);
        assert!(!hosts[0].hashed);
        assert_eq!(hosts[0].key_type, "ssh-ed25519");
        assert!(hosts[0].fingerprint.starts_with("SHA256:"));
        assert_eq!(hosts[1].patterns, ["(hashed)"]);
        assert!(hosts[1].hashed);
        assert_eq!(hosts[2].marker.as_deref(), Some("@cert-authority"));
        assert!(knows(&path, "git.corp:2222").unwrap());
        assert!(!knows(&path, "git.corp").unwrap());
        assert!(list(&path.with_file_name("missing")).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn removing_a_host_takes_its_lines_hashed_or_not_and_keeps_every_other_byte() {
        let text = format!(
            "# keep this comment\r\ngithub.com,140.82.121.4 {ED25519}\r\n\r\n{} {ECDSA}\r\ngitlab.com {ED25519}\r\n*.github.com {ECDSA}\r\n!github.com,* {ECDSA}\r\n{} {ED25519}",
            hashed("github.com", b"saltsaltsaltsaltsalt"),
            hashed("github.com", b"another salt, longer")
        );
        let path = file("remove", &text);
        assert_eq!(remove_host(&path, "GitHub.com").unwrap(), 3);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            format!(
                "# keep this comment\r\n\r\ngitlab.com {ED25519}\r\n*.github.com {ECDSA}\r\n!github.com,* {ECDSA}\r\n"
            )
        );
        // Nothing to remove: the file is not even rewritten.
        let before = std::fs::metadata(&path).unwrap().modified().unwrap();
        assert_eq!(remove_host(&path, "bitbucket.org").unwrap(), 0);
        assert_eq!(
            std::fs::metadata(&path).unwrap().modified().unwrap(),
            before
        );
        assert_eq!(
            std::fs::read_dir(path.parent().unwrap()).unwrap().count(),
            1,
            "no temporary file is left"
        );
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_host_on_another_port_is_a_host_of_its_own() {
        let text = format!("git.corp {ED25519}\n[git.corp]:2222 {ECDSA}\n");
        let path = file("port", &text);
        assert_eq!(remove_host(&path, "[git.corp]:2222").unwrap(), 1);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            format!("git.corp {ED25519}\n")
        );
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_revoked_key_and_a_certificate_authority_stay_when_their_host_goes() {
        let text = format!(
            "git.corp {ED25519}\n@revoked git.corp {ECDSA}\n@cert-authority git.corp {ED25519}\n"
        );
        let path = file("markers", &text);
        assert_eq!(remove_host(&path, "git.corp").unwrap(), 1);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            format!("@revoked git.corp {ECDSA}\n@cert-authority git.corp {ED25519}\n")
        );
        assert!(
            !knows(&path, "git.corp").unwrap(),
            "a revoked key is no known key"
        );
        assert_eq!(remove_host(&path, "git.corp").unwrap(), 0);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_known_hosts_that_is_a_link_stays_a_link() {
        let target = file(
            "link",
            &format!("git.corp {ED25519}\ngitlab.com {ED25519}\n"),
        );
        let dir = target.parent().unwrap().to_path_buf();
        let link = dir.join("known_hosts_link");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&target, &link).unwrap();
        #[cfg(windows)]
        if let Err(error) = std::os::windows::fs::symlink_file(&target, &link) {
            // Links need Developer Mode or an administrator on Windows.
            eprintln!("no link could be made ({error}): skipped");
            let _ = std::fs::remove_dir_all(dir);
            return;
        }
        assert_eq!(remove_host(&link, "git.corp").unwrap(), 1);
        assert!(
            std::fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink(),
            "the link is still a link"
        );
        assert_eq!(
            std::fs::read_to_string(&target).unwrap(),
            format!("gitlab.com {ED25519}\n"),
            "the file it points to has the change"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
