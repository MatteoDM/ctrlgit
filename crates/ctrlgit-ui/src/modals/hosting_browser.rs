//! The services of the Repositories window's *Clone* tab:
//! *Clone with URL*, then each hosting service with its account — the cloud ones of
//! `config.integrations` and the company servers of `custom_hosts`. A service without an
//! account shows the form of Settings → Cloud & Forge Integrations that connects it; a connected
//! one its namespaces (organizations, groups, workspaces, projects, collections) and the
//! repositories of the one picked, with a fuzzy search.
//!
//! Every request goes through [`gcm::CredentialManager::call`] on a thread of its own, never in
//! a frame: with the account's token, or with the one Git Credential Manager gives, which may
//! open the browser only after a click (`interactive`). What the services answered is kept per
//! account in a cache bounded in bytes ([`CACHE_BYTES`]), emptied by *Refresh* for its account
//! and freed when the window closes ([`HostingBrowser::release`]).

use crate::fit;
use crate::icons::*;
use crate::settings::SettingsState;
use crate::theme::*;
use crossbeam_channel::{Receiver, Sender, unbounded};
use ctrlgit_core::config::{AccountAuth, CtrlGitConfig, ForgeAccountConfig};
use ctrlgit_core::hosting::{
    self, HostingKind, Listing, Namespace, NamespaceKind, RemoteRepository, gcm,
};
use egui::{Rect, Sense, Ui, pos2, vec2};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// The name a service row keeps beside its *Preview* mark, at least: wide enough to tell the
/// two Bitbucket and the two Azure DevOps services apart.
const PREVIEW_TITLE_MIN: f32 = 90.0;

/// The most the window keeps of what the services listed, in bytes: about 30 000 repositories.
/// Past it, the listings not on screen go, the least recently shown first.
pub const CACHE_BYTES: usize = 16 * 1024 * 1024;

/// What the left column of the Clone tab lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Service {
    /// Any HTTPS or SSH address, typed.
    Url,
    /// A cloud service, with its built-in account.
    Cloud(HostingKind),
    /// A company server of `custom_hosts`, by its service and its URL as configured.
    Server { kind: HostingKind, host: String },
    /// A self-hosted service without a server yet: the form that adds one.
    NewServer(HostingKind),
}

impl Service {
    /// The services the window lists, in the order of [`HostingKind::ALL`].
    pub fn all(config: &CtrlGitConfig) -> Vec<Service> {
        let mut services = vec![Service::Url];
        for kind in HostingKind::ALL {
            if kind.is_cloud() {
                services.push(Service::Cloud(kind));
                continue;
            }
            let before = services.len();
            services.extend(config.integrations.servers_of(kind).map(|(_, server)| {
                Service::Server {
                    kind,
                    host: server.host.clone(),
                }
            }));
            if services.len() == before {
                services.push(Service::NewServer(kind));
            }
        }
        services
    }

    pub fn kind(&self) -> Option<HostingKind> {
        match self {
            Service::Url => None,
            Service::Cloud(kind) | Service::Server { kind, .. } | Service::NewServer(kind) => {
                Some(*kind)
            }
        }
    }

    /// The first line of its row.
    pub fn title(&self) -> &str {
        match self {
            Service::Url => "Clone with URL",
            _ => self.kind().map_or("", HostingKind::label),
        }
    }

    /// Its row's accessible name: two servers of one service differ by their URL.
    fn name(&self) -> String {
        match self {
            Service::Server { kind, host } => format!("{} {host}", kind.label()),
            _ => self.title().to_string(),
        }
    }
}

/// The account of `service` in `config`, with its service.
pub fn account_of<'a>(
    config: &'a mut CtrlGitConfig,
    service: &Service,
) -> Option<(HostingKind, &'a mut ForgeAccountConfig)> {
    match service {
        Service::Cloud(kind) => config
            .integrations
            .cloud_account_mut(*kind)
            .map(|account| (*kind, account)),
        Service::Server { kind, host } => config
            .integrations
            .custom_hosts
            .iter_mut()
            .find(|server| server.kind == Some(*kind) && server.host == *host)
            .map(|server| (*kind, server)),
        _ => None,
    }
}

/// Whether `account` can list its repositories: turned on, with a token or a sign-in with Git
/// Credential Manager, and a server's URL.
pub fn is_connected(kind: HostingKind, account: &ForgeAccountConfig) -> bool {
    let signed_in = (account.auth == AccountAuth::CredentialManager && gcm::supports(kind))
        || !account.token.trim().is_empty();
    account.enabled && signed_in && (kind.is_cloud() || !account.host.trim().is_empty())
}

/// One account, as the cache tells accounts apart.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct AccountKey {
    kind: HostingKind,
    host: String,
    user: String,
    collection: String,
    credential_manager: bool,
}

impl AccountKey {
    fn of(kind: HostingKind, account: &ForgeAccountConfig) -> Self {
        Self {
            kind,
            host: account.host.trim().to_lowercase(),
            user: account.username.trim().to_string(),
            collection: account.collection.trim().to_string(),
            credential_manager: account.auth == AccountAuth::CredentialManager,
        }
    }
}

/// A listing of an account: its namespaces (`namespace` `None`), or the repositories of one.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ListingKey {
    account: AccountKey,
    namespace: Option<(NamespaceKind, String)>,
}

#[derive(Debug, Clone)]
enum Loaded {
    Namespaces(Result<Arc<Listing<Namespace>>, String>),
    Repositories(Result<Arc<Listing<RemoteRepository>>, String>),
}

