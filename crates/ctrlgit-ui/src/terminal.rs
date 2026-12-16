//! The integrated terminal: shells in pseudo-terminals, drawn in a drawer that slides up over
//! the bottom of the graph area. Each shell belongs to the repository (or submodule) it started
//! in: the drawer shows that repository's shells, and those of the others go on running unseen.
//! A shell ends when it is killed from the drawer or when CtrlGit closes, never before.

use crate::icons::{Codicon, codicon_icon_button, paint_codicon};
use crate::theme::*;
use egui::{
    Color32, CursorIcon, Event, FontId, Key, Modifiers, Rect, Sense, Stroke, Ui, pos2, vec2,
};
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

const DEFAULT_HEIGHT: f32 = 280.0;
const MIN_HEIGHT: f32 = 120.0;
/// As tall as the console drawer can be dragged.
const MAX_HEIGHT: f32 = 700.0;
const HEADER_HEIGHT: f32 = 26.0;
const PADDING: f32 = 6.0;
/// What the header keeps for the kill and hide buttons and a little of the shell's folder.
const HEADER_RIGHT_WIDTH: f32 = 160.0;
const MIN_TABS_WIDTH: f32 = 40.0;
const SCROLLBACK: usize = 5000;

/// A number of rows or columns as vt100 takes it: never zero. The drawer asks for at least 2
/// rows and 10 columns, so the floor of 1 is only a guard.
fn grid_size(cells: u16) -> std::num::NonZeroU16 {
    std::num::NonZeroU16::new(cells).unwrap_or(std::num::NonZeroU16::MIN)
}

/// Whether the pseudo console redraws the whole screen from its own buffer after a resize. The
/// Windows ConPTY does: grown, it keeps its lines at the top and adds blank ones below. A Unix pty
/// only tells the program, which redraws at most its own prompt.
const PTY_REDRAWS_ON_RESIZE: bool = cfg!(windows);

/// Gives the screen its new size. Grown, vt100 pulls the last lines of the scrollback back on
/// screen, as xterm does. Where the pseudo console redraws the screen (`redrawn`), its redraw
/// would cover them, and they would be gone from both: they scroll back into the scrollback, and
/// the screen keeps its lines at the top with blank ones below, as the console's does.
fn resize_screen(parser: &mut vt100::Parser<Replies>, rows: u16, cols: u16, redrawn: bool) {
    let (old_row, _) = parser.screen().cursor_position();
    let old_rows = parser.screen().size().0.get();
    parser.set_size(grid_size(rows), grid_size(cols));
    let (row, col) = parser.screen().cursor_position();
    // vt100 moves the cursor down by the lines it pulled back (none on the alternate screen,
    // which has no scrollback).
    let pulled = row.saturating_sub(old_row);
    if !redrawn || rows <= old_rows || pulled == 0 {
        return;
    }
    let rows = parser.screen().size().0.get();
    let mut scroll = format!("\x1b[{rows};1H").into_bytes();
    scroll.extend(std::iter::repeat_n(b'\n', usize::from(pulled)));
    scroll.extend(format!("\x1b[{};{}H", old_row + 1, col + 1).into_bytes());
    parser.process(&scroll);
}

/// The text the terminal draws with: the editor's monospace font, at its size.
fn terminal_font() -> FontId {
    font_editor()
}

pub struct TerminalDrawerState {
    pub is_open: bool,
    pub height: f32,
    /// The shells of every repository, in the order they started.
    sessions: Vec<TerminalSession>,
    /// The repository in view: the drawer shows the shell of this folder last used.
    cwd: String,
    /// Stamps [`TerminalSession::last_used`].
    uses: u64,
    /// Keys and clipboard events taken from the frame before the app's shortcuts saw them.
    pending: Vec<Event>,
    error: Option<String>,
    /// Wheel movement not yet worth a whole row.
    scroll_rest: f32,
    /// Give the terminal the keyboard once it is drawn (it is not, the frame it opens).
    focus_pending: bool,
    /// Bring the number of the shell just shown into the header's view.
    reveal_pending: bool,
}

impl Default for TerminalDrawerState {
    fn default() -> Self {
        Self {
            is_open: false,
            height: DEFAULT_HEIGHT,
            sessions: Vec::new(),
            cwd: String::new(),
            uses: 0,
            pending: Vec::new(),
            error: None,
            scroll_rest: 0.0,
            focus_pending: false,
            reveal_pending: false,
        }
    }
}

impl TerminalDrawerState {
    pub fn id() -> egui::Id {
        egui::Id::unique("integrated_terminal")
    }

    /// Opens the drawer and gives the terminal the keyboard.
    pub fn open(&mut self) {
        self.is_open = true;
        self.focus_pending = true;
        // A shell that could not start is tried again.
        self.error = None;
    }

    pub fn toggle(&mut self) {
        if self.is_open {
            self.is_open = false;
        } else {
            self.open();
        }
    }

    /// The shell in view: the one of this repository last used.
    fn shown_index(&self) -> Option<usize> {
        self.sessions
            .iter()
            .enumerate()
            .filter(|(_, s)| s.cwd == self.cwd)
            .max_by_key(|(_, s)| s.last_used)
            .map(|(index, _)| index)
    }

