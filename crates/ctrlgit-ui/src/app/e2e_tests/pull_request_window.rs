//! The *Create Pull Request* window against a hosting service on 127.0.0.1: what it proposes,
//! the request it sends, a pull request already open, *Publish and Create* through a local bare
//! repository, cancelling, and what it says before trying. No request leaves the machine.

use super::*;
use crate::modals::create_pull_request::CreatePrPhase;
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::{Arc, Mutex};

/// A request the server got: `METHOD /path HTTP/1.1`, its `Authorization` and its body.
#[derive(Debug, Clone)]
struct Asked {
    line: String,
    authorization: String,
    body: String,
}

/// A hosting service's REST API on 127.0.0.1: each request is answered by `answer(line, body)`
/// with a status, a JSON body and a delay in milliseconds, on a thread of its own.
struct FakeForge {
    base: String,
    asked: Arc<Mutex<Vec<Asked>>>,
}

impl FakeForge {
    fn start(answer: impl Fn(&str, &str) -> (u16, String, u64) + Send + Sync + 'static) -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        let base = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let answer = Arc::new(answer);
        let record = asked.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let (record, answer) = (record.clone(), answer.clone());
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(stream.try_clone().expect("stream"));
                    let mut first = String::new();
                    let _ = reader.read_line(&mut first);
                    let (mut length, mut authorization) = (0usize, String::new());
                    let mut line = String::new();
                    while reader.read_line(&mut line).unwrap_or(0) > 0 && !line.trim().is_empty() {
                        let lower = line.to_ascii_lowercase();
                        if let Some(value) = lower.strip_prefix("content-length:") {
                            length = value.trim().parse().unwrap_or(0);
                        }
                        if lower.starts_with("authorization:") {
                            authorization = line["authorization:".len()..].trim().to_string();
                        }
                        line.clear();
                    }
                    let mut body = vec![0; length];
                    let _ = reader.read_exact(&mut body);
                    let body = String::from_utf8_lossy(&body).into_owned();
                    let first = first.trim().to_string();
                    // Not a git server: git's own requests (the background fetch) fail, so
                    // `--prune` never takes an empty answer for a remote without branches.
                    let (status, json, delay) = if first.contains(".git/") {
                        (404, "{}".to_string(), 0)
                    } else {
                        answer(&first, &body)
                    };
                    record.lock().unwrap().push(Asked {
                        line: first,
                        authorization,
                        body,
                    });
                    std::thread::sleep(Duration::from_millis(delay));
                    let _ = write!(
                        stream,
                        "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{json}",
                        json.len()
                    );
                });
            }
        });
        Self { base, asked }
    }

    /// The requests whose line starts with `start` (`POST /api/v3/…`).
    fn asked(&self, start: &str) -> Vec<Asked> {
        self.asked
            .lock()
            .unwrap()
            .iter()
            .filter(|a| a.line.starts_with(start))
            .cloned()
            .collect()
    }
}

/// A clone whose `origin` is `project` on the service at `server` for reads and the web, and
/// the local bare repository for pushes; an account of `kind` for the server in Settings.
fn repo_on_service(
    area: &Path,
    server: &str,
    project: &str,
    kind: ctrlgit_core::hosting::HostingKind,
) -> (PathBuf, PathBuf, Driver) {
    let (origin, me) = origin_and_clone(area, "me");
    git(
        &me,
        &[
            "remote",
            "set-url",
            "origin",
            &format!("{server}/{project}.git"),
        ],
    );
    git(
        &me,
        &[
            "remote",
            "set-url",
            "--push",
            "origin",
            origin.to_str().expect("UTF-8"),
        ],
    );
    // The driver opens once the working tree has a change to show.
    fs::write(
        me.join("a.txt"),
        "changed
",
    )
    .expect("edit a.txt");
    let mut d = Driver::open(&me);
    // The first background fetch is put off: it starts three seconds after the open, which on
    // a loaded machine falls between the texts taken before a dialog opens and the check of the
    // dialog's own. The toolbar then says `Background fetch…` with its Cancel under the window,
    // new texts that `overlay_problems` took for the window's, drawn over its `From` and
    // `feature` (the Windows suite under load). Covered by the window, no user sees them.
    d.app.next_auto_fetch = std::time::Instant::now() + Duration::from_secs(3600);
    d.app.config.forge_ci_status = false;
    d.app
        .config
        .integrations
        .custom_hosts
        .push(ctrlgit_core::config::ForgeAccountConfig {
            host: server.to_string(),
            username: "ada".to_string(),
            token: "srv-token".to_string(),
            kind: Some(kind),
            ..Default::default()
        });
    ctrlgit_core::config::save_config(&mut d.app.config).expect("save the account");
    d.app.refresh_state();
    d.settle_until_still();
    (origin, me, d)
}

/// Waits until the sidebar has read the pull request list, so nothing behind a dialog changes
/// while the dialog's own texts are checked.
fn wait_for_the_pull_request_list(d: &mut Driver) {
    // And the refresh done: on a loaded machine its answer can land after the list, move the
    // graph, and make the texts already there look new to `overlay_problems`. So can the end of
    // a background fetch that started while the repository opened, before it was put off.
    d.run_until("the pull request list and the refresh", |app| {
        app.sidebar_state.pull_requests_loaded
            && !app.sidebar_state.pull_requests_loading
            && !app.is_refreshing
            && app.auto_fetch_running.is_none()
    });
    d.settle_until_still();
}

fn wait_for_proposal(d: &mut Driver) {
    d.run_until("the proposal", |app| {
        app.create_pr.as_ref().is_some_and(|w| !w.reading)
    });
    d.settle();
}

fn wait_until_done(d: &mut Driver) {
    d.run_until("the pull request", |app| {
        app.create_pr.as_ref().is_some_and(|w| {
            matches!(w.phase, CreatePrPhase::Done(_) | CreatePrPhase::Editing) && w.answer.is_none()
        })
    });
    d.settle();
}