impl Loaded {
    /// What it holds on the heap, about.
    fn heap_bytes(&self) -> usize {
        let text = |texts: &[&String]| texts.iter().map(|t| t.capacity()).sum::<usize>();
        match self {
            Loaded::Namespaces(Ok(listing)) => listing
                .items
                .iter()
                .map(|ns| std::mem::size_of::<Namespace>() + text(&[&ns.id, &ns.name]))
                .sum(),
            Loaded::Repositories(Ok(listing)) => listing
                .items
                .iter()
                .map(|r| {
                    std::mem::size_of::<RemoteRepository>()
                        + text(&[
                            &r.name,
                            &r.full_name,
                            &r.group,
                            &r.description,
                            &r.https_url,
                            &r.ssh_url,
                            &r.web_url,
                            &r.default_branch,
                            &r.updated_at,
                        ])
                })
                .sum(),
            Loaded::Namespaces(Err(e)) | Loaded::Repositories(Err(e)) => e.capacity(),
        }
    }
}

struct Cached {
    loaded: Loaded,
    bytes: usize,
    /// When it was last shown, on the cache's own clock.
    used: u64,
}

/// What the services listed, per account and namespace, bounded by [`CACHE_BYTES`].
#[derive(Default)]
struct Cache {
    entries: HashMap<ListingKey, Cached>,
    bytes: usize,
    clock: u64,
}

impl Cache {
    fn get(&mut self, key: &ListingKey) -> Option<Loaded> {
        self.clock += 1;
        let clock = self.clock;
        self.entries.get_mut(key).map(|entry| {
            entry.used = clock;
            entry.loaded.clone()
        })
    }

    /// Keeps `loaded`, then lets go of the least recently shown listings past the bound,
    /// never those in `keep` (on screen).
    fn insert(&mut self, key: ListingKey, loaded: Loaded, keep: &[ListingKey]) {
        self.clock += 1;
        let bytes = loaded.heap_bytes();
        if let Some(old) = self.entries.insert(
            key,
            Cached {
                loaded,
                bytes,
                used: self.clock,
            },
        ) {
            self.bytes -= old.bytes;
        }
        self.bytes += bytes;
        while self.bytes > CACHE_BYTES {
            let oldest = self
                .entries
                .iter()
                .filter(|(key, _)| !keep.contains(key))
                .min_by_key(|(_, entry)| entry.used)
                .map(|(key, _)| key.clone());
            let Some(oldest) = oldest else { break };
            if let Some(gone) = self.entries.remove(&oldest) {
                self.bytes -= gone.bytes;
            }
        }
    }

    fn forget_account(&mut self, account: &AccountKey) {
        let gone: Vec<ListingKey> = self
            .entries
            .keys()
            .filter(|key| key.account == *account)
            .cloned()
            .collect();
        for key in gone {
            if let Some(entry) = self.entries.remove(&key) {
                self.bytes -= entry.bytes;
            }
        }
    }
}

/// A listing's answer, from its thread.
struct Answer {
    generation: u64,
    request: u64,
    key: ListingKey,
    loaded: Loaded,
}

/// A row of the repositories list: a group's heading (the group of that repository) or a
/// repository, by its index in the listing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    Group(u32),
    Repo(u32),
}

/// The rows of a listing for a search, built when either changes, never per frame.
struct RepoRows {
    listing: Arc<Listing<RemoteRepository>>,
    query: String,
    rows: Vec<Row>,
    matches: usize,
}

/// The rows of `listing` for `query`: every repository under its group's heading, in the
/// listing's order; with a query only those it matches (fuzzily, on the name or the full
/// path), the best first within each group and the group with the best match first.
fn build_rows(listing: &Listing<RemoteRepository>, query: &str) -> (Vec<Row>, usize) {
    let query = query.trim();
    let mut rows = Vec::new();
    if query.is_empty() {
        let mut group: Option<&str> = None;
        for (index, repo) in listing.items.iter().enumerate() {
            if group != Some(repo.group.as_str()) {
                group = Some(repo.group.as_str());
                rows.push(Row::Group(index as u32));
            }
            rows.push(Row::Repo(index as u32));
        }
        return (rows, listing.items.len());
    }
    let mut groups: Vec<(&str, i32, Vec<(i32, usize)>)> = Vec::new();
    let mut group_index: HashMap<&str, usize> = HashMap::new();
    let mut matches = 0;
    for (index, repo) in listing.items.iter().enumerate() {
        let score = [&repo.name, &repo.full_name]
            .into_iter()
            .filter_map(|text| ctrlgit_core::fuzzy::fuzzy_match(query, text))
            .max();
        let Some(score) = score else { continue };
        matches += 1;
        let slot = *group_index.entry(repo.group.as_str()).or_insert_with(|| {
            groups.push((repo.group.as_str(), score, Vec::new()));
            groups.len() - 1
        });
        let group = &mut groups[slot];
        group.1 = group.1.max(score);
        group.2.push((score, index));
    }
    groups.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    for (_, _, mut repos) in groups {
        repos.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        rows.push(Row::Group(repos[0].1 as u32));
        rows.extend(repos.into_iter().map(|(_, index)| Row::Repo(index as u32)));
    }
    (rows, matches)
}

/// What a frame of the services side asks of the window.
#[derive(Debug, Default)]
pub struct BrowserOutput {
    /// A repository was picked: its name, for the folder.
    pub picked: Option<String>,
    /// A repository was double-clicked: clone it.
    pub clone_now: bool,
    /// The configuration changed (a token, a server, a sign-in): to save.
    pub config_changed: bool,
}

/// The services, their accounts' listings and what is picked in them.
pub struct HostingBrowser {
    pub service: Service,
    /// The connect form of a connected account, opened to change it.
    editing: bool,
    cache: Cache,
    /// The listings being read, with their request number and the flag that stops them.
    in_flight: HashMap<ListingKey, (u64, Arc<AtomicBool>)>,
    next_request: u64,
    /// Bumped when the window closes: answers of before are dropped.
    generation: u64,
    tx: Sender<Answer>,
    rx: Receiver<Answer>,
    /// The namespace whose repositories are listed.
    pub namespace: Option<Namespace>,
    pub search: String,
    rows: Option<RepoRows>,
    /// The repository to clone.
    pub selected: Option<RemoteRepository>,
    /// Clone with the SSH URL rather than the HTTPS one.
    pub ssh: bool,
    /// Frames left in which the requests started follow a click: Git Credential Manager may
    /// open the browser for them. A click's request starts in its frame or the next one.
    click: u8,
    /// The listings on screen, which the cache keeps whatever its size.
    shown: Vec<ListingKey>,
    /// The server being added, for a self-hosted service without one.
    new_server: ForgeAccountConfig,
}

