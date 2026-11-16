//! The latest release of CtrlGit on GitHub, to say when a newer version is out. Read with one
//! `curl` (the forge requests' [`crate::forge::curl_request`]) from GitHub's REST API, which
//! lists only published releases: no draft, no pre-release. CtrlGit never updates itself.

use serde::{Deserialize, Serialize};

/// Where CtrlGit's releases are published.
pub const RELEASES_REPOSITORY: &str = "MatteoDM/ctrlgit";

/// How long a request may take: it runs on a thread, the window never waits for it.
const TIMEOUT_SECS: u32 = 20;

/// A release of CtrlGit: its version (`0.22.0`, without the tag's `v`) and its page.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    pub version: String,
    pub url: String,
}

/// The page of the releases, where a release whose page the API did not give is found.
pub fn releases_page() -> String {
    format!("https://github.com/{RELEASES_REPOSITORY}/releases")
}

/// Reads the latest release on GitHub. The repository may be private: the request carries the
/// github.com token CtrlGit already sends there (the GitHub account of Settings, `GH_TOKEN`,
/// the GitHub CLI's), and goes without one when there is none. An error is a sentence for the
/// status bar.
pub fn latest_release() -> Result<Release, String> {
    let url = format!("https://api.github.com/repos/{RELEASES_REPOSITORY}/releases/latest");
    let user_agent = format!("CtrlGit/{}", crate::config::APP_VERSION);
    let token =
        crate::forge::get_saved_forge_token(crate::forge::ForgeProvider::GitHub, "github.com")
            .or_else(|| crate::ci_status::gh_cli_token("github.com"));
    let authorization = token.as_ref().map(|token| format!("Bearer {token}"));
    let mut headers = vec![
        ("Accept", "application/vnd.github+json"),
        ("User-Agent", user_agent.as_str()),
        ("X-GitHub-Api-Version", "2022-11-28"),
    ];
    if let Some(authorization) = &authorization {
        headers.push(("Authorization", authorization.as_str()));
    }
    let (body, status, _) = crate::forge::curl_request(&url, &headers, None, true, TIMEOUT_SECS)?;
    if status == 401 && token.is_some() {
        // An expired token: the releases of a public repository are read without one, as CI
        // status does, rather than failing every day.
        headers.retain(|(name, _)| *name != "Authorization");
        let (body, status, _) =
            crate::forge::curl_request(&url, &headers, None, true, TIMEOUT_SECS)?;
        return answer(status, &body, false);
    }
    answer(status, &body, token.is_some())
}

/// What GitHub's answer says: the release, or why there is none.
fn answer(status: u16, body: &[u8], with_token: bool) -> Result<Release, String> {
    match status {
        200 => parse_release(body),
        // GitHub answers 404, not 401, for a private repository it doesn't show you.
        404 if with_token => Err(format!(
            "GitHub shows no release of {RELEASES_REPOSITORY} to your GitHub account"
        )),
        404 => Err(format!(
            "GitHub shows no release of {RELEASES_REPOSITORY}: the repository may be private; add your GitHub account in Settings → Cloud & Forge Integrations"
        )),
        401 => Err("GitHub refused the GitHub account's token (HTTP 401)".to_string()),
        403 | 429 => Err("GitHub refused the request for now (rate limit); try again later".into()),
        other => Err(format!("GitHub answered HTTP {other}")),
    }
}

/// The release in the API's answer (`tag_name`, `html_url`). A page that is not on GitHub's
/// pages of CtrlGit's releases is replaced by the releases page: the link opens in the browser.
pub fn parse_release(body: &[u8]) -> Result<Release, String> {
    #[derive(Deserialize)]
    struct Answer {
        tag_name: String,
        #[serde(default)]
        html_url: String,
    }
    let answer: Answer = serde_json::from_slice(body)
        .map_err(|error| format!("GitHub's answer could not be read: {error}"))?;
    let version = answer
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    if parse_version(&version).is_none() {
        return Err(format!(
            "The latest release has no version number ('{}')",
            answer.tag_name
        ));
    }
    let releases = releases_page();
    let url = if answer.html_url.starts_with(&format!("{releases}/")) {
        answer.html_url
    } else {
        releases
    };
    Ok(Release { version, url })
}

/// `major.minor.patch` and whether it is a final release (no `-beta.1` after it), so that
/// `0.22.0` comes after `0.22.0-beta.1`. `None` when it is no version.
fn parse_version(version: &str) -> Option<(u64, u64, u64, bool)> {
    let version = version.trim().trim_start_matches(['v', 'V']);
    let version = version.split('+').next().unwrap_or_default();
    let (numbers, pre) = match version.split_once('-') {
        Some((numbers, pre)) => (numbers, !pre.is_empty()),
        None => (version, false),
    };
    let mut parts = numbers.split('.').map(|part| part.parse::<u64>().ok());
    let major = parts.next()??;
    let minor = parts.next().unwrap_or(Some(0))?;
    let patch = parts.next().unwrap_or(Some(0))?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch, !pre))
}

/// Whether `latest` is a newer version than `current`. Anything not a version is not newer.
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(latest), Some(current)) => latest > current,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_newer_version_is_told_from_the_same_or_an_older_one() {
        assert!(is_newer("0.22.0", "0.21.0"));
        assert!(is_newer("v1.0.0", "0.21.9"));
        assert!(is_newer("0.21.10", "0.21.9"), "numbers, not text");
        assert!(
            is_newer("0.22.0", "0.22.0-beta.1"),
            "the release after its beta"
        );
        assert!(!is_newer("0.22.0-beta.1", "0.22.0"));
        assert!(!is_newer("0.21.0", "0.21.0"));
        assert!(!is_newer("0.20.5", "0.21.0"));
        assert!(!is_newer("nightly", "0.21.0"));
        assert!(!is_newer("0.22.0", "dev"));
    }

    #[test]
    fn the_release_is_read_from_the_api_answer() {
        let body = br#"{"tag_name":"v0.22.0","html_url":"https://github.com/MatteoDM/ctrlgit/releases/tag/v0.22.0","draft":false}"#;
        assert_eq!(
            parse_release(body),
            Ok(Release {
                version: "0.22.0".into(),
                url: "https://github.com/MatteoDM/ctrlgit/releases/tag/v0.22.0".into(),
            })
        );
    }

    #[test]
    fn a_private_repository_without_a_token_says_how_to_see_it() {
        let without = answer(404, b"{}", false).unwrap_err();
        assert!(without.contains("Settings"), "{without}");
        let with = answer(404, b"{}", true).unwrap_err();
        assert!(with.contains("your GitHub account"), "{with}");
        let ok = answer(200, br#"{"tag_name":"v1.2.3"}"#, false).unwrap();
        assert_eq!(ok.version, "1.2.3");
    }

    #[test]
    fn a_page_elsewhere_or_a_tag_without_a_version_is_not_trusted() {
        let body = br#"{"tag_name":"v0.22.0","html_url":"https://example.com/x"}"#;
        assert_eq!(parse_release(body).unwrap().url, releases_page());
        let body = br#"{"tag_name":"latest","html_url":""}"#;
        assert!(parse_release(body).is_err());
        assert!(parse_release(b"<html>").is_err());
    }
}
