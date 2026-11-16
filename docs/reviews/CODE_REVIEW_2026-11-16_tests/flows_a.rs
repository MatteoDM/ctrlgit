//! Review 2026-11-16, user flows (a): exploratory tests, removed after the review.
//!
//! The *Create Pull Request* window walked as a user walks it, against each service CtrlGit
//! creates pull requests on, served on 127.0.0.1.

use super::*;
use crate::modals::create_pull_request::CreatePrPhase;
use ctrlgit_core::hosting::HostingKind;
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::{Arc, Mutex};

// --- A service on 127.0.0.1 (copied from `pull_request_window.rs`) -------------------------

#[derive(Debug, Clone)]
struct Asked {
    line: String,
    body: String,
}

type Reply = (u16, String, u64);

struct FakeForge {
    base: String,
    asked: Arc<Mutex<Vec<Asked>>>,
}

impl FakeForge {
    fn start(answer: impl Fn(&str, &str) -> Reply + Send + Sync + 'static) -> Self {
        Self::start_on("127.0.0.1:0", answer).expect("a port")
    }

    fn start_on(
        addr: &str,
        answer: impl Fn(&str, &str) -> Reply + Send + Sync + 'static,
    ) -> Option<Self> {
        let listener = std::net::TcpListener::bind(addr).ok()?;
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
                    let mut length = 0usize;
                    let mut line = String::new();
                    while reader.read_line(&mut line).unwrap_or(0) > 0 && !line.trim().is_empty() {
                        let lower = line.to_ascii_lowercase();
                        if let Some(value) = lower.strip_prefix("content-length:") {
                            length = value.trim().parse().unwrap_or(0);
                        }
                        line.clear();
                    }
                    let mut body = vec![0; length];
                    let _ = reader.read_exact(&mut body);
                    let body = String::from_utf8_lossy(&body).into_owned();
                    let first = first.trim().to_string();
                    let (status, json, delay) = if first.contains(".git/") {
                        (404, "{}".to_string(), 0)
                    } else {
                        answer(&first, &body)
                    };
                    record.lock().unwrap().push(Asked { line: first, body });
                    std::thread::sleep(Duration::from_millis(delay));
                    let kind = if json.trim_start().starts_with('<') {
                        "text/html"
                    } else {
                        "application/json"
                    };
                    let _ = write!(
                        stream,
                        "HTTP/1.1 {status} X\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{json}",
                        json.len()
                    );
                });
            }
        });
        Some(Self { base, asked })
    }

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

/// Notes for the reviewer: appended to `$FLOWS_A_NOTES/<test>.txt` when set.
fn note(test: &str, text: &str) {
    if let Some(dir) = std::env::var_os("FLOWS_A_NOTES") {
        let dir = PathBuf::from(dir);
        let _ = fs::create_dir_all(&dir);
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join(format!("{test}.txt")))
            .unwrap();
        let _ = writeln!(file, "{text}");
    }
}

// --- One service ---------------------------------------------------------------------------

/// What differs between services.
#[derive(Clone, Copy)]
struct Spec {
    kind: HostingKind,
    /// The repository's path in its clone URL, without `.git`.
    project: &'static str,
    /// The request line that creates one, up to the query.
    post: &'static str,
    /// The service's answer for a pull request just created.
    created: fn(&str, u64, bool) -> String,
    item: &'static str,
    sign: &'static str,
    /// The service's templates on `main`: the default first.
    templates: &'static [(&'static str, &'static str)],
}