impl Default for HostingBrowser {
    fn default() -> Self {
        let (tx, rx) = unbounded();
        Self {
            service: Service::Url,
            editing: false,
            cache: Cache::default(),
            in_flight: HashMap::new(),
            next_request: 0,
            generation: 0,
            tx,
            rx,
            namespace: None,
            search: String::new(),
            rows: None,
            selected: None,
            ssh: false,
            click: 0,
            shown: Vec::new(),
            new_server: ForgeAccountConfig::default(),
        }
    }
}

/// The answer of a read run by [`crate::app::run_caught`]: its panic is its error.
fn flat<T>(read: Result<Result<T, String>, String>) -> Result<T, String> {
    read.and_then(|answer| answer)
}

impl HostingBrowser {
    /// The URL the repository picked is cloned from, with the protocol chosen; empty when it has
    /// none of that kind.
    pub fn clone_url(&self) -> Option<&str> {
        let repo = self.selected.as_ref()?;
        let url = if self.ssh {
            &repo.ssh_url
        } else {
            &repo.https_url
        };
        (!url.trim().is_empty()).then_some(url.trim())
    }

    /// Bytes the cache holds (tests).
    pub fn cached_bytes(&self) -> usize {
        self.cache.bytes
    }

    /// Listings in the cache (tests).
    pub fn cached_listings(&self) -> usize {
        self.cache.entries.len()
    }

    /// Whether a listing is being read.
    pub fn loading(&self) -> bool {
        !self.in_flight.is_empty()
    }

    /// The window closes: the requests stop, their answers are dropped and the cache is freed.
    pub fn release(&mut self) {
        for (_, cancel) in self.in_flight.values() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.in_flight = HashMap::new();
        self.generation += 1;
        self.cache = Cache::default();
        self.rows = None;
        self.namespace = None;
        self.selected = None;
        self.search.clear();
        self.shown.clear();
        self.editing = false;
        self.click = 0;
        while self.rx.try_recv().is_ok() {}
    }

    /// Shows `service`, from nothing picked.
    pub fn select(&mut self, service: Service, config: &mut CtrlGitConfig) {
        self.ssh = account_of(config, &service)
            .is_some_and(|(_, account)| account.preferred_protocol == "ssh");
        if let Service::NewServer(kind) = &service
            && self.new_server.kind != Some(*kind)
        {
            let kind = *kind;
            self.new_server = ForgeAccountConfig {
                kind: Some(kind),
                collection: if kind == HostingKind::AzureDevOpsServer {
                    "DefaultCollection".to_string()
                } else {
                    String::new()
                },
                ..ForgeAccountConfig::default()
            };
        }
        self.service = service;
        self.editing = false;
        self.namespace = None;
        self.rows = None;
        self.selected = None;
        self.search.clear();
        self.click = 2;
    }

    /// Takes the answers of the listings' threads.
    pub fn receive(&mut self) {
        while let Ok(answer) = self.rx.try_recv() {
            if answer.generation != self.generation {
                continue;
            }
            match self.in_flight.get(&answer.key) {
                Some((request, cancel)) if *request == answer.request => {
                    let cancelled = cancel.load(Ordering::Relaxed);
                    self.in_flight.remove(&answer.key);
                    if cancelled {
                        continue;
                    }
                }
                // Replaced by a newer request, or stopped: the answer is not wanted.
                _ => continue,
            }
            self.cache.insert(answer.key, answer.loaded, &self.shown);
        }
    }

    /// A sign-in with Git Credential Manager of `kind` worked: its account is turned on and
    /// lists its repositories. Returns whether the configuration changed.
    pub fn signed_in(&mut self, kind: HostingKind, config: &mut CtrlGitConfig) -> bool {
        if self.service != Service::Cloud(kind) {
            return false;
        }
        let Some(account) = config.integrations.cloud_account_mut(kind) else {
            return false;
        };
        let changed = !account.enabled;
        account.enabled = true;
        self.cache.forget_account(&AccountKey::of(kind, account));
        self.editing = false;
        self.namespace = None;
        self.rows = None;
        changed
    }

