//! Links in commit messages (GitLens *autolinks*, Fork): `#123` and `!45` to the pull request,
//! merge request, issue or work item of the repository's service, and the user's own rules
//! (`ABC-123` to a Jira server); and the page of a commit on its service.

use crate::forge::{ForgeProvider, ForgeRemoteInfo, forge_web_base, url_encode_component};
use serde::{Deserialize, Serialize};

/// A rule of the user's (`ctrlgit.forge.autolinks`): text starting with `prefix` and followed
/// by a number links to `url`, with `<num>` replaced by the number (GitLens' format).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutolinkRule {
    pub prefix: String,
    pub url: String,
}

impl AutolinkRule {
    /// Why the rule links nothing, said where it is typed; `None` when it works.
    pub fn problem(&self) -> Option<&'static str> {
        let prefix = self.prefix.trim();
        let url = self.url.trim();
        if prefix.is_empty() {
            Some("Type the text before the number, such as ABC-")
        } else if prefix.chars().any(char::is_whitespace) {
            Some("The prefix can't contain spaces")
        } else if !url.contains("<num>") {
            Some("The address needs <num> where the number goes")
        } else if !crate::forge::is_web_url(&url.replace("<num>", "1")) {
            Some("The address must start with https:// or http://")
        } else {
            None
        }
    }
}

/// A reference found in a commit message, and where it leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Autolink {
    /// As written in the message: `#123`, `!45`, `ABC-123`.
    pub text: String,
    pub url: String,
}

/// The page of commit `sha` on the repository's service.
pub fn commit_url(info: &ForgeRemoteInfo, sha: &str) -> Option<String> {
    let sha = sha.trim();
    if sha.is_empty() || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let web = forge_web_base(&info.host);
    let project = info.project_path.trim_matches('/');
    Some(match info.provider {
        ForgeProvider::GitHub => format!("{web}/{project}/commit/{sha}"),
        ForgeProvider::GitLab => format!("{web}/{project}/-/commit/{sha}"),
        ForgeProvider::AzureDevOps => format!("{}/commit/{sha}", azure_repo_page(&web, project)),
        ForgeProvider::Bitbucket => format!("{web}/{project}/commits/{sha}"),
        ForgeProvider::BitbucketDataCenter => {
            format!("{}/commits/{sha}", data_center_repo_page(&web, project))
        }
        ForgeProvider::None => return None,
    })
}

/// The web page of an Azure DevOps repository, `…/<org>/<project>/_git/<repo>`.
fn azure_repo_page(web: &str, project: &str) -> String {
    match crate::forge::parse_azure_devops_coords(project) {
        Some((org, proj, repo)) if !org.is_empty() && !proj.is_empty() => {
            format!("{web}/{org}/{proj}/_git/{repo}")
        }
        _ => format!("{web}/{project}"),
    }
}

/// The web page of a Bitbucket Data Center repository, `…/projects/<KEY>/repos/<repo>` (a
/// personal one under `users/`).
fn data_center_repo_page(web: &str, project: &str) -> String {
    let (owner, repo) = project.rsplit_once('/').unwrap_or(("", project));
    let place = match owner.strip_prefix('~') {
        Some(user) => format!("users/{}", url_encode_component(user)),
        None => format!("projects/{}", url_encode_component(owner)),
    };
    format!("{web}/{place}/repos/{}", url_encode_component(repo))
}

/// Where `#<num>` leads on the repository's service: GitHub's issue or pull request (one
/// numbering, GitHub redirects), GitLab's issue, Bitbucket's pull request (its merge commits
/// say `pull request #12`), Azure DevOps' work item.
fn hash_reference(info: &ForgeRemoteInfo, number: &str) -> Option<String> {
    let web = forge_web_base(&info.host);
    let project = info.project_path.trim_matches('/');
    Some(match info.provider {
        ForgeProvider::GitHub => format!("{web}/{project}/issues/{number}"),
        ForgeProvider::GitLab => format!("{web}/{project}/-/issues/{number}"),
        ForgeProvider::Bitbucket => format!("{web}/{project}/pull-requests/{number}"),
        ForgeProvider::BitbucketDataCenter => format!(
            "{}/pull-requests/{number}",
            data_center_repo_page(&web, project)
        ),
        ForgeProvider::AzureDevOps => {
            let (org, proj, _) = crate::forge::parse_azure_devops_coords(project)?;
            format!("{web}/{org}/{proj}/_workitems/edit/{number}")
        }
        ForgeProvider::None => return None,
    })
}

