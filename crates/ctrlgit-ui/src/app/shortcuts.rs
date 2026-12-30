//! The keyboard shortcuts of the main window, handled at the start of every frame (`ui()`).

use super::*;

/// The mouse's back button pressed on this frame: one step back per click. Its click
/// (`button_clicked`, on the release) and its press were both read, and a click went back two
/// steps: from a diff's preview past the diff, two links at once (review 2026-11-25, M11).
pub(super) fn mouse_back_pressed(input: &egui::InputState) -> bool {
    input.pointer.button_pressed(egui::PointerButton::Extra1)
}

/// The end of the warning that the merge tool holds picks not saved (`merge_tool_picks_not_saved`).
pub(crate) const PICKS_NOT_SAVED: &str =
    "are not saved: save them, or close the merge tool to drop them";
/// The end of the warning that the merge tool's file is still being saved.
pub(crate) const STILL_BEING_SAVED: &str =
    "is still being saved: wait until it ends, or close the merge tool";

impl CtrlGitApp {
    /// An Escape that closed something else (the console, the rows picked in the sidebar) while
    /// the rebase editor is shown: taken, so the editor drawn after it does not cancel its plan
    /// with the same key.
    fn keep_escape_from_the_rebase_editor(&self, ui: &mut egui::Ui) {
        if self.rebase_editor.is_some() && self.active_tab == AppTab::Graph {
            ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        }
    }

    /// Whether a dialog, a window, the palette or a menu is over the main window: it has the
    /// keys, and what changes the repository waits until it is closed.
    pub(super) fn something_on_top(&self, ctx: &egui::Context) -> bool {
        self.dialog_on_top() || egui::Popup::is_any_open(ctx)
    }

    /// The view on screen Ctrl+F and the palette's *Edit: Find* search: the merge tool, a file
    /// being edited (its own view, the diff's pencil, Compare), the open diff, the open file.
    /// From state the app holds, as the palette asks it every frame it is open.
    pub(super) fn find_in_view_target(&self) -> Option<FindTarget> {
        let graph = self.active_tab == AppTab::Graph;
        if let Some(editor) = self
            .inspector_state
            .conflict_editor
            .as_ref()
            .filter(|_| graph)
        {
            // A file one side deleted shows buttons, not text: nothing to search.
            return editor
                .deleted_side()
                .is_none()
                .then_some(FindTarget::MergeTool);
        }
        if let Some(path) = self
            .shown_editor
            .as_ref()
            .filter(|path| self.editors.contains_key(*path))
        {
            return Some(FindTarget::Editor(path.clone()));
        }
        if graph
            && self.inspector_state.selected_file.is_some()
            && self.inspector_state.diff_content.is_some()
            && !self.diff_blame_active
        {
            return Some(FindTarget::Diff);
        }
        (graph && self.editor_file_path.is_some() && !self.editor_blame_active)
            .then_some(FindTarget::FileView)
    }

    /// Opens the search of the view on screen ([`Self::find_in_view_target`]); `false` when
    /// there is none.
    pub(super) fn open_find_in_view(&mut self) -> bool {
        match self.find_in_view_target() {
            Some(FindTarget::MergeTool) => {
                if let Some(editor) = &mut self.inspector_state.conflict_editor {
                    editor.request_find();
                }
            }
            Some(FindTarget::Editor(path)) => {
                if let Some(editor) = self.editors.get_mut(&path) {
                    editor.find.view.find.request_open();
                }
            }
            Some(FindTarget::Diff) => self.inspector_state.diff_selection.view.find.request_open(),
            Some(FindTarget::FileView) => self.editor_view.find.request_open(),
            None => return false,
        }
        true
    }

    /// Whether the merge tool is open with picks not saved yet; if so the status says how to
    /// keep or drop them, a warning the status bar has the room to show whole. What would close
    /// the merge tool asks this first and does nothing then.
    pub(super) fn merge_tool_picks_not_saved(&mut self) -> bool {
        let Some(editor) = self.inspector_state.conflict_editor.as_ref() else {
            return false;
        };
        if !editor.has_unsaved_work() {
            return false;
        }
        let path = editor.path.clone();
        self.set_status(if self.conflict_being_saved(&path) {
            format!("'{path}' {STILL_BEING_SAVED}")
        } else {
            format!("Your picks for '{path}' {PICKS_NOT_SAVED}")
        });
        true
    }