    /// Starts a shell in the repository in view and shows it.
    fn start_shell(&mut self, ctx: &egui::Context, rows: u16, cols: u16) {
        match TerminalSession::spawn(ctx, &self.cwd, rows, cols) {
            Ok(mut session) => {
                let shells = self.sessions.iter().filter(|s| s.cwd == self.cwd);
                session.number = shells.map(|s| s.number).max().unwrap_or(0) + 1;
                self.sessions.push(session);
                self.show(self.sessions.len() - 1);
            }
            Err(e) => self.error = Some(e),
        }
    }

    fn show(&mut self, index: usize) {
        self.uses += 1;
        self.sessions[index].last_used = self.uses;
        self.reveal_pending = true;
    }

    /// Ends a shell, without making the window wait for one that ignores the hangup.
    fn kill(&mut self, index: usize) {
        let session = self.sessions.remove(index);
        let _ = std::thread::Builder::new()
            .name("terminal-kill".into())
            .spawn(move || drop(session));
    }

    /// The text on the screen of the shell in view, row by row.
    pub fn screen_text(&self) -> Option<String> {
        self.shown_index()
            .map(|index| lock(&self.sessions[index].parser).screen().contents())
    }

    /// The directory the shell in view started in.
    pub fn session_cwd(&self) -> Option<&str> {
        self.shown_index()
            .map(|index| self.sessions[index].cwd.as_str())
    }

    /// How many shells the repository in view has, and how many there are in all.
    pub fn shell_count(&self) -> (usize, usize) {
        let here = self.sessions.iter().filter(|s| s.cwd == self.cwd).count();
        (here, self.sessions.len())
    }

    /// While the terminal has the keyboard, takes this frame's keys, text and clipboard events
    /// out of the input, so Escape, Ctrl+Z and the other shortcuts reach the shell, not CtrlGit;
    /// but for the two the window keeps ([`window_keeps`]): the palette and the drawer's own key.
    pub fn capture_input(&mut self, ctx: &egui::Context) {
        if !self.is_open || !ctx.memory(|m| m.has_focus(Self::id())) {
            return;
        }
        ctx.input_mut(|input| {
            let mut kept = Vec::with_capacity(input.events.len());
            for event in input.events.drain(..) {
                match event {
                    Event::Key {
                        key,
                        physical_key,
                        modifiers,
                        ..
                    } if window_keeps(key, physical_key, modifiers) => kept.push(event),
                    Event::Key { .. }
                    | Event::Text(_)
                    | Event::Paste(_)
                    | Event::Copy
                    | Event::Cut => self.pending.push(event),
                    other => kept.push(other),
                }
            }
            input.events = kept;
        });
    }
}

/// Answers the terminal queries shells and programs wait on, which `vt100` only parses.
#[derive(Default)]
struct Replies {
    out: Vec<u8>,
    title: Option<String>,
}

impl vt100::Callbacks for Replies {
    fn set_window_title(&mut self, _: &mut vt100::Screen, title: &[u8]) {
        self.title = Some(String::from_utf8_lossy(title).into_owned());
    }

    fn unhandled_csi(
        &mut self,
        screen: &mut vt100::Screen,
        i1: Option<u8>,
        _i2: Option<u8>,
        params: &[&[u16]],
        c: char,
    ) {
        let first = params.first().and_then(|p| p.first()).copied().unwrap_or(0);
        match (c, i1) {
            // Primary and secondary device attributes.
            ('c', None) if first == 0 => self.out.extend_from_slice(b"\x1b[?62;22c"),
            ('c', Some(b'>')) => self.out.extend_from_slice(b"\x1b[>0;0;0c"),
            // Device status and cursor position reports.
            ('n', None) if first == 5 => self.out.extend_from_slice(b"\x1b[0n"),
            ('n', None) if first == 6 => {
                let (row, col) = screen.cursor_position();
                self.out
                    .extend_from_slice(format!("\x1b[{};{}R", row + 1, col + 1).as_bytes());
            }
            _ => {}
        }
    }
}

