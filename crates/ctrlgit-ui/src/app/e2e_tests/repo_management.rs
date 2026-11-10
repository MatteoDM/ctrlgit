//! The Repository Management window (Ctrl+Shift+O): its tabs, the hosting services of the Clone
//! tab with their namespaces and repositories, the search, the accounts connected from it, and
//! a clone started from an account's list. The services' APIs are a server on 127.0.0.1 and Git
//! Credential Manager a script: no network, no real GCM.

use super::*;
use ctrlgit_core::config::{AccountAuth, ForgeAccountConfig};
use ctrlgit_core::hosting::HostingKind;
use std::io::{BufRead, BufReader, Write as _};
use std::sync::{Arc, Mutex};

/// A REST API on 127.0.0.1: `answer(path, query)` gives each request's status and JSON body.
/// `requests` lists what was asked, path and query.
pub(super) struct FakeApi {
    pub base: String,
    pub requests: Arc<Mutex<Vec<String>>>,
}

impl FakeApi {
    pub fn start(answer: impl Fn(&str, &str) -> (u16, String) + Send + Sync + 'static) -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        let base = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&requests);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut reader = BufReader::new(stream.try_clone().expect("stream"));
                let mut first = String::new();
                let _ = reader.read_line(&mut first);
                let mut line = String::new();
                while reader.read_line(&mut line).unwrap_or(0) > 0 && !line.trim().is_empty() {
                    line.clear();
                }
                let target = first.split_whitespace().nth(1).unwrap_or("/").to_string();
                let (path, query) = target.split_once('?').unwrap_or((&target, ""));
                let (status, body) = answer(path, query);
                seen.lock().unwrap().push(target.clone());
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} Answer\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        Self { base, requests }
    }

    /// How many requests asked for `path`.
    pub fn asked(&self, path: &str) -> usize {
        self.requests
            .lock()
            .unwrap()
            .iter()
            .filter(|target| target.split('?').next() == Some(path))
            .count()
    }
}

/// `text` as a JSON string.
pub(super) fn json_text(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// A repository as GitHub's API lists it.
pub(super) fn github_repo(owner: &str, name: &str, clone_url: &str, flags: &str) -> String {
    format!(
        r#"{{"name":{},"full_name":{},"owner":{{"login":{}}},"description":{},"clone_url":{},"ssh_url":{},"html_url":"https://example.invalid","private":{},"archived":{},"default_branch":"main"}}"#,
        json_text(name),
        json_text(&format!("{owner}/{name}")),
        json_text(owner),
        json_text(&format!("The {name} repository")),
        json_text(clone_url),
        json_text(&format!("git@example.invalid:{owner}/{name}.git")),
        flags.contains("private"),
        flags.contains("archived"),
    )
}

/// The page asked for in a query (`page=3`), from 1.
fn page_of(query: &str) -> usize {
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix("page="))
        .and_then(|n| n.parse().ok())
        .unwrap_or(1)
}

/// A configuration whose GitHub.com account signs in with Git Credential Manager, the script
/// of `remotes.rs` answering for it with its API at `api`, and whose clones go to
/// `area/clones`.
pub(super) fn github_through_gcm(area: &Path, api: &str) -> CtrlGitConfig {
    ctrlgit_core::secrets::use_keychain(Box::new(FakeKeychain::default()));
    ctrlgit_core::hosting::gcm::shared().use_helper(super::remotes::fake_gcm(
        &area.join("gcm"),
        api,
        true,
    ));
    let clones = area.join("clones");
    fs::create_dir_all(&clones).unwrap();
    let mut config = CtrlGitConfig {
        clone_default_folder: clones.to_string_lossy().to_string(),
        ..CtrlGitConfig::default()
    };
    config.integrations.github.auth = AccountAuth::CredentialManager;
    config
}

/// Waits until the window has no listing being read.
pub(super) fn wait_for_listings(d: &mut Driver) {
    d.run_until("the listings of the account", |app| {
        !app.clone_repo_modal.hosting.loading()
    });
    d.settle();
}