    /// Reads `key` on a thread, unless it is known or being read.
    fn ensure(
        &mut self,
        ctx: &egui::Context,
        key: &ListingKey,
        namespace: Option<&Namespace>,
        kind: HostingKind,
        account: &ForgeAccountConfig,
    ) {
        if self.cache.entries.contains_key(key) || self.in_flight.contains_key(key) {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.next_request += 1;
        let request = self.next_request;
        self.in_flight
            .insert(key.clone(), (request, Arc::clone(&cancel)));
        let (tx, generation, interactive) = (self.tx.clone(), self.generation, self.click > 0);
        let (asked, lists_namespaces) = (key.clone(), namespace.is_none());
        let (key, namespace, account, ctx) = (
            key.clone(),
            namespace.cloned(),
            account.clone(),
            ctx.clone(),
        );
        let spawned = std::thread::Builder::new()
            .name("ctrlgit-hosting-list".into())
            .spawn(move || {
                let manager = gcm::shared();
                // A panic is an answer too: the listing would otherwise load forever.
                let loaded = match &namespace {
                    None => Loaded::Namespaces(flat(crate::app::run_caught(|| {
                        manager
                            .call(
                                kind,
                                &account,
                                interactive,
                                &cancel,
                                hosting::list_namespaces,
                            )
                            .map(Arc::new)
                            .map_err(|e| e.message)
                    }))),
                    Some(namespace) => Loaded::Repositories(flat(crate::app::run_caught(|| {
                        manager
                            .call(kind, &account, interactive, &cancel, |api| {
                                hosting::list_repositories(api, namespace)
                            })
                            .map(Arc::new)
                            .map_err(|e| e.message)
                    }))),
                };
                let _ = tx.send(Answer {
                    generation,
                    request,
                    key,
                    loaded,
                });
                ctx.request_repaint();
            });
        if let Err(error) = spawned {
            // Never started: it can't be loading, and the error is what is shown.
            let failed = format!("Could not start the request: {error}");
            self.in_flight.remove(&asked);
            let loaded = if lists_namespaces {
                Loaded::Namespaces(Err(failed))
            } else {
                Loaded::Repositories(Err(failed))
            };
            self.cache.insert(asked, loaded, &self.shown);
        }
    }

    /// Stops the listings of `account` that are not `keep`: the namespace left is not wanted.
    fn stop_others(&mut self, account: &AccountKey, keep: &ListingKey) {
        self.in_flight.retain(|key, (_, cancel)| {
            let other = key.account == *account && key.namespace.is_some() && key != keep;
            if other {
                cancel.store(true, Ordering::Relaxed);
            }
            !other
        });
    }

    /// Forgets what `account` listed, stops its reads and lists it again (after a click).
    fn refresh(&mut self, account: &AccountKey) {
        self.cache.forget_account(account);
        self.in_flight.retain(|key, (_, cancel)| {
            let mine = key.account == *account;
            if mine {
                cancel.store(true, Ordering::Relaxed);
            }
            !mine
        });
        self.rows = None;
        self.click = 2;
    }

    /// The left column: *Clone with URL* and every service. Returns whether one was clicked.
    pub fn render_services(&mut self, ui: &mut Ui, config: &mut CtrlGitConfig) {
        let services = Service::all(config);
        // A server removed or renamed in Settings meanwhile.
        if !services.contains(&self.service) {
            self.select(Service::Url, config);
        }
        let row_h = ui_px(38.0);
        egui::ScrollArea::vertical()
            .id_salt("repo-management-services")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for service in services {
                    let selected = self.service == service;
                    let (subtitle, color) = match &service {
                        Service::Url => ("Any HTTPS or SSH address".to_string(), text_dim()),
                        Service::NewServer(_) => ("Add a server".to_string(), text_dim()),
                        Service::Cloud(_) | Service::Server { .. } => {
                            let (kind, account) =
                                account_of(config, &service).expect("listed from the config");
                            let server = match &service {
                                Service::Server { host, .. } => {
                                    format!("{}  ·  ", ctrlgit_core::config::forge_host_name(host))
                                }
                                _ => String::new(),
                            };
                            if !is_connected(kind, account) {
                                (format!("{server}Not connected"), text_dim())
                            } else if account.auth == AccountAuth::CredentialManager {
                                (format!("{server}Signed in with the browser"), success())
                            } else {
                                (format!("{server}Connected with a token"), success())
                            }
                        }
                    };
                    let enabled = ui.is_enabled();
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());
                    let name = service.name();
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(egui::Role::Button, enabled, selected, &name)
                    });
                    paint_row_background(ui, rect, selected, response.hovered());
                    let painter = ui.painter_at(rect);
                    let icon = match service {
                        Service::Url => Codicon::Cloud,
                        Service::Cloud(_) => Codicon::Repo,
                        _ => Codicon::GitFork,
                    };
                    let icon_rect = Rect::from_center_size(
                        pos2(rect.left() + 14.0, rect.center().y),
                        crate::theme::icon_size(),
                    );
                    paint_codicon(&painter, icon_rect, icon, color);
                    let left = rect.left() + 28.0;
                    let width = rect.right() - 6.0 - left;
                    let title_y = rect.top() + row_h * 0.32;
                    // The *Preview* mark, with its meaning on hover; left out when it would leave
                    // the name too short to tell Bitbucket.org from Bitbucket Data Center (a
                    // narrow window), and then the whole row says it.
                    let mut badge = 0.0;
                    if let Some(kind) = service.kind().filter(|kind| kind.is_preview()) {
                        let mark = fit::preview_badge_width(ui) + 6.0;
                        let title = fit::text_width(ui, service.title(), font_body());
                        if width - mark >= title.min(PREVIEW_TITLE_MIN) {
                            let at =
                                fit::paint_preview_badge(ui, &painter, rect.right() - 6.0, title_y);
                            ui.interact(at, response.id.with("preview"), Sense::hover())
                                .on_hover_text(kind.preview_note());
                            badge = mark;
                        } else {
                            response.clone().on_hover_text(kind.preview_note());
                        }
                    }
                    fit::paint_elided(
                        &painter,
                        pos2(left, title_y),
                        egui::Align::Min,
                        service.title(),
                        font_body(),
                        if selected {
                            text_bright()
                        } else {
                            text_primary()
                        },
                        width - badge,
                    );
                    fit::paint_elided(
                        &painter,
                        pos2(left, rect.top() + row_h * 0.72),
                        egui::Align::Min,
                        &subtitle,
                        font_small(),
                        color,
                        width,
                    );
                    if response.clicked() && !selected {
                        self.select(service, config);
                    }
                }
            });
    }

    /// The right side for a service: its connect form, or its namespaces and repositories.
    pub fn render_content(
        &mut self,
        ui: &mut Ui,
        config: &mut CtrlGitConfig,
        settings: &mut SettingsState,
    ) -> BrowserOutput {
        let mut out = BrowserOutput::default();
        let service = self.service.clone();
        if let Service::NewServer(kind) = service {
            self.render_new_server(ui, config, settings, kind, &mut out);
        } else if let Some((kind, account)) = account_of(config, &service) {
            // The form stays until *Connect*: a token being typed is not listed with.
            if !is_connected(kind, account) {
                self.editing = true;
            }
            if self.editing {
                let connected = is_connected(kind, account);
                let akey = AccountKey::of(kind, account);
                let (changed, connect) = connect_pane(ui, settings, account, kind, connected);
                out.config_changed |= changed;
                // The server's URL is how the window finds it again.
                if let Service::Server { host, .. } = &mut self.service {
                    host.clone_from(&account.host);
                }
                match connect {
                    Some(true) => {
                        account.enabled = true;
                        out.config_changed = true;
                        self.editing = false;
                        self.refresh(&akey);
                        self.refresh(&AccountKey::of(kind, account));
                        self.namespace = None;
                    }
                    Some(false) => self.editing = false,
                    None => {}
                }
            } else {
                let account = account.clone();
                self.render_listing(ui, kind, &account, &mut out);
            }
        }
        self.click = self.click.saturating_sub(1);
        out
    }

    fn render_new_server(
        &mut self,
        ui: &mut Ui,
        config: &mut CtrlGitConfig,
        settings: &mut SettingsState,
        kind: HostingKind,
        out: &mut BrowserOutput,
    ) {
        let mut server = std::mem::take(&mut self.new_server);
        let (_, connect) = connect_pane(ui, settings, &mut server, kind, false);
        if connect == Some(true) {
            let host = server.host.trim().to_string();
            server.host.clone_from(&host);
            server.enabled = true;
            server.kind = Some(kind);
            config.integrations.custom_hosts.push(server);
            out.config_changed = true;
            self.select(Service::Server { kind, host }, config);
        } else {
            self.new_server = server;
        }
    }

    /// A connected account: its namespaces on the left, the repositories of the one picked on
    /// the right, with the search over them.
    fn render_listing(
        &mut self,
        ui: &mut Ui,
        kind: HostingKind,
        account: &ForgeAccountConfig,
        out: &mut BrowserOutput,
    ) {
        let ctx = ui.ctx().clone();
        let akey = AccountKey::of(kind, account);
        let nkey = ListingKey {
            account: akey.clone(),
            namespace: None,
        };
        self.ensure(&ctx, &nkey, None, kind, account);
        let namespaces = self.cache.get(&nkey);
        // The first namespace is shown until another is picked.
        if let Some(Loaded::Namespaces(Ok(listing))) = &namespaces
            && !self
                .namespace
                .as_ref()
                .is_some_and(|ns| listing.items.contains(ns))
        {
            self.namespace = listing.items.first().cloned();
            self.rows = None;
            self.selected = None;
        }
        let rkey = self.namespace.as_ref().map(|ns| ListingKey {
            account: akey.clone(),
            namespace: Some((ns.kind, ns.id.clone())),
        });
        if let (Some(rkey), Some(namespace)) = (&rkey, self.namespace.clone()) {
            self.stop_others(&akey, rkey);
            self.ensure(&ctx, rkey, Some(&namespace), kind, account);
        }
        self.shown = std::iter::once(nkey.clone()).chain(rkey.clone()).collect();
        let repositories = rkey.as_ref().and_then(|key| self.cache.get(key));

        // The service and its buttons.
        let (mut refresh, mut edit) = (false, false);
        let title = match &self.service {
            Service::Server { host, .. } => format!("{}  ·  {host}", kind.label()),
            _ => kind.label().to_string(),
        };
        fit::row_with_trailing(
            ui,
            "hosting-header",
            ui_px(120.0),
            |ui| {
                refresh = ui
                    .button("\u{E094} Refresh")
                    .on_hover_text("List the namespaces and repositories again")
                    .clicked();
                edit = ui
                    .button("Account…")
                    .on_hover_text("Change the token or the sign-in of this account")
                    .clicked();
            },
            |ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&title)
                            .font(font_heading())
                            .strong()
                            .color(text_bright()),
                    )
                    .truncate(),
                )
                .on_hover_text(&title);
            },
        );
        self.editing |= edit;
        if refresh {
            self.refresh(&akey);
            return;
        }
        ui.add_space(4.0);

        let area = ui.available_rect_before_wrap();
        let ns_width = (area.width() * 0.32).clamp(ui_px(120.0), ui_px(220.0));
        let ns_rect = Rect::from_min_max(area.min, pos2(area.left() + ns_width, area.bottom()));
        let repo_rect = Rect::from_min_max(pos2(ns_rect.right() + 10.0, area.top()), area.max);
        ui.painter().vline(
            ns_rect.right() + 5.0,
            area.y_range(),
            egui::Stroke::new(1.0, border_subtle()),
        );
        let mut ns_ui = ui.new_child(egui::UiBuilder::new().max_rect(ns_rect));
        self.render_namespaces(&mut ns_ui, namespaces.as_ref(), &akey);
        let mut repo_ui = ui.new_child(egui::UiBuilder::new().max_rect(repo_rect));
        self.render_repositories(
            &mut repo_ui,
            repositories.as_ref(),
            kind,
            rkey.as_ref(),
            out,
        );
        ui.allocate_rect(area, Sense::hover());
    }

    fn render_namespaces(&mut self, ui: &mut Ui, loaded: Option<&Loaded>, account: &AccountKey) {
        let listing = match loaded {
            Some(Loaded::Namespaces(Ok(listing))) => listing.clone(),
            Some(Loaded::Namespaces(Err(error))) => {
                if error_with_retry(ui, error) {
                    self.refresh(account);
                }
                return;
            }
            _ => {
                waiting(ui, "Listing the namespaces…");
                return;
            }
        };
        if listing.items.is_empty() {
            muted(ui, "No organizations, groups or projects");
            return;
        }
        if listing.truncated {
            warning_note(
                ui,
                &format!("Only the first {} are listed", listing.items.len()),
            );
        }
        let row_h = ui_px(24.0);
        let mut picked = None;
        egui::ScrollArea::vertical()
            .id_salt("repo-management-namespaces")
            .auto_shrink([false, false])
            .show_rows(ui, row_h, listing.items.len(), |ui, range| {
                for namespace in &listing.items[range] {
                    let selected = self.namespace.as_ref() == Some(namespace);
                    let enabled = ui.is_enabled();
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::Role::Button,
                            enabled,
                            selected,
                            &namespace.name,
                        )
                    });
                    paint_row_background(ui, rect, selected, response.hovered());
                    let painter = ui.painter_at(rect);
                    let indent = rect.left() + 4.0 + namespace.depth.min(8) as f32 * ui_px(12.0);
                    let icon = if namespace.kind == NamespaceKind::Mine {
                        Codicon::Account
                    } else {
                        Codicon::Folder
                    };
                    paint_codicon(
                        &painter,
                        Rect::from_center_size(
                            pos2(indent + 7.0, rect.center().y),
                            vec2(13.0, 13.0),
                        ),
                        icon,
                        text_muted(),
                    );
                    fit::paint_elided(
                        &painter,
                        pos2(indent + 20.0, rect.center().y),
                        egui::Align::Min,
                        &namespace.name,
                        font_body(),
                        if selected {
                            text_bright()
                        } else {
                            text_primary()
                        },
                        rect.right() - 4.0 - indent - 20.0,
                    );
                    let response = if response.hovered() {
                        response.on_hover_text(&namespace.name)
                    } else {
                        response
                    };
                    if response.clicked() && !selected {
                        picked = Some(namespace.clone());
                    }
                }
            });
        if let Some(namespace) = picked {
            self.namespace = Some(namespace);
            self.rows = None;
            self.selected = None;
            self.search.clear();
            self.click = 2;
        }
    }

    fn render_repositories(
        &mut self,
        ui: &mut Ui,
        loaded: Option<&Loaded>,
        kind: HostingKind,
        key: Option<&ListingKey>,
        out: &mut BrowserOutput,
    ) {
        let listing = match loaded {
            Some(Loaded::Repositories(Ok(listing))) => listing.clone(),
            Some(Loaded::Repositories(Err(error))) => {
                if error_with_retry(ui, error)
                    && let Some(key) = key
                {
                    // Only this namespace is read again.
                    if let Some(entry) = self.cache.entries.remove(key) {
                        self.cache.bytes -= entry.bytes;
                    }
                    self.click = 2;
                }
                return;
            }
            _ if self.namespace.is_none() => return,
            _ => {
                waiting(ui, "Listing the repositories…");
                return;
            }
        };

        // The search, and how many it shows.
        let count = match &self.rows {
            Some(rows) if !rows.query.trim().is_empty() => {
                format!("{} of {}", rows.matches, listing.items.len())
            }
            _ if listing.items.len() == 1 => "1 repository".to_string(),
            _ => format!("{} repositories", listing.items.len()),
        };
        fit::row_with_trailing(
            ui,
            "hosting-search",
            ui_px(120.0),
            |ui| {
                ui.label(
                    egui::RichText::new(&count)
                        .font(font_small())
                        .color(text_muted()),
                );
            },
            |ui| {
                let named_field = ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text("Search repositories")
                        .desired_width(ui.available_width()),
                );
                crate::icons::name_field(ui, &named_field, "Search repositories");
            },
        );
        if listing.truncated {
            warning_note(
                ui,
                &format!(
                    "Only the first {} repositories are listed: {} has more. Clone the others with their URL.",
                    listing.items.len(),
                    kind.label()
                ),
            );
        }
        let current = self
            .rows
            .as_ref()
            .is_some_and(|rows| Arc::ptr_eq(&rows.listing, &listing) && rows.query == self.search);
        if !current {
            let (rows, matches) = build_rows(&listing, &self.search);
            // A repository the search hides is not cloned by Enter.
            if let Some(selected) = &self.selected
                && !rows.iter().any(|row| {
                    matches!(row, Row::Repo(i) if listing.items[*i as usize].full_name == selected.full_name)
                })
            {
                self.selected = None;
            }
            self.rows = Some(RepoRows {
                listing: Arc::clone(&listing),
                query: self.search.clone(),
                rows,
                matches,
            });
        }
        let Some(rows) = &self.rows else { return };
        if listing.items.is_empty() {
            muted(ui, "No repositories here");
            return;
        }
        if rows.rows.is_empty() {
            muted(ui, "No repository matches the search");
            return;
        }

        let row_h = ui_px(24.0);
        let mut picked = None;
        let mut double = false;
        egui::ScrollArea::vertical()
            .id_salt("repo-management-repositories")
            .auto_shrink([false, false])
            .show_rows(ui, row_h, rows.rows.len(), |ui, range| {
                for row in &rows.rows[range] {
                    let enabled = ui.is_enabled();
                    match *row {
                        Row::Group(index) => {
                            let (rect, _) = ui.allocate_exact_size(
                                vec2(ui.available_width(), row_h),
                                Sense::hover(),
                            );
                            let group = &listing.items[index as usize].group;
                            let text = if group.is_empty() { "—" } else { group };
                            fit::paint_elided(
                                ui.painter(),
                                pos2(rect.left() + 4.0, rect.center().y + 2.0),
                                egui::Align::Min,
                                text,
                                font_small(),
                                text_muted(),
                                rect.width() - 8.0,
                            );
                        }
                        Row::Repo(index) => {
                            let repo = &listing.items[index as usize];
                            let selected = self
                                .selected
                                .as_ref()
                                .is_some_and(|s| s.full_name == repo.full_name);
                            let (rect, response) = ui.allocate_exact_size(
                                vec2(ui.available_width(), row_h),
                                Sense::click(),
                            );
                            response.widget_info(|| {
                                egui::WidgetInfo::selected(
                                    egui::Role::Button,
                                    enabled,
                                    selected,
                                    &repo.name,
                                )
                            });
                            paint_row_background(ui, rect, selected, response.hovered());
                            paint_repository(ui, rect, repo, selected);
                            let response = if response.hovered() {
                                response.on_hover_text(repository_tooltip(repo))
                            } else {
                                response
                            };
                            if response.clicked() || response.double_clicked() {
                                picked = Some(repo.clone());
                                double |= response.double_clicked();
                            }
                        }
                    }
                }
            });
        if let Some(repo) = picked {
            out.picked = Some(repo.name.clone());
            self.selected = Some(repo);
            out.clone_now = double;
        }
    }
}