    /// A click or a key of the user's that would show something else in the merge tool's place
    /// (another file, the same one again, a commit, a branch, the graph): with picks not saved, the
    /// merge tool comes back on screen, the status says how to keep or drop them, and
    /// nothing else moves, as the header's arrows. Openings the app makes itself (the next
    /// conflict after a save, a new step's) do not ask this.
    pub(super) fn merge_picks_stay(&mut self) -> bool {
        if !self.merge_picks_unsaved() {
            return false;
        }
        self.active_tab = AppTab::Graph;
        self.put_merge_tool_on_screen();
        self.merge_tool_picks_not_saved()
    }

    /// Whether the merge tool, on screen or not, holds picks or text not saved: what the app does
    /// by itself leaves it alone then, and says nothing.
    pub(super) fn merge_picks_unsaved(&self) -> bool {
        self.inspector_state
            .conflict_editor
            .as_ref()
            .is_some_and(|editor| editor.has_unsaved_work())
    }

    /// The merge tool in the Graph tab again, on its file: it is drawn only while that file is the
    /// one selected and nothing (the bisect, a file's view) is over it. Its picks were kept but
    /// shut in, once a click on *Graph* had left the file (SCIMMIA-1 of the search for lost work
    /// of 24/12/2026).
    pub(super) fn put_merge_tool_on_screen(&mut self) {
        let inspector = &mut self.inspector_state;
        let Some(editor) = inspector.conflict_editor.as_ref() else {
            return;
        };
        let path = editor.path.clone();
        if inspector
            .selected_file
            .as_ref()
            .is_none_or(|file| file.path != path)
        {
            inspector.selected_file = Some(FileChange {
                status: "C".to_string(),
                path: path.clone(),
                old_path: None,
            });
            inspector.clear_file_selection();
            inspector.selected_files.insert(path);
        }
        inspector.is_working_tree = true;
        inspector.is_staged = false;
        inspector.diff_content = None;
        self.bisect_open = false;
        self.leave_file_view();
        self.selected_hashes.clear();
        self.selected_hashes.insert("WORKTREE".to_string());
        self.commit_detail = None;
        self.multi_commit_detail = None;
    }

    /// The mouse's back button or Alt+← with the merge tool on screen: it closes, as a diff
    /// does, unless its picks are not saved yet (a back button is easily pressed): then the
    /// status says how to keep or drop them, and nothing else moves.
    fn close_merge_tool_from_the_back_keys(&mut self) {
        self.back_keys_taken = true;
        if self.inspector_state.conflict_editor.is_none() || self.merge_picks_stay() {
            return;
        }
        self.inspector_state.conflict_editor = None;
        self.inspector_state.selected_file = None;
        self.inspector_state.diff_content = None;
    }