const CREATED: &str =
    r#"{"number":12,"html_url":"https://ghe.example.invalid/acme/app/pull/12","draft":true}"#;

#[test]
fn e2e_a_pull_request_is_proposed_from_the_commits_and_the_template_and_created_on_the_server() {
    run_isolated!(
        "e2e_a_pull_request_is_proposed_from_the_commits_and_the_template_and_created_on_the_server",
        |area| {
            let posts = Arc::new(Mutex::new(0usize));
            let counted = posts.clone();
            let server = FakeForge::start(move |line, _| {
                if line.starts_with("POST /api/v3/repos/acme/app/pulls") {
                    let mut posts = counted.lock().unwrap();
                    *posts += 1;
                    if *posts == 1 {
                        return (201, CREATED.to_string(), 0);
                    }
                    // The second time GitHub says it exists: the open one is returned.
                    return (
                        422,
                        r#"{"message":"Validation Failed","errors":[{"resource":"PullRequest","code":"custom","message":"A pull request already exists for acme:feature."}]}"#.to_string(),
                        0,
                    );
                }
                if line.starts_with("GET /api/v3/repos/acme/app/pulls?state=open&head=") {
                    return (200, format!("[{CREATED}]"), 0);
                }
                (200, "[]".to_string(), 0)
            });
            let (_origin, me, mut d) = repo_on_service(
                area,
                &server.base,
                "acme/app",
                ctrlgit_core::hosting::HostingKind::GitHubEnterprise,
            );
            // The template is on the base; two commits on the branch.
            git(&me, &["checkout", "-q", "main"]);
            fs::create_dir_all(me.join(".github")).unwrap();
            fs::write(
                me.join(".github/pull_request_template.md"),
                "## What\n\n## Why\n",
            )
            .unwrap();
            git(&me, &["add", "."]);
            git(&me, &["commit", "-qm", "template"]);
            git(&me, &["push", "-q", "origin", "main"]);
            git(&me, &["checkout", "-q", "-b", "feature"]);
            for (file, subject) in [("one.txt", "First step"), ("two.txt", "Second step")] {
                fs::write(me.join(file), file).unwrap();
                git(&me, &["add", file]);
                git(&me, &["commit", "-qm", subject]);
            }
            git(&me, &["push", "-q", "-u", "origin", "feature"]);
            d.app.refresh_state();
            d.run_until("feature checked out", current_branch_is("feature"));
            wait_for_the_pull_request_list(&mut d);
            let before = d.texts.clone();

            d.app.execute_palette_command(
                crate::modals::command_palette::PaletteCommand::CreatePullRequest,
            );
            wait_for_proposal(&mut d);
            assert!(d.has("Create Pull Request"), "{:?}", d.visible_labels());
            {
                let window = d.app.create_pr.as_ref().unwrap();
                assert_eq!(
                    window.title, "Feature",
                    "several commits: the branch's name"
                );
                assert_eq!(window.body, "## What\n\n## Why", "the template wins");
                assert_eq!(window.commits, Some((2, false)));
                assert_eq!(window.problem, None, "the account answers for the server");
            }
            assert!(d.has("pull_request_template"), "the template is named");
            assert!(
                d.has("2 commits of 'feature' into 'origin/main'"),
                "{:?}",
                d.visible_labels()
            );
            assert_eq!(d.overlay_problems(&before), Vec::<String>::new());
            d.click_label("Draft");
            d.click_label("Create Pull Request");
            wait_until_done(&mut d);
            assert!(
                d.has("Created draft pull request #12"),
                "{:?}",
                d.visible_labels()
            );
            let sent = server.asked("POST /api/v3/repos/acme/app/pulls");
            assert_eq!(sent.len(), 1);
            assert_eq!(sent[0].authorization, "Bearer srv-token");
            for field in [
                r#""title":"Feature""#,
                "\"body\":\"## What\\n\\n## Why\"",
                r#""head":"feature""#,
                r#""base":"main""#,
                r#""draft":true"#,
            ] {
                assert!(sent[0].body.contains(field), "{field} in {}", sent[0].body);
            }
            let _ = crate::external::take_opened();
            d.click_label("Open in Browser");
            assert_eq!(
                crate::external::take_opened(),
                ["https://ghe.example.invalid/acme/app/pull/12"]
            );
            assert!(
                d.app.sidebar_state.pull_requests_loading
                    || d.app.sidebar_state.pull_requests_loaded,
                "the sidebar's list is read again"
            );
            d.click_label("Close");
            assert!(d.app.create_pr.is_none());

            // Once more: the one already open is shown, not an error.
            d.app.execute_palette_command(
                crate::modals::command_palette::PaletteCommand::CreatePullRequest,
            );
            wait_for_proposal(&mut d);
            d.click_label("Create Pull Request");
            wait_until_done(&mut d);
            assert!(
                d.has("A pull request for these branches was already open: #12"),
                "{:?}",
                d.visible_labels()
            );
        }
    );
}