#[test]
fn e2e_repository_management_clones_from_an_account() {
    run_isolated!("e2e_repository_management_clones_from_an_account", |area| {
        let repo = fixture_repo(area);
        let (origin, _) = origin_and_clone(area, "work");
        let origin_url = origin.to_string_lossy().replace('\\', "/");
        let url = origin_url.clone();
        let api = FakeApi::start(move |path, _| {
            let body = match path {
                "/user/orgs" => r#"[{"login":"acme"}]"#.to_string(),
                "/user/repos" => {
                    format!(
                        "[{}]",
                        github_repo("octo", "personal-notes", &url, "private")
                    )
                }
                "/orgs/acme/repos" => format!(
                    "[{},{}]",
                    github_repo("acme", "api-server", &url, "archived"),
                    github_repo("acme", "web-app", &url, "")
                ),
                _ => return (404, r#"{"message":"Not Found"}"#.to_string()),
            };
            (200, body)
        });
        let config = github_through_gcm(area, &api.base);
        let mut d = Driver::open_with_config(&repo, config);

        // Ctrl+Shift+O opens the window on Clone; the other tabs are there.
        d.key(Key::O, Modifiers::CTRL | Modifiers::SHIFT);
        assert!(d.app.clone_repo_modal.is_open);
        assert_eq!(d.app.clone_repo_modal.tab, crate::modals::RepoTab::Clone);
        for service in [
            "Clone with URL",
            "GitHub.com",
            "GitHub Enterprise",
            "GitLab.com",
            "GitLab Self-Managed",
            "Bitbucket.org",
            "Bitbucket Data Center",
            "Azure DevOps",
            "Azure DevOps Server",
        ] {
            assert!(d.has(service), "{service}: {:?}", d.visible_labels());
        }
        d.click_label("Open");
        assert!(
            d.has("Browse for a Repository…"),
            "{:?}",
            d.visible_labels()
        );
        assert!(
            d.has("repo"),
            "the recent repository: {:?}",
            d.visible_labels()
        );
        d.click_label("Init");
        assert!(d.has_text_starting_with("Not available yet"));
        d.click_label("Clone");

        // The account's namespaces, the first one's repositories, grouped by owner.
        d.click_label("GitHub.com");
        wait_for_listings(&mut d);
        for shown in [
            "Your repositories",
            "acme",
            "octo",
            "personal-notes",
            "1 repository",
        ] {
            assert!(d.has(shown), "{shown}: {:?}", d.visible_labels());
        }
        let calls = fs::read_to_string(area.join("gcm").join("calls")).unwrap_or_default();
        assert!(calls.starts_with("get\n"), "GCM gave the token: {calls}");

        // Another namespace, then the search.
        d.click_label("acme");
        wait_for_listings(&mut d);
        assert!(d.has("api-server") && d.has("web-app") && d.has("archived"));
        assert!(!d.has("personal-notes"));
        d.click_label("Search repositories");
        d.type_text("web");
        assert!(
            d.has("web-app") && d.has("1 of 2"),
            "{:?}",
            d.visible_labels()
        );
        assert!(!d.has("api-server"));
        // Each listing was asked once, not once per frame.
        assert_eq!(api.asked("/user/orgs"), 1);
        assert_eq!(api.asked("/orgs/acme/repos"), 1);

        // Picking the repository names the folder and gives the URL; SSH has the other.
        d.click_label("web-app");
        assert_eq!(d.app.clone_repo_modal.folder_name_input, "web-app");
        assert!(d.has(&origin_url), "{:?}", d.visible_labels());
        d.click_label("SSH");
        assert!(d.has("git@example.invalid:acme/web-app.git"));
        d.click_label("HTTPS");

        d.click_label("⬇ Clone");
        d.run_until("the clone to open", |app| {
            !app.clone_repo_modal.is_open && app.repo_root.ends_with("web-app")
        });
        let cloned = area.join("clones").join("web-app");
        assert_eq!(
            git_stdout(&cloned, &["log", "-1", "--format=%s"]).trim(),
            "base"
        );
        // Closing the window freed what the services listed.
        assert_eq!(d.app.clone_repo_modal.hosting.cached_listings(), 0);
        assert_eq!(d.app.clone_repo_modal.hosting.cached_bytes(), 0);
    });
}

#[test]
fn e2e_repository_management_connects_a_server_and_lists_its_groups() {
    run_isolated!(
        "e2e_repository_management_connects_a_server_and_lists_its_groups",
        |area| {
            let repo = fixture_repo(area);
            let keychain = FakeKeychain::default();
            ctrlgit_core::secrets::use_keychain(Box::new(keychain.clone()));
            let project = |id: usize| {
                format!(
                    r#"{{"name":"big-repo-{id:04}","path_with_namespace":"platform/big-repo-{id:04}","namespace":{{"full_path":"platform"}},"http_url_to_repo":"https://example.invalid/big-{id}.git","visibility":"internal"}}"#
                )
            };
            let api = FakeApi::start(move |path, query| {
                match path {
                "/api/v4/groups" => (
                    200,
                    r#"[{"id":7,"full_path":"platform","full_name":"Platform"},{"id":8,"full_path":"platform/tools","full_name":"Platform / Tools"},{"id":9,"full_path":"secret","full_name":"Secret"}]"#.to_string(),
                ),
                "/api/v4/projects" => (200, "[]".to_string()),
                "/api/v4/groups/8/projects" => (
                    200,
                    r#"[{"name":"linter","path_with_namespace":"platform/tools/linter","namespace":{"full_path":"platform/tools"},"http_url_to_repo":"https://example.invalid/linter.git","ssh_url_to_repo":"git@example.invalid:platform/tools/linter.git","visibility":"private"}]"#.to_string(),
                ),
                "/api/v4/groups/9/projects" => (401, r#"{"message":"401 Unauthorized"}"#.to_string()),
                // 100 a page, every page: the listing stops at its limit.
                "/api/v4/groups/7/projects" => {
                    let first = (page_of(query) - 1) * 100;
                    let items: Vec<String> = (first..first + 100).map(project).collect();
                    (200, format!("[{}]", items.join(",")))
                }
                _ => (404, r#"{"message":"404 Not Found"}"#.to_string()),
            }
            });
            let mut d = Driver::open(&repo);
            d.key(Key::O, Modifiers::CTRL | Modifiers::SHIFT);

            // A self-hosted service without a server: the form of Settings adds one.
            d.click_label("GitLab Self-Managed");
            assert!(
                d.has("Connect GitLab Self-Managed"),
                "{:?}",
                d.visible_labels()
            );
            assert!(d.has("Server URL") && d.has("Personal Access Token (PAT)"));
            d.click_label("https://git.company.com");
            d.type_text(&api.base);
            d.click_label("Paste the token...");
            d.type_text("glpat-window-token");
            d.click_label("Connect");
            wait_for_listings(&mut d);
            let servers = &d.app.config.integrations.custom_hosts;
            assert_eq!(servers.len(), 1);
            assert_eq!(servers[0].kind, Some(HostingKind::GitLabSelfManaged));
            assert_eq!(servers[0].host, api.base);
            ctrlgit_core::secrets::flush(Duration::from_secs(10));
            assert_eq!(
                keychain.get("forge:127.0.0.1").as_deref(),
                Some("glpat-window-token")
            );
            assert!(!config_file().contains("glpat-window-token"));

            // Its groups, the subgroup under its parent; its own projects are none.
            for shown in [
                "Your projects",
                "Platform",
                "Platform / Tools",
                "Secret",
                "No repositories here",
                "127.0.0.1  ·  Connected with a token",
            ] {
                assert!(d.has(shown), "{shown}: {:?}", d.visible_labels());
            }
            d.click_label("Platform / Tools");
            wait_for_listings(&mut d);
            assert!(d.has("linter"), "{:?}", d.visible_labels());

            // A listing the server refuses says why, and is asked again on Try again only.
            d.click_label("Secret");
            wait_for_listings(&mut d);
            assert!(
                d.has_text_starting_with(
                    "GitLab Self-Managed: the server did not accept the token (HTTP 401)"
                ),
                "{:?}",
                d.visible_labels()
            );
            let refused = api.asked("/api/v4/groups/9/projects");
            d.settle();
            assert_eq!(api.asked("/api/v4/groups/9/projects"), refused);
            d.click_label("Try again");
            wait_for_listings(&mut d);
            assert!(api.asked("/api/v4/groups/9/projects") > refused);

            // 5 000 repositories: the list says it was cut and draws only the rows in view.
            d.click_label("Platform");
            wait_for_listings(&mut d);
            assert!(
                d.has_text_starting_with("Only the first 5000 repositories are listed"),
                "{:?}",
                d.visible_labels()
            );
            assert!(d.has("5000 repositories"));
            let drawn = d
                .texts
                .iter()
                .filter(|t| t.text.starts_with("big-repo-"))
                .count();
            assert!(drawn > 5 && drawn < 80, "{drawn} rows drawn");
            d.click_label("Search repositories");
            d.type_text("4999");
            assert!(d.has("big-repo-4999") && d.has("1 of 5000"));

            // The namespaces were asked once; closing frees everything listed.
            assert_eq!(api.asked("/api/v4/groups"), 1);
            assert!(d.app.clone_repo_modal.hosting.cached_bytes() > 0);
            d.key(Key::Escape, Modifiers::NONE);
            assert!(!d.app.clone_repo_modal.is_open);
            assert_eq!(d.app.clone_repo_modal.hosting.cached_listings(), 0);

            // Opened again, the server is listed as connected and listed anew.
            d.key(Key::O, Modifiers::CTRL | Modifiers::SHIFT);
            d.click_label(&format!("GitLab Self-Managed {}", api.base));
            wait_for_listings(&mut d);
            assert_eq!(api.asked("/api/v4/groups"), 2);
            assert!(d.has("Platform / Tools"));
        }
    );
}

/// The services of a self-hosted kind with a server are that server, and a disabled cloud
/// account shows its form until connected again.
#[test]
fn e2e_repository_management_shows_the_form_of_an_account_not_connected() {
    run_isolated!(
        "e2e_repository_management_shows_the_form_of_an_account_not_connected",
        |area| {
            let repo = fixture_repo(area);
            ctrlgit_core::secrets::use_keychain(Box::new(FakeKeychain::default()));
            let mut config = CtrlGitConfig::default();
            config.integrations.custom_hosts.push(ForgeAccountConfig {
                host: "https://tfs.corp/tfs".into(),
                kind: Some(HostingKind::AzureDevOpsServer),
                collection: "DefaultCollection".into(),
                ..ForgeAccountConfig::default()
            });
            let mut d = Driver::open_with_config(&repo, config);
            let before = d.texts.clone();
            d.key(Key::O, Modifiers::CTRL | Modifiers::SHIFT);
            d.click_label("Azure DevOps Server https://tfs.corp/tfs");
            for shown in [
                "Connect Azure DevOps Server",
                "Project Collection",
                "Self-hosted servers sign in with a token.",
            ] {
                assert!(d.has(shown), "{shown}: {:?}", d.visible_labels());
            }
            // Nothing to connect with yet: no request leaves.
            d.click_label("Connect");
            assert!(!d.app.clone_repo_modal.hosting.loading());
            assert!(d.has("Connect Azure DevOps Server"));

            // Bitbucket.org asks for the email its API tokens go with.
            d.click_label("Bitbucket.org");
            assert!(d.has("Atlassian Account Email"), "{:?}", d.visible_labels());
            assert!(d.has("Sign in with browser (Git Credential Manager)"));
            let problems = d.overlay_problems(&before);
            assert!(problems.is_empty(), "{problems:#?}");
        }
    );
}
