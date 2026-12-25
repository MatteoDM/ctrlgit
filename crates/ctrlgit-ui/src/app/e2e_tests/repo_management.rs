//! The Repositories window (Ctrl+Shift+O): its tabs, the hosting services of the Clone
//! tab with their namespaces and repositories, the search, the accounts connected from it, and
//! a clone started from an account's list. The services' APIs are a server on 127.0.0.1 and Git
//! Credential Manager a script: no network, no real GCM.

use super::*;
use ctrlgit_core::config::{AccountAuth, ForgeAccountConfig};
use ctrlgit_core::hosting::HostingKind;
use std::io::{BufRead, BufReader, Write as _};
use std::sync::{Arc, Mutex};

/// A REST API on 127.0.0.1: `answer(path, query)` gives each request's status and JSON body.
/// `requests` lists what was asked, path and query; `bodies` each request's method, path and
/// body (read whole before answering: a body left unread would reset the connection).
pub(super) struct FakeApi {
    pub base: String,
    pub requests: Arc<Mutex<Vec<String>>>,
    pub bodies: Arc<Mutex<Vec<(String, String, String)>>>,
}

impl FakeApi {
    pub fn start(answer: impl Fn(&str, &str) -> (u16, String) + Send + Sync + 'static) -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        let base = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let bodies = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&requests);
        let sent = Arc::clone(&bodies);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut reader = BufReader::new(stream.try_clone().expect("stream"));
                let mut first = String::new();
                let _ = reader.read_line(&mut first);
                let mut line = String::new();
                let mut length = 0usize;
                while reader.read_line(&mut line).unwrap_or(0) > 0 && !line.trim().is_empty() {
                    if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap_or(0);
                    }
                    line.clear();
                }
                let mut request_body = vec![0; length];
                let _ = std::io::Read::read_exact(&mut reader, &mut request_body);
                let method = first.split_whitespace().next().unwrap_or("GET").to_string();
                let target = first.split_whitespace().nth(1).unwrap_or("/").to_string();
                let (path, query) = target.split_once('?').unwrap_or((&target, ""));
                let (status, body) = answer(path, query);
                seen.lock().unwrap().push(target.clone());
                sent.lock().unwrap().push((
                    method,
                    path.to_string(),
                    String::from_utf8_lossy(&request_body).into_owned(),
                ));
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} Answer\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        Self {
            base,
            requests,
            bodies,
        }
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
        assert!(d.has("Create Repository") && d.has(".gitignore templates"));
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

        d.click_label("\u{E20C} Clone");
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
                // None archived, as usual: answered with 100 a page too, they were 50 more
                // requests, each a `curl` (about 70 ms in a debug build here, and past the 30 s
                // of `wait_for_listings` under the load of other builds).
                "/api/v4/groups/7/projects" if query.contains("archived=true") => {
                    (200, "[]".to_string())
                }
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
            // The window as it settles (the commit box takes its measured height after the
            // first frame): what is behind the dialog, not a frame before it.
            d.settle_until_still();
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

/// git's user configuration for the child process of an Init test: a first branch other than
/// git's own default, and an identity for the first commit (the test machine may have none).
fn init_git_config(area: &Path) {
    let file = area.join("gitconfig-init");
    fs::write(
        &file,
        "[init]\n\tdefaultBranch = trunk\n[user]\n\tname = Init Tester\n\temail = init@example.invalid\n",
    )
    .unwrap();
    // SAFETY: the child runs this test alone, and nothing has started git yet.
    unsafe { std::env::set_var("GIT_CONFIG_GLOBAL", &file) };
}

/// A configuration whose clones and new repositories go in `area/new`.
fn config_creating_in(area: &Path) -> (CtrlGitConfig, PathBuf) {
    let parent = area.join("new");
    fs::create_dir_all(&parent).unwrap();
    let config = CtrlGitConfig {
        clone_default_folder: parent.to_string_lossy().to_string(),
        ..CtrlGitConfig::default()
    };
    (config, parent)
}

fn bare_repository(area: &Path, name: &str) -> PathBuf {
    let bare = area.join(name);
    fs::create_dir_all(&bare).unwrap();
    git(&bare, &["init", "-q", "--bare"]);
    bare
}

