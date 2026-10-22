use crate::icons::*;
use crate::theme::*;
use egui::{Align2, CornerRadius, CursorIcon, Key, Rect, Sense, Stroke, pos2, vec2};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct FolderItem {
    pub name: String,
    pub path: PathBuf,
    pub is_git_repo: bool,
}

pub struct OpenRepoModal {
    pub is_open: bool,
    pub current_dir: PathBuf,
    pub selected_dir: Option<PathBuf>,
    pub filter: String,
    pub cached_entries: Vec<FolderItem>,
    pub error_msg: Option<String>,
    pub request_system_picker: bool,
    pub request_clone_modal: bool,
}

impl Default for OpenRepoModal {
    fn default() -> Self {
        let initial_dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
        let mut modal = Self {
            is_open: false,
            current_dir: initial_dir,
            selected_dir: None,
            filter: String::new(),
            cached_entries: Vec::new(),
            error_msg: None,
            request_system_picker: false,
            request_clone_modal: false,
        };
        modal.refresh_entries();
        modal
    }
}

impl OpenRepoModal {
    pub fn new(start_dir: Option<PathBuf>) -> Self {
        let dir = start_dir
            .filter(|p| p.is_dir())
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")));
        let mut modal = Self {
            is_open: false,
            current_dir: dir,
            selected_dir: None,
            filter: String::new(),
            cached_entries: Vec::new(),
            error_msg: None,
            request_system_picker: false,
            request_clone_modal: false,
        };
        modal.refresh_entries();
        modal
    }

    pub fn open(&mut self, start_dir: Option<PathBuf>) {
        if let Some(d) = start_dir.filter(|p| p.is_dir()) {
            self.current_dir = d;
        }
        self.selected_dir = None;
        self.filter.clear();
        self.error_msg = None;
        self.request_system_picker = false;
        self.request_clone_modal = false;
        self.refresh_entries();
        self.is_open = true;
    }

    pub fn close(&mut self) {
        self.is_open = false;
        self.request_system_picker = false;
        self.request_clone_modal = false;
        self.error_msg = None;
    }