/// A connect form, its title and its buttons. Returns whether the configuration changed, and
/// *Connect* (`Some(true)`) or *Back* (`Some(false)`) when clicked.
fn connect_pane(
    ui: &mut Ui,
    settings: &mut SettingsState,
    account: &mut ForgeAccountConfig,
    kind: HostingKind,
    can_go_back: bool,
) -> (bool, Option<bool>) {
    let mut changed = false;
    let mut answer = None;
    ui.label(
        egui::RichText::new(format!("Connect {}", kind.label()))
            .font(font_heading())
            .strong()
            .color(text_bright()),
    );
    if kind.is_preview() {
        ui.add(
            egui::Label::new(
                egui::RichText::new(format!("\u{E4E0} {}", kind.preview_note()))
                    .font(font_small())
                    .color(warning()),
            )
            .wrap(),
        );
    }
    ui.add(
        egui::Label::new(
            egui::RichText::new(
                "CtrlGit lists your repositories with this account. The same account is in Settings → Cloud & Forge Integrations.",
            )
            .font(font_small())
            .color(text_muted()),
        )
        .wrap(),
    );
    ui.add_space(6.0);
    let button_h = ui.spacing().interact_size.y + 12.0;
    let form_h = (ui.available_height() - button_h).max(60.0);
    egui::ScrollArea::vertical()
        .id_salt(("repo-management-connect", kind))
        .max_height(form_h)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            // The fields and Show / Hide stay left of the scroll bar (review 2026-12-01b, B13).
            crate::inspector::panel_kit::keep_clear_of_scroll_bar(ui);
            changed |= crate::settings::connect_account_form(ui, settings, account, kind);
        });
    ui.add_space(6.0);
    let has_way_in = !account.token.trim().is_empty()
        || (account.auth == AccountAuth::CredentialManager && gcm::supports(kind));
    let has_server = kind.is_cloud() || !account.host.trim().is_empty();
    ui.horizontal(|ui| {
        let connect = ui
            .add_enabled(
                has_way_in && has_server,
                crate::buttons::solid_button("Connect", crate::buttons::Tone::Accent),
            )
            .on_hover_text("List the repositories of this account");
        if connect.clicked() {
            answer = Some(true);
        }
        if can_go_back && ui.button("Back").clicked() {
            answer = Some(false);
        }
    });
    (changed, answer)
}