#[test]
fn e2e_init_creates_a_repository_with_its_files_and_pushes_it() {
    run_isolated!(
        "e2e_init_creates_a_repository_with_its_files_and_pushes_it",
        |area| {
            init_git_config(area);
            let repo = fixture_repo(area);
            let bare = bare_repository(area, "remote.git");
            let (config, parent) = config_creating_in(area);
            let mut d = Driver::open_with_config(&repo, config);
            let before = d.texts.clone();
            d.key(Key::O, Modifiers::CTRL | Modifiers::SHIFT);
            d.click_label("Init");
            // The first branch is git's init.defaultBranch, read off the frame.
            d.run_until("git's defaults", |app| {
                app.clone_repo_modal.init.branch == "trunk"
            });
            let problems = d.overlay_problems(&before);
            assert!(problems.is_empty(), "{problems:#?}");

            d.click_label("new-repository");
            d.type_text("tool");
            assert!(
                d.has_text_starting_with("Will be created in"),
                "{:?}",
                d.visible_labels()
            );
            // Two templates found by the search, in the order chosen.
            d.click_label("Search .gitignore templates");
            d.type_text("rust");
            d.click_label("Rust");
            d.click_label("rust");
            d.key(Key::End, Modifiers::NONE);
            for _ in 0..4 {
                d.key(Key::Backspace, Modifiers::NONE);
            }
            d.type_text("macos");
            d.click_label("macOS");
            assert_eq!(d.app.clone_repo_modal.init.gitignores, ["Rust", "macOS"]);
            assert!(d.has(".gitignore from Rust, macOS"));

            // The license, its holder from git's user.name.
            d.click_label("None");
            d.click_label("MIT License");
            assert_eq!(d.app.clone_repo_modal.init.license, Some("mit"));
            assert_eq!(d.app.clone_repo_modal.init.license_holder, "Init Tester");

            d.click_label("URL");
            d.click_label("https://github.com/owner/repository.git");
            let url = bare.to_string_lossy().replace('\\', "/");
            d.type_text(&url);
            d.click_label("Create Repository");
            d.run_until("the new repository to open", |app| {
                !app.clone_repo_modal.is_open && app.repo_root.ends_with("tool")
            });

            let made = parent.join("tool");
            assert_eq!(
                git_stdout(&made, &["ls-files"]).trim(),
                ".gitignore\nLICENSE\nREADME.md"
            );
            assert_eq!(
                git_stdout(&made, &["log", "--format=%s %an"]).trim(),
                "Initial commit Init Tester"
            );
            assert_eq!(
                git_stdout(&made, &["symbolic-ref", "--short", "HEAD"]).trim(),
                "trunk"
            );
            let gitignore = fs::read_to_string(made.join(".gitignore")).unwrap();
            assert!(gitignore.starts_with("### Rust ###\n"), "{gitignore}");
            assert!(gitignore.contains("### macOS ###\n"));
            let license = fs::read_to_string(made.join("LICENSE")).unwrap();
            assert!(license.contains(" Init Tester\n"), "{license}");
            assert!(!license.contains("[year]"));
            assert_eq!(
                fs::read_to_string(made.join("README.md")).unwrap(),
                "# tool\n"
            );
            assert_eq!(
                git_stdout(&made, &["rev-parse", "--abbrev-ref", "trunk@{upstream}"]).trim(),
                "origin/trunk"
            );
            assert_eq!(
                git_stdout(&bare, &["rev-parse", "trunk"]),
                git_stdout(&made, &["rev-parse", "HEAD"])
            );
            let status = status_text(&d.app);
            assert!(status.contains("pushed to origin"), "{status}");

            // Opened again: a new name, and no templates chosen.
            d.key(Key::O, Modifiers::CTRL | Modifiers::SHIFT);
            d.click_label("Init");
            assert!(d.app.clone_repo_modal.init.name.is_empty());
            assert!(d.app.clone_repo_modal.init.gitignores.is_empty());
            // A folder that is a repository already is refused before anything runs.
            d.click_label("new-repository");
            d.type_text("tool");
            assert!(
                d.has_text_starting_with(&format!(
                    "{} is already a Git repository",
                    made.display()
                )),
                "{:?}",
                d.visible_labels()
            );
        }
    );
}