struct TerminalSession {
    cwd: String,
    parser: Arc<Mutex<vt100::Parser<Replies>>>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    master: Box<dyn MasterPty + Send>,
    child: Box<dyn Child + Send + Sync>,
    exited: Arc<AtomicBool>,
    /// Whether the window shows this shell: only then does its output repaint the window.
    in_view: Arc<AtomicBool>,
    size: (u16, u16),
    /// The cells dragged over, as (row, column) on the screen in view: anchor, then head.
    selection: Option<((u16, u16), (u16, u16))>,
    /// When this shell was last in view, on [`TerminalDrawerState::uses`]'s count.
    last_used: u64,
    /// The number in its tab's name, which stays when the shells before it end.
    number: u32,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl TerminalSession {
    fn spawn(ctx: &egui::Context, cwd: &str, rows: u16, cols: u16) -> Result<Self, String> {
        let pair = native_pty_system()
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| format!("Could not open a terminal: {e}"))?;
        let mut cmd = CommandBuilder::new_default_prog();
        cmd.cwd(cwd);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| format!("Could not start the shell: {e}"))?;
        drop(pair.slave);
        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| format!("Could not read the terminal: {e}"))?;
        let writer: Arc<Mutex<Box<dyn Write + Send>>> = Arc::new(Mutex::new(
            pair.master
                .take_writer()
                .map_err(|e| format!("Could not write to the terminal: {e}"))?,
        ));
        let parser = Arc::new(Mutex::new(vt100::Parser::new_with_callbacks(
            grid_size(rows),
            grid_size(cols),
            SCROLLBACK,
            Replies::default(),
        )));
        let exited = Arc::new(AtomicBool::new(false));
        let in_view = Arc::new(AtomicBool::new(true));

        let (thread_parser, thread_writer, thread_exited, thread_in_view) = (
            parser.clone(),
            writer.clone(),
            exited.clone(),
            in_view.clone(),
        );
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .name("terminal-reader".into())
            .spawn(move || {
                let mut buf = [0u8; 16 * 1024];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            let replies = {
                                let mut parser = lock(&thread_parser);
                                parser.process(&buf[..n]);
                                std::mem::take(&mut parser.callbacks_mut().out)
                            };
                            if !replies.is_empty() {
                                let mut writer = lock(&thread_writer);
                                let _ = writer.write_all(&replies);
                                let _ = writer.flush();
                            }
                            if thread_in_view.load(Ordering::Relaxed) {
                                ctx.request_repaint();
                            }
                        }
                    }
                }
                thread_exited.store(true, Ordering::Relaxed);
                if thread_in_view.load(Ordering::Relaxed) {
                    ctx.request_repaint();
                }
            })
            .map_err(|e| format!("Could not start the terminal reader: {e}"))?;

        Ok(Self {
            cwd: cwd.to_string(),
            parser,
            writer,
            master: pair.master,
            child,
            exited,
            in_view,
            size: (rows, cols),
            selection: None,
            last_used: 0,
            number: 0,
        })
    }

    fn write(&self, bytes: &[u8]) {
        let mut writer = lock(&self.writer);
        let _ = writer.write_all(bytes);
        let _ = writer.flush();
    }

    fn resize(&mut self, rows: u16, cols: u16) {
        if self.size == (rows, cols) {
            return;
        }
        self.size = (rows, cols);
        // The screen first, and held until the pty has its size too: the reader thread then
        // draws what the pty sends for the new size (on Windows a full redraw) on the new screen.
        let mut parser = lock(&self.parser);
        resize_screen(&mut parser, rows, cols, PTY_REDRAWS_ON_RESIZE);
        let _ = self.master.resize(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        });
    }

    fn has_exited(&mut self) -> bool {
        self.exited.load(Ordering::Relaxed) || matches!(self.child.try_wait(), Ok(Some(_)))
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

/// The 16 ANSI colors, taken from the theme so the shell matches the rest of the window.
fn ansi_color(index: u8) -> Color32 {
    let dark = mix(text_muted(), bg_primary(), 0.55);
    let base = [
        dark,
        danger(),
        success(),
        warning(),
        info(),
        purple(),
        mix(info(), success(), 0.5),
        text_primary(),
    ];
    match index {
        0..=7 => base[index as usize],
        8 => text_muted(),
        9..=14 => mix(base[(index - 8) as usize], text_bright(), 0.3),
        15 => text_bright(),
        16..=231 => {
            let i = index - 16;
            let level = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            Color32::from_rgb(level(i / 36), level((i / 6) % 6), level(i % 6))
        }
        _ => {
            let v = 8 + (index - 232) * 10;
            Color32::from_rgb(v, v, v)
        }
    }
}

fn resolve_color(color: vt100::Color, default: Color32, bold: bool) -> Color32 {
    match color {
        vt100::Color::Default => default,
        vt100::Color::Idx(i) if bold && i < 8 => ansi_color(i + 8),
        vt100::Color::Idx(i) => ansi_color(i),
        vt100::Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
    }
}

/// The keys the window keeps while the terminal has the keyboard (interface review 0.33, C7,
/// X6): the command palette (Ctrl+Shift+P) and the terminal drawer's own key
/// ([`is_drawer_key`]), to close it.
pub(crate) fn window_keeps(key: Key, physical_key: Option<Key>, modifiers: Modifiers) -> bool {
    let palette = key == Key::P && modifiers.command && modifiers.shift && !modifiers.alt;
    palette || is_drawer_key(key, physical_key, modifiers)
}

/// The terminal drawer's key: Ctrl (Control on macOS too) with the key left of 1, without Shift
/// or Alt, on every layout. The key is read where it is on the keyboard as well as for what it
/// writes: egui gets what the layout writes without Ctrl when it knows that key (`\` on an
/// Italian keyboard, `0` on a Hungarian one), and the key where it is otherwise (the targeted
/// review of 0.33, I3). So on those layouts that key with Ctrl never reaches the shell (it was
/// `Ctrl+\`, SIGQUIT; Matteo's decision D2, 16/12/2026).
pub(crate) fn is_drawer_key(key: Key, physical_key: Option<Key>, modifiers: Modifiers) -> bool {
    modifiers.ctrl
        && !modifiers.shift
        && !modifiers.alt
        && (key == Key::Backtick || physical_key == Some(Key::Backtick))
}

/// Takes this frame's events of the drawer's key ([`is_drawer_key`]) out of `input`, so that
/// what the layout makes of it (`Ctrl+0`, the zoom, on a Hungarian keyboard) does nothing else,
/// and says whether it was pressed.
pub(crate) fn take_drawer_key(input: &mut egui::InputState) -> bool {
    let mut pressed = false;
    input.events.retain(|event| match event {
        Event::Key {
            key,
            physical_key,
            modifiers,
            pressed: down,
            ..
        } if is_drawer_key(*key, *physical_key, *modifiers) => {
            pressed |= *down;
            false
        }
        _ => true,
    });
    pressed
}

/// Bytes a key sends to the shell, as xterm sends them.
fn key_bytes(key: Key, modifiers: Modifiers, app_cursor: bool) -> Option<Vec<u8>> {
    let csi = |s: &str| Some(format!("\x1b[{s}").into_bytes());
    let cursor = |c: char| {
        let m = 1 + modifiers.shift as u8 + 2 * modifiers.alt as u8 + 4 * modifiers.ctrl as u8;
        if m > 1 {
            Some(format!("\x1b[1;{m}{c}").into_bytes())
        } else if app_cursor {
            Some(format!("\x1bO{c}").into_bytes())
        } else {
            Some(format!("\x1b[{c}").into_bytes())
        }
    };
    if modifiers.ctrl && !modifiers.alt {
        let name = key.name();
        if name.len() == 1 {
            let c = name.as_bytes()[0].to_ascii_lowercase();
            if c.is_ascii_lowercase() {
                return Some(vec![c - b'a' + 1]);
            }
        }
        match key {
            Key::OpenBracket => return Some(vec![0x1b]),
            Key::Backslash => return Some(vec![0x1c]),
            Key::CloseBracket => return Some(vec![0x1d]),
            Key::Space => return Some(vec![0]),
            _ => {}
        }
    }
    match key {
        Key::Enter => Some(b"\r".to_vec()),
        Key::Backspace if modifiers.ctrl || modifiers.alt => Some(b"\x1b\x7f".to_vec()),
        Key::Backspace => Some(b"\x7f".to_vec()),
        Key::Tab if modifiers.shift => csi("Z"),
        Key::Tab => Some(b"\t".to_vec()),
        Key::Escape => Some(b"\x1b".to_vec()),
        Key::ArrowUp => cursor('A'),
        Key::ArrowDown => cursor('B'),
        Key::ArrowRight => cursor('C'),
        Key::ArrowLeft => cursor('D'),
        Key::Home => cursor('H'),
        Key::End => cursor('F'),
        Key::Insert => csi("2~"),
        Key::Delete => csi("3~"),
        Key::PageUp => csi("5~"),
        Key::PageDown => csi("6~"),
        Key::F1 => Some(b"\x1bOP".to_vec()),
        Key::F2 => Some(b"\x1bOQ".to_vec()),
        Key::F3 => Some(b"\x1bOR".to_vec()),
        Key::F4 => Some(b"\x1bOS".to_vec()),
        Key::F5 => csi("15~"),
        Key::F6 => csi("17~"),
        Key::F7 => csi("18~"),
        Key::F8 => csi("19~"),
        Key::F9 => csi("20~"),
        Key::F10 => csi("21~"),
        Key::F11 => csi("23~"),
        Key::F12 => csi("24~"),
        // Alt+letter: Escape, then the letter (egui sends no text for it).
        _ if modifiers.alt && !modifiers.ctrl && key.name().len() == 1 => {
            let c = key.name().as_bytes()[0];
            let c = if modifiers.shift {
                c
            } else {
                c.to_ascii_lowercase()
            };
            Some(vec![0x1b, c])
        }
        _ => None,
    }
}

/// What was done with a shell's tab.
struct ShellTab {
    response: egui::Response,
    selected: bool,
    killed: bool,
}

/// A shell's tab, as the repositories' tabs: its name, and the ✕ that kills that shell.
fn shell_tab(ui: &mut Ui, name: &str, title: Option<&str>, selected: bool) -> ShellTab {
    let (mut clicked, mut killed) = (false, false);
    let frame = egui::Frame::new()
        .fill(if selected { chrome() } else { bg_secondary() })
        .stroke(Stroke::new(
            1.0,
            if selected { accent() } else { border_subtle() },
        ))
        .corner_radius(egui::CornerRadius {
            nw: 4,
            ne: 4,
            sw: 2,
            se: 2,
        })
        .inner_margin(egui::Margin {
            left: 8,
            right: 2,
            top: 0,
            bottom: 0,
        });
    let response = frame
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let color = if selected {
                text_bright()
            } else {
                text_muted()
            };
            let label = egui::Label::new(egui::RichText::new(name).font(font_small()).color(color))
                .sense(Sense::click())
                .selectable(false);
            let label = ui.add(label);
            let label = match title.filter(|t| !t.trim().is_empty()) {
                Some(title) => label.on_hover_text(title),
                None => label,
            };
            if label.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            clicked = label.clicked();
            killed =
                codicon_icon_button(ui, Codicon::Close, 10.0, &format!("Kill {name}")).clicked();
        })
        .response;
    ShellTab {
        response,
        selected: clicked,
        killed,
    }
}