/// The background of a row: selected, under the pointer, or none.
fn paint_row_background(ui: &Ui, rect: Rect, selected: bool, hovered: bool) {
    if selected {
        ui.painter().rect_filled(rect, 3.0, bg_selected());
    } else if hovered {
        ui.painter().rect_filled(rect, 3.0, bg_hover());
    }
}

/// A repository's row: a lock when private, its name and description, and "archived".
fn paint_repository(ui: &Ui, rect: Rect, repo: &RemoteRepository, selected: bool) {
    let painter = ui.painter_at(rect);
    let mut right = rect.right() - 6.0;
    if repo.archived {
        let galley = painter.layout_no_wrap("archived".to_string(), font_small(), warning());
        let left = right - galley.size().x;
        painter.galley(
            pos2(left, rect.center().y - galley.size().y / 2.0),
            galley,
            warning(),
        );
        right = left - 8.0;
    }
    let left = rect.left() + ui_px(14.0);
    if repo.private {
        paint_codicon(
            &painter,
            Rect::from_center_size(pos2(left + 6.0, rect.center().y), vec2(12.0, 12.0)),
            Codicon::Lock,
            text_muted(),
        );
    }
    fit::paint_title_and_tail(
        &painter,
        left + 18.0,
        rect.center().y,
        right,
        &repo.name,
        &repo.description,
        font_body(),
        if selected {
            text_bright()
        } else {
            text_primary()
        },
        text_dim(),
    );
}

