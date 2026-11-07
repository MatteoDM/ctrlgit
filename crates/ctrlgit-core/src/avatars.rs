//! Authors' profile pictures, as GitKraken shows them on the graph: where a commit's email has
//! one, a cache of the downloaded files, and the download itself.
//!
//! Git keeps only a name and an email per commit, so the picture is found from the email with no
//! server of ours: an address GitHub gives to hide the real one
//! (`<id>+<login>@users.noreply.github.com`) has its account's picture at a fixed address, any
//! other has the one its owner put on [Gravatar](https://gravatar.com) (what GitKraken and most
//! git hosts show), asked by the SHA-256 of the address with `d=404`, so an address without one
//! answers 404 instead of a generated image and the initials stay.
//!
//! Downloads run one `curl` for a whole batch (`curl` ships with Windows 10+, macOS and every
//! Linux desktop): no TLS library to build, the system's certificates (a company proxy that
//! inspects TLS is trusted on Windows as in the browser), and the proxy git itself uses.
//! Files are kept in the user's cache folder for [`PICTURE_TTL`]; an address with no picture
//! is asked again after [`NO_PICTURE_TTL`]; offline, the last picture downloaded is shown.

use directories::BaseDirs;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

/// Pixels asked for: twice the largest avatar drawn (32 points in the inspector), for zoom.
pub const PICTURE_SIZE: u32 = 64;
/// A downloaded picture is used without asking again for a week.
pub const PICTURE_TTL: Duration = Duration::from_secs(7 * 24 * 3600);
/// An address without a picture is asked again after half a day: someone who just set up
/// Gravatar sees it the same day.
pub const NO_PICTURE_TTL: Duration = Duration::from_secs(12 * 3600);
/// Addresses per `curl` process, so a command line stays far from Windows' 32 767 characters.
pub const BATCH_SIZE: usize = 40;

/// The address an email's picture is downloaded from, `None` when it can't have one.
pub fn picture_url(email: &str) -> Option<String> {
    let email = email.trim().to_lowercase();
    let (local, domain) = email.rsplit_once('@')?;
    if local.is_empty() || domain.is_empty() {
        return None;
    }
    if domain == "users.noreply.github.com" {
        // `<id>+<login>@…` since 2017, `<login>@…` before.
        return Some(match local.split_once('+') {
            Some((id, _)) if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) => {
                format!("https://avatars.githubusercontent.com/u/{id}?s={PICTURE_SIZE}&v=4")
            }
            _ => format!(
                "https://github.com/{}.png?size={PICTURE_SIZE}",
                url_component(local)
            ),
        });
    }
    Some(format!(
        "https://gravatar.com/avatar/{}?s={PICTURE_SIZE}&d=404",
        hex_sha256(&email)
    ))
}

fn hex_sha256(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// A login is letters, digits and `-`, but `[bot]` accounts and hand-written emails aren't.
fn url_component(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// The folder pictures are kept in: the user's cache folder, or the test area's when
/// [`crate::config::CONFIG_DIR_ENV`] is set.
pub fn cache_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os(crate::config::CONFIG_DIR_ENV).filter(|dir| !dir.is_empty())
    {
        PathBuf::from(dir).join("avatars")
    } else if let Some(base_dirs) = BaseDirs::new() {
        base_dirs.cache_dir().join("ctrlgit").join("avatars")
    } else {
        PathBuf::from(".cache/ctrlgit/avatars")
    }
}

/// What is known about an email's picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Picture {
    /// The downloaded file, as the server sent it (PNG, JPEG or GIF).
    Found(Vec<u8>),
    /// The address has no picture (or can't have one).
    None,
    /// No answer (offline, a timeout, `curl` missing) and nothing downloaded before: ask later.
    Unreachable,
}

/// How one download of a batch ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Download {
    /// The file was written where it was asked.
    Saved,
    /// The server says there is no such picture (404, 410).
    Missing,
    /// Anything else: no network, a timeout, a server error.
    Failed,
}

/// Downloads every `(url, destination)` and says how each ended, in the same order.
pub type Fetch<'a> = dyn Fn(&[(String, PathBuf)]) -> Vec<Download> + 'a;

/// The pictures of `emails`, in the same order: from the cache while it is fresh, the others
/// downloaded by one call of `fetch` (per [`BATCH_SIZE`]) and kept in `dir`.
pub fn pictures(emails: &[String], dir: &Path, fetch: &Fetch<'_>) -> Vec<Picture> {
    pictures_cached_first(emails, dir, fetch, &mut |_, _| {})
}