fn ghe_created(base: &str, n: u64, draft: bool) -> String {
    format!(r#"{{"number":{n},"html_url":"{base}/acme/app/pull/{n}","draft":{draft}}}"#)
}
fn gitlab_created(base: &str, n: u64, draft: bool) -> String {
    format!(r#"{{"iid":{n},"web_url":"{base}/g/p/-/merge_requests/{n}","draft":{draft}}}"#)
}
fn bbdc_created(base: &str, n: u64, draft: bool) -> String {
    format!(
        r#"{{"id":{n},"title":"t","draft":{draft},"state":"OPEN","fromRef":{{"id":"refs/heads/feature","displayId":"feature","repository":{{"slug":"repo","project":{{"key":"PROJ"}}}}}},"toRef":{{"id":"refs/heads/main","displayId":"main","repository":{{"slug":"repo","project":{{"key":"PROJ"}}}}}},"links":{{"self":[{{"href":"{base}/projects/PROJ/repos/repo/pull-requests/{n}"}}]}}}}"#
    )
}
fn azure_created(_base: &str, n: u64, draft: bool) -> String {
    format!(r#"{{"pullRequestId":{n},"isDraft":{draft},"status":"active"}}"#)
}

const GHE: Spec = Spec {
    kind: HostingKind::GitHubEnterprise,
    project: "acme/app",
    post: "POST /api/v3/repos/acme/app/pulls",
    created: ghe_created,
    item: "Pull Request",
    sign: "#",
    templates: &[
        (".github/pull_request_template.md", "## What\n\n## Why\n"),
        (".github/PULL_REQUEST_TEMPLATE/bug.md", "## Bug\n\nSteps:\n"),
    ],
};
const GITLAB: Spec = Spec {
    kind: HostingKind::GitLabSelfManaged,
    project: "g/p",
    post: "POST /api/v4/projects/g%2Fp/merge_requests",
    created: gitlab_created,
    item: "Merge Request",
    sign: "!",
    templates: &[
        (
            ".gitlab/merge_request_templates/Default.md",
            "## What\n\n## Why\n",
        ),
        (
            ".gitlab/merge_request_templates/Bug.md",
            "## Bug\n\nSteps:\n",
        ),
    ],
};
const BBDC: Spec = Spec {
    kind: HostingKind::BitbucketDataCenter,
    project: "scm/PROJ/repo",
    post: "POST /rest/api/1.0/projects/PROJ/repos/repo/pull-requests",
    created: bbdc_created,
    item: "Pull Request",
    sign: "#",
    templates: &[],
};
const AZURE: Spec = Spec {
    kind: HostingKind::AzureDevOpsServer,
    project: "DefaultCollection/Proj/_git/repo",
    post: "POST /DefaultCollection/Proj/_apis/git/repositories/repo/pullrequests",
    created: azure_created,
    item: "Pull Request",
    sign: "#",
    templates: &[
        (
            ".azuredevops/pull_request_template.md",
            "## What\n\n## Why\n",
        ),
        (
            ".azuredevops/pull_request_template/bug.md",
            "## Bug\n\nSteps:\n",
        ),
    ],
};

struct Service {
    spec: Spec,
    server: FakeForge,
    /// The answer to the next creations; `None`: created.
    reply: Arc<Mutex<Option<Reply>>>,
    origin: PathBuf,
    me: PathBuf,
    d: Driver,
}

/// `me`, a clone whose `origin` is `spec.project` on a service at 127.0.0.1 (`addr`) for reads
/// and a local bare repository for pushes; `main` has two templates, `release` and `develop`
/// are bases too, and `feature` (checked out, pushed) has two commits.
fn service_on(area: &Path, spec: Spec, addr: &str) -> Option<Service> {
    let reply: Arc<Mutex<Option<Reply>>> = Arc::new(Mutex::new(None));
    let numbers = Arc::new(Mutex::new(40u64));
    let base_slot = Arc::new(Mutex::new(String::new()));
    let (r, n, b) = (reply.clone(), numbers.clone(), base_slot.clone());
    let server = FakeForge::start_on(addr, move |line, body| {
        if line.starts_with(spec.post) {
            if let Some(reply) = r.lock().unwrap().clone() {
                return reply;
            }
            let mut n = n.lock().unwrap();
            *n += 1;
            let draft = body.contains(r#""draft":true"#)
                || body.contains(r#""isDraft":true"#)
                || body.contains("Draft: ");
            return (201, (spec.created)(&b.lock().unwrap(), *n, draft), 0);
        }
        if line.starts_with("GET /api/v4/projects/") && !line.contains("merge_requests") {
            return (
                200,
                r#"{"id":7,"path_with_namespace":"g/p"}"#.to_string(),
                0,
            );
        }
        if line.contains("personal_access_tokens/self") {
            return (200, r#"{"id":1,"scopes":["api"]}"#.to_string(), 0);
        }
        if line.contains("/_apis/") {
            return (200, r#"{"value":[],"count":0}"#.to_string(), 0);
        }
        if line.contains("/rest/api/1.0/") {
            return (200, r#"{"values":[],"isLastPage":true}"#.to_string(), 0);
        }
        (200, "[]".to_string(), 0)
    })?;
    *base_slot.lock().unwrap() = server.base.clone();

    let (origin, me) = origin_and_clone(area, "me");
    git(&me, &["checkout", "-q", "main"]);
    for (path, text) in spec.templates {
        let path = me.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    fs::write(me.join("readme.md"), "app\n").unwrap();
    git(&me, &["add", "."]);
    git(&me, &["commit", "-qm", "templates"]);
    git(&me, &["push", "-q", "origin", "main"]);
    for base in ["release", "develop"] {
        git(&me, &["push", "-q", "origin", &format!("main:{base}")]);
    }
    git(&me, &["fetch", "-q", "origin"]);
    git(&me, &["checkout", "-q", "-b", "feature"]);
    for (file, subject) in [("one.txt", "First step"), ("two.txt", "Second step")] {
        fs::write(me.join(file), file).unwrap();
        git(&me, &["add", file]);
        git(&me, &["commit", "-qm", subject]);
    }
    git(&me, &["push", "-q", "-u", "origin", "feature"]);
    git(
        &me,
        &[
            "remote",
            "set-url",
            "origin",
            &format!("{}/{}.git", server.base, spec.project),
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
    fs::write(me.join("a.txt"), "changed\n").unwrap();

    let mut config = CtrlGitConfig {
        auto_fetch_interval_minutes: 0,
        forge_ci_status: false,
        ..CtrlGitConfig::default()
    };
    config
        .integrations
        .custom_hosts
        .push(ctrlgit_core::config::ForgeAccountConfig {
            host: server.base.clone(),
            username: "ada".to_string(),
            token: "srv-token".to_string(),
            kind: Some(spec.kind),
            ..Default::default()
        });
    ctrlgit_core::config::save_config(&config).expect("save the account");
    let mut d = Driver::open_with_config(&me, config);
    d.run_until("feature checked out", current_branch_is("feature"));
    d.settle_until_still();
    Some(Service {
        spec,
        server,
        reply,
        origin,
        me,
        d,
    })
}

fn service(area: &Path, spec: Spec) -> Service {
    service_on(area, spec, "127.0.0.1:0").expect("a port")
}

impl Service {
    fn posts(&self) -> Vec<Asked> {
        self.server.asked(self.spec.post)
    }

    fn title(&self) -> String {
        format!("Create {}", self.spec.item)
    }
}

// --- What a user does in the window ---------------------------------------------------------

fn wait_for_proposal(d: &mut Driver) {
    d.run_until("the proposal", |app| {
        app.create_pr.as_ref().is_some_and(|w| !w.reading)
    });
    d.settle_until_still();
}

/// Waits for the push or the request to end, up to `secs`.
fn wait_until_answered(d: &mut Driver, secs: u64) {
    let deadline = std::time::Instant::now() + Duration::from_secs(secs);
    while std::time::Instant::now() < deadline {
        d.step(Vec::new());
        let done = d.app.create_pr.as_ref().is_none_or(|w| {
            matches!(w.phase, CreatePrPhase::Done(_) | CreatePrPhase::Editing) && w.answer.is_none()
        });
        if done {
            d.settle();
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!(
        "no answer in {secs} s: phase {:?}",
        d.app.create_pr.as_ref().map(|w| w.phase.clone())
    );
}

fn widget(d: &Driver, label: &str, role: Role) -> Option<Widget> {
    d.widgets
        .iter()
        .find(|w| w.label == label && w.role == role)
        .cloned()
}

/// Clicks inside the top left of a field: a long text makes its node taller than the window.
fn click_field(d: &mut Driver, label: &str, role: Role) {
    let w = widget(d, label, role)
        .unwrap_or_else(|| panic!("no {role:?} `{label}`: {:?}", d.visible_labels()));
    let at = pos2(
        (w.rect.left() + 20.0).min(w.rect.right() - 2.0),
        (w.rect.top() + 8.0).min(w.rect.bottom() - 2.0),
    );
    d.click(at);
}

fn select_all(d: &mut Driver) {
    d.key(
        Key::A,
        Modifiers {
            ctrl: true,
            command: true,
            ..Default::default()
        },
    );
}

/// The window is there, at its size, inside the screen, with its fields and buttons.
fn assert_whole(d: &Driver, title: &str, step: &str) -> Rect {
    let (rect, inside) = d.window(title).unwrap_or_else(|| {
        panic!(
            "{step}: no window `{title}`; visible: {:?}",
            d.visible_labels()
        )
    });
    let view = Rect::from_min_size(Pos2::ZERO, d.viewport);
    assert!(
        rect.height() >= 200.0,
        "{step}: `{title}` folded to {:.0} px: {:?}",
        rect.height(),
        d.visible_labels()
    );
    assert!(
        view.expand(1.0).contains_rect(rect),
        "{step}: `{title}` {rect:?} is not inside the screen {view:?}"
    );
    let window = d.app.create_pr.as_ref().expect("the window's state");
    let needed: Vec<String> = match window.phase {
        CreatePrPhase::Done(_) => vec!["Close".into()],
        CreatePrPhase::Publishing | CreatePrPhase::Creating => {
            vec![
                "Cancel".into(),
                "Title".into(),
                "Into".into(),
                "Draft".into(),
            ]
        }
        CreatePrPhase::Editing => vec![
            "Cancel (Esc)".into(),
            "Open on Web".into(),
            window.create_label(),
            "Title".into(),
            "Description".into(),
            "Into".into(),
            "Draft".into(),
        ],
    };
    for label in needed {
        assert!(
            inside
                .iter()
                .any(|w| w.label == label && view.contains(w.center)),
            "{step}: `{label}` is not drawn in `{title}` {rect:?}; inside: {:?}",
            inside
                .iter()
                .map(|w| (w.label.clone(), w.center))
                .collect::<Vec<_>>()
        );
    }
    rect
}

/// Text that starts with `start` is drawn inside `rect` and on screen.
fn assert_text_in(d: &Driver, start: &str, rect: Rect, step: &str) {
    let probe: String = start.chars().take(40).collect();
    let hit = d
        .texts
        .iter()
        .rev()
        .find(|t| t.text.starts_with(&probe))
        .unwrap_or_else(|| panic!("{step}: `{probe}` is not drawn: {:?}", d.visible_labels()));
    assert!(
        rect.expand(1.0).contains_rect(hit.rect) && hit.clip.intersects(hit.rect),
        "{step}: `{probe}` drawn at {:?}, outside {rect:?} or clipped by {:?}",
        hit.rect,
        hit.clip
    );
}

fn open_from_menu(d: &mut Driver, branch: &str) {
    d.context_click_label(&format!("Local branch {branch}"));
    d.settle();
    d.click_label("\u{E0A0} Create Pull Request…");
    wait_for_proposal(d);
}

fn open_from_palette(d: &mut Driver) {
    d.key(
        Key::P,
        Modifiers {
            ctrl: true,
            shift: true,
            ..Default::default()
        },
    );
    assert!(d.app.command_palette.is_open);
    d.type_text("create pull request");
    d.settle();
    d.key(Key::Enter, Modifiers::NONE);
    wait_for_proposal(d);
}

/// Clicks the base's list, types `filter` and presses Enter.
fn choose_base_by_enter(d: &mut Driver, filter: &str) {
    let combo = widget(d, "Into", Role::ComboBox).expect("the base's list");
    d.click(combo.center);
    d.settle();
    if !d.has("Search branches") {
        d.click(combo.center);
        d.settle();
    }
    let open_before = d.has("Search branches");
    select_all(d);
    d.type_text(filter);
    let shown: Vec<String> = d
        .texts
        .iter()
        .filter(|t| t.text.contains(filter) || t.text.starts_with("origin/"))
        .map(|t| t.text.clone())
        .collect();
    let focused = d.ctx.memory(|m| m.focused());
    d.key(Key::Enter, Modifiers::NONE);
    wait_for_proposal(d);
    note(
        "choose_base_by_enter",
        &format!(
            "filter {filter}: list open {open_before}, after typing {shown:?}, focus {focused:?}, chosen {:?}",
            d.app
                .create_pr
                .as_ref()
                .unwrap()
                .chosen_base()
                .map(|b| b.label())
        ),
    );
}

/// Clicks `label` in the base's list once it is open.
fn choose_base_by_click(d: &mut Driver, label: &str) {
    let combo = widget(d, "Into", Role::ComboBox).expect("the base's list");
    d.click(combo.center);
    d.settle();
    if !d.has("Search branches") {
        // After a choice made with Enter the first click only closes the list egui still
        // thinks open (`flows_a_base_list_reopens_after_enter`).
        d.click(combo.center);
        d.settle();
    }
    if !d
        .widgets
        .iter()
        .any(|w| w.label == label && w.role != Role::ComboBox)
    {
        // ... and the search typed before Enter is still in it.
        select_all(d);
        d.key(Key::Backspace, Modifiers::NONE);
    }
    let row = d
        .widgets
        .iter()
        .rev()
        .find(|w| w.label == label && w.role != Role::ComboBox)
        .map(|w| w.center)
        .unwrap_or_else(|| {
            panic!(
                "no row `{label}`; popup open {}; origin texts {:?}",
                egui::Popup::is_any_open(&d.ctx),
                d.texts
                    .iter()
                    .filter(|t| t.text.contains("release")
                        || t.text.contains("branch")
                        || t.text.contains("match"))
                    .map(|t| (t.text.clone(), t.rect.min))
                    .collect::<Vec<_>>()
            )
        });
    d.click(row);
    wait_for_proposal(d);
}

fn click_create(d: &mut Driver) {
    let label = d.app.create_pr.as_ref().unwrap().create_label();
    let button = d
        .widgets
        .iter()
        .find(|w| w.label == label && w.role == Role::Button)
        .map(|w| w.center)
        .unwrap_or_else(|| panic!("no `{label}`: {:?}", d.visible_labels()));
    d.click(button);
}

/// The close button in the window's title bar.
fn click_x(d: &mut Driver, title: &str) {
    let (rect, inside) = d.window(title).expect("the window");
    let x = inside
        .iter()
        .filter(|w| w.role == Role::Button && w.center.y < rect.top() + 32.0)
        .max_by(|a, b| a.center.x.total_cmp(&b.center.x))
        .map(|w| w.center)
        .unwrap_or(pos2(rect.right() - 16.0, rect.top() + 14.0));
    d.click(x);
}

/// A server answer, the window's state after it, and where its error is drawn.
fn create_answered(s: &mut Service, reply: Reply, step: &str) -> Option<String> {
    *s.reply.lock().unwrap() = Some(reply.clone());
    let before = s.posts().len();
    let (title, body) = {
        let w = s.d.app.create_pr.as_ref().unwrap();
        (w.title.clone(), w.body.clone())
    };
    click_create(&mut s.d);
    wait_until_answered(&mut s.d, 30);
    s.d.settle_until_still();
    // GitLab tries a refused token once more as `PRIVATE-TOKEN` (older servers).
    assert!(
        (before + 1..=before + 2).contains(&s.posts().len()),
        "{step}: one request sent"
    );
    let rect = assert_whole(&s.d, &s.title(), step);
    let w = s.d.app.create_pr.as_ref().unwrap();
    assert_eq!(w.phase, CreatePrPhase::Editing, "{step}");
    assert_eq!(
        (&w.title, &w.body),
        (&title, &body),
        "{step}: the text is kept"
    );
    let error = w.error.clone();
    if let Some(error) = &error {
        assert_text_in(&s.d, error, rect, step);
        note("errors", &format!("{:?} {step}: {error}", s.spec.kind));
    } else {
        panic!("{step}: no error said");
    }
    error
}

// --- The walks -----------------------------------------------------------------------------

/// Everything a user does with the window, on one service.
fn walk(area: &Path, spec: Spec, test: &str) {
    walk_service(service(area, spec), test);
}

fn walk_service(mut s: Service, test: &str) {
    let spec = s.spec;
    let title = s.title();
    let notes = |t: &str| note(test, t);

    // From the branch menu: the proposal, the template, the base.
    open_from_menu(&mut s.d, "feature");
    let rect = assert_whole(&s.d, &title, "opened from the branch menu");
    notes(&format!("window {rect:?}"));
    {
        let w = s.d.app.create_pr.as_ref().unwrap();
        assert_eq!(w.chosen_base().unwrap().label(), "origin/main");
        assert_eq!(w.commits, Some((2, false)));
        assert_eq!(w.problem, None, "{:?}", w.problem);
        assert_eq!(w.templates.len(), spec.templates.len(), "the templates");
        notes(&format!("proposed title {:?} body {:?}", w.title, w.body));
    }
    assert!(
        s.d.has(&format!("2 commits of 'feature' into 'origin/main'")),
        "{:?}",
        s.d.visible_labels()
    );
    let combos =
        s.d.window(&title)
            .unwrap()
            .1
            .iter()
            .filter(|w| w.role == Role::ComboBox)
            .map(|w| w.label.clone())
            .collect::<Vec<_>>();
    notes(&format!("named lists in the window: {combos:?}"));
    let used = s.d.exercise_window(&title, &[]);
    assert!(used >= 2, "base and Draft: {used}");
    assert_whole(&s.d, &title, "after every control was used");
    if s.d.app.create_pr.as_ref().unwrap().draft {
        s.d.click_label("Draft");
    }

    // Another base by typing and Enter, then by clicks.
    choose_base_by_enter(&mut s.d, "release");
    assert_eq!(
        s.d.app
            .create_pr
            .as_ref()
            .unwrap()
            .chosen_base()
            .unwrap()
            .label(),
        "origin/release",
        "Enter picks the first match"
    );
    assert_whole(&s.d, &title, "base chosen with Enter");
    // The list then stays half open (`flows_a_base_list_reopens_after_enter`): closed and
    // opened again, from the palette.
    s.d.click_label("Cancel (Esc)");
    if s.d.app.create_pr.is_some() {
        s.d.click_label("Cancel (Esc)");
    }
    assert!(s.d.app.create_pr.is_none());
    open_from_palette(&mut s.d);
    assert_whole(&s.d, &title, "reopened from the palette");
    choose_base_by_click(&mut s.d, "origin/develop");
    assert_whole(&s.d, &title, "base chosen with a click");
    assert!(
        s.d.has("2 commits of 'feature' into 'origin/develop'"),
        "{:?}",
        s.d.visible_labels()
    );
    choose_base_by_click(&mut s.d, "origin/main");
    assert_whole(&s.d, &title, "base chosen back");
    // A click elsewhere in the window closes what egui still holds open.
    let at = widget(&s.d, "Description", Role::Label).map(|w| w.center);
    if let Some(at) = at {
        s.d.click(at);
    }
    assert!(!egui::Popup::is_any_open(&s.d.ctx), "the list closed");

    // The template list (it has no accessible name: found by its text).
    if spec.templates.len() > 1 {
        let (shown, other) = {
            let w = s.d.app.create_pr.as_ref().unwrap();
            let shown = w.template.map(|i| w.templates[i].name.clone());
            let other = w
                .templates
                .iter()
                .enumerate()
                .find(|(i, _)| Some(*i) != w.template)
                .map(|(_, t)| t.name.clone())
                .unwrap();
            (shown.unwrap_or_else(|| "None".to_string()), other)
        };
        notes(&format!("template shown {shown:?}, other {other:?}"));
        let at = s.d.text_center(&shown).expect("the template's name");
        s.d.click(at);
        s.d.settle();
        let row =
            s.d.widgets
                .iter()
                .rev()
                .find(|w| w.label == other)
                .map(|w| w.center)
                .unwrap_or_else(|| panic!("no `{other}`: {:?}", s.d.visible_labels()));
        s.d.click(row);
        s.d.settle_until_still();
        assert_whole(&s.d, &title, "another template");
        assert!(
            s.d.app.create_pr.as_ref().unwrap().body.contains("Bug"),
            "{:?}",
            s.d.app.create_pr.as_ref().unwrap().body
        );
    }

    // The title and a long description typed.
    click_field(&mut s.d, "Title", Role::TextInput);
    select_all(&mut s.d);
    s.d.type_text("Add the login page");
    click_field(&mut s.d, "Description", Role::MultilineTextInput);
    select_all(&mut s.d);
    let line = "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod.\n";
    let long: String = line.repeat(70); // ~5100 characters, 70 lines
    s.d.type_text(&long);
    s.d.settle_until_still();
    {
        let w = s.d.app.create_pr.as_ref().unwrap();
        assert_eq!(w.title, "Add the login page");
        assert_eq!(w.body, long, "the description typed");
    }
    let rect = assert_whole(&s.d, &title, "a long description typed");
    let azure = spec.kind == HostingKind::AzureDevOpsServer;
    if azure {
        let counter = format!("{} / 4000", long.chars().count());
        assert!(s.d.has(&counter), "{counter}: {:?}", s.d.visible_labels());
        let blocker = s.d.app.create_pr.as_ref().unwrap().blocker().unwrap();
        assert!(blocker.contains("at most 4000"), "{blocker}");
        assert_text_in(&s.d, &blocker, rect, "Azure's limit said");
        // Ctrl+Enter does nothing either.
        s.d.key(
            Key::Enter,
            Modifiers {
                ctrl: true,
                command: true,
                ..Default::default()
            },
        );
        assert!(s.posts().is_empty(), "nothing sent over the limit");
        // Shortened under the limit.
        let w = s.d.app.create_pr.as_mut().unwrap();
        w.body = line.repeat(50);
        s.d.settle();
        assert!(s.d.app.create_pr.as_ref().unwrap().blocker().is_none());
    } else {
        assert_eq!(s.d.app.create_pr.as_ref().unwrap().blocker(), None);
    }

    // Smaller screens: the window and its buttons stay on screen.
    for size in [vec2(1024.0, 640.0), vec2(800.0, 520.0), vec2(640.0, 420.0)] {
        s.d.viewport = size;
        s.d.settle_until_still();
        assert_whole(&s.d, &title, &format!("a {size:?} window"));
    }
    s.d.viewport = vec2(1440.0, 900.0);
    s.d.settle_until_still();

    // What the server can answer.
    let mut errors = Vec::new();
    for (status, body, step) in [
        (404, r#"{"message":"Not Found"}"#.to_string(), "404"),
        (500, "{}".to_string(), "500"),
        (
            200,
            "<!DOCTYPE html><html><head><title>Sign in</title></head><body>x</body></html>"
                .to_string(),
            "an HTML page",
        ),
        (
            502,
            "<html><head><title>502 Bad Gateway</title></head></html>".to_string(),
            "502 HTML",
        ),
        (201, "{}".to_string(), "201 without a pull request"),
        (201, "not json".to_string(), "201 not JSON"),
    ] {
        errors.push(create_answered(&mut s, (status, body, 0), step));
        let w = s.d.app.create_pr.as_ref().unwrap();
        assert_eq!(w.blocker(), None, "{step}: it can be tried again");
    }
    notes(&format!("errors {errors:#?}"));

    // Slow: cancelled while Creating, and the late answer changes nothing.
    *s.reply.lock().unwrap() = Some((201, (spec.created)(&s.server.base, 77, false), 6_000));
    let before = s.posts().len();
    click_create(&mut s.d);
    s.d.run_until("the request sent", |_| true);
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while s.server.asked(spec.post).len() == before && std::time::Instant::now() < deadline {
        s.d.step(Vec::new());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        s.d.app.create_pr.as_ref().unwrap().phase,
        CreatePrPhase::Creating
    );
    assert_whole(&s.d, &title, "while Creating");
    // Esc and the X do not close it while it runs.
    s.d.key(Key::Escape, Modifiers::NONE);
    assert!(s.d.app.create_pr.is_some(), "Esc while creating");
    let started = std::time::Instant::now();
    s.d.click_label("Cancel");
    wait_until_answered(&mut s.d, 10);
    let took = started.elapsed();
    notes(&format!("cancel during Creating took {took:?}"));
    {
        let w = s.d.app.create_pr.as_ref().expect("the window stays");
        assert_eq!(w.phase, CreatePrPhase::Editing);
        assert!(
            w.error.as_deref().is_some_and(|e| e.contains("cancel")),
            "{:?}",
            w.error
        );
    }
    assert!(took < Duration::from_secs(3), "cancel took {took:?}");
    assert_whole(&s.d, &title, "after the cancel");
    std::thread::sleep(Duration::from_millis(6_500));
    s.d.settle_until_still();
    assert_eq!(
        s.d.app.create_pr.as_ref().unwrap().phase,
        CreatePrPhase::Editing,
        "the late answer is dropped"
    );

    // Created, as a draft, then created again: the one open.
    *s.reply.lock().unwrap() = None;
    s.d.click_label("Draft");
    click_create(&mut s.d);
    wait_until_answered(&mut s.d, 30);
    let number = match &s.d.app.create_pr.as_ref().unwrap().phase {
        CreatePrPhase::Done(created) => created.number,
        other => panic!(
            "not created: {other:?} {:?}",
            s.d.app.create_pr.as_ref().unwrap().error
        ),
    };
    s.d.settle_until_still();
    let said = format!(
        "Created draft {} {}{number}",
        spec.item.to_lowercase(),
        spec.sign
    );
    assert!(s.d.has(&said), "{said}: {:?}", s.d.visible_labels());
    assert_whole(&s.d, &title, "created");
    let sent = s.posts().last().unwrap().body.clone();
    notes(&format!("created with {sent}"));
    assert!(sent.contains("Add the login page"), "{sent}");
    let _ = crate::external::take_opened();
    if s.d.has("Open in Browser") {
        s.d.click_label("Open in Browser");
        notes(&format!("opened {:?}", crate::external::take_opened()));
    } else {
        notes("no Open in Browser after creating");
    }
    s.d.click_label("Close");
    assert!(s.d.app.create_pr.is_none());

    // Reopened from the palette: whole, and Open on Web.
    open_from_palette(&mut s.d);
    assert_whole(&s.d, &title, "reopened from the palette");
    let _ = crate::external::take_opened();
    s.d.click_label("Open on Web");
    let opened = crate::external::take_opened();
    notes(&format!("Open on Web: {opened:?}"));
    let web_page = opened.first().cloned().unwrap_or_default();
    assert_eq!(opened.len(), 1, "{opened:?}");
    assert!(
        opened[0].contains("feature") && opened[0].contains("main"),
        "{opened:?}"
    );
    assert_whole(&s.d, &title, "after Open on Web");

    // Cancel (Esc), the X, reopened whole each time.
    s.d.click_label("Cancel (Esc)");
    assert!(s.d.app.create_pr.is_none(), "Cancel (Esc) closes");
    open_from_palette(&mut s.d);
    assert_whole(&s.d, &title, "reopened after Cancel");
    click_x(&mut s.d, &title);
    assert!(s.d.app.create_pr.is_none(), "the X closes");
    open_from_menu(&mut s.d, "feature");
    assert_whole(&s.d, &title, "reopened after the X");

    // 403 and 401: said, with the button to the account.
    for (status, step) in [(403, "403"), (401, "401")] {
        create_answered(
            &mut s,
            (status, r#"{"message":"nope"}"#.to_string(), 0),
            step,
        );
        let rect = assert_whole(&s.d, &title, step);
        let w = s.d.app.create_pr.as_ref().unwrap();
        assert!(w.problem.is_some(), "{step}: {:?}", w.error);
        let blocker = w.blocker().unwrap();
        assert_text_in(&s.d, &blocker, rect, step);
        assert!(
            s.d.has("Add Account…"),
            "{step}: {:?}",
            s.d.visible_labels()
        );
        // Closed and opened again: the account is read again.
        s.d.click_label("Cancel (Esc)");
        open_from_menu(&mut s.d, "feature");
    }

    // Last, as it does not stop the walk: Open on Web went to the server of the remote.
    assert!(
        web_page.starts_with(&format!("{}/", s.server.base)),
        "Open on Web opened {web_page}, not a page of {}",
        s.server.base
    );
}

#[test]
fn flows_a_github_enterprise() {
    run_isolated!("flows_a_github_enterprise", |area| {
        walk(area, GHE, "flows_a_github_enterprise");
    });
}

#[test]
fn flows_a_gitlab() {
    run_isolated!("flows_a_gitlab", |area| {
        walk(area, GITLAB, "flows_a_gitlab");
    });
}

#[test]
fn flows_a_bitbucket_data_center() {
    run_isolated!("flows_a_bitbucket_data_center", |area| {
        walk(area, BBDC, "flows_a_bitbucket_data_center");
    });
}

/// Azure DevOps Server on its usual http port, 8080.
#[test]
fn flows_a_azure_devops_server() {
    run_isolated!("flows_a_azure_devops_server", |area| {
        let Some(s) = service_on(area, AZURE, "127.0.0.1:8080") else {
            note("flows_a_azure_devops_server", "8080 busy: skipped");
            return;
        };
        walk_service(s, "flows_a_azure_devops_server");
    });
}

/// Azure DevOps Server over http on another port, as a Settings account names it
/// (`http://tfs.corp:8081`): the requests go where the account says.
#[test]
fn flows_a_azure_devops_server_on_another_http_port() {
    run_isolated!("flows_a_azure_devops_server_on_another_http_port", |area| {
        let mut s = service(area, AZURE);
        open_from_menu(&mut s.d, "feature");
        assert_whole(&s.d, &s.title(), "opened");
        let w = s.d.app.create_pr.as_ref().unwrap();
        assert_eq!(w.problem, None, "{:?}", w.problem);
        note(
            "flows_a_azure_devops_server_on_another_http_port",
            &format!("base {:?}", w.chosen_base().map(|b| b.info.clone())),
        );
        click_create(&mut s.d);
        wait_until_answered(&mut s.d, 30);
        let w = s.d.app.create_pr.as_ref().unwrap();
        assert!(
            matches!(w.phase, CreatePrPhase::Done(_)),
            "not created on {}: {:?}; asked {:?}",
            s.server.base,
            w.error,
            s.server
                .asked
                .lock()
                .unwrap()
                .iter()
                .map(|a| a.line.clone())
                .collect::<Vec<_>>()
        );
    });
}

fn publication_is(
    branch: &'static str,
    state: ctrlgit_core::forge::PublishState,
) -> impl Fn(&CtrlGitApp) -> bool {
    move |app| {
        app.repo_state.as_ref().is_some_and(|r| {
            r.branches.iter().any(|b| {
                b.name == branch && ctrlgit_core::forge::BranchPublication::of(b).state == state
            })
        })
    }
}

/// Ahead, diverged, a push the server refuses; another repository tab while it is open.
#[test]
fn flows_a_publish_states_and_tabs() {
    run_isolated!("flows_a_publish_states_and_tabs", |area| {
        use ctrlgit_core::forge::PublishState;
        let mut s = service(area, GHE);
        let title = s.title();

        // Ahead: one commit not pushed, pushed by Publish and Create.
        fs::write(s.me.join("three.txt"), "3").unwrap();
        git(&s.me, &["add", "three.txt"]);
        git(&s.me, &["commit", "-qm", "Third step"]);
        s.d.app.refresh_state();
        s.d.run_until(
            "feature ahead",
            publication_is(
                "feature",
                PublishState::Ahead {
                    ahead: 1,
                    behind: 0,
                },
            ),
        );
        s.d.settle_until_still();
        open_from_menu(&mut s.d, "feature");
        let rect = assert_whole(&s.d, &title, "ahead");
        assert_eq!(
            s.d.app.create_pr.as_ref().unwrap().create_label(),
            "Publish and Create"
        );
        assert_text_in(&s.d, "1 commit is not pushed", rect, "ahead note");
        click_create(&mut s.d);
        wait_until_answered(&mut s.d, 30);
        assert!(
            matches!(
                s.d.app.create_pr.as_ref().unwrap().phase,
                CreatePrPhase::Done(_)
            ),
            "{:?}",
            s.d.app.create_pr.as_ref().unwrap().error
        );
        assert_eq!(
            git_stdout(&s.origin, &["rev-parse", "refs/heads/feature"]).trim(),
            git_stdout(&s.me, &["rev-parse", "feature"]).trim(),
            "pushed first"
        );
        s.d.click_label("Close");

        // Diverged: the server has a commit this branch lacks and it has one the server lacks.
        let other = clone_of(area, &s.origin, "other");
        git(&other, &["checkout", "-q", "feature"]);
        fs::write(other.join("theirs.txt"), "theirs").unwrap();
        git(&other, &["add", "theirs.txt"]);
        git(&other, &["commit", "-qm", "Theirs"]);
        git(&other, &["push", "-q", "origin", "feature"]);
        fs::write(s.me.join("mine.txt"), "mine").unwrap();
        git(&s.me, &["add", "mine.txt"]);
        git(&s.me, &["commit", "-qm", "Mine"]);
        git(
            &s.me,
            &[
                "fetch",
                "-q",
                s.origin.to_str().unwrap(),
                "+refs/heads/feature:refs/remotes/origin/feature",
            ],
        );
        s.d.app.refresh_state();
        s.d.run_until(
            "feature diverged",
            publication_is(
                "feature",
                PublishState::Ahead {
                    ahead: 1,
                    behind: 1,
                },
            ),
        );
        s.d.settle_until_still();
        open_from_menu(&mut s.d, "feature");
        let rect = assert_whole(&s.d, &title, "diverged");
        let blocker = s.d.app.create_pr.as_ref().unwrap().blocker().unwrap();
        assert!(blocker.contains("diverged"), "{blocker}");
        assert_text_in(&s.d, &blocker, rect, "diverged said");
        let posts = s.posts().len();
        click_create(&mut s.d);
        s.d.settle_until_still();
        assert_eq!(s.posts().len(), posts, "nothing sent");
        s.d.click_label("Cancel (Esc)");

        // A branch the server refuses to take (its hook): said, nothing created.
        let hook = s.origin.join("hooks/pre-receive");
        fs::write(&hook, "#!/bin/sh\necho 'refused by policy' >&2\nexit 1\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
        }
        git(&s.me, &["checkout", "-q", "-b", "hooked", "main"]);
        fs::write(s.me.join("h.txt"), "h").unwrap();
        git(&s.me, &["add", "h.txt"]);
        git(&s.me, &["commit", "-qm", "Hooked work"]);
        s.d.app.refresh_state();
        s.d.run_until("hooked checked out", current_branch_is("hooked"));
        s.d.settle_until_still();
        open_from_menu(&mut s.d, "hooked");
        assert_eq!(
            s.d.app.create_pr.as_ref().unwrap().create_label(),
            "Publish and Create"
        );
        click_create(&mut s.d);
        wait_until_answered(&mut s.d, 30);
        s.d.settle_until_still();
        let rect = assert_whole(&s.d, &title, "push refused");
        let error =
            s.d.app
                .create_pr
                .as_ref()
                .unwrap()
                .error
                .clone()
                .expect("the push's failure said");
        note(
            "flows_a_publish_states_and_tabs",
            &format!("refused push: {error}"),
        );
        assert_text_in(&s.d, &error, rect, "push refused said");
        assert!(error.contains("refused by policy"), "{error}");
        assert_eq!(s.posts().len(), posts, "nothing created");

        // Another repository tab while it is open, by Ctrl+Tab with the focus off the text.
        s.d.click_label("Cancel (Esc)");
        fs::remove_file(&hook).unwrap();
        let second = area.join("second");
        fs::create_dir_all(&second).unwrap();
        git(&second, &["init", "-q", "-b", "main"]);
        git(&second, &["config", "user.name", "x"]);
        git(&second, &["config", "user.email", "x@example.invalid"]);
        git(&second, &["commit", "-q", "--allow-empty", "-m", "x"]);
        let first = s.d.app.repo_root.clone();
        s.d.app.open_repository_now(
            canonical_path(&second)
                .unwrap()
                .to_string_lossy()
                .to_string(),
        );
        s.d.settle();
        s.d.app.switch_to_repo_tab(0);
        s.d.run_until("back in the first", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.branch.as_deref() == Some("hooked"))
        });
        s.d.settle_until_still();
        open_from_menu(&mut s.d, "hooked");
        click_field(&mut s.d, "Title", Role::TextInput);
        select_all(&mut s.d);
        s.d.type_text("Typed before switching");
        s.d.click_label("Draft");
        s.d.settle();
        s.d.key(Key::Tab, Modifiers::CTRL);
        s.d.settle_until_still();
        let switched = s.d.app.repo_root != first;
        note(
            "flows_a_publish_states_and_tabs",
            &format!(
                "Ctrl+Tab with the window open: switched={switched}, window={}",
                s.d.app.create_pr.is_some()
            ),
        );
        if switched {
            s.d.key(Key::Tab, Modifiers::CTRL);
            s.d.settle_until_still();
            assert_eq!(s.d.app.repo_root, first);
            assert!(
                s.d.app.create_pr.is_some(),
                "Ctrl+Tab with the window open switched the repository and closed the window with its text; back in the first tab it is gone"
            );
        } else {
            assert_whole(&s.d, &title, "after Ctrl+Tab");
        }
    });
}

/// A merge request from a fork: `origin` is the fork, `upstream` the project.
#[test]
fn flows_a_gitlab_fork() {
    run_isolated!("flows_a_gitlab_fork", |area| {
        let mut s = service(area, GITLAB);
        let base = s.server.base.clone();
        // origin becomes the fork `ada/p`; upstream the project `g/p`, with its branches.
        git(
            &s.me,
            &["remote", "set-url", "origin", &format!("{base}/ada/p.git")],
        );
        git(
            &s.me,
            &["remote", "add", "upstream", &format!("{base}/g/p.git")],
        );
        for branch in ["main", "release"] {
            git(
                &s.me,
                &[
                    "update-ref",
                    &format!("refs/remotes/upstream/{branch}"),
                    &format!("refs/remotes/origin/{branch}"),
                ],
            );
        }
        s.d.app.refresh_state();
        s.d.run_until("upstream's branches", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.remote_branches.iter().any(|b| b.name == "upstream/main"))
        });
        s.d.settle_until_still();
        open_from_menu(&mut s.d, "feature");
        let title = s.title();
        assert_whole(&s.d, &title, "fork");
        {
            let w = s.d.app.create_pr.as_ref().unwrap();
            assert_eq!(w.chosen_base().unwrap().label(), "upstream/main");
            assert_eq!(w.head_repo, "ada/p");
        }
        assert!(
            s.d.has("feature (ada/p)"),
            "the fork is named: {:?}",
            s.d.visible_labels()
        );
        let used = s.d.exercise_window(&title, &[]);
        assert!(used >= 2);
        // Into the fork's own main: not a fork any more.
        choose_base_by_click(&mut s.d, "origin/main");
        assert_eq!(s.d.app.create_pr.as_ref().unwrap().head_repo, "");
        assert!(s.d.has("feature"), "{:?}", s.d.visible_labels());
        assert_whole(&s.d, &title, "into the fork's main");
        choose_base_by_click(&mut s.d, "upstream/main");
        assert_eq!(s.d.app.create_pr.as_ref().unwrap().head_repo, "ada/p");
        let asked_before = s.server.asked("POST").len();
        click_create(&mut s.d);
        wait_until_answered(&mut s.d, 30);
        let posts: Vec<Asked> = s.server.asked("POST")[asked_before..].to_vec();
        note(
            "flows_a_gitlab_fork",
            &format!(
                "asked {:?}; window {:?} {:?}",
                posts.iter().map(|a| (&a.line, &a.body)).collect::<Vec<_>>(),
                s.d.app.create_pr.as_ref().unwrap().phase,
                s.d.app.create_pr.as_ref().unwrap().error
            ),
        );
        assert!(
            posts.iter().any(|a| a
                .line
                .starts_with("POST /api/v4/projects/ada%2Fp/merge_requests")),
            "created on the fork: {posts:?}"
        );
    });
}

/// A remote on no service CtrlGit knows, and one on a service without an account.
#[test]
fn flows_a_unsupported_service() {
    run_isolated!("flows_a_unsupported_service", |area| {
        let server = FakeForge::start(|_, _| (200, "[]".to_string(), 0));
        let (_origin, me) = origin_and_clone(area, "me");
        git(&me, &["checkout", "-q", "-b", "feature"]);
        fs::write(me.join("f.txt"), "f").unwrap();
        git(&me, &["add", "f.txt"]);
        git(&me, &["commit", "-qm", "Feature"]);
        git(
            &me,
            &[
                "remote",
                "set-url",
                "origin",
                &format!("{}/team/app.git", server.base),
            ],
        );
        fs::write(me.join("a.txt"), "changed\n").unwrap();
        let config = CtrlGitConfig {
            auto_fetch_interval_minutes: 0,
            forge_ci_status: false,
            ..CtrlGitConfig::default()
        };
        let mut d = Driver::open_with_config(&me, config);
        d.run_until("feature", current_branch_is("feature"));
        d.settle_until_still();
        // The branch menu has no entry; the palette says why.
        d.context_click_label("Local branch feature");
        d.settle();
        let in_menu = d.has("\u{E0A0} Create Pull Request…");
        d.key(Key::Escape, Modifiers::NONE);
        d.key(
            Key::P,
            Modifiers {
                ctrl: true,
                shift: true,
                ..Default::default()
            },
        );
        d.type_text("create pull request");
        d.settle();
        let labels = d.visible_labels();
        note(
            "flows_a_unsupported_service",
            &format!(
                "menu entry {in_menu}; palette {:?}",
                labels
                    .iter()
                    .filter(|l| l.contains("Pull") || l.contains("remote"))
                    .collect::<Vec<_>>()
            ),
        );
        assert!(!in_menu, "no entry for a remote on no service");
        assert!(
            labels
                .iter()
                .any(|l| l.contains("No GitHub, GitLab, Bitbucket or Azure DevOps remote")),
            "the palette says why: {labels:?}"
        );
        d.key(Key::Enter, Modifiers::NONE);
        d.settle();
        assert!(d.app.create_pr.is_none(), "nothing opens");
        note(
            "flows_a_unsupported_service",
            &format!("status after Enter: {:?}", status_text(&d.app)),
        );
        d.key(Key::Escape, Modifiers::NONE);

        // A GitLab remote by its name, no account: said before trying, button to the account.
        git(
            &me,
            &[
                "remote",
                "set-url",
                "origin",
                "https://gitlab.example.invalid/team/app.git",
            ],
        );
        git(
            &me,
            &[
                "update-ref",
                "refs/remotes/origin/develop",
                "refs/remotes/origin/main",
            ],
        );
        d.app.refresh_state();
        d.settle_until_still();
        d.app.execute_palette_command(
            crate::modals::command_palette::PaletteCommand::CreatePullRequest,
        );
        wait_for_proposal(&mut d);
        let title = "Create Merge Request";
        let rect = assert_whole(&d, title, "no account");
        let blocker = d.app.create_pr.as_ref().unwrap().blocker().unwrap();
        note(
            "flows_a_unsupported_service",
            &format!("no account: {blocker}"),
        );
        assert!(blocker.contains("needs an account"), "{blocker}");
        assert_text_in(&d, &blocker, rect, "no account said");
        assert!(d.has("Add Account…"));
        let used = d.exercise_window(title, &[]);
        assert!(used >= 2);
        // Typed text, then Add Account…: Settings opens.
        click_field(&mut d, "Title", Role::TextInput);
        select_all(&mut d);
        d.type_text("Mine");
        d.click_label("Add Account…");
        d.settle();
        note(
            "flows_a_unsupported_service",
            &format!(
                "after Add Account: window {} settings {:?}",
                d.app.create_pr.is_some(),
                d.app.settings_state.active_category
            ),
        );
        assert!(
            d.app.create_pr.as_ref().is_some_and(|w| w.title == "Mine"),
            "Add Account… closed the window and dropped the title typed in it"
        );
    });
}

/// After a base is chosen with Enter, the list opens again on the next click.
#[test]
fn flows_a_base_list_reopens_after_enter() {
    run_isolated!("flows_a_base_list_reopens_after_enter", |area| {
        let mut s = service(area, GHE);
        open_from_menu(&mut s.d, "feature");
        let combo = widget(&s.d, "Into", Role::ComboBox).unwrap();
        s.d.click(combo.center);
        s.d.settle();
        let first_open = egui::Popup::is_any_open(&s.d.ctx);
        s.d.type_text("release");
        s.d.key(Key::Enter, Modifiers::NONE);
        wait_for_proposal(&mut s.d);
        let after_enter = egui::Popup::is_any_open(&s.d.ctx);
        let rows_after_enter =
            s.d.widgets
                .iter()
                .filter(|w| w.label.starts_with("origin/") && w.role != Role::ComboBox)
                .map(|w| (w.label.clone(), w.role))
                .collect::<Vec<_>>();
        note(
            "flows_a_base_list_reopens_after_enter",
            &format!("rows drawn after Enter: {rows_after_enter:?}"),
        );
        if std::env::var_os("FLOWS_A_ESC").is_some() {
            // Esc with nothing open on screen: the window closes (or not).
            s.d.key(Key::Escape, Modifiers::NONE);
            let after_one = s.d.app.create_pr.is_some();
            s.d.key(Key::Escape, Modifiers::NONE);
            note(
                "flows_a_base_list_reopens_after_enter",
                &format!(
                    "Esc after Enter: window still open after 1st Esc {after_one}, after 2nd {}",
                    s.d.app.create_pr.is_some()
                ),
            );
            return;
        }
        let mut opens = Vec::new();
        for _ in 0..3 {
            let combo = widget(&s.d, "Into", Role::ComboBox).unwrap();
            s.d.click(combo.center);
            s.d.settle();
            opens.push(egui::Popup::is_any_open(&s.d.ctx));
            if *opens.last().unwrap() {
                break;
            }
        }
        let rows: Vec<String> =
            s.d.widgets
                .iter()
                .filter(|w| w.label.starts_with("origin/") && w.role != Role::ComboBox)
                .map(|w| w.label.clone())
                .collect();
        let filter_shown = s.d.texts.iter().any(|t| t.text == "release");
        note(
            "flows_a_base_list_reopens_after_enter",
            &format!(
                "first click open {first_open}; open after Enter {after_enter}; next clicks {opens:?}; reopened rows {rows:?}; old search shown {filter_shown}"
            ),
        );
        assert!(
            rows.iter().any(|r| r == "origin/develop"),
            "the list reopened shows only {rows:?}: the search typed before Enter is still in it ({filter_shown})"
        );
        assert!(first_open);
        assert_eq!(
            opens.first(),
            Some(&true),
            "after a base chosen with Enter, a click on 'Into' does not open the list (clicks: {opens:?})"
        );
    });
}

/// A base chosen with a click, then another one searched and taken with Enter.
#[test]
fn flows_a_enter_after_a_click_in_the_base_list() {
    run_isolated!("flows_a_enter_after_a_click_in_the_base_list", |area| {
        let mut s = service(area, GHE);
        open_from_menu(&mut s.d, "feature");
        let combo = widget(&s.d, "Into", Role::ComboBox).unwrap();
        s.d.click(combo.center);
        s.d.settle();
        let row =
            s.d.widgets
                .iter()
                .rev()
                .find(|w| w.label == "origin/develop" && w.role != Role::ComboBox)
                .map(|w| w.center)
                .unwrap();
        s.d.click(row);
        wait_for_proposal(&mut s.d);
        let still_open = egui::Popup::is_any_open(&s.d.ctx);
        let mut clicks = 0;
        while !s.d.has("Search branches") && clicks < 3 {
            let combo = widget(&s.d, "Into", Role::ComboBox).unwrap();
            s.d.click(combo.center);
            s.d.settle();
            clicks += 1;
        }
        s.d.type_text("release");
        s.d.key(Key::Enter, Modifiers::NONE);
        wait_for_proposal(&mut s.d);
        let chosen =
            s.d.app
                .create_pr
                .as_ref()
                .unwrap()
                .chosen_base()
                .map(|b| b.label());
        note(
            "flows_a_enter_after_a_click_in_the_base_list",
            &format!(
                "after the click: popup open {still_open}; clicks to reopen {clicks}; Enter chose {chosen:?}; list still shown {}",
                s.d.has("Search branches")
            ),
        );
        assert_eq!(
            chosen.as_deref(),
            Some("origin/release"),
            "Enter in the base list's search, after a base was chosen with a click, takes nothing"
        );
    });
}