fn ordered(selection: ((u16, u16), (u16, u16))) -> ((u16, u16), (u16, u16)) {
    let (a, b) = selection;
    if a <= b { (a, b) } else { (b, a) }
}

/// Shows the terminal at the bottom of `ui` (the graph area), sliding it in and out, with the
/// shells of `cwd`, the root of the open repository or submodule. Those of other repositories
/// are kept, for when their repository is open again.
pub fn render_terminal_drawer(ui: &mut Ui, state: &mut TerminalDrawerState, cwd: &str) {
    if state.cwd != cwd {
        state.cwd = cwd.to_string();
        state.error = None;
        state.scroll_rest = 0.0;
    }
    let shown = state.shown_index().filter(|_| state.is_open);
    for (index, session) in state.sessions.iter().enumerate() {
        session
            .in_view
            .store(shown == Some(index), Ordering::Relaxed);
    }

    let max_height = (ui.available_height() - 60.0).clamp(MIN_HEIGHT, MAX_HEIGHT);
    let height = state.height.clamp(MIN_HEIGHT, max_height);
    let mut is_open = state.is_open;
    egui::Panel::bottom("terminal_drawer_panel")
        .exact_size(height)
        .resizable(false)
        .show_separator_line(false)
        .frame(
            egui::Frame::new()
                .fill(diff_code_bg())
                .stroke(Stroke::new(1.0, border())),
        )
        .show_collapsible(ui, &mut is_open, |ui| {
            let panel_rect = ui.max_rect();
            let mut content_ui = ui.new_child(egui::UiBuilder::new().max_rect(panel_rect));
            content_ui.shrink_clip_rect(panel_rect);
            render_contents(&mut content_ui, state, max_height);
            ui.advance_cursor_after_rect(panel_rect);
        });
    if !is_open {
        state.is_open = false;
    }
    if !state.is_open {
        state.pending.clear();
    }
}