/// [`pictures`], telling `cached` each picture found in the cache (even a stale one) before
/// downloading the others: a slow network doesn't hold back what is already on disk.
pub fn pictures_cached_first(
    emails: &[String],
    dir: &Path,
    fetch: &Fetch<'_>,
    cached_answer: &mut dyn FnMut(usize, &Picture),
) -> Vec<Picture> {
    let now = SystemTime::now();
    let mut answers = vec![Picture::Unreachable; emails.len()];
    // (index in `emails`, url, the file it is kept in)
    let mut wanted = Vec::new();
    for (index, email) in emails.iter().enumerate() {
        let Some(url) = picture_url(email) else {
            answers[index] = Picture::None;
            continue;
        };
        let file = dir.join(hex_sha256(&url));
        match cached(&file, now) {
            Some((picture, true)) => {
                cached_answer(index, &picture);
                answers[index] = picture;
            }
            Some((picture, false)) => {
                // Stale: shown until the new download answers, and kept if it fails.
                cached_answer(index, &picture);
                answers[index] = picture;
                wanted.push((index, url, file));
            }
            None => wanted.push((index, url, file)),
        }
    }
    if wanted.is_empty() {
        return answers;
    }
    let _ = fs::create_dir_all(dir);
    for chunk in wanted.chunks(BATCH_SIZE) {
        let jobs: Vec<(String, PathBuf)> = chunk
            .iter()
            .map(|(_, url, file)| (url.clone(), part_file(file)))
            .collect();
        let results = fetch(&jobs);
        for (job, ((index, _, file), (_, part))) in chunk.iter().zip(&jobs).enumerate() {
            match results.get(job).copied().unwrap_or(Download::Failed) {
                Download::Saved => match fs::read(part) {
                    Ok(bytes) if !bytes.is_empty() => {
                        let _ = fs::rename(part, file.with_extension("img"));
                        let _ = fs::remove_file(file.with_extension("none"));
                        answers[*index] = Picture::Found(bytes);
                    }
                    _ => {
                        let _ = fs::remove_file(part);
                    }
                },
                Download::Missing => {
                    let _ = fs::write(file.with_extension("none"), b"");
                    let _ = fs::remove_file(file.with_extension("img"));
                    answers[*index] = Picture::None;
                }
                Download::Failed => {
                    let _ = fs::remove_file(part);
                }
            }
        }
    }
    answers
}

fn part_file(file: &Path) -> PathBuf {
    file.with_extension("part")
}

/// The cached answer for `file` (without extension) and whether it is still fresh.
fn cached(file: &Path, now: SystemTime) -> Option<(Picture, bool)> {
    let age = |path: &Path| -> Option<Duration> {
        let modified = fs::metadata(path).ok()?.modified().ok()?;
        Some(now.duration_since(modified).unwrap_or_default())
    };
    let image = file.with_extension("img");
    if let Some(age) = age(&image) {
        let bytes = fs::read(&image).ok().filter(|bytes| !bytes.is_empty())?;
        return Some((Picture::Found(bytes), age < PICTURE_TTL));
    }
    let none = file.with_extension("none");
    age(&none).map(|age| (Picture::None, age < NO_PICTURE_TTL))
}