fn repository_tooltip(repo: &RemoteRepository) -> String {
    let mut text = repo.full_name.clone();
    if !repo.description.is_empty() {
        text.push('\n');
        text.push_str(&repo.description);
    }
    let mut flags = Vec::new();
    if repo.private {
        flags.push("private".to_string());
    }
    if repo.archived {
        flags.push("archived: it can be cloned, not pushed to".to_string());
    }
    if !repo.default_branch.is_empty() {
        flags.push(format!("default branch {}", repo.default_branch));
    }
    if !flags.is_empty() {
        text.push('\n');
        text.push_str(&flags.join(" · "));
    }
    text
}

fn waiting(ui: &mut Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label(
            egui::RichText::new(text)
                .font(font_small())
                .color(text_muted()),
        );
    });
}

fn muted(ui: &mut Ui, text: &str) {
    ui.add(
        egui::Label::new(
            egui::RichText::new(text)
                .font(font_small())
                .color(text_muted()),
        )
        .wrap(),
    );
}

fn warning_note(ui: &mut Ui, text: &str) {
    ui.add(
        egui::Label::new(
            egui::RichText::new(text)
                .font(font_small())
                .color(warning()),
        )
        .wrap(),
    );
}

/// What a listing failed with, and *Try again*: returns whether it was clicked.
fn error_with_retry(ui: &mut Ui, error: &str) -> bool {
    egui::ScrollArea::vertical()
        .id_salt("repo-management-error")
        .max_height(ui_px(120.0))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(error)
                        .font(font_small())
                        .color(danger()),
                )
                .wrap(),
            );
        });
    ui.button("Try again")
        .on_hover_text("Ask the service again; Git Credential Manager may open the browser")
        .clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(group: &str, name: &str) -> RemoteRepository {
        RemoteRepository {
            name: name.to_string(),
            full_name: format!("{group}/{name}"),
            group: group.to_string(),
            https_url: format!("https://example.invalid/{group}/{name}.git"),
            ..RemoteRepository::default()
        }
    }

    fn key(account: &str, namespace: Option<&str>) -> ListingKey {
        ListingKey {
            account: AccountKey {
                kind: HostingKind::GitHub,
                host: account.to_string(),
                user: String::new(),
                collection: String::new(),
                credential_manager: false,
            },
            namespace: namespace.map(|id| (NamespaceKind::Organization, id.to_string())),
        }
    }

    #[test]
    fn rows_group_the_repositories_and_the_search_keeps_the_best_first() {
        let listing = Listing {
            items: vec![
                repo("acme", "api"),
                repo("acme", "web-app"),
                repo("zeta", "app"),
                repo("zeta", "tools"),
            ],
            truncated: false,
        };
        let (rows, matches) = build_rows(&listing, "");
        assert_eq!(matches, 4);
        assert_eq!(
            rows,
            vec![
                Row::Group(0),
                Row::Repo(0),
                Row::Repo(1),
                Row::Group(2),
                Row::Repo(2),
                Row::Repo(3)
            ]
        );
        // "app" is zeta/app exactly: its group comes first; acme/web-app matches less well.
        let (rows, matches) = build_rows(&listing, "app");
        assert_eq!(matches, 2);
        assert_eq!(
            rows,
            vec![Row::Group(2), Row::Repo(2), Row::Group(1), Row::Repo(1)]
        );
        let (rows, matches) = build_rows(&listing, "nothing-like-it");
        assert_eq!((rows.len(), matches), (0, 0));
    }

    #[test]
    fn the_cache_stays_under_its_bound_and_keeps_what_is_shown() {
        let big = |n: usize| {
            Loaded::Repositories(Ok(Arc::new(Listing {
                items: (0..n)
                    .map(|i| RemoteRepository {
                        description: "d".repeat(1000),
                        ..repo("group", &format!("repo-{i}"))
                    })
                    .collect(),
                truncated: false,
            })))
        };
        let mut cache = Cache::default();
        let shown = key("a", Some("shown"));
        cache.insert(shown.clone(), big(4000), &[]);
        let first = cache.bytes;
        assert!(first > 4_000_000, "{first}");
        for i in 0..20 {
            cache.insert(
                key("a", Some(&format!("ns{i}"))),
                big(4000),
                std::slice::from_ref(&shown),
            );
            assert!(cache.bytes <= CACHE_BYTES, "{}", cache.bytes);
            assert!(cache.entries.contains_key(&shown), "what is shown stays");
        }
        // The most recent stays too; the oldest went.
        assert!(cache.entries.contains_key(&key("a", Some("ns19"))));
        assert!(!cache.entries.contains_key(&key("a", Some("ns0"))));
        let total: usize = cache.entries.values().map(|e| e.bytes).sum();
        assert_eq!(total, cache.bytes);

        cache.insert(key("b", None), big(1), &[]);
        cache.forget_account(&key("a", None).account);
        assert_eq!(cache.entries.len(), 1);
        assert_eq!(
            cache.bytes,
            cache.entries.values().map(|e| e.bytes).sum::<usize>()
        );
    }

    #[test]
    fn releasing_the_window_frees_the_cache_and_stops_the_reads() {
        let mut browser = HostingBrowser::default();
        browser
            .cache
            .insert(key("a", None), Loaded::Namespaces(Err("x".repeat(64))), &[]);
        let cancel = Arc::new(AtomicBool::new(false));
        browser
            .in_flight
            .insert(key("a", Some("ns")), (1, Arc::clone(&cancel)));
        browser.release();
        assert_eq!(browser.cached_listings(), 0);
        assert_eq!(browser.cached_bytes(), 0);
        assert!(cancel.load(Ordering::Relaxed));
        assert!(!browser.loading());
        // An answer of before the release is dropped.
        browser
            .tx
            .send(Answer {
                generation: browser.generation - 1,
                request: 1,
                key: key("a", Some("ns")),
                loaded: Loaded::Namespaces(Err("late".into())),
            })
            .unwrap();
        browser.receive();
        assert_eq!(browser.cached_listings(), 0);
    }

    #[test]
    fn the_services_are_every_cloud_and_each_server_or_the_form_to_add_one() {
        let mut config = CtrlGitConfig::default();
        config.integrations.custom_hosts.push(ForgeAccountConfig {
            host: "https://git.corp".into(),
            kind: Some(HostingKind::GitLabSelfManaged),
            ..ForgeAccountConfig::default()
        });
        let services = Service::all(&config);
        assert_eq!(
            services,
            vec![
                Service::Url,
                Service::Cloud(HostingKind::GitHub),
                Service::NewServer(HostingKind::GitHubEnterprise),
                Service::Cloud(HostingKind::GitLab),
                Service::Server {
                    kind: HostingKind::GitLabSelfManaged,
                    host: "https://git.corp".into()
                },
                Service::Cloud(HostingKind::Bitbucket),
                Service::NewServer(HostingKind::BitbucketDataCenter),
                Service::Cloud(HostingKind::AzureDevOps),
                Service::NewServer(HostingKind::AzureDevOpsServer),
            ]
        );
        let (kind, server) = account_of(&mut config, &services[4]).unwrap();
        assert_eq!(kind, HostingKind::GitLabSelfManaged);
        assert!(!is_connected(kind, server), "no token");
        server.token = "glpat".into();
        assert!(is_connected(kind, server));
        server.enabled = false;
        assert!(!is_connected(kind, server));
        // GitLab.com cannot sign in with Git Credential Manager: only a token connects it.
        config.integrations.gitlab.auth = AccountAuth::CredentialManager;
        assert!(!is_connected(
            HostingKind::GitLab,
            &config.integrations.gitlab
        ));
        config.integrations.github.auth = AccountAuth::CredentialManager;
        assert!(is_connected(
            HostingKind::GitHub,
            &config.integrations.github
        ));
    }
}