    /// The keyboard shortcuts and the mouse's back button, read before anything is drawn. A
    /// repository to open or a tab to close is left in `next_open_repo` / `next_close_tab`.
    pub(super) fn handle_shortcuts(
        &mut self,
        ui: &mut egui::Ui,
        next_open_repo: &mut Option<String>,
        next_close_tab: &mut Option<usize>,
    ) {
        let ctx = ui.ctx().clone();
        let typing = ui.ctx().egui_wants_keyboard_input() || ui.ctx().text_edit_focused();
        // Arrow keys move through lists only when no dialog, menu or palette has them.
        let nothing_on_top = !self.something_on_top(&ctx);
        let lists_have_keys = !typing && nothing_on_top;
        // F7 types nothing, so the merge tool takes it from its output and its find bar too.
        if nothing_on_top && self.active_tab == AppTab::Graph {
            let step = ui.input(|i| {
                (!i.modifiers.command && !i.modifiers.ctrl && i.key_pressed(egui::Key::F7))
                    .then_some(!i.modifiers.shift)
            });
            if let (Some(forward), Some(editor)) =
                (step, self.inspector_state.conflict_editor.as_mut())
                && (!ctx.text_edit_focused() || editor.has_text_focus(&ctx))
            {
                editor.step_conflict(forward);
            }
        }
        // Ctrl+S types nothing either: the merge tool's *Save and mark resolved*, from its output
        // and its find bar too (`render_graph_tab` runs it, or says why it can't).
        self.merge_save_keyed = nothing_on_top
            && self
                .merge_tool_on_screen()
                .is_some_and(|editor| !ctx.text_edit_focused() || editor.has_text_focus(&ctx))
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S));
        // Ctrl+S with a file's editor on the Graph tab and the keyboard in no text box (a click
        // in a list): the editor's Save, which its button names (review of the 0.34, I4).
        if nothing_on_top
            && self.active_tab == AppTab::Graph
            && !ctx.text_edit_focused()
            && let Some(path) = self.shown_editor.clone().filter(|path| {
                self.editors
                    .get(path)
                    .is_some_and(|editor| editor.is_dirty())
            })
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S))
        {
            self.save_editor_file(&path);
        }
        // A changed file being edited (a diff's File mode) opens with the keyboard in it:
        // Alt+↑/↓ still step through the changed files there, as in Compare. Its arrows and
        // other keys stay the text's.
        let in_code_editor = self.active_tab == AppTab::Graph
            && self.diff_file_mode
            && self.inspector_state.selected_file.is_some()
            && self.editors.values().any(|editor| editor.has_focus(&ctx));
        if !typing || in_code_editor {
            let alt_up = ui.input(|i| {
                i.modifiers.alt
                    && !i.modifiers.command
                    && !i.modifiers.ctrl
                    && i.key_pressed(egui::Key::ArrowUp)
            });
            let alt_down = ui.input(|i| {
                i.modifiers.alt
                    && !i.modifiers.command
                    && !i.modifiers.ctrl
                    && i.key_pressed(egui::Key::ArrowDown)
            });
            let plain_up = ui.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::ArrowUp));
            let plain_down =
                ui.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::ArrowDown));
            let f7_next = ui.input(|i| {
                !i.modifiers.shift
                    && !i.modifiers.command
                    && !i.modifiers.ctrl
                    && i.key_pressed(egui::Key::F7)
            });
            let f7_prev = ui.input(|i| {
                i.modifiers.shift
                    && !i.modifiers.command
                    && !i.modifiers.ctrl
                    && i.key_pressed(egui::Key::F7)
            });

            // The Compare tab steps through its files itself (`render_compare_view`).
            if lists_have_keys && self.active_tab == AppTab::Settings {
                if plain_down {
                    self.step_settings_category(true);
                } else if plain_up {
                    self.step_settings_category(false);
                }
            } else if (lists_have_keys || (in_code_editor && nothing_on_top))
                && self.active_tab == AppTab::Graph
            {
                let diff_open =
                    self.inspector_state.selected_file.is_some() || self.editor_file_path.is_some();
                let has_text_caret = self.inspector_state.diff_selection.view.selection.is_some()
                    || self.editor_view.selection.is_some();

                if f7_next || f7_prev {
                    if self.inspector_state.selected_file.is_some()
                        && self.inspector_state.conflict_editor.is_none()
                        && self.diff_shown()
                    {
                        self.inspector_state.diff_selection.step_change(f7_next);
                    }
                } else if alt_down {
                    self.step_inspector_file(true);
                } else if alt_up {
                    self.step_inspector_file(false);
                } else if (plain_down || plain_up)
                    && !typing
                    && !has_text_caret
                    // The Markdown preview under the pointer, or clicked, scrolls with them.
                    && !(self.markdown_preview_visible() && self.markdown.view.has_keys())
                    && !self.diff_history_active
                    && !self.editor_history_active
                    && (diff_open || self.inspector_hovered)
                {
                    // The file list has the key: the graph under it must not move its selection too.
                    ui.input_mut(|i| {
                        i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown);
                        i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp);
                    });
                    self.step_inspector_file(plain_down);
                } else if !typing
                    && !has_text_caret
                    && !self.diff_history_active
                    && !self.editor_history_active
                    && (diff_open || self.inspector_hovered)
                    // The file view over a row only marked (a diff's Markdown preview) is not
                    // that row's diff: Space there staged a file not on screen.
                    && !self.file_view_on_screen()
                    // Nor with a file's editor on screen: what it holds is not on disk yet.
                    && self.shown_editor.is_none()
                    && ui.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::Space))
                    && self.stage_selection_and_move_on()
                {
                    // Space stages (or unstages) the file shown and goes to the next one.
                    ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Space));
                }
            }

            if typing || !nothing_on_top {
                // Ctrl+Tab, Ctrl+W, Ctrl+T: not from a text, as before, nor under a dialog,
                // whose answer would then go to another repository or be lost with its window.
            } else if ui.input(|i| {
                (i.modifiers.command || i.modifiers.ctrl)
                    && !i.modifiers.shift
                    && i.key_pressed(egui::Key::Tab)
            }) {
                self.next_repo_tab();
            } else if ui.input(|i| {
                (i.modifiers.command || i.modifiers.ctrl)
                    && i.modifiers.shift
                    && i.key_pressed(egui::Key::Tab)
            }) {
                self.prev_repo_tab();
            } else if ui.input(|i| {
                (i.modifiers.command || i.modifiers.ctrl)
                    && !i.modifiers.shift
                    && i.key_pressed(egui::Key::W)
            }) {
                self.close_view_or_tab(next_close_tab);
            } else if ui.input(|i| {
                (i.modifiers.command || i.modifiers.ctrl)
                    && !i.modifiers.shift
                    && i.key_pressed(egui::Key::T)
            }) {
                // A tab with the first screen, as the page says; Ctrl+O is the folder dialog
                // (interface review 0.33, C4).
                self.open_new_tab();
            } else if ui.input(|i| {
                // `command`: Ctrl, and ⌘ alone on macOS, where Control+Q is no quit key.
                i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::Q)
            }) {
                // As *File → Quit*: what would be lost is asked about first.
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        // Ctrl+H, Ctrl+, (and Ctrl+F below) and Undo / Redo wait for a dialog, a window, the palette or a menu, as
        // Ctrl+P does: an Undo behind a question rewrote the branch under it, and the Reflog or
        // Settings replaced the view the question was about (review 2026-11-26, B25).
        if !typing
            && !self.something_on_top(&ctx)
            && ui.input(|i| {
                (i.modifiers.command || i.modifiers.ctrl)
                    && !i.modifiers.shift
                    && i.key_pressed(egui::Key::H)
            })
        {
            if self.active_tab == AppTab::Reflog {
                self.active_tab = AppTab::Graph;
            } else {
                self.active_tab = AppTab::Reflog;
                self.bisect_open = false;
                self.close_file_view();
                self.load_reflog_if_needed();
            }
        }
        // The palette over a dialog would share its keys (one Esc closing both) and could run a
        // command that replaces it: it opens once the dialog is answered.
        let dialog_open = self.something_on_top(&ctx) && !self.command_palette.is_open;
        if dialog_open {
            // Nothing: Ctrl+P / Ctrl+Shift+P wait for the dialog.
        } else if ui.input(|i| {
            (i.modifiers.command || i.modifiers.ctrl)
                && i.modifiers.shift
                && i.key_pressed(egui::Key::P)
        }) {
            if self.command_palette.is_open && self.command_palette.mode == PaletteMode::Commands {
                self.command_palette.close();
            } else {
                self.command_palette
                    .open(PaletteMode::Commands, &self.repo_root);
            }
        } else if ui.input(|i| {
            (i.modifiers.command || i.modifiers.ctrl)
                && !i.modifiers.shift
                && i.key_pressed(egui::Key::P)
        }) {
            if self.command_palette.is_open && self.command_palette.mode == PaletteMode::Files {
                self.command_palette.close();
            } else {
                self.command_palette
                    .open(PaletteMode::Files, &self.repo_root);
            }
        } else if ui.input(|i| {
            (i.modifiers.command || i.modifiers.ctrl)
                && i.modifiers.shift
                && i.key_pressed(egui::Key::O)
        }) {
            self.open_clone_dialog();
        } else if ui
            .input(|i| (i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::O))
        {
            self.open_repository_dialog();
        }
        // Behind a dialog Ctrl+F waits too: with no file on screen it took the view to the graph,
        // under a question about the Reflog or Compare, and its search field took the keys.
        if !self.something_on_top(&ctx)
            && ui
                .input(|i| (i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::F))
            && !self.open_find_in_view()
        {
            // Ctrl+F searches what is on screen; with no file on screen, the graph.
            self.graph_search_open = true;
            self.graph_search_focus = true;
            self.active_tab = AppTab::Graph;
        }
        self.update_graph_search();
        // In a text field (commit message, conflict output, find bar) Ctrl+Z / Ctrl+Y undo and
        // redo the typing: they must never also rewrite the repository's history.
        let redo_keys = ui.input(|i| {
            (i.modifiers.command || i.modifiers.ctrl)
                && ((i.modifiers.shift && i.key_pressed(egui::Key::Z))
                    || i.key_pressed(egui::Key::Y))
        });
        if !typing && !self.something_on_top(&ctx) {
            if redo_keys {
                self.run_redo();
            } else if ui
                .input(|i| (i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::Z))
            {
                self.run_undo();
            }
        }
        // One rule for the keys of the window under a dialog, a window, the palette or a menu:
        // they wait for it, as Ctrl+H, Ctrl+, and Undo do (interface review 0.33, C7). F5 under
        // a question read the repository again, Ctrl+B moved the panels it was drawn over.
        let on_top = self.something_on_top(&ctx);
        // Ctrl+` is the terminal drawer's, Control on macOS too (interface review 0.33, X6): the
        // key left of 1 on every layout, taken before the zoom reads Ctrl+0 (the targeted review
        // of 0.33, I3).
        if !on_top && ui.input_mut(crate::terminal::take_drawer_key) {
            self.execute_palette_command(PaletteCommand::ToggleTerminal);
        }
        // Zoom by 10% steps (egui's own keyboard zoom is off, see `configure_theme`).
        let zoom_key = ui.input(|i| {
            if on_top || !(i.modifiers.command || i.modifiers.ctrl) {
                None
            } else if i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals) {
                Some(UI_ZOOM_STEP)
            } else if i.key_pressed(egui::Key::Minus) {
                Some(-UI_ZOOM_STEP)
            } else if i.key_pressed(egui::Key::Num0) {
                Some(0.0)
            } else {
                None
            }
        });
        if let Some(step) = zoom_key {
            let zoom = if step == 0.0 {
                UI_ZOOM_DEFAULT
            } else {
                normalize_zoom_factor(self.config.ui_zoom_factor) + step
            };
            self.set_zoom_factor(ui.ctx(), zoom);
        }
        if !on_top
            && ui.input(|i| {
                (i.modifiers.command || i.modifiers.ctrl)
                    && !i.modifiers.shift
                    && !i.modifiers.alt
                    && i.key_pressed(egui::Key::J)
            })
        {
            self.execute_palette_command(PaletteCommand::ToggleConsole);
        }
        let code_on_screen = self.editor_file_path.is_some()
            || self.inspector_state.diff_content.is_some()
            || (self.active_tab == AppTab::Compare && !self.compare_files.is_empty());
        if code_on_screen
            && !on_top
            && !ui.ctx().egui_wants_keyboard_input()
            && ui.input(|i| {
                i.modifiers.alt
                    && !i.modifiers.command
                    && !i.modifiers.ctrl
                    && i.key_pressed(egui::Key::Z)
            })
        {
            self.toggle_word_wrap();
        }
        // Ctrl+Shift+V, the usual key for it: the Markdown preview of the file on screen.
        if code_on_screen
            && !on_top
            && self.active_tab == AppTab::Graph
            && !ui.ctx().egui_wants_keyboard_input()
            && ui.input(|i| {
                (i.modifiers.command || i.modifiers.ctrl)
                    && i.modifiers.shift
                    && !i.modifiers.alt
                    && i.key_pressed(egui::Key::V)
            })
        {
            self.toggle_markdown_preview();
        }
        if on_top {
            // Ctrl+B and Ctrl+Shift+B wait too.
        } else if ui.input(|i| {
            (i.modifiers.command || i.modifiers.ctrl)
                && i.modifiers.shift
                && i.key_pressed(egui::Key::B)
        }) {
            self.toggle_sidebar();
        } else if ui
            .input(|i| (i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::B))
        {
            self.toggle_inspector();
        }
        if !self.something_on_top(&ctx)
            && ui.input(|i| {
                (i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::Comma)
            })
        {
            if self.active_tab == AppTab::Settings {
                self.active_tab = AppTab::Graph;
            } else {
                self.active_tab = AppTab::Settings;
            }
        }
        // A diff or a file on screen closes first (`graph_tab.rs`): one step back per click, not
        // that and the parent repository too.
        // The merge tool is a view of its own (its `diff_content` is `None`): the back keys close
        // it before they go to the parent repository (review 2026-11-26, B13).
        let merge_tool_open =
            self.active_tab == AppTab::Graph && self.inspector_state.conflict_editor.is_some();
        let view_to_close = merge_tool_open
            || (self.active_tab == AppTab::Graph
                && ((self.inspector_state.selected_file.is_some()
                    && self.inspector_state.diff_content.is_some())
                    || self.editor_file_path.is_some()));
        // Behind a dialog, the palette or a menu the back keys do nothing: they would close the
        // diff under a confirmation, or open the parent repository with a dialog of the
        // submodule still open, whose action would then run on the parent.
        self.back_keys_taken = self.something_on_top(&ctx);
        if !self.back_keys_taken && ui.input(mouse_back_pressed) {
            if self.active_tab == AppTab::Settings {
                self.active_tab = AppTab::Graph;
                self.back_keys_taken = true;
            } else if merge_tool_open {
                self.close_merge_tool_from_the_back_keys();
            } else if !view_to_close
                && let Some(parent) = self
                    .repo_state
                    .as_ref()
                    .and_then(|r| r.parent_repo.as_ref())
            {
                *next_open_repo = Some(parent.root.clone());
            }
        }
        // In a text field Alt+← moves a word back (Option+← on macOS).
        let alt_left = !self.back_keys_taken
            && !ui.ctx().egui_wants_keyboard_input()
            && ui.input(|i| i.modifiers.alt && i.key_pressed(egui::Key::ArrowLeft));
        let return_to_parent_key = alt_left && !view_to_close;
        if alt_left && merge_tool_open {
            self.close_merge_tool_from_the_back_keys();
        }
        if return_to_parent_key && self.active_tab == AppTab::Settings {
            // Out of Settings first, as the mouse's back button: in a submodule it opened the
            // parent repository with Settings still shown (code review 2026-11-25, phase 10).
            self.active_tab = AppTab::Graph;
            self.back_keys_taken = true;
        } else if return_to_parent_key
            && let Some(parent) = self
                .repo_state
                .as_ref()
                .and_then(|r| r.parent_repo.as_ref())
        {
            *next_open_repo = Some(parent.root.clone());
        }
        if !on_top && ui.input(|i| i.key_pressed(egui::Key::F5)) {
            self.refresh_asked();
        }
        // Esc with a menu or a list open closes just that (egui does it).
        let popup_open = egui::Popup::is_any_open(&ctx);
        if !popup_open && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            // The Escape that closes a dialog (or leaves Settings) closes only that: the views
            // drawn after these lines (the rebase editor, a diff) never see it.
            let closes_a_dialog = self.branch_drop_menu.is_some()
                || self.command_palette.is_open
                || self.large_repo.sparse_window.is_some()
                || (self.clone_repo_modal.is_open && !self.clone_repo_modal.is_cloning)
                || self.prompt_modal.is_some()
                || self.active_tab == AppTab::Settings;
            // The drop menu takes its Esc alone, also over a window that closes on its own Esc.
            if self.branch_drop_menu.is_some()
                || (closes_a_dialog
                    && self.create_pr.is_none()
                    && self.code_search.is_none()
                    && self.range_diff.is_none())
            {
                ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
            }
            if self.branch_drop_menu.is_some() {
                // The menu over everything else: it closes alone.
                self.branch_drop_menu = None;
            } else if self.command_palette.is_open {
                self.command_palette.close();
            } else if self.large_repo.sparse_window.is_some() {
                self.large_repo.sparse_window = None;
            } else if self.create_pr.is_some() {
                // The window takes its own Esc: it stays while a push or a request runs.
            } else if self.code_search.is_some() || self.range_diff.is_some() {
                // Each closes on its own Esc; what is behind it (the diff open, the graph's
                // search, Settings) stays.
            } else if self.clone_repo_modal.is_open && !self.clone_repo_modal.is_cloning {
                self.clone_repo_modal.close();
            } else if let Some(PromptModal::TrustRepository {
                path, at_startup, ..
            }) = &self.prompt_modal
            {
                // Esc is *Don't Open*, said and done as the button does (review 2026-12-01b, B5).
                let (path, at_startup) = (path.clone(), *at_startup);
                self.prompt_modal = None;
                self.dont_open(&path, at_startup);
            } else if self.prompt_modal.is_some() {
                // A dialog opened over Settings closes first; Settings stays behind it.
                self.prompt_modal = None;
            } else if self.active_tab == AppTab::Settings {
                self.active_tab = AppTab::Graph;
            } else if let Some(editor) = crate::inspector::code_editor::shown_editor(&ctx)
                .and_then(|path| self.editors.get_mut(&path))
                .filter(|editor| editor.find.view.find.open)
            {
                // Esc closes the search of the file being edited, before anything else.
                editor.find.close();
            } else if self.console_state.is_open {
                self.console_state.is_open = false;
                self.keep_escape_from_the_rebase_editor(ui);
            } else if !self.sidebar_state.picks.is_empty() {
                self.sidebar_state.picks.clear();
                self.keep_escape_from_the_rebase_editor(ui);
            } else if self.active_tab == AppTab::Compare {
                // Typing in the file, Esc leaves the text first; then it leaves the edit mode.
                // The Graph's search, filter and diff are not on screen here: Esc leaves them be.
                if self.compare_editing.is_some() && !ui.ctx().egui_wants_keyboard_input() {
                    self.compare_leave_editor();
                } else if self.compare_editing.is_none() && self.compare_image.is_none() {
                    // In the stream, Esc drops the text selected in a diff, as in the diff view.
                    self.compare_stream.selection = None;
                }
                self.compare_image = None;
            } else if self.graph_search_open {
                self.close_graph_search();
            } else if self.path_shown().is_some() {
                self.set_graph_path_filter(None);
            } else if self
                .inspector_state
                .conflict_editor
                .as_ref()
                .is_some_and(|editor| editor.find_open())
            {
                // Esc closes the search before it closes the merge tool.
                if let Some(editor) = &mut self.inspector_state.conflict_editor {
                    editor.close_find();
                }
            } else if self
                .inspector_state
                .conflict_editor
                .as_mut()
                .is_some_and(|editor| editor.close_completion(&ctx))
            {
                // And the list of words in its output.
            } else if (self.diff_file_mode || self.editor_edit_mode)
                && ui.ctx().egui_wants_keyboard_input()
            {
                // Typing in the file: Esc leaves the text (or closes its completion) first.
            } else if (self.active_tab != AppTab::Graph || self.bisect_open)
                && self.merge_picks_unsaved()
            {
                // Under another view, where nobody sees them go: Esc closes the merge tool, and
                // drops its picks, only when it is on screen.
            } else if self.diff_or_conflict_on_screen()
                && self.inspector_state.conflict_editor.is_none()
                && self.inspector_state.diff_selection.view.find.open
            {
                // Esc closes the search first, then drops the selection, then closes the diff.
                self.inspector_state.diff_selection.view.find.open = false;
                self.inspector_state.diff_selection.view.find.in_selection = None;
            } else if self.diff_or_conflict_on_screen()
                && self.inspector_state.conflict_editor.is_none()
                && (!self
                    .inspector_state
                    .diff_selection
                    .selected_lines
                    .is_empty()
                    || self.inspector_state.diff_selection.view.selection.is_some())
            {
                self.inspector_state.diff_selection.clear_selection();
            } else if self.diff_or_conflict_on_screen() {
                self.inspector_state.conflict_editor = None;
                self.inspector_state.selected_file = None;
                self.inspector_state.diff_content = None;
                self.inspector_state.diff_selection.clear();
                self.diff_blame_active = false;
                self.diff_blame = file_reads::BlameView::default();
            } else if self.editor_file_path.is_some() && self.editor_view.find.open {
                self.editor_view.find.open = false;
                self.editor_view.find.in_selection = None;
            } else if self.editor_file_path.is_some() && self.editor_view.selection.is_some() {
                self.editor_view.selection = None;
            } else if self.editor_file_path.is_some() {
                self.close_file_view();
            } else if self.selected_hashes.len() > 1 {
                self.selected_hashes.clear();
                if let Some(ref d) = self.commit_detail {
                    self.selected_hashes.insert(d.hash.clone());
                }
            } else if self.active_tab == AppTab::Graph
                && !self.bisect_open
                && self.graph_place.from.is_some()
            {
                self.show_whole_graph();
            }
        }
    }
}

/// The view whose search Ctrl+F and *Edit: Find* open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum FindTarget {
    MergeTool,
    /// The editor of this file.
    Editor(String),
    Diff,
    FileView,
}