/// The proxy git uses (`http.proxy`), for `curl` to reach the network the same way; `curl`
/// reads `HTTPS_PROXY` and `NO_PROXY` itself.
pub fn git_http_proxy(repo_root: &str) -> Option<String> {
    crate::git::exec::git_exec(repo_root, &["config", "--get", "http.proxy"])
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// Downloads `jobs` with one `curl` process, several at once.
pub fn curl_fetch(jobs: &[(String, PathBuf)], proxy: Option<&str>) -> Vec<Download> {
    if jobs.is_empty() {
        return Vec::new();
    }
    match run_curl(jobs, proxy, true) {
        // curl before 7.66 (2019) doesn't know --parallel: one at a time, still one process.
        CurlRun::UnknownOption => match run_curl(jobs, proxy, false) {
            CurlRun::Done(results) => results,
            _ => vec![Download::Failed; jobs.len()],
        },
        CurlRun::Done(results) => results,
        CurlRun::NotRun => vec![Download::Failed; jobs.len()],
    }
}

enum CurlRun {
    Done(Vec<Download>),
    UnknownOption,
    NotRun,
}

fn run_curl(jobs: &[(String, PathBuf)], proxy: Option<&str>, parallel: bool) -> CurlRun {
    let mut cmd = Command::new("curl");
    crate::git::exec::hide_console_window(&mut cmd);
    cmd.args([
        // First: not `~/.curlrc`, whose options would change these.
        "-q",
        "--silent",
        "--show-error",
        "--fail",
        "--location",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--connect-timeout",
        "8",
        "--max-time",
        "20",
        "--user-agent",
        concat!("CtrlGit/", env!("CARGO_PKG_VERSION")),
        // One line per download: "<status> <file>"; 000 when nothing answered.
        "--write-out",
        "%{http_code} %{filename_effective}\\n",
    ]);
    if parallel {
        cmd.args(["--parallel", "--parallel-max", "8"]);
    }
    // In the environment, not on the command line, which any user of the machine can read: a
    // proxy URL may hold a password. Only https is fetched (`--proto =https`).
    // Both spellings: curl reads `https_proxy` first, and the one git uses must win as
    // `--proxy` did.
    if let Some(proxy) = proxy {
        cmd.env("https_proxy", proxy).env("HTTPS_PROXY", proxy);
    }
    // Files by their bare name from their folder: curl writes the names back in the console's
    // encoding, which on Windows can't spell every user folder.
    let folder = jobs[0]
        .1
        .parent()
        .filter(|folder| jobs.iter().all(|(_, file)| file.parent() == Some(*folder)));
    if let Some(folder) = folder {
        cmd.current_dir(folder);
    }
    let named: Vec<(String, PathBuf)> = jobs
        .iter()
        .map(|(url, file)| {
            let name = folder
                .and_then(|_| file.file_name())
                .map_or_else(|| file.clone(), PathBuf::from);
            (url.clone(), name)
        })
        .collect();
    for (url, file) in &named {
        cmd.arg("--output").arg(file).arg(url);
    }
    cmd.stdin(std::process::Stdio::null());
    let Ok(output) = cmd.output() else {
        return CurlRun::NotRun;
    };
    let stderr = String::from_utf8_lossy(&output.stderr);
    if output.status.code() == Some(2) && stderr.contains("parallel") {
        return CurlRun::UnknownOption;
    }
    CurlRun::Done(read_write_out(
        &String::from_utf8_lossy(&output.stdout),
        &named,
    ))
}

/// The result of each job from curl's `--write-out` lines, matched by file (with --parallel
/// they come in the order downloads end).
fn read_write_out(stdout: &str, jobs: &[(String, PathBuf)]) -> Vec<Download> {
    let mut results = vec![Download::Failed; jobs.len()];
    for line in stdout.lines() {
        let Some((code, file)) = line.split_once(' ') else {
            continue;
        };
        let Some(index) = jobs
            .iter()
            .position(|(_, path)| path.as_os_str() == std::ffi::OsStr::new(file))
        else {
            continue;
        };
        results[index] = match code {
            "200" => Download::Saved,
            "404" | "410" => Download::Missing,
            _ => Download::Failed,
        };
    }
    results
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ctrlgit_avatars_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn an_email_is_asked_to_gravatar_by_the_sha256_of_its_trimmed_lowercase_form() {
        // The example of Gravatar's documentation.
        let url = picture_url("  MyEmailAddress@example.com ").expect("an address");
        assert_eq!(
            url,
            "https://gravatar.com/avatar/84059b07d4be67b806386c0aad8070a23f18836bbaae342275dc0a83414c32ee?s=64&d=404"
        );
        assert_eq!(picture_url("not an address"), None);
        assert_eq!(picture_url("@example.com"), None);
        assert_eq!(picture_url(""), None);
    }

    #[test]
    fn github_private_addresses_go_straight_to_the_account_picture() {
        assert_eq!(
            picture_url("49699333+dependabot[bot]@users.noreply.github.com").as_deref(),
            Some("https://avatars.githubusercontent.com/u/49699333?s=64&v=4")
        );
        assert_eq!(
            picture_url("octocat@users.noreply.github.com").as_deref(),
            Some("https://github.com/octocat.png?size=64")
        );
        assert_eq!(
            picture_url("web-flow[bot]@users.noreply.github.com").as_deref(),
            Some("https://github.com/web-flow%5Bbot%5D.png?size=64")
        );
    }

    #[test]
    fn a_picture_is_downloaded_once_and_then_read_from_the_cache() {
        let dir = scratch("once");
        let calls = AtomicUsize::new(0);
        let fetch = |jobs: &[(String, PathBuf)]| {
            calls.fetch_add(1, Ordering::SeqCst);
            jobs.iter()
                .map(|(url, file)| {
                    if url.contains("gravatar") {
                        fs::write(file, b"picture").expect("write download");
                        Download::Saved
                    } else {
                        Download::Missing
                    }
                })
                .collect()
        };
        let emails = vec![
            "ada@example.com".to_string(),
            "1+bot@users.noreply.github.com".to_string(),
            "nobody".to_string(),
        ];
        let first = pictures(&emails, &dir, &fetch);
        assert_eq!(
            first,
            vec![
                Picture::Found(b"picture".to_vec()),
                Picture::None,
                Picture::None
            ]
        );
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "one call for the whole batch"
        );

        let again = pictures(&emails, &dir, &fetch);
        assert_eq!(again, first);
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "both answers come from the cache"
        );
        let leftovers = fs::read_dir(&dir)
            .expect("cache folder")
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "part"))
            .count();
        assert_eq!(leftovers, 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn offline_nothing_is_remembered_and_the_last_picture_is_kept() {
        let dir = scratch("offline");
        let emails = vec!["ada@example.com".to_string()];
        let offline = |jobs: &[(String, PathBuf)]| vec![Download::Failed; jobs.len()];
        assert_eq!(
            pictures(&emails, &dir, &offline),
            vec![Picture::Unreachable]
        );

        let online = |jobs: &[(String, PathBuf)]| {
            jobs.iter()
                .map(|(_, file)| {
                    fs::write(file, b"v1").expect("write download");
                    Download::Saved
                })
                .collect()
        };
        assert_eq!(
            pictures(&emails, &dir, &online),
            vec![Picture::Found(b"v1".to_vec())]
        );

        // A week later the picture is stale: asked again, and kept while the network is down.
        let image = dir
            .join(hex_sha256(&picture_url(&emails[0]).unwrap()))
            .with_extension("img");
        let old = SystemTime::now() - PICTURE_TTL - Duration::from_secs(60);
        fs::File::options()
            .write(true)
            .open(&image)
            .and_then(|file| file.set_modified(old))
            .expect("age the cached picture");
        let asked = Mutex::new(0);
        let offline_counting = |jobs: &[(String, PathBuf)]| {
            *asked.lock().unwrap() += jobs.len();
            vec![Download::Failed; jobs.len()]
        };
        assert_eq!(
            pictures(&emails, &dir, &offline_counting),
            vec![Picture::Found(b"v1".to_vec())]
        );
        assert_eq!(*asked.lock().unwrap(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Reaches Gravatar and GitHub for real: `cargo test -p ctrlgit-core --lib avatars -- --ignored`.
    #[test]
    #[ignore = "needs the network"]
    fn curl_downloads_pictures_and_tells_a_missing_one() {
        let dir = scratch("curl");
        let emails = vec![
            // Gravatar's founder, whose picture its documentation shows.
            "beau@dentedreality.com.au".to_string(),
            "583231+octocat@users.noreply.github.com".to_string(),
            "nobody-at-all-4f1c@example.invalid".to_string(),
        ];
        let found = pictures(&emails, &dir, &|jobs| curl_fetch(jobs, None));
        assert!(
            matches!(&found[0], Picture::Found(bytes) if bytes.starts_with(b"\x89PNG") || bytes.starts_with(&[0xFF, 0xD8]))
        );
        assert!(matches!(&found[1], Picture::Found(_)));
        assert_eq!(found[2], Picture::None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn curl_lines_are_matched_to_their_file_whatever_the_order() {
        let jobs = vec![
            ("https://a".to_string(), PathBuf::from("/c/a b.part")),
            ("https://b".to_string(), PathBuf::from("/c/b.part")),
            ("https://c".to_string(), PathBuf::from("/c/c.part")),
        ];
        let out = "404 /c/b.part\n200 /c/a b.part\n000 /c/c.part\n";
        assert_eq!(
            read_write_out(out, &jobs),
            vec![Download::Saved, Download::Missing, Download::Failed]
        );
    }
}