fn render_contents(ui: &mut Ui, state: &mut TerminalDrawerState, max_height: f32) {
    let rect = ui.max_rect();
    let ctx = ui.ctx().clone();

    // Resize handle along the top edge.
    let handle_rect = Rect::from_min_size(rect.min, vec2(rect.width(), 6.0));
    let handle = ui.interact(
        handle_rect,
        ui.scope_id().with("terminal_resize"),
        Sense::click_and_drag(),
    );
    if handle.hovered() || handle.dragged() {
        ctx.set_cursor_icon(CursorIcon::ResizeVertical);
        ui.painter().line_segment(
            [
                pos2(handle_rect.left(), handle_rect.top() + 1.0),
                pos2(handle_rect.right(), handle_rect.top() + 1.0),
            ],
            Stroke::new(2.5, accent()),
        );
    }
    if handle.dragged() {
        state.height = (state.height - handle.drag_delta().y).clamp(MIN_HEIGHT, max_height);
    }
    if handle.double_clicked() {
        state.height = DEFAULT_HEIGHT;
    }

    let font = terminal_font();
    let (cell_w, cell_h) = ctx.fonts_mut(|f| (f.glyph_width(&font, 'M'), f.row_height(&font)));
    let grid_rect = Rect::from_min_max(
        pos2(rect.left() + PADDING, rect.top() + HEADER_HEIGHT),
        pos2(rect.right() - PADDING, rect.bottom() - PADDING),
    );
    let cols = ((grid_rect.width() / cell_w).floor() as u16).max(10);
    let rows = ((grid_rect.height() / cell_h).floor() as u16).max(2);

    // A shell for this repository: the first time the drawer shows it.
    if state.shown_index().is_none() && state.error.is_none() && state.is_open {
        state.start_shell(&ctx, rows, cols);
    }

    let shown = state.shown_index();
    let shells: Vec<usize> = (0..state.sessions.len())
        .filter(|&index| state.sessions[index].cwd == state.cwd)
        .collect();
    let exited = shown.is_some_and(|index| state.sessions[index].has_exited());
    let title = shown
        .and_then(|index| {
            lock(&state.sessions[index].parser)
                .callbacks()
                .title
                .clone()
        })
        .filter(|t| !t.trim().is_empty());

    // Header: icon, a tab for each shell of this repository, a new shell, the folder the shell
    // in view started in, kill and hide.
    let header_rect = Rect::from_min_max(
        pos2(rect.left() + PADDING, rect.top() + 4.0),
        pos2(rect.right() - PADDING, rect.top() + HEADER_HEIGHT - 2.0),
    );
    let mut header = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(header_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    let (icon_rect, _) = header.allocate_exact_size(crate::theme::icon_size(), Sense::hover());
    paint_codicon(header.painter(), icon_rect, Codicon::Terminal, accent());
    let (mut select, mut kill, mut hide) = (None, None, false);
    // However many tabs there are, the buttons after them stay in the header.
    let tabs_width = (header.available_width() - HEADER_RIGHT_WIDTH).max(MIN_TABS_WIDTH);
    egui::ScrollArea::horizontal()
        .id_salt("terminal_shells")
        .max_width(tabs_width)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(&mut header, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for &index in &shells {
                    let session = &state.sessions[index];
                    let tooltip = lock(&session.parser).callbacks().title.clone();
                    let name = format!("Terminal {}", session.number);
                    let selected = shown == Some(index);
                    let tab = shell_tab(ui, &name, tooltip.as_deref(), selected);
                    if tab.selected {
                        select = Some(index);
                    }
                    if tab.killed {
                        kill = Some(index);
                    }
                    if selected && std::mem::take(&mut state.reveal_pending) {
                        tab.response.scroll_to_me(None);
                    }
                }
            });
        });
    let add = codicon_icon_button(&mut header, Codicon::Add, 14.0, "New terminal").clicked();
    header.add_space(6.0);
    header.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        hide = codicon_icon_button(ui, Codicon::ChevronDown, 14.0, "Hide the terminal").clicked();
        if codicon_icon_button(ui, Codicon::Trash, 14.0, "Kill the terminal").clicked() {
            kill = shown;
        }
        let error = state.error.as_ref().filter(|_| shown.is_some());
        let detail = match error {
            Some(error) => error.clone(),
            None if exited => "exited — press Enter to start it again".to_string(),
            None => title.unwrap_or_else(|| state.cwd.clone()),
        };
        ui.add(
            egui::Label::new(egui::RichText::new(detail).font(font_small()).color(
                if error.is_some() {
                    danger()
                } else {
                    text_muted()
                },
            ))
            .truncate(),
        );
    });
    if add {
        state.error = None;
        state.start_shell(&ctx, rows, cols);
        state.focus_pending = true;
    }
    if let Some(index) = select {
        state.error = None;
        state.show(index);
        state.focus_pending = true;
    }
    if let Some(index) = kill {
        state.error = None;
        state.kill(index);
        // The last shell of this repository goes with the drawer, not with a new one.
        hide |= state.shown_index().is_none();
        state.focus_pending = !hide;
    }
    if hide {
        state.is_open = false;
        ctx.memory_mut(|m| m.surrender_focus(TerminalDrawerState::id()));
        return;
    }
    if add || select.is_some() || kill.is_some() {
        ctx.request_repaint();
    }

    // The grid: click to focus, drag to select, wheel to scroll back.
    let response = ui.interact(
        grid_rect,
        TerminalDrawerState::id(),
        Sense::click_and_drag(),
    );
    if response.clicked() || response.drag_started() || std::mem::take(&mut state.focus_pending) {
        response.request_focus();
    }
    let focused = response.has_focus();
    if focused {
        ctx.memory_mut(|m| {
            m.set_focus_lock_filter(
                TerminalDrawerState::id(),
                egui::EventFilter {
                    tab: true,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: true,
                },
            )
        });
    }
    if response.hovered() {
        ctx.set_cursor_icon(CursorIcon::Text);
    }

    let Some(index) = state.shown_index() else {
        if let Some(error) = &state.error {
            ui.painter().text(
                grid_rect.left_top(),
                egui::Align2::LEFT_TOP,
                error,
                font_small(),
                danger(),
            );
        }
        return;
    };
    let session = &mut state.sessions[index];
    let exited = session.has_exited();
    // Sized for the drawer fully open: the slide only moves it, so the shell is not resized
    // on every frame of the animation.
    session.resize(rows, cols);

    let cell_at = |pos: egui::Pos2| -> (u16, u16) {
        let col = ((pos.x - grid_rect.left()) / cell_w)
            .floor()
            .clamp(0.0, cols as f32 - 1.0);
        let row = ((pos.y - grid_rect.top()) / cell_h)
            .floor()
            .clamp(0.0, rows as f32 - 1.0);
        (row as u16, col as u16)
    };
    if response.drag_started()
        && let Some(pos) = response.interact_pointer_pos()
    {
        let cell = cell_at(pos);
        session.selection = Some((cell, cell));
    } else if response.dragged()
        && let Some(pos) = response.interact_pointer_pos()
        && let Some((_, head)) = session.selection.as_mut()
    {
        *head = cell_at(pos);
    } else if response.clicked() {
        session.selection = None;
    }

    // Input: the keys taken before the shortcuts, then the wheel.
    let mut input = Vec::new();
    let mut copy = None;
    {
        let parser = lock(&session.parser);
        let screen = parser.screen();
        let selected_text = session.selection.map(|sel| {
            let ((r0, c0), (r1, c1)) = ordered(sel);
            screen.contents_between(r0, c0, r1, c1 + 1)
        });
        for event in state.pending.drain(..) {
            match event {
                Event::Text(text) => input.extend_from_slice(text.as_bytes()),
                Event::Paste(text) => {
                    if screen.bracketed_paste() {
                        input.extend_from_slice(b"\x1b[200~");
                        input.extend_from_slice(text.as_bytes());
                        input.extend_from_slice(b"\x1b[201~");
                    } else {
                        input.extend_from_slice(
                            text.replace("\r\n", "\r").replace('\n', "\r").as_bytes(),
                        );
                    }
                }
                // Ctrl+C copies what is selected, and interrupts the shell when nothing is.
                Event::Copy => match selected_text.as_ref().filter(|t| !t.is_empty()) {
                    Some(text) => copy = Some(text.clone()),
                    None => input.push(0x03),
                },
                Event::Cut => input.push(0x18),
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    if let Some(bytes) = key_bytes(key, modifiers, screen.application_cursor()) {
                        input.extend(bytes);
                    }
                }
                _ => {}
            }
        }
    }
    if let Some(text) = copy {
        ctx.copy_text(text);
        session.selection = None;
    }

    if response.hovered() {
        let wheel = ui.input(|i| i.smooth_scroll_delta.y);
        if wheel != 0.0 {
            state.scroll_rest += wheel / cell_h;
            let lines = state.scroll_rest.trunc() as i32;
            state.scroll_rest -= lines as f32;
            if lines != 0 {
                let mut parser = lock(&session.parser);
                if parser.screen().alternate_screen() {
                    // Full-screen programs (less, vim) scroll with the arrow keys.
                    let key = if lines > 0 { b"\x1b[A" } else { b"\x1b[B" };
                    for _ in 0..lines.unsigned_abs().min(10) {
                        input.extend_from_slice(key);
                    }
                } else {
                    let offset = parser.screen().scrollback() as i32 + lines;
                    parser.screen_mut().set_scrollback(offset.max(0) as usize);
                    session.selection = None;
                }
            }
        }
    }

    if exited && input.contains(&b'\r') {
        // Enter on a shell that exited starts a new one, in its place.
        match TerminalSession::spawn(&ctx, &session.cwd, rows, cols) {
            Ok(mut new_session) => {
                new_session.last_used = session.last_used;
                new_session.number = session.number;
                *session = new_session;
            }
            Err(e) => state.error = Some(e),
        }
        ctx.request_repaint();
        return;
    }
    if !input.is_empty() && !exited {
        // Typing goes back to the bottom, as in any terminal.
        lock(&session.parser).screen_mut().set_scrollback(0);
        session.selection = None;
        session.write(&input);
    }

    paint_grid(
        ui,
        session,
        grid_rect,
        cell_w,
        cell_h,
        &font,
        focused && !exited,
    );
}

