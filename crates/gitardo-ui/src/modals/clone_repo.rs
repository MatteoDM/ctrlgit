use crate::icons::*;
use crate::theme::*;
use egui::{Align2, Key, Sense, vec2};
use gitardo_core::extract_repo_name_from_url;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct CloneRepoModal {
    pub is_open: bool,
    pub url_input: String,
    pub parent_dir_input: String,
    pub folder_name_input: String,
    pub recurse_submodules: bool,
    pub is_cloning: bool,
    pub error_msg: Option<String>,
    pub request_system_picker: bool,
    last_derived_url: String,
}

impl Default for CloneRepoModal {
    fn default() -> Self {
        let initial_dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
        Self {
            is_open: false,
            url_input: String::new(),
            parent_dir_input: initial_dir.to_string_lossy().to_string(),
            folder_name_input: String::new(),
            recurse_submodules: true,
            is_cloning: false,
            error_msg: None,
            request_system_picker: false,
            last_derived_url: String::new(),
        }
    }
}

impl CloneRepoModal {
    pub fn new(default_dir: Option<PathBuf>, recurse_submodules: bool) -> Self {
        let dir = default_dir
            .filter(|p| p.is_dir())
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")));
        Self {
            is_open: false,
            url_input: String::new(),
            parent_dir_input: dir.to_string_lossy().to_string(),
            folder_name_input: String::new(),
            recurse_submodules,
            is_cloning: false,
            error_msg: None,
            request_system_picker: false,
            last_derived_url: String::new(),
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
            let path = std::env::temp_dir()
                .join(format!("gitardo-clone-repo-{}-{id}", std::process::id()));
            std::fs::create_dir_all(&path).expect("create test directory");
            Self(path)
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).expect("remove test directory");
        }
    }

    fn render(
        modal: &mut CloneRepoModal,
        events: Vec<Event>,
    ) -> (Option<(String, PathBuf, bool)>, egui::FullOutput) {
        let ctx = egui::Context::default();
        let mut action = None;
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
                events,
                ..Default::default()
            },
            |ui| action = modal.render(ui.ctx()),
        );
        output.textures_delta.clear();
        (action, output)
    }

    fn enter_event() -> Event {
        Event::Key {
            key: Key::Enter,
            physical_key: Some(Key::Enter),
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }
    }

    #[test]
    fn destination_and_modal_state_use_existing_directories_only() {
        let root = TestDirectory::new();
        let child = root.0.join("child");
        std::fs::create_dir(&child).expect("create child directory");
        let mut modal = CloneRepoModal::new(Some(root.0.clone()), false);

        modal.folder_name_input = "  project  ".into();
        assert_eq!(modal.target_directory(), root.0.join("project"));
        modal.set_destination_dir(root.0.join("missing"));
        assert_eq!(modal.parent_dir_input, root.0.to_string_lossy());

        modal.error_msg = Some("old error".into());
        modal.is_cloning = true;
        modal.request_system_picker = true;
        modal.open(Some(child.clone()));
        assert!(modal.is_open);
        assert_eq!(modal.parent_dir_input, child.to_string_lossy());
        assert!(modal.error_msg.is_none());
        assert!(!modal.is_cloning);
        assert!(!modal.request_system_picker);

        modal.close();
        assert!(!modal.is_open);
        assert!(modal.error_msg.is_none());
    }

    #[test]
    fn rendering_confirms_valid_clone_and_closes_on_escape() {
        let root = TestDirectory::new();
        let mut modal = CloneRepoModal::new(Some(root.0.clone()), true);
        modal.is_open = true;
        modal.url_input = " https://example.test/owner/project.git ".into();
        modal.folder_name_input = "project".into();

        let (action, output) = render(&mut modal, vec![enter_event()]);
        assert!(!output.shapes.is_empty());
        assert_eq!(
            action,
            Some((
                "https://example.test/owner/project.git".into(),
                root.0.join("project"),
                true
            ))
        );

        modal.is_open = true;
        render(
            &mut modal,
            vec![Event::Key {
                key: Key::Escape,
                physical_key: Some(Key::Escape),
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
        );
        assert!(!modal.is_open);
    }

    #[test]
    fn rendering_exercises_destination_validation_error_and_clone_in_progress() {
        let root = TestDirectory::new();
        let mut modal = CloneRepoModal::new(Some(root.0.clone()), true);
        modal.is_open = true;
        modal.folder_name_input = "existing".into();
        std::fs::create_dir(root.0.join("existing")).expect("create existing destination");
        modal.error_msg = Some("remote rejected the request".into());
        let (action, output) = render(&mut modal, Vec::new());
        assert!(action.is_none());
        assert!(!output.shapes.is_empty());

        modal.is_cloning = true;
        modal.error_msg = None;
        let (_, output) = render(&mut modal, Vec::new());
        assert!(!output.shapes.is_empty());
        assert!(modal.is_open);
    }
}

impl CloneRepoModal {
    pub fn open(&mut self, default_dir: Option<PathBuf>) {
        if let Some(d) = default_dir.filter(|p| p.is_dir()) {
            self.parent_dir_input = d.to_string_lossy().to_string();
        }
        self.error_msg = None;
        self.is_cloning = false;
        self.request_system_picker = false;
        self.is_open = true;
    }

    pub fn close(&mut self) {
        self.is_open = false;
        self.is_cloning = false;
        self.request_system_picker = false;
        self.error_msg = None;
    }

    pub fn set_destination_dir(&mut self, dir: PathBuf) {
        if dir.is_dir() {
            self.parent_dir_input = dir.to_string_lossy().to_string();
        }
    }

    pub fn target_directory(&self) -> PathBuf {
        Path::new(&self.parent_dir_input).join(self.folder_name_input.trim())
    }

    /// Renders the Clone Repository modal window.
    /// Returns Some((url, target_path, recurse_submodules)) when confirmed to start cloning.
    pub fn render(&mut self, ctx: &egui::Context) -> Option<(String, PathBuf, bool)> {
        if !self.is_open {
            return None;
        }

        let mut confirmed_action: Option<(String, PathBuf, bool)> = None;

        // Escape closes modal (if not actively cloning)
        if ctx.input(|i| i.key_pressed(Key::Escape)) && !self.is_cloning {
            self.close();
            return None;
        }

        let enter_pressed = ctx.input(|i| i.key_pressed(Key::Enter));

        let screen_rect = ctx.viewport_rect();
        let modal_w = (screen_rect.width() * 0.58).clamp(520.0, 720.0);
        let modal_h = (screen_rect.height() * 0.50).clamp(380.0, 520.0);

        let mut is_open = self.is_open;
        let mut should_close = false;

        let window = egui::Window::new("⬇ Clone Repository")
            .collapsible(false)
            .resizable(true)
            .default_size(vec2(modal_w, modal_h))
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .open(&mut is_open);

        window.show(ctx, |ui| {
            ui.add_space(4.0);

            // Header info
            ui.horizontal(|ui| {
                let (icon_rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                paint_codicon(ui.painter(), icon_rect, Codicon::Cloud, COLOR_ACCENT_CYAN);
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new("Clone Remote Repository").font(font_heading()).strong().color(COLOR_TEXT_BRIGHT));
                    ui.label(egui::RichText::new("Download and set up a Git repository from GitHub, GitLab, or any remote URL").font(font_small()).color(COLOR_TEXT_MUTED));
                });
            });

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);

            // 1. Repository URL
            ui.label(egui::RichText::new("Repository URL (HTTPS or SSH):").font(font_body()).strong().color(COLOR_TEXT_PRIMARY));
            let url_edit = ui.add(
                egui::TextEdit::singleline(&mut self.url_input)
                    .hint_text("https://github.com/owner/repository.git or git@github.com:owner/repository.git")
                    .desired_width(ui.available_width())
            );

            // Auto-extract folder name if empty or previously auto-derived
            if url_edit.changed() {
                let derived = extract_repo_name_from_url(&self.url_input);
                if self.folder_name_input.is_empty() || self.folder_name_input == self.last_derived_url {
                    self.folder_name_input = derived.clone();
                }
                self.last_derived_url = derived;
            }

            ui.add_space(8.0);

            // 2. Destination Folder (Parent Directory)
            ui.label(egui::RichText::new("Destination Folder:").font(font_body()).strong().color(COLOR_TEXT_PRIMARY));
            ui.horizontal(|ui| {
                let text_w = (ui.available_width() - 170.0).max(120.0);
                ui.add(
                    egui::TextEdit::singleline(&mut self.parent_dir_input)
                        .hint_text("/home/user/Work")
                        .desired_width(text_w)
                );

                let browse_btn = ui.button("🖥 Browse...").on_hover_text("Select destination folder using system native explorer (Zenity / Kdialog / FileDialog)");
                if browse_btn.clicked() {
                    self.request_system_picker = true;
                }
            });

            ui.add_space(8.0);

            // 3. Target Directory Name
            ui.label(egui::RichText::new("Repository Folder Name:").font(font_body()).strong().color(COLOR_TEXT_PRIMARY));
            ui.add(
                egui::TextEdit::singleline(&mut self.folder_name_input)
                    .hint_text("repo-name")
                    .desired_width(ui.available_width())
            );

            ui.add_space(6.0);

            // Target Full Path Preview & Validation
            let target_path = self.target_directory();
            let target_str = target_path.to_string_lossy().to_string();
            let parent_exists = Path::new(&self.parent_dir_input).is_dir();
            let target_exists = target_path.exists();

            ui.horizontal(|ui| {
                let (icon_rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                if !parent_exists {
                    paint_codicon(ui.painter(), icon_rect, Codicon::Error, COLOR_DANGER);
                    ui.label(egui::RichText::new(format!("Parent folder does not exist: {}", &self.parent_dir_input)).font(font_small()).color(COLOR_DANGER));
                } else if target_exists {
                    paint_codicon(ui.painter(), icon_rect, Codicon::Warning, COLOR_WARNING);
                    ui.label(egui::RichText::new(format!("Destination already exists: {}", &target_str)).font(font_small()).color(COLOR_WARNING));
                } else {
                    paint_codicon(ui.painter(), icon_rect, Codicon::Folder, COLOR_ACCENT_GREEN);
                    ui.label(egui::RichText::new(format!("Will be cloned to: {}", &target_str)).font(font_small()).color(COLOR_TEXT_MUTED));
                }
            });

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(6.0);

            // 4. Options
            ui.checkbox(&mut self.recurse_submodules, "Recurse submodules (--recurse-submodules)")
                .on_hover_text("Automatically clone and initialize submodules contained in the repository");

            // 5. In-progress spinner or Error feedback
            if self.is_cloning {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(egui::RichText::new("Cloning repository in background... Please wait.").font(font_body()).color(COLOR_ACCENT_CYAN).strong());
                });
            } else if let Some(ref err) = self.error_msg {
                ui.add_space(6.0);
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        let (icon_rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                        paint_codicon(ui.painter(), icon_rect, Codicon::Error, COLOR_DANGER);
                        ui.label(egui::RichText::new("Clone Error:").font(font_small()).strong().color(COLOR_DANGER));
                    });
                    ui.add_space(2.0);
                    egui::ScrollArea::vertical().max_height(80.0).show(ui, |ui| {
                        ui.label(egui::RichText::new(err).font(font_small()).color(COLOR_DANGER));
                    });
                });
            }

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);

            // 6. Action buttons
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let can_clone = !self.is_cloning
                        && !self.url_input.trim().is_empty()
                        && !self.folder_name_input.trim().is_empty()
                        && parent_exists;

                    let clone_btn = ui.add_enabled(
                        can_clone,
                        egui::Button::new(
                            egui::RichText::new("⬇ Clone Repository")
                                .font(font_body())
                                .strong()
                                .color(if can_clone { egui::Color32::WHITE } else { COLOR_TEXT_MUTED })
                        ).fill(if can_clone { COLOR_ACCENT } else { COLOR_BG_HOVER })
                    );

                    if (clone_btn.clicked() || (enter_pressed && can_clone)) && !self.is_cloning {
                        confirmed_action = Some((
                            self.url_input.trim().to_string(),
                            target_path,
                            self.recurse_submodules,
                        ));
                    }

                    if ui.button("Cancel").clicked() && !self.is_cloning {
                        should_close = true;
                    }
                });
            });
        });

        if !is_open || should_close {
            self.close();
        }

        confirmed_action
    }
}