/// Where `!<num>` leads: a GitLab merge request; nothing elsewhere.
fn bang_reference(info: &ForgeRemoteInfo, number: &str) -> Option<String> {
    (info.provider == ForgeProvider::GitLab).then(|| {
        format!(
            "{}/{}/-/merge_requests/{number}",
            forge_web_base(&info.host),
            info.project_path.trim_matches('/')
        )
    })
}

/// Whether the character before a reference lets it start there: the start of the text, a
/// space or punctuation, never a letter, digit or `/` (`abc#1`, `a/b#2`, `x!3` are not ones).
fn starts_a_word(before: Option<char>) -> bool {
    before.is_none_or(|c| !(c.is_alphanumeric() || matches!(c, '/' | '_' | '-' | '#' | '!')))
}

/// The digits at the start of `text`, if a reference can end after them (not followed by a
/// letter or a digit: `#12a` is not a reference).
fn leading_number(text: &str) -> Option<&str> {
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    let after = text[end..].chars().next();
    (end > 0 && after.is_none_or(|c| !(c.is_alphanumeric() || c == '_'))).then(|| &text[..end])
}

/// The references of `message`, in the order they appear, each once: the service's `#123` and
/// `!45` when the repository is on one, and the text the user's `rules` match (Jira's
/// `ABC-123`, compared without case as Jira does). A rule that `problem` refuses links nothing.
pub fn autolinks(
    message: &str,
    info: Option<&ForgeRemoteInfo>,
    rules: &[AutolinkRule],
) -> Vec<Autolink> {
    let rules: Vec<&AutolinkRule> = rules.iter().filter(|r| r.problem().is_none()).collect();
    let mut found: Vec<Autolink> = Vec::new();
    let mut push = |text: String, url: String| {
        if !found.iter().any(|link| link.text == text) {
            found.push(Autolink { text, url });
        }
    };
    let chars: Vec<(usize, char)> = message.char_indices().collect();
    for (position, &(index, c)) in chars.iter().enumerate() {
        let before = position
            .checked_sub(1)
            .and_then(|p| chars.get(p))
            .map(|&(_, c)| c);
        if !starts_a_word(before) {
            continue;
        }
        let rest = &message[index..];
        // The user's rules first: a prefix such as `#` or `GH-` of theirs wins over the service.
        let mut matched = false;
        for rule in &rules {
            let prefix = rule.prefix.trim();
            let Some(head) = rest.get(..prefix.len()) else {
                continue;
            };
            if !head.eq_ignore_ascii_case(prefix) {
                continue;
            }
            if let Some(number) = leading_number(&rest[prefix.len()..]) {
                push(
                    format!("{head}{number}"),
                    rule.url.trim().replace("<num>", number),
                );
                matched = true;
                break;
            }
        }
        if matched {
            continue;
        }
        let Some(info) = info else {
            continue;
        };
        let url = match c {
            '#' => leading_number(&rest[1..]).and_then(|n| Some((n, hash_reference(info, n)?))),
            '!' => leading_number(&rest[1..]).and_then(|n| Some((n, bang_reference(info, n)?))),
            _ => None,
        };
        if let Some((number, url)) = url {
            push(format!("{c}{number}"), url);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(provider: ForgeProvider, host: &str, project: &str) -> ForgeRemoteInfo {
        ForgeRemoteInfo {
            provider,
            host: host.into(),
            project_path: project.into(),
            remote_name: "origin".into(),
        }
    }

    const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

    #[test]
    fn each_service_names_the_page_of_a_commit() {
        let cases = [
            (
                info(ForgeProvider::GitHub, "github.com", "octo/repo"),
                format!("https://github.com/octo/repo/commit/{SHA}"),
            ),
            (
                info(ForgeProvider::GitLab, "gitlab.corp:8443", "group/sub/repo"),
                format!("https://gitlab.corp:8443/group/sub/repo/-/commit/{SHA}"),
            ),
            (
                info(
                    ForgeProvider::AzureDevOps,
                    "dev.azure.com",
                    "org/proj/_git/repo",
                ),
                format!("https://dev.azure.com/org/proj/_git/repo/commit/{SHA}"),
            ),
            (
                info(ForgeProvider::Bitbucket, "bitbucket.org", "team/repo"),
                format!("https://bitbucket.org/team/repo/commits/{SHA}"),
            ),
            (
                info(
                    ForgeProvider::BitbucketDataCenter,
                    "http://git.corp:7990/bitbucket",
                    "PROJ/repo",
                ),
                format!("http://git.corp:7990/bitbucket/projects/PROJ/repos/repo/commits/{SHA}"),
            ),
            (
                info(ForgeProvider::BitbucketDataCenter, "git.corp", "~jdoe/repo"),
                format!("https://git.corp/users/jdoe/repos/repo/commits/{SHA}"),
            ),
        ];
        for (info, url) in cases {
            assert_eq!(commit_url(&info, SHA).as_deref(), Some(url.as_str()));
        }
        let github = info(ForgeProvider::GitHub, "github.com", "octo/repo");
        assert_eq!(commit_url(&github, "not a sha"), None);
        assert_eq!(
            commit_url(&info(ForgeProvider::None, "example.com", "x/y"), SHA),
            None
        );
    }

    #[test]
    fn the_services_references_link_to_their_pages() {
        let github = info(ForgeProvider::GitHub, "github.com", "octo/repo");
        let links = autolinks(
            "Fix #12 and #12, see (#7). abc#3 x/y#4 #5a",
            Some(&github),
            &[],
        );
        assert_eq!(
            links,
            [
                Autolink {
                    text: "#12".into(),
                    url: "https://github.com/octo/repo/issues/12".into()
                },
                Autolink {
                    text: "#7".into(),
                    url: "https://github.com/octo/repo/issues/7".into()
                },
            ]
        );
        assert!(
            autolinks("Revert !45", Some(&github), &[]).is_empty(),
            "only GitLab has !"
        );

        let gitlab = info(ForgeProvider::GitLab, "gitlab.com", "g/p");
        let links = autolinks("Closes #3, merged in !45", Some(&gitlab), &[]);
        assert_eq!(links[0].url, "https://gitlab.com/g/p/-/issues/3");
        assert_eq!(links[1].url, "https://gitlab.com/g/p/-/merge_requests/45");

        let bitbucket = info(ForgeProvider::Bitbucket, "bitbucket.org", "team/repo");
        assert_eq!(
            autolinks("Merged in topic (pull request #12)", Some(&bitbucket), &[])[0].url,
            "https://bitbucket.org/team/repo/pull-requests/12"
        );
        let azure = info(
            ForgeProvider::AzureDevOps,
            "dev.azure.com",
            "org/proj/_git/repo",
        );
        assert_eq!(
            autolinks("Fixes #321", Some(&azure), &[])[0].url,
            "https://dev.azure.com/org/proj/_workitems/edit/321"
        );
        assert!(autolinks("Fixes #321", None, &[]).is_empty(), "no service");
    }

    #[test]
    fn the_users_rules_link_jira_keys_without_case() {
        let rules = [
            AutolinkRule {
                prefix: "ABC-".into(),
                url: "https://jira.corp/browse/ABC-<num>".into(),
            },
            AutolinkRule {
                prefix: "OPS-".into(),
                url: "no number here".into(),
            },
        ];
        let links = autolinks(
            "ABC-12: fix. Also abc-7, XABC-9, ABC-x, OPS-3 and #4",
            None,
            &rules,
        );
        assert_eq!(
            links,
            [
                Autolink {
                    text: "ABC-12".into(),
                    url: "https://jira.corp/browse/ABC-12".into()
                },
                Autolink {
                    text: "abc-7".into(),
                    url: "https://jira.corp/browse/ABC-7".into()
                },
            ]
        );
        assert_eq!(rules[0].problem(), None);
        assert!(rules[1].problem().is_some());
        assert!(
            AutolinkRule {
                prefix: "A B".into(),
                url: "https://x/<num>".into()
            }
            .problem()
            .is_some()
        );
        assert!(
            AutolinkRule {
                prefix: "A-".into(),
                url: "javascript:<num>".into()
            }
            .problem()
            .is_some()
        );
    }
}