#[test]
fn e2e_init_creates_the_repository_on_an_account_and_pushes_to_it() {
    run_isolated!(
        "e2e_init_creates_the_repository_on_an_account_and_pushes_to_it",
        |area| {
            init_git_config(area);
            ctrlgit_core::secrets::use_keychain(Box::new(FakeKeychain::default()));
            let repo = fixture_repo(area);
            let bare = bare_repository(area, "service.git");
            let url = bare.to_string_lossy().replace('\\', "/");
            let creations = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let made = Arc::clone(&creations);
            let address = url.clone();
            let api = FakeApi::start(move |path, _| {
                match path {
                "/api/v3/user/orgs" => (200, r#"[{"login":"acme"}]"#.to_string()),
                // The first name is taken; the second is created, with the bare repository
                // as its address.
                "/api/v3/orgs/acme/repos"
                    if made.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 =>
                {
                    (
                        422,
                        r#"{"message":"Repository creation failed.","errors":[{"message":"name already exists on this account"}]}"#
                            .to_string(),
                    )
                }
                "/api/v3/orgs/acme/repos" => (
                    201,
                    github_repo("acme", "service-tool-2", &address, "private"),
                ),
                _ => (404, r#"{"message":"Not Found"}"#.to_string()),
            }
            });
            let (mut config, parent) = config_creating_in(area);
            config.integrations.custom_hosts.push(ForgeAccountConfig {
                host: api.base.clone(),
                token: "t0ken".to_string(),
                kind: Some(HostingKind::GitHubEnterprise),
                ..Default::default()
            });
            let other_host = format!("{}/gitlab", api.base);
            config.integrations.custom_hosts.push(ForgeAccountConfig {
                host: other_host.clone(),
                token: "t0ken".to_string(),
                kind: Some(HostingKind::GitLabSelfManaged),
                ..Default::default()
            });
            let github_label = format!("GitHub Enterprise · {}", api.base);
            let other_label = format!("{} · {other_host}", HostingKind::GitLabSelfManaged.label());
            let mut d = Driver::open_with_config(&repo, config);
            d.key(Key::O, Modifiers::CTRL | Modifiers::SHIFT);
            d.click_label("Init");
            d.click_label("new-repository");
            d.type_text("service-tool");
            d.click_label("Create on a service");
            assert!(d.app.clone_repo_modal.init.service.is_none());
            d.click_label("Choose…");
            d.click_label(&format!("GitHub Enterprise · {}", api.base));
            d.run_until("the account's organizations", |app| {
                app.clone_repo_modal.init.namespace.is_some()
            });
            d.settle();
            d.click_label("Your account");
            d.click_label("acme");
            assert_eq!(
                d.app
                    .clone_repo_modal
                    .init
                    .namespace
                    .as_ref()
                    .map(|ns| ns.name.as_str()),
                Some("acme")
            );

            // Taken: said, and nothing is made here.
            d.click_label("Create Repository");
            d.run_until("the service to answer", |app| {
                !app.clone_repo_modal.init.running()
            });
            d.settle();
            assert!(
                d.has_text_starting_with(
                    "GitHub Enterprise: there is already a repository named 'service-tool' in acme"
                ),
                "{:?}",
                d.visible_labels()
            );
            assert!(!parent.join("service-tool").exists());

            // Another account: the refusal of the first is not about it.
            d.click_label(&github_label);
            d.click_label(&other_label);
            d.settle();
            assert!(
                !d.has_text_starting_with("GitHub Enterprise: there is already"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label(&other_label);
            d.click_label(&github_label);
            d.run_until("the account's organizations again", |app| {
                app.clone_repo_modal.init.namespace.is_some()
            });
            d.settle();
            d.click_label("Your account");
            d.click_label("acme");

            d.click_label("service-tool");
            d.key(Key::End, Modifiers::NONE);
            d.type_text("-2");
            d.click_label("Create Repository");
            d.run_until("the new repository to open", |app| {
                !app.clone_repo_modal.is_open && app.repo_root.ends_with("service-tool-2")
            });
            let sent = api.bodies.lock().unwrap().clone();
            let created: Vec<&(String, String, String)> = sent
                .iter()
                .filter(|(method, _, _)| method == "POST")
                .collect();
            assert_eq!(created.len(), 2, "{sent:?}");
            let body = &created[1].2;
            for sent in [
                r#""name":"service-tool-2""#,
                r#""private":true"#,
                r#""auto_init":false"#,
            ] {
                assert!(body.contains(sent), "{sent}: {body}");
            }

            let local = parent.join("service-tool-2");
            assert_eq!(
                git_stdout(&local, &["remote", "get-url", "origin"]).trim(),
                url
            );
            assert_eq!(
                git_stdout(&bare, &["rev-parse", "trunk"]),
                git_stdout(&local, &["rev-parse", "HEAD"])
            );
            let status = status_text(&d.app);
            assert!(
                status.contains("created acme/service-tool-2 on GitHub Enterprise"),
                "{status}"
            );

            // Opened again, the account is still chosen and its places are read again: found
            // with a real account, "Where" stayed empty with nothing to choose.
            d.key(Key::O, Modifiers::CTRL | Modifiers::SHIFT);
            d.click_label("Init");
            d.run_until("the account's places to be read again", |app| {
                app.clone_repo_modal.init.namespace.is_some()
            });
            d.settle();
            assert!(d.has("Your account"), "{:?}", d.visible_labels());
        }
    );
}

/// The title bar spans the whole window: the content was laid out wider than the size given
/// to the window, which grew past its title bar, leaving a step right of the ✕.
#[test]
fn e2e_repository_management_title_bar_spans_the_window() {
    run_isolated!(
        "e2e_repository_management_title_bar_spans_the_window",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.app.open_clone_dialog();
            let id = egui::Id::unique("repository-management");
            let mut widths = Vec::new();
            for tab in [
                crate::modals::RepoTab::Clone,
                crate::modals::RepoTab::Open,
                crate::modals::RepoTab::Init,
            ] {
                d.app.clone_repo_modal.tab = tab;
                d.settle();
                let window = d.ctx.memory(|m| m.area_rect(id)).expect("the window");
                let close = d.widget_matches("Close window")[0].center;
                assert!(
                    window.right() - close.x < 32.0,
                    "{tab:?}: the close button at {} stops {} short of the edge {}",
                    close.x,
                    window.right() - close.x,
                    window.right()
                );
                widths.push(window.width().round());
            }
            assert!(widths.windows(2).all(|w| w[0] == w[1]), "{widths:?}");
        }
    );
}

/// A repository found to run nothing is looked at again when it opens again: its tab closed, or
/// taken by another repository.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn repo_trust__e2e_a_repository_opened_again_is_looked_at_again() {
    run_isolated!(
        "repo_trust__e2e_a_repository_opened_again_is_looked_at_again",
        |area| {
            let mut paths = Vec::new();
            for name in ["one", "two"] {
                let folder = area.join(name);
                fs::create_dir_all(&folder).unwrap();
                paths.push(fixture_repo(&folder));
            }
            let mut d = Driver::open(&paths[0]);
            let one = d.app.repo_root.clone();
            let known = |app: &CtrlGitApp, path: &str| {
                let start = format!("{path}\n");
                app.trust_checked
                    .iter()
                    .any(|name| name.starts_with(&start))
            };
            assert!(known(&d.app, &one));
            d.app
                .open_repository_here(paths[1].to_string_lossy().into_owned());
            d.run_until("the other repository", |app| {
                app.repo_root != one && app.repo_state.is_some() && !app.is_refreshing
            });
            let two = d.app.repo_root.clone();
            assert_eq!(
                d.app.open_repo_tabs,
                std::slice::from_ref(&two),
                "in the same tab"
            );
            assert!(known(&d.app, &two) && !known(&d.app, &one));

            d.app.open_repository(one.clone());
            d.run_until("the first one again", |app| {
                app.repo_root == one && app.repo_state.is_some() && !app.is_refreshing
            });
            assert!(known(&d.app, &one), "looked at again");
            let at = d.app.open_repo_tabs.iter().position(|tab| *tab == two);
            d.app.close_repo_tab(at.expect("its tab"));
            assert!(!known(&d.app, &two) && known(&d.app, &one));
        }
    );
}