    pub fn set_directory(&mut self, dir: PathBuf) {
        if dir.is_dir() {
            self.current_dir = dir;
            self.selected_dir = None;
            self.filter.clear();
            self.error_msg = None;
            self.refresh_entries();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Key, Pos2, RawInput, Rect, vec2};
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT_TEMP_DIR: AtomicUsize = AtomicUsize::new(0);

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let id = NEXT_TEMP_DIR.fetch_add(1, Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("ctrlgit-open-repo-{}-{id}", std::process::id()));
            fs::create_dir_all(&path).expect("create test directory");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).expect("remove test directory");
        }
    }

    fn render(
        modal: &mut OpenRepoModal,
        events: Vec<Event>,
        recent: &[String],
    ) -> egui::FullOutput {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
                events,
                ..Default::default()
            },
            |ui| {
                modal.render(ui.ctx(), recent);
            },
        );
        output.textures_delta.clear();
        output
    }

    #[test]
    fn refresh_lists_visible_folders_with_git_repositories_first() {
        let root = TestDirectory::new();
        fs::create_dir(root.path().join("z-plain")).expect("create plain directory");
        fs::create_dir(root.path().join(".hidden")).expect("create hidden directory");
        fs::create_dir_all(root.path().join("b-repo/.git")).expect("create repository");
        fs::create_dir_all(root.path().join("a-repo/.git")).expect("create repository");

        let modal = OpenRepoModal::new(Some(root.path().to_path_buf()));
        let entries: Vec<_> = modal
            .cached_entries
            .iter()
            .map(|entry| (entry.name.as_str(), entry.is_git_repo))
            .collect();

        assert_eq!(
            entries,
            [("a-repo", true), ("b-repo", true), ("z-plain", false),]
        );
    }

    #[test]
    fn open_and_set_directory_reset_selection_filter_and_picker_requests() {
        let root = TestDirectory::new();
        let child = root.path().join("child");
        fs::create_dir(&child).expect("create child directory");
        let mut modal = OpenRepoModal::new(Some(root.path().to_path_buf()));

        modal.selected_dir = Some(root.path().to_path_buf());
        modal.filter = "previous".into();
        modal.request_system_picker = true;
        modal.request_clone_modal = true;
        modal.open(Some(child.clone()));

        assert!(modal.is_open);
        assert_eq!(modal.current_dir, child);
        assert!(modal.selected_dir.is_none());
        assert!(modal.filter.is_empty());
        assert!(!modal.request_system_picker);
        assert!(!modal.request_clone_modal);

        modal.selected_dir = Some(child.clone());
        modal.filter = "filter".into();
        modal.set_directory(root.path().to_path_buf());
        assert_eq!(modal.current_dir, root.path());
        assert!(modal.selected_dir.is_none());
        assert!(modal.filter.is_empty());

        modal.close();
        assert!(!modal.is_open);
        assert!(modal.error_msg.is_none());
    }

    #[test]
    fn refresh_reports_unreadable_directory_and_render_handles_filter_and_escape() {
        let root = TestDirectory::new();
        fs::create_dir(root.path().join("visible")).expect("create visible directory");
        let mut modal = OpenRepoModal::new(Some(root.path().to_path_buf()));
        modal.current_dir = root.path().join("missing");
        modal.refresh_entries();
        assert!(
            modal
                .error_msg
                .as_deref()
                .is_some_and(|error| error.starts_with("Cannot read directory:"))
        );
        assert!(modal.cached_entries.is_empty());

        modal.current_dir = root.path().to_path_buf();
        modal.refresh_entries();
        modal.filter = "not-found".into();
        modal.error_msg = Some("visible test error".into());
        modal.is_open = true;
        let recent = vec!["/tmp/first".into(), "/tmp/second".into()];
        let output = render(&mut modal, Vec::new(), &recent);
        assert!(!output.shapes.is_empty());
        assert!(modal.is_open);

        render(
            &mut modal,
            vec![Event::Key {
                key: Key::Escape,
                physical_key: Some(Key::Escape),
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
            &[],
        );
        assert!(!modal.is_open);
    }
}

impl OpenRepoModal {
    pub fn refresh_entries(&mut self) {
        let mut items = Vec::new();
        self.error_msg = None;

        match fs::read_dir(&self.current_dir) {
            Ok(entries) => {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        let name = entry.file_name().to_string_lossy().to_string();
                        // Ignore hidden folders unless user specifically browses into them
                        let is_hidden = name.starts_with('.') && name != ".git";
                        if !is_hidden {
                            let is_git = path.join(".git").exists();
                            items.push(FolderItem {
                                name,
                                path,
                                is_git_repo: is_git,
                            });
                        }
                    }
                }

                // Sort: Git repositories first, then alphabetically
                items.sort_by(|a, b| match (a.is_git_repo, b.is_git_repo) {
                    (true, false) => std::cmp::Ordering::Less,
                    (false, true) => std::cmp::Ordering::Greater,
                    _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                });
                self.cached_entries = items;
            }
            Err(e) => {
                self.error_msg = Some(format!("Cannot read directory: {}", e));
                self.cached_entries.clear();
            }
        }
    }

    /// Renders the modal window. Returns Some(PathBuf) if a repository is confirmed to open.
    pub fn render(&mut self, ctx: &egui::Context, recent_repos: &[String]) -> Option<PathBuf> {
        if !self.is_open {
            return None;
        }

        let mut confirmed_repo: Option<PathBuf> = None;
        let mut navigate_to: Option<PathBuf> = None;

        // Escape closes modal
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.close();
            return None;
        }

        // Enter opens selected repository
        let enter_pressed = ctx.input(|i| i.key_pressed(Key::Enter));

        let screen_rect = ctx.viewport_rect();
        let modal_w = (screen_rect.width() * 0.72).clamp(540.0, 800.0);
        let modal_h = (screen_rect.height() * 0.70).clamp(420.0, 680.0);

        let mut is_open = self.is_open;
        let mut should_refresh = false;
        let mut should_close = false;

        let window = egui::Window::new("📁 Open Repository")
            .collapsible(false)
            .resizable(true)
            .default_size(vec2(modal_w, modal_h))
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .open(&mut is_open);

        window.show(ctx, |ui| {
            ui.add_space(4.0);

            // 1. Recent Repositories Chips
            if !recent_repos.is_empty() {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Recent:")
                            .font(font_small())
                            .color(COLOR_TEXT_DIM),
                    );
                    egui::ScrollArea::horizontal().show(ui, |ui| {
                        for repo_path in recent_repos.iter().take(6) {
                            let folder_name = Path::new(repo_path)
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_else(|| repo_path.clone());

                            let tooltip = format!("Open {}", repo_path);
                            let btn = ui
                                .small_button(format!("📦 {}", folder_name))
                                .on_hover_text(tooltip);
                            if btn.clicked() {
                                confirmed_repo = Some(PathBuf::from(repo_path));
                            }
                        }
                    });
                });
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(4.0);
            }

            // 2. Breadcrumbs Navigation Bar
            ui.horizontal(|ui| {
                // Up button
                let has_parent = self.current_dir.parent().is_some();
                let up_btn =
                    codicon_icon_button(ui, Codicon::ArrowUp, 14.0, "Up to parent directory");
                if up_btn.clicked() && has_parent {
                    if let Some(parent) = self.current_dir.parent() {
                        navigate_to = Some(parent.to_path_buf());
                    }
                }

                // Refresh button
                if codicon_icon_button(ui, Codicon::Refresh, 14.0, "Refresh directory listing")
                    .clicked()
                {
                    should_refresh = true;
                }

                ui.separator();

                // Clickable Breadcrumbs
                egui::ScrollArea::horizontal().show(ui, |ui| {
                    let mut accum = PathBuf::new();
                    for (i, component) in self.current_dir.components().enumerate() {
                        accum.push(component);
                        let comp_str = component.as_os_str().to_string_lossy();
                        let display_name = if comp_str.is_empty() || comp_str == "/" {
                            "/".to_string()
                        } else {
                            comp_str.to_string()
                        };

                        let target_path = accum.clone();
                        let is_last = target_path == self.current_dir;
                        let text_color = if is_last {
                            COLOR_TEXT_BRIGHT
                        } else {
                            COLOR_TEXT_SECONDARY
                        };

                        let resp = ui.link(
                            egui::RichText::new(&display_name)
                                .color(text_color)
                                .strong(),
                        );
                        if resp.clicked() && !is_last {
                            navigate_to = Some(target_path);
                        }

                        if !is_last && i > 0 {
                            ui.label(egui::RichText::new("/").color(COLOR_TEXT_MUTED));
                        }
                    }
                });
            });

            ui.add_space(6.0);

            // 3. Search / Filter Input
            ui.horizontal(|ui| {
                let (icon_rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                paint_codicon(ui.painter(), icon_rect, Codicon::Search, COLOR_TEXT_MUTED);

                let filter_w = (ui.available_width() - 28.0).max(100.0);
                ui.add(
                    egui::TextEdit::singleline(&mut self.filter)
                        .desired_width(filter_w)
                        .hint_text("Filter folders..."),
                );
                if !self.filter.is_empty() {
                    if ui.small_button("✕").clicked() {
                        self.filter.clear();
                    }
                }
            });

            ui.add_space(4.0);
            ui.separator();

            // Error display
            if let Some(ref err) = self.error_msg {
                ui.label(
                    egui::RichText::new(err)
                        .color(COLOR_DANGER)
                        .font(font_small()),
                );
                ui.add_space(4.0);
            }

            // 4. Folder List
            let filter_lower = self.filter.to_lowercase();
            let mut double_clicked_folder: Option<PathBuf> = None;

            let available_h = ui.available_height() - 48.0; // Reserve room for bottom footer
            egui::ScrollArea::vertical()
                .max_height(available_h.max(160.0))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let matching_entries: Vec<&FolderItem> = self
                        .cached_entries
                        .iter()
                        .filter(|e| {
                            filter_lower.is_empty() || e.name.to_lowercase().contains(&filter_lower)
                        })
                        .collect();

                    if matching_entries.is_empty() {
                        ui.vertical_centered(|ui| {
                            ui.add_space(24.0);
                            ui.label(
                                egui::RichText::new("No matching folders found")
                                    .color(COLOR_TEXT_MUTED),
                            );
                        });
                    } else {
                        for item in matching_entries {
                            let is_selected = self.selected_dir.as_ref() == Some(&item.path);

                            let (row_rect, resp) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 26.0),
                                Sense::click(),
                            );
                            if resp.hovered() {
                                ui.painter().rect_filled(
                                    row_rect,
                                    CornerRadius::same(3),
                                    COLOR_BG_HOVER,
                                );
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }
                            if is_selected {
                                ui.painter().rect_filled(
                                    row_rect,
                                    CornerRadius::same(3),
                                    COLOR_BG_SELECTED,
                                );
                            }

                            if resp.clicked() {
                                self.selected_dir = Some(item.path.clone());
                            }

                            if resp.double_clicked() {
                                double_clicked_folder = Some(item.path.clone());
                            }

                            let painter = ui.painter();
                            let icon_rect = Rect::from_min_size(
                                pos2(row_rect.left() + 6.0, row_rect.center().y - 7.0),
                                vec2(14.0, 14.0),
                            );

                            if item.is_git_repo {
                                paint_codicon(
                                    painter,
                                    icon_rect,
                                    Codicon::GitBranch,
                                    COLOR_SUCCESS,
                                );
                            } else {
                                paint_codicon(painter, icon_rect, Codicon::Folder, COLOR_WARNING);
                            }

                            // Text Label
                            let mut text_right = row_rect.right() - 8.0;

                            // Badge if Git repo
                            if item.is_git_repo {
                                let badge_text = "Git Repo";
                                let badge_w = 64.0;
                                let b_rect = Rect::from_min_size(
                                    pos2(
                                        row_rect.right() - badge_w - 6.0,
                                        row_rect.center().y - 8.0,
                                    ),
                                    vec2(badge_w, 16.0),
                                );
                                painter.rect_filled(
                                    b_rect,
                                    CornerRadius::same(3),
                                    COLOR_SUCCESS.linear_multiply(0.2),
                                );
                                painter.rect_stroke(
                                    b_rect,
                                    CornerRadius::same(3),
                                    Stroke::new(1.0, COLOR_SUCCESS),
                                    egui::epaint::StrokeKind::Inside,
                                );
                                painter.text(
                                    b_rect.center(),
                                    Align2::CENTER_CENTER,
                                    badge_text,
                                    font_small(),
                                    COLOR_SUCCESS,
                                );
                                text_right = b_rect.left() - 6.0;
                            }

                            let text_clip = painter.with_clip_rect(Rect::from_min_max(
                                pos2(row_rect.left() + 26.0, row_rect.top()),
                                pos2(text_right, row_rect.bottom()),
                            ));
                            let text_color = if item.is_git_repo {
                                COLOR_TEXT_BRIGHT
                            } else {
                                COLOR_TEXT_PRIMARY
                            };
                            text_clip.text(
                                pos2(row_rect.left() + 26.0, row_rect.center().y),
                                Align2::LEFT_CENTER,
                                &item.name,
                                font_body(),
                                text_color,
                            );
                        }
                    }
                });

            // Handle double-click navigation or opening
            if let Some(clicked) = double_clicked_folder {
                if clicked.join(".git").exists() {
                    confirmed_repo = Some(clicked);
                } else {
                    navigate_to = Some(clicked);
                }
            }

            ui.separator();
            ui.add_space(4.0);

            // 5. Bottom Action Bar
            ui.horizontal(|ui| {
                // System file chooser fallback button
                if ui
                    .button("🖥 Browse System Dialog...")
                    .on_hover_text("Open native file chooser (safe subprocess)")
                    .clicked()
                {
                    self.request_system_picker = true;
                }

                if ui
                    .button("⬇ Clone from URL...")
                    .on_hover_text("Clone a repository from GitHub / GitLab / Git URL")
                    .clicked()
                {
                    self.request_clone_modal = true;
                    should_close = true;
                }

                // Current selection text
                let selection_text = if let Some(ref sel) = self.selected_dir {
                    sel.to_string_lossy().to_string()
                } else {
                    self.current_dir.to_string_lossy().to_string()
                };
                let sel_label = format!("📁 {}", selection_text);
                ui.label(
                    egui::RichText::new(sel_label)
                        .font(font_small())
                        .color(COLOR_TEXT_DIM)
                        .italics(),
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let target_to_open = self
                        .selected_dir
                        .clone()
                        .unwrap_or_else(|| self.current_dir.clone());
                    let is_git = target_to_open.join(".git").exists();
                    let open_label = if is_git {
                        "Open Repository"
                    } else {
                        "Open Folder"
                    };

                    if ui.button(open_label).clicked() || enter_pressed {
                        confirmed_repo = Some(target_to_open);
                    }

                    if ui.button("Cancel").clicked() {
                        should_close = true;
                    }
                });
            });
        });

        if !is_open || should_close {
            self.close();
        }

        if should_refresh {
            self.refresh_entries();
        }

        // Navigate into directory
        if let Some(target) = navigate_to {
            self.set_directory(target);
        }

        if confirmed_repo.is_some() {
            self.close();
        }

        confirmed_repo
    }
}