#[test]
fn e2e_publish_and_create_pushes_the_branch_first_and_a_request_can_be_cancelled() {
    run_isolated!(
        "e2e_publish_and_create_pushes_the_branch_first_and_a_request_can_be_cancelled",
        |area| {
            let slow = Arc::new(Mutex::new(false));
            let slow_now = slow.clone();
            let server = FakeForge::start(move |line, _| {
                if line.starts_with("POST /api/v3/repos/acme/app/pulls") {
                    let delay = if *slow_now.lock().unwrap() { 20_000 } else { 0 };
                    return (201, r#"{"number":3,"html_url":"https://ghe.example.invalid/acme/app/pull/3","draft":false}"#.to_string(), delay);
                }
                (200, "[]".to_string(), 0)
            });
            let (origin, me, mut d) = repo_on_service(
                area,
                &server.base,
                "acme/app",
                ctrlgit_core::hosting::HostingKind::GitHubEnterprise,
            );
            git(&me, &["checkout", "-q", "-b", "topic"]);
            fs::write(me.join("t.txt"), "t\n").unwrap();
            git(&me, &["add", "t.txt"]);
            git(&me, &["commit", "-qm", "Topic work\n\nWhy it matters"]);
            d.app.refresh_state();
            d.run_until("topic checked out", current_branch_is("topic"));

            d.context_click_label("Local branch topic");
            d.settle();
            d.click_label("\u{E0A0} Create Pull Request…");
            wait_for_proposal(&mut d);
            assert_eq!(
                d.app.create_pr.as_ref().unwrap().head.remote,
                "origin",
                "git push's remote"
            );
            assert!(d.has("Publish and Create"), "{:?}", d.visible_labels());
            assert!(
                d.has_text_starting_with("'topic' is not published"),
                "{:?}",
                d.visible_labels()
            );
            assert_eq!(d.app.create_pr.as_ref().unwrap().body, "Why it matters");
            d.click_label("Publish and Create");
            wait_until_done(&mut d);
            assert!(d.has("Created pull request #3"), "{:?}", d.visible_labels());
            // Pushed to the remote's push URL, with its upstream set (`-u`).
            assert_eq!(
                git_stdout(&origin, &["rev-parse", "refs/heads/topic"]).trim(),
                git_stdout(&me, &["rev-parse", "topic"]).trim()
            );
            assert_eq!(
                git_stdout(&me, &["rev-parse", "--abbrev-ref", "topic@{upstream}"]).trim(),
                "origin/topic"
            );
            let sent = server.asked("POST /api/v3/repos/acme/app/pulls");
            assert_eq!(sent.len(), 1);
            assert!(
                sent[0].body.contains(r#""head":"topic""#),
                "{}",
                sent[0].body
            );
            d.click_label("Close");

            // A request the server is slow to answer stops at Cancel; the window stays.
            *slow.lock().unwrap() = true;
            d.app.refresh_state();
            d.run_until("topic's upstream to be read", |app| {
                app.repo_state.as_ref().is_some_and(|repo| {
                    repo.branches
                        .iter()
                        .any(|b| b.name == "topic" && b.upstream.is_some())
                })
            });
            d.settle_until_still();
            d.app.execute_palette_command(
                crate::modals::command_palette::PaletteCommand::CreatePullRequest,
            );
            wait_for_proposal(&mut d);
            assert_eq!(
                d.app.create_pr.as_ref().unwrap().create_label(),
                "Create Pull Request",
                "published now"
            );
            d.click_label("Create Pull Request");
            // A click that starts nothing says why in the window: looked at after a few frames.
            for _ in 0..50 {
                d.settle();
                if d.app
                    .create_pr
                    .as_ref()
                    .is_some_and(|w| w.phase == CreatePrPhase::Creating || w.error.is_some())
                {
                    break;
                }
            }
            {
                let w = d.app.create_pr.as_ref().unwrap();
                assert_eq!(
                    w.phase,
                    CreatePrPhase::Creating,
                    "error {:?}, blocker {:?}, bases {:?}, remotes {:?}",
                    w.error,
                    w.blocker(),
                    w.bases.len(),
                    d.app
                        .repo_state
                        .as_ref()
                        .map(|r| (r.remote_branches.len(), r.remote_details.clone()))
                );
            }
            d.run_until("the server to be asked", |_| {
                server.asked("POST /api/v3/repos/acme/app/pulls").len() == 2
            });
            d.click_label("Cancel");
            wait_until_done(&mut d);
            let window = d.app.create_pr.as_ref().expect("the window stays");
            assert_eq!(window.phase, CreatePrPhase::Editing);
            assert!(
                window
                    .error
                    .as_deref()
                    .is_some_and(|e| e.contains("cancelled")),
                "{:?}",
                window.error
            );
        }
    );
}

#[test]
fn e2e_what_stops_a_merge_request_is_said_when_the_window_opens() {
    run_isolated!(
        "e2e_what_stops_a_merge_request_is_said_when_the_window_opens",
        |area| {
            let server = FakeForge::start(|line, _| {
                if line.starts_with("GET /api/v4/personal_access_tokens/self") {
                    return (
                        200,
                        r#"{"id":1,"scopes":["read_api","read_repository"]}"#.to_string(),
                        0,
                    );
                }
                (200, "[]".to_string(), 0)
            });
            let (_origin, me, mut d) = repo_on_service(
                area,
                &server.base,
                "g/p",
                ctrlgit_core::hosting::HostingKind::GitLabSelfManaged,
            );
            // A branch with nothing the base lacks, and a name long enough to need shortening,
            // in a small window.
            git(&me, &["checkout", "-q", "-b", LONG_BRANCH]);
            git(&me, &["push", "-q", "-u", "origin", LONG_BRANCH]);
            d.viewport = vec2(860.0, 600.0);
            d.app.refresh_state();
            d.run_until(
                "the long branch checked out",
                current_branch_is(LONG_BRANCH),
            );
            wait_for_the_pull_request_list(&mut d);
            let before = d.texts.clone();
            d.app.execute_palette_command(
                crate::modals::command_palette::PaletteCommand::CreatePullRequest,
            );
            wait_for_proposal(&mut d);
            assert_eq!(d.overlay_problems(&before), Vec::<String>::new());
            assert!(d.has("Add Account…"), "the button stays in the window");
            assert!(
                d.has("Create Merge Request"),
                "GitLab's name: {:?}",
                d.visible_labels()
            );
            let window = d.app.create_pr.as_ref().unwrap();
            assert_eq!(window.commits, Some((0, false)));
            let blocker = window.blocker().expect("a reason");
            assert!(
                blocker.contains("read_api, read_repository") && blocker.contains("'api'"),
                "{blocker}"
            );
            assert!(
                d.has(&blocker),
                "said in the window: {:?}",
                d.visible_labels()
            );
            // Nothing was sent to create it.
            assert!(server.asked("POST").is_empty());
            // The scope fixed, what remains is said: nothing to propose.
            let window = d.app.create_pr.as_mut().unwrap();
            let problem = window.problem.take();
            assert!(
                window
                    .blocker()
                    .is_some_and(|b| b.contains("nothing to propose"))
            );
            window.problem = problem;
            d.settle();
            d.click_label("Add Account…");
            d.settle();
            assert_eq!(
                d.app.settings_state.active_category,
                crate::settings::SettingsCategory::Integrations
            );
        }
    );
}

/// Choosing another base, the template or Draft leaves the window whole: a close called for
/// the base's list once folded the window down to its title bar for the rest of the session.
#[test]
fn e2e_the_pull_request_window_stays_whole_while_its_controls_are_used() {
    run_isolated!(
        "e2e_the_pull_request_window_stays_whole_while_its_controls_are_used",
        |area| {
            let server = FakeForge::start(|_, _| (200, "[]".to_string(), 0));
            let (_origin, me, mut d) = repo_on_service(
                area,
                &server.base,
                "acme/app",
                ctrlgit_core::hosting::HostingKind::GitHubEnterprise,
            );
            git(&me, &["checkout", "-q", "main"]);
            for base in ["release", "develop"] {
                git(&me, &["push", "-q", "origin", &format!("main:{base}")]);
            }
            git(&me, &["checkout", "-q", "-b", "feature"]);
            fs::write(me.join("one.txt"), "one").unwrap();
            git(&me, &["add", "one.txt"]);
            git(&me, &["commit", "-qm", "One step"]);
            git(&me, &["push", "-q", "-u", "origin", "feature"]);
            d.app.refresh_state();
            d.run_until("feature checked out", current_branch_is("feature"));
            wait_for_the_pull_request_list(&mut d);

            d.app.execute_palette_command(
                crate::modals::command_palette::PaletteCommand::CreatePullRequest,
            );
            wait_for_proposal(&mut d);
            let used = d.exercise_window("Create Pull Request", &[]);
            assert!(used >= 2, "the base and Draft at least, used {used}");
            assert!(
                d.app.create_pr.is_some(),
                "the window is still open after its controls were used"
            );
        }
    );
}

/// A branch made from `origin/main` tracks it: *Publish and Create* pushes it under its own name,
/// never onto `main` (review 2026-11-16, A2); a push cancelled while it runs gives the form back
/// (A3); what was typed comes back when the window closes and opens again (M7, M28).
#[test]
fn e2e_a_branch_tracking_the_main_line_is_published_under_its_own_name() {
    run_isolated!(
        "e2e_a_branch_tracking_the_main_line_is_published_under_its_own_name",
        |area| {
            let server = FakeForge::start(|line, _| {
                if line.starts_with("POST /api/v3/repos/acme/app/pulls") {
                    return (201, r#"{"number":5,"html_url":"https://ghe.example.invalid/acme/app/pull/5","draft":false}"#.to_string(), 0);
                }
                (200, "[]".to_string(), 0)
            });
            let (origin, me, mut d) = repo_on_service(
                area,
                &server.base,
                "acme/app",
                ctrlgit_core::hosting::HostingKind::GitHubEnterprise,
            );
            let main_before = git_stdout(&origin, &["rev-parse", "refs/heads/main"]);
            git(
                &me,
                &["checkout", "-q", "--track", "-b", "feature", "origin/main"],
            );
            fs::write(me.join("f.txt"), "f\n").unwrap();
            git(&me, &["add", "f.txt"]);
            git(&me, &["commit", "-qm", "Feature work"]);
            d.app.refresh_state();
            d.run_until("feature checked out", current_branch_is("feature"));
            d.settle_until_still();

            d.app.execute_palette_command(
                crate::modals::command_palette::PaletteCommand::CreatePullRequest,
            );
            wait_for_proposal(&mut d);
            {
                let w = d.app.create_pr.as_mut().unwrap();
                assert_eq!(
                    w.head.branch, "feature",
                    "the head is the branch, not its upstream"
                );
                w.title = "Typed title".into();
                w.body = "Typed description".into();
                w.edited = true;
            }
            // Closed and opened again: the text comes back.
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(d.app.create_pr.is_none());
            d.app.execute_palette_command(
                crate::modals::command_palette::PaletteCommand::CreatePullRequest,
            );
            wait_for_proposal(&mut d);
            {
                let w = d.app.create_pr.as_ref().unwrap();
                assert_eq!(
                    (w.title.as_str(), w.body.as_str()),
                    ("Typed title", "Typed description")
                );
            }
            d.click_label("Publish and Create");
            wait_until_done(&mut d);
            assert!(d.has("Created pull request #5"), "{:?}", d.visible_labels());
            assert_eq!(
                git_stdout(&origin, &["rev-parse", "refs/heads/main"]),
                main_before,
                "the commit went onto main"
            );
            assert_eq!(
                git_stdout(&origin, &["rev-parse", "refs/heads/feature"]).trim(),
                git_stdout(&me, &["rev-parse", "feature"]).trim()
            );
            let sent = server.asked("POST /api/v3/repos/acme/app/pulls");
            assert!(
                sent[0].body.contains(r#""head":"feature""#),
                "{}",
                sent[0].body
            );
        }
    );
}

/// *Cancel* while *Publish and Create* pushes gives the form back (review 2026-11-16, A3).
#[cfg(unix)]
#[test]
fn e2e_a_push_cancelled_by_publish_and_create_gives_the_form_back() {
    run_isolated!(
        "e2e_a_push_cancelled_by_publish_and_create_gives_the_form_back",
        |area| {
            let server = FakeForge::start(|_, _| (200, "[]".to_string(), 0));
            let (origin, me, mut d) = repo_on_service(
                area,
                &server.base,
                "acme/app",
                ctrlgit_core::hosting::HostingKind::GitHubEnterprise,
            );
            // A slow server: its pre-receive hook waits.
            let hook = origin.join("hooks/pre-receive");
            fs::write(&hook, "#!/bin/sh\nsleep 20\n").unwrap();
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
            }
            git(&me, &["checkout", "-q", "-b", "slow"]);
            fs::write(me.join("s.txt"), "s\n").unwrap();
            git(&me, &["add", "s.txt"]);
            git(&me, &["commit", "-qm", "Slow work"]);
            d.app.refresh_state();
            d.run_until("slow checked out", current_branch_is("slow"));
            d.settle_until_still();
            d.app.execute_palette_command(
                crate::modals::command_palette::PaletteCommand::CreatePullRequest,
            );
            wait_for_proposal(&mut d);
            d.click_label("Publish and Create");
            d.run_until("the push", |app| {
                app.create_pr
                    .as_ref()
                    .is_some_and(|w| w.phase == CreatePrPhase::Publishing)
            });
            // The window's *Cancel* (the running-work indicator has one too).
            let (_, inside) = d.window("Create Pull Request").expect("the window");
            let cancel = inside
                .iter()
                .find(|w| w.label == "Cancel")
                .expect("the window's Cancel")
                .center;
            d.click(cancel);
            d.run_until("the form back", |app| {
                app.create_pr
                    .as_ref()
                    .is_some_and(|w| w.phase == CreatePrPhase::Editing)
            });
            let w = d.app.create_pr.as_ref().unwrap();
            assert!(
                w.error.as_deref().is_some_and(|e| e.contains("cancelled")),
                "{:?}",
                w.error
            );
        }
    );
}

/// The *Template* list, found by its name: another template replaces one still untouched, and
/// goes under a description written by hand (review 2026-11-16, B17, B34).
#[test]
fn e2e_a_template_replaces_a_template_and_keeps_a_written_description() {
    run_isolated!(
        "e2e_a_template_replaces_a_template_and_keeps_a_written_description",
        |area| {
            let server = FakeForge::start(|_, _| (200, "[]".to_string(), 0));
            let (_origin, me, mut d) = repo_on_service(
                area,
                &server.base,
                "acme/app",
                ctrlgit_core::hosting::HostingKind::GitHubEnterprise,
            );
            git(&me, &["checkout", "-q", "main"]);
            fs::create_dir_all(me.join(".github/PULL_REQUEST_TEMPLATE")).unwrap();
            fs::write(me.join(".github/pull_request_template.md"), "## What\n").unwrap();
            fs::write(me.join(".github/PULL_REQUEST_TEMPLATE/bug.md"), "## Bug\n").unwrap();
            git(&me, &["add", "."]);
            git(&me, &["commit", "-qm", "templates"]);
            git(&me, &["push", "-q", "origin", "main"]);
            git(&me, &["checkout", "-q", "-b", "feature"]);
            fs::write(me.join("x.txt"), "x").unwrap();
            git(&me, &["add", "x.txt"]);
            git(&me, &["commit", "-qm", "Work"]);
            git(&me, &["push", "-q", "-u", "origin", "feature"]);
            d.app.refresh_state();
            d.run_until("feature checked out", current_branch_is("feature"));
            d.settle_until_still();
            d.app.execute_palette_command(
                crate::modals::command_palette::PaletteCommand::CreatePullRequest,
            );
            wait_for_proposal(&mut d);
            let pick = |d: &mut Driver, name: &str| {
                d.click_label("Template");
                d.settle();
                let row = d
                    .widgets
                    .iter()
                    .rev()
                    .find(|w| w.label == name && w.role == Role::Button)
                    .map(|w| w.center)
                    .unwrap_or_else(|| panic!("no `{name}`: {:?}", d.visible_labels()));
                d.click(row);
                d.settle_until_still();
            };
            let body = |d: &Driver| d.app.create_pr.as_ref().unwrap().body.clone();
            assert!(body(&d).contains("## What"), "{}", body(&d));
            pick(&mut d, "bug");
            assert_eq!(
                body(&d).trim(),
                "## Bug",
                "an untouched template is replaced"
            );
            d.app.create_pr.as_mut().unwrap().body = "Written by hand".into();
            pick(&mut d, "pull_request_template");
            assert_eq!(body(&d).trim_end(), "Written by hand\n\n## What");
        }
    );
}

const LONG_REFUSAL: &str = r#"{"message":"Validation Failed","errors":[{"resource":"PullRequest","code":"custom","message":"The base branch release is protected by an organization rule that requires every pull request opened against it to reference an approved change ticket in its title, to be opened from a branch of this repository and not from a fork, and to have a linked issue in the same project before it can be created."}]}"#;

/// Review 2026-11-18, M28: a long refusal of the server is said in a band that scrolls, so the
/// window and its buttons stay on the screen at every size, down to the smallest window at a
/// 125% zoom (800x500 pixels, 640x420 points).
#[test]
fn flowb_pull_request_window_at_three_sizes_with_a_refusal() {
    run_isolated!(
        "flowb_pull_request_window_at_three_sizes_with_a_refusal",
        |area| {
            let server = FakeForge::start(|line, _| {
                if line.starts_with("POST /api/v3/repos/acme/app/pulls") {
                    return (422, LONG_REFUSAL.to_string(), 0);
                }
                (200, "[]".to_string(), 0)
            });
            let (_origin, me, mut d) = repo_on_service(
                area,
                &server.base,
                "acme/app",
                ctrlgit_core::hosting::HostingKind::GitHubEnterprise,
            );
            git(&me, &["checkout", "-q", "-b", "feature"]);
            fs::write(me.join("one.txt"), "one").unwrap();
            git(&me, &["add", "one.txt"]);
            git(&me, &["commit", "-qm", "One step"]);
            git(&me, &["push", "-q", "-u", "origin", "feature"]);
            d.app.refresh_state();
            d.run_until("feature checked out", current_branch_is("feature"));
            wait_for_the_pull_request_list(&mut d);
            let title = "Create Pull Request";
            for viewport in [vec2(1280.0, 820.0), vec2(800.0, 500.0), vec2(640.0, 420.0)] {
                d.viewport = viewport;
                d.app.console_state.is_open = false;
                d.settle_until_still();
                d.app.execute_palette_command(
                    crate::modals::command_palette::PaletteCommand::CreatePullRequest,
                );
                wait_for_proposal(&mut d);
                d.settle_until_still();
                d.click_label("Create Pull Request");
                wait_until_done(&mut d);
                let error = d.app.create_pr.as_ref().and_then(|w| w.error.clone());
                assert!(
                    error
                        .as_deref()
                        .is_some_and(|e| e.contains("protected by an organization rule")),
                    "{viewport:?}: the server's message is said: {error:?}"
                );
                d.settle_until_still();
                d.assert_window_on_screen(title, &format!("at {viewport:?}"));
                let (rect, inside) = d
                    .window(title)
                    .unwrap_or_else(|| panic!("{viewport:?}: no window: {:?}", d.visible_labels()));
                for label in [
                    "Cancel (Esc)",
                    "Create Pull Request",
                    "Open on Web",
                    "Draft",
                ] {
                    let widget = inside
                        .iter()
                        .find(|w| w.label == label)
                        .unwrap_or_else(|| panic!("{viewport:?}: no `{label}` in the window"));
                    assert!(
                        rect.expand(1.0).contains_rect(widget.rect),
                        "{viewport:?}: `{label}` {:?} is outside the window {rect:?}",
                        widget.rect
                    );
                }
                d.click_label("Cancel (Esc)");
                assert!(d.app.create_pr.is_none());
                d.settle_until_still();
            }
        }
    );
}

/// Review 2026-11-18, M29: a server error while CtrlGit has a token is said as the server gave
/// it, without sending to `gh auth login` (which would change nothing), and the error, its hint
/// and *Retry* are each on a row of their own, in a narrow sidebar too.
#[test]
fn flowb_pull_request_header_refresh_against_a_server() {
    run_isolated!(
        "flowb_pull_request_header_refresh_against_a_server",
        |area| {
            let server = FakeForge::start(|line, _| {
                if line.contains("/pulls") {
                    return (500, r#"{"message":"Server Error"}"#.to_string(), 0);
                }
                (200, "[]".to_string(), 0)
            });
            let (_origin, _me, mut d) = repo_on_service(
                area,
                &server.base,
                "acme/app",
                ctrlgit_core::hosting::HostingKind::GitHubEnterprise,
            );
            wait_for_the_pull_request_list(&mut d);
            let error = d.app.sidebar_state.pull_requests_error.clone();
            let error = error.expect("the list failed");
            assert!(error.contains("500"), "the server's answer: {error}");
            assert!(
                !error.contains("gh auth"),
                "a token is there and the server failed: {error}"
            );
            // The longest the section shows, beside a hint, in a narrow sidebar.
            d.app.sidebar_state.pull_requests_error = Some(format!(
                "To get started with GitHub CLI, please run:  gh auth login ({})",
                "x".repeat(150)
            ));
            for width in [320.0, 200.0] {
                d.app.config.sidebar_width = width;
                d.settle_until_still();
                assert!(d.has("Run 'gh auth login' in a terminal, then Retry."));
                let problems: Vec<String> = d
                    .layout_problems()
                    .into_iter()
                    .filter(|p| {
                        p.contains("Retry") || p.contains("gh auth") || p.contains('\u{E4E0}')
                    })
                    .collect();
                assert!(problems.is_empty(), "{width}: {problems:#?}");
            }
        }
    );
}

/// Review 2026-11-18, B22: the benchmarks isolated git's configuration but not the network. On
/// a clone of a real repository the app fetched its remotes in the background three seconds
/// after it opened, and asked the hosting service for CI statuses and pull requests, while the
/// benchmark measured frames. With the benchmarks' settings (`bench_config`) and environment
/// (`isolate_bench_config`), the app opened on a repository whose remote is a hosting service it
/// has an account for sends it nothing, and runs no git command that reaches a remote.
#[test]
fn e2e_a_benchmark_starts_nothing_that_goes_on_the_network() {
    run_isolated!(
        "e2e_a_benchmark_starts_nothing_that_goes_on_the_network",
        |area| {
            // SAFETY: the child test process, before the app and its threads start. The
            // benchmarks' empty git configuration is written in the temporary folder: here.
            unsafe {
                for variable in ["TMPDIR", "TMP", "TEMP"] {
                    std::env::set_var(variable, area);
                }
            }
            isolate_bench_config();
            let server = FakeForge::start(|_, _| (200, "[]".to_string(), 0));
            let (origin, me) = origin_and_clone(area, "me");
            git(
                &me,
                &[
                    "remote",
                    "set-url",
                    "origin",
                    &format!("{}/acme/app.git", server.base),
                ],
            );
            git(
                &me,
                &[
                    "remote",
                    "set-url",
                    "--push",
                    "origin",
                    origin.to_str().expect("UTF-8"),
                ],
            );
            fs::write(me.join("a.txt"), "changed\n").expect("edit a.txt");
            // An account for the server, as on a developer's machine: a request would have a
            // token to go with.
            let mut config = bench_config();
            config
                .integrations
                .custom_hosts
                .push(ctrlgit_core::config::ForgeAccountConfig {
                    host: server.base.clone(),
                    username: "ada".to_string(),
                    token: "srv-token".to_string(),
                    kind: Some(ctrlgit_core::hosting::HostingKind::GitHubEnterprise),
                    ..Default::default()
                });
            let before = last_git_command_id();
            let mut d = Driver::open_with_config(&me, config);
            // A benchmark runs for minutes: past the first background fetch's delay.
            d.app.next_auto_fetch = std::time::Instant::now();
            for _ in 0..75 {
                std::thread::sleep(Duration::from_millis(20));
                d.step(Vec::new());
            }
            d.settle_until_still();

            let asked: Vec<String> = server
                .asked
                .lock()
                .unwrap()
                .iter()
                .map(|asked| asked.line.clone())
                .collect();
            assert!(
                asked.is_empty(),
                "the hosting service was asked: {asked:#?}"
            );
            let network: Vec<String> = git_commands_since(&me, before)
                .into_iter()
                .filter(|command| {
                    ["fetch", "pull", "push", "ls-remote", "remote update"]
                        .iter()
                        .any(|verb| command.contains(verb))
                })
                .collect();
            assert!(network.is_empty(), "git reached a remote: {network:#?}");
            assert!(!d.app.config.avatars_download, "the avatars are downloaded");
            assert!(!d.app.update_check.automatic);
        }
    );
}

/// Roadmap (low priority, review 2026-11-25 `flows_shell_create_pull_request_window_closes_when_pull_requests_are_turned_off`):
/// pull requests turned off closed the *Pull Requests* dialog but left *Create Pull Request*
/// open, and its *Create* still sent the request. It closes too and says so (Matteo's choice of
/// 2026-11-26), from the palette and from Settings; what was typed comes back once they are on
/// again.
#[test]
fn e2e_create_pull_request_window_closes_when_pull_requests_are_turned_off() {
    run_isolated!(
        "e2e_create_pull_request_window_closes_when_pull_requests_are_turned_off",
        |area| {
            let repo = fixture_repo(area);
            // A hosting service on 127.0.0.1 where nothing listens: every read fails at once,
            // nothing leaves the machine.
            let server = "http://127.0.0.1:9";
            git(
                &repo,
                &["remote", "add", "origin", &format!("{server}/acme/app.git")],
            );
            git(&repo, &["checkout", "-q", "-b", "feature"]);
            let mut d = Driver::open(&repo);
            d.app.config.forge_ci_status = false;
            d.app
                .config
                .integrations
                .custom_hosts
                .push(ctrlgit_core::config::ForgeAccountConfig {
                    host: server.to_string(),
                    username: "ada".to_string(),
                    token: "srv-token".to_string(),
                    kind: Some(ctrlgit_core::hosting::HostingKind::GitHubEnterprise),
                    ..Default::default()
                });
            ctrlgit_core::config::save_config(&mut d.app.config).expect("save the account");
            d.app.refresh_state();
            d.run_until("feature checked out", current_branch_is("feature"));
            // The refresh says "Repository refreshed" when it ends: on a slow git (Windows) it
            // ended after the toggle and covered what the toggle says.
            d.run_until("the refresh", |app| {
                !app.is_refreshing && app.status_after_refresh.is_none()
            });
            d.app.open_create_pull_request("feature", Some("main"));
            d.settle();
            {
                let w = d.app.create_pr.as_mut().expect("the window opens");
                w.title = "Typed title".into();
                w.edited = true;
            }

            d.app.execute_palette_command(
                crate::modals::command_palette::PaletteCommand::TogglePullRequests,
            );
            d.settle();
            assert!(!d.app.config.pull_requests_enabled, "pull requests are off");
            assert!(
                d.app.create_pr.is_none(),
                "Create Pull Request is still open with pull requests turned off: {:?}",
                d.app.create_pr.as_ref().map(|w| w.head.label())
            );
            assert_eq!(
                status_text(&d.app),
                "Pull requests turned off: no request is sent for them. Create Pull Request was \
                 closed: nothing was created (what was typed in it is kept for when they are on \
                 again)."
            );

            // On again: the window opens with what was typed. Off from Settings: closed too.
            d.app.execute_palette_command(
                crate::modals::command_palette::PaletteCommand::TogglePullRequests,
            );
            d.settle();
            d.app.open_create_pull_request("feature", Some("main"));
            d.settle();
            assert_eq!(
                d.app.create_pr.as_ref().map(|w| w.title.as_str()),
                Some("Typed title")
            );
            d.app.config.pull_requests_enabled = false;
            d.settle();
            assert!(d.app.create_pr.is_none(), "closed from Settings too");
            assert_eq!(
                status_text(&d.app),
                "Pull requests turned off. Create Pull Request was closed: nothing was created \
                 (what was typed in it is kept for when they are on again)."
            );
        }
    );
}

/// The first page of a GitLab project's merge requests, as its REST API gives it: `!3095` down to
/// `!3046`, the newest first. `!3095` is "Fix the brushes", the others "Another change": no
/// title has a number, so a number found is the merge request's own.
fn fifty_merge_requests() -> String {
    let items: Vec<String> = (0..50u64)
        .map(|i| {
            let n = 3095 - i;
            let title = if n == 3095 {
                "Fix the brushes"
            } else {
                "Another change"
            };
            format!(
                r#"{{"iid":{n},"title":"{title}","author":{{"username":"ada"}},"source_branch":"mr-{n}","target_branch":"main","state":"opened","web_url":"https://gitlab.example.invalid/g/p/-/merge_requests/{n}","updated_at":"2026-12-08T10:{:02}:00Z"}}"#,
                59 - i
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

/// A GitLab server on 127.0.0.1 whose project `g/p` has the merge requests `page` (JSON), and a
/// clone of it whose list has been read.
fn repo_with_merge_requests(area: &Path, page: String) -> (FakeForge, Driver) {
    let server = FakeForge::start(move |line, _| {
        if line.starts_with("GET /api/v4/projects/g%2Fp/merge_requests") {
            return (200, page.clone(), 0);
        }
        (200, "[]".to_string(), 0)
    });
    let (_origin, _me, mut d) = repo_on_service(
        area,
        &server.base,
        "g/p",
        ctrlgit_core::hosting::HostingKind::GitLabSelfManaged,
    );
    wait_for_the_pull_request_list(&mut d);
    assert_eq!(
        d.app.sidebar_state.pull_requests_error,
        None,
        "{:?}",
        server.asked("GET")
    );
    d.app.sidebar_state.pull_requests_open = true;
    d.settle();
    (server, d)
}

/// Selects what the focused field holds and types `text` over it.
fn retype(d: &mut Driver, text: &str) {
    d.key(Key::A, Modifiers::COMMAND);
    d.type_text(text);
    d.settle();
}

/// A click on a merge request of the sidebar shows it in the window: GitLab numbers them `!3095`,
/// and the window's filter once got `#3095` from the click while it compared `!3095` ("No Merge
/// Requests match the active filter", Matteo, 08/12/2026). The window's filter finds it as `!n`,
/// `#n` and `n`, and says how to; the sidebar's finds it as `!n`, the way it shows it.
#[test]
fn e2e_a_merge_request_clicked_in_the_sidebar_is_shown_and_found_by_its_number() {
    run_isolated!(
        "e2e_a_merge_request_clicked_in_the_sidebar_is_shown_and_found_by_its_number",
        |area| {
            let (_server, mut d) = repo_with_merge_requests(area, fifty_merge_requests());
            assert_eq!(d.app.sidebar_state.pull_requests.len(), 50);
            let row = "!3095: Fix the brushes";
            assert!(d.has(row), "{:?}", d.visible_labels());

            d.click_label(row);
            d.settle();
            let Some(PromptModal::PullRequests { filter, .. }) = &d.app.prompt_modal else {
                panic!("the window: {:?}", d.visible_labels());
            };
            assert_eq!(filter, "!3095");
            let one = "Showing 1 of 50 Merge Request(s)";
            assert!(d.has(one), "{:?}", d.visible_labels());
            assert!(d.has("Fix the brushes"), "{:?}", d.visible_labels());

            // Typed in the window: `#n` by habit, `!n` as GitLab writes it, `n` alone.
            d.click_label("Clear");
            d.settle();
            let hint = "Search by !number, title, author, branch...";
            assert!(d.has(hint), "GitLab's sign: {:?}", d.visible_labels());
            d.click_label(hint);
            d.settle();
            for typed in ["#3095", "!3095", "3095"] {
                retype(&mut d, typed);
                assert!(
                    d.has(one) && d.has("Fix the brushes"),
                    "{typed}: {:?}",
                    d.visible_labels()
                );
            }
            // A number with a sign is that one only, not every number it starts.
            retype(&mut d, "!309");
            assert!(d.has("No Merge Requests match the active filter (ALL)."));
            d.click_label("Close");
            d.settle();
            assert!(d.app.prompt_modal.is_none());

            // The sidebar's filter, with the number as the sidebar writes it.
            d.click_label("Filter refs...");
            d.settle();
            d.type_text("!3090");
            d.settle();
            assert!(d.has("!3090: Another change"), "{:?}", d.visible_labels());
            assert!(!d.has(row));
        }
    );
}

/// A long title in a narrow window is cut with "…" in what *Check Out*, *Copy* and *Web* leave:
/// it once went on under them, the buttons drawn over its text (Matteo, 09/12/2026). The whole
/// title is shown on hover.
#[test]
fn e2e_a_long_pull_request_title_leaves_its_buttons_their_room() {
    run_isolated!(
        "e2e_a_long_pull_request_title_leaves_its_buttons_their_room",
        |area| {
            let title = "Bump the dependencies of the brushes, the filters, the plug-ins and the \
                         scripts to their latest versions, with the changes they ask for";
            let page = format!(
                r#"[{{"iid":7,"title":"{title}","author":{{"username":"dependabot"}},"source_branch":"deps","target_branch":"main","state":"opened","web_url":"https://gitlab.example.invalid/g/p/-/merge_requests/7","updated_at":"2026-12-09T08:00:00Z"}}]"#
            );
            let (_server, mut d) = repo_with_merge_requests(area, page);
            d.viewport = vec2(760.0, 600.0);
            d.settle();
            d.app.execute_palette_command(
                crate::modals::command_palette::PaletteCommand::CheckoutPullRequest,
            );
            d.settle();
            // The text of a hit is the whole title, cut or not: where it is drawn says.
            let shown = d
                .texts
                .iter()
                .rev()
                .find(|hit| hit.text == title)
                .unwrap_or_else(|| panic!("the title: {:?}", d.visible_labels()))
                .clone();
            for button in ["Check Out", "Copy", "Web"] {
                let found = d.widget_matches(button);
                let [widget] = found.as_slice() else {
                    panic!("one `{button}`: {:?}", d.visible_labels());
                };
                assert!(
                    !widget.rect.intersects(shown.rect),
                    "`{button}` at {:?} on the title at {:?}",
                    widget.rect,
                    shown.rect
                );
            }
            assert!(
                d.has("Showing 1 of 1 Merge Request(s)"),
                "the window stays in the screen: {:?}",
                d.visible_labels()
            );
            // Cut, so its whole text comes on hover: a second text, in the tooltip.
            assert_eq!(d.count_text(title), 1);
            hover(&mut d, shown.center);
            // egui shows a tooltip once the pointer rests for half a second.
            for _ in 0..45 {
                d.step(Vec::new());
            }
            assert_eq!(d.count_text(title), 2, "{:?}", d.visible_labels());
        }
    );
}