fn paint_grid(
    ui: &Ui,
    session: &TerminalSession,
    grid_rect: Rect,
    cell_w: f32,
    cell_h: f32,
    font: &FontId,
    focused: bool,
) {
    let painter = ui.painter_at(grid_rect.expand(PADDING));
    let parser = lock(&session.parser);
    let screen = parser.screen();
    let (rows, cols) = screen.size();
    let (rows, cols) = (rows.get(), cols.get());
    let default_fg = text_primary();
    let default_bg = diff_code_bg();
    let selection = session.selection.map(ordered);
    let is_selected = |row: u16, col: u16| {
        selection.is_some_and(|(start, end)| (row, col) >= start && (row, col) <= end)
    };

    for row in 0..rows {
        let y = grid_rect.top() + row as f32 * cell_h;
        // Runs of plain ASCII in one style are drawn as one text; anything else cell by cell,
        // so a glyph from a fallback font cannot push the rest of the row out of its columns.
        let mut run = String::new();
        let mut run_start = 0u16;
        let mut run_color = default_fg;
        let mut run_underline = false;
        let flush = |run: &mut String, start: u16, color: Color32, underline: bool| {
            if run.trim().is_empty() {
                run.clear();
                return;
            }
            let pos = pos2(grid_rect.left() + start as f32 * cell_w, y);
            let galley = painter.layout_no_wrap(std::mem::take(run), font.clone(), color);
            let width = galley.size().x;
            painter.galley(pos, galley, color);
            if underline {
                painter.line_segment(
                    [
                        pos2(pos.x, y + cell_h - 1.5),
                        pos2(pos.x + width, y + cell_h - 1.5),
                    ],
                    Stroke::new(1.0, color),
                );
            }
        };
        for col in 0..cols {
            let Some(cell) = screen.cell(row, col) else {
                continue;
            };
            if cell.is_wide_continuation() {
                continue;
            }
            let width = if cell.is_wide() { 2.0 } else { 1.0 };
            let mut fg = resolve_color(cell.fgcolor(), default_fg, cell.bold());
            let mut bg = resolve_color(cell.bgcolor(), default_bg, false);
            if cell.inverse() {
                std::mem::swap(&mut fg, &mut bg);
            }
            if cell.dim() {
                fg = mix(fg, bg, 0.4);
            }
            if is_selected(row, col) {
                bg = bg_selected();
                fg = text_bright();
            }
            let x = grid_rect.left() + col as f32 * cell_w;
            if bg != default_bg {
                painter.rect_filled(
                    Rect::from_min_size(pos2(x, y), vec2(cell_w * width, cell_h)),
                    0.0,
                    bg,
                );
            }
            let text = cell.contents();
            let ascii = text.len() <= 1 && text.bytes().all(|b| b.is_ascii());
            if !ascii || fg != run_color || cell.underline() != run_underline {
                flush(&mut run, run_start, run_color, run_underline);
                run_start = col;
                run_color = fg;
                run_underline = cell.underline();
            }
            if ascii {
                if run.is_empty() {
                    run_start = col;
                }
                run.push_str(if text.is_empty() { " " } else { text });
            } else {
                painter.text(pos2(x, y), egui::Align2::LEFT_TOP, text, font.clone(), fg);
                run_start = col + 1;
            }
        }
        flush(&mut run, run_start, run_color, run_underline);
    }

    // The cursor: a block while the terminal has the keyboard, an outline otherwise.
    if screen.scrollback() == 0 && !screen.hide_cursor() {
        let (row, col) = screen.cursor_position();
        let cursor = Rect::from_min_size(
            pos2(
                grid_rect.left() + col as f32 * cell_w,
                grid_rect.top() + row as f32 * cell_h,
            ),
            vec2(cell_w, cell_h),
        );
        if focused {
            painter.rect_filled(cursor, 0.0, accent().linear_multiply(0.7));
            if let Some(cell) = screen.cell(row, col)
                && cell.has_contents()
            {
                painter.text(
                    cursor.min,
                    egui::Align2::LEFT_TOP,
                    cell.contents(),
                    font.clone(),
                    diff_code_bg(),
                );
            }
        } else {
            painter.rect_stroke(
                cursor,
                0.0,
                Stroke::new(1.0, text_muted()),
                egui::StrokeKind::Inside,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_send_what_xterm_sends() {
        let none = Modifiers::NONE;
        assert_eq!(key_bytes(Key::Enter, none, false), Some(b"\r".to_vec()));
        assert_eq!(
            key_bytes(Key::ArrowUp, none, false),
            Some(b"\x1b[A".to_vec())
        );
        assert_eq!(
            key_bytes(Key::ArrowUp, none, true),
            Some(b"\x1bOA".to_vec())
        );
        assert_eq!(key_bytes(Key::C, Modifiers::CTRL, false), Some(vec![0x03]));
        assert_eq!(key_bytes(Key::D, Modifiers::CTRL, false), Some(vec![0x04]));
        assert_eq!(
            key_bytes(Key::ArrowLeft, Modifiers::CTRL, false),
            Some(b"\x1b[1;5D".to_vec())
        );
        assert_eq!(
            key_bytes(Key::B, Modifiers::ALT, false),
            Some(b"\x1bb".to_vec())
        );
        assert_eq!(key_bytes(Key::A, none, false), None, "letters come as text");
    }

    #[test]
    fn cursor_position_queries_are_answered() {
        let mut parser =
            vt100::Parser::new_with_callbacks(grid_size(24), grid_size(80), 0, Replies::default());
        parser.process(b"ab\x1b[6n\x1b[c");
        assert_eq!(parser.callbacks().out, b"\x1b[1;3R\x1b[?62;22c");
    }

    fn five_lines_with_a_prompt() -> vt100::Parser<Replies> {
        let mut parser = vt100::Parser::new_with_callbacks(
            grid_size(5),
            grid_size(20),
            SCROLLBACK,
            Replies::default(),
        );
        parser.process(b"one\r\ntwo\r\nthree\r\nfour\r\n$ ");
        parser
    }

    fn screen_rows(parser: &vt100::Parser<Replies>) -> Vec<String> {
        parser
            .screen()
            .rows(0, 20)
            .map(|row| row.trim_end().to_string())
            .collect()
    }

    /// Every line, from the oldest in the scrollback to the last on screen.
    fn all_lines(parser: &mut vt100::Parser<Replies>) -> Vec<String> {
        parser.screen_mut().set_scrollback(SCROLLBACK);
        let back = parser.screen().scrollback();
        let mut lines = Vec::new();
        for offset in (1..=back).rev() {
            parser.screen_mut().set_scrollback(offset);
            lines.push(screen_rows(parser)[0].clone());
        }
        parser.screen_mut().set_scrollback(0);
        lines.extend(screen_rows(parser));
        lines
    }

    /// A shorter drawer keeps the prompt in view, as a terminal emulator does: the lines above
    /// it go to the scrollback. With a Unix pty they come back when the drawer grows again.
    #[test]
    fn a_shorter_terminal_keeps_the_prompt_and_scrolls_back_the_lines_above() {
        let mut parser = five_lines_with_a_prompt();
        resize_screen(&mut parser, 3, 20, false);
        assert_eq!(screen_rows(&parser), ["three", "four", "$"]);
        assert_eq!(parser.screen().cursor_position(), (2, 2));
        parser.screen_mut().set_scrollback(SCROLLBACK);
        assert_eq!(parser.screen().scrollback(), 2, "one and two");
        parser.screen_mut().set_scrollback(0);

        resize_screen(&mut parser, 5, 20, false);
        assert_eq!(screen_rows(&parser), ["one", "two", "three", "four", "$"]);
        assert_eq!(parser.screen().cursor_position(), (4, 2));
        assert_eq!(grid_size(0).get(), 1, "never zero");
    }

    /// The Windows ConPTY redraws the whole screen after a resize, its lines at the top. Grown
    /// back, the drawer leaves the lines in the scrollback, so the redraw covers none of them.
    #[test]
    fn a_terminal_grown_back_under_a_redrawing_console_loses_no_line() {
        let mut parser = five_lines_with_a_prompt();
        resize_screen(&mut parser, 3, 20, true);
        assert_eq!(screen_rows(&parser), ["three", "four", "$"]);

        resize_screen(&mut parser, 5, 20, true);
        assert_eq!(screen_rows(&parser), ["three", "four", "$", "", ""]);
        assert_eq!(parser.screen().cursor_position(), (2, 2), "on the prompt");
        // The console's redraw: home, clear, its three lines.
        parser.process(b"\x1b[H\x1b[2Jthree\r\nfour\r\n$ ");
        assert_eq!(
            all_lines(&mut parser),
            ["one", "two", "three", "four", "$", "", ""]
        );

        // Without it, the redraw covers the lines pulled back: they are lost.
        let mut pulled = five_lines_with_a_prompt();
        resize_screen(&mut pulled, 3, 20, false);
        resize_screen(&mut pulled, 5, 20, false);
        pulled.process(b"\x1b[H\x1b[2Jthree\r\nfour\r\n$ ");
        assert_eq!(all_lines(&mut pulled), ["three", "four", "$", "", ""]);
    }

    /// Full-screen programs draw on the alternate screen, which has no scrollback: nothing is
    /// pulled back, and the screen just grows below.
    #[test]
    fn the_alternate_screen_grows_below() {
        let mut parser = five_lines_with_a_prompt();
        parser.process(b"\x1b[?1049h\x1b[Hx");
        resize_screen(&mut parser, 3, 20, true);
        resize_screen(&mut parser, 5, 20, true);
        assert_eq!(screen_rows(&parser), ["x", "", "", "", ""]);
        assert_eq!(parser.screen().cursor_position(), (0, 1));
    }
}
