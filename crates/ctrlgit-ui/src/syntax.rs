//! Syntax highlighting for the diff, file and editor views: Sublime Text grammars (`syntect`)
//! with bat's extra ones (`two-face`, about 200 languages), read with a theme of our own whose
//! colours are token kinds, painted with VS Code's Dark+ or Light+ colours to suit the theme.
//!
//! Highlighting a long file takes a while, so documents are highlighted on one worker thread,
//! the most recently requested first, and drawn as plain text until their colours arrive; at
//! most a few documents are kept.

use crate::theme::*;
use egui::{Color32, Id};
use std::collections::HashMap;
use std::ops::Range;
use std::str::FromStr;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use syntect::highlighting::{
    Color, HighlightState, Highlighter, RangedHighlightIterator, ScopeSelectors, StyleModifier,
    Theme, ThemeItem, ThemeSettings,
};
use syntect::parsing::{ParseState, ScopeStack, SyntaxReference, SyntaxSet};

/// What a piece of code is, as far as its colour goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Token {
    Plain = 0,
    Comment,
    String,
    Number,
    Constant,
    Keyword,
    Control,
    Operator,
    Type,
    Function,
    Variable,
    Tag,
    Attribute,
    Heading,
}

impl Token {
    const ALL: [Token; 14] = [
        Token::Plain,
        Token::Comment,
        Token::String,
        Token::Number,
        Token::Constant,
        Token::Keyword,
        Token::Control,
        Token::Operator,
        Token::Type,
        Token::Function,
        Token::Variable,
        Token::Tag,
        Token::Attribute,
        Token::Heading,
    ];

    fn from_index(index: u8) -> Token {
        Token::ALL.get(index as usize).copied().unwrap_or(Token::Plain)
    }

    /// Its colour, VS Code's Dark+ or Light+ by the theme's background; `None` for plain text,
    /// which keeps the line's own colour.
    pub fn color(self) -> Option<Color32> {
        let light = theme_is_light();
        let rgb = |dark: u32, light_rgb: u32| {
            let c = if light { light_rgb } else { dark };
            Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
        };
        Some(match self {
            Token::Plain => return None,
            Token::Comment => rgb(0x6A9955, 0x008000),
            Token::String => rgb(0xCE9178, 0xA31515),
            Token::Number => rgb(0xB5CEA8, 0x098658),
            Token::Constant => rgb(0x4FC1FF, 0x0070C1),
            Token::Keyword => rgb(0x569CD6, 0x0000FF),
            Token::Control => rgb(0xC586C0, 0xAF00DB),
            Token::Operator => return None,
            Token::Type => rgb(0x4EC9B0, 0x267F99),
            Token::Function => rgb(0xDCDCAA, 0x795E26),
            Token::Variable => rgb(0x9CDCFE, 0x001080),
            Token::Tag => rgb(0x569CD6, 0x800000),
            Token::Attribute => rgb(0x9CDCFE, 0xE50000),
            Token::Heading => rgb(0x569CD6, 0x800000),
        })
    }
}

/// The grammars, loaded once (a few tens of milliseconds), on the first worker that needs them.
pub fn syntaxes() -> &'static SyntaxSet {
    static SET: OnceLock<SyntaxSet> = OnceLock::new();
    SET.get_or_init(two_face::syntax::extra_newlines)
}

/// A theme whose foreground colours are token kinds (`Token as u8` in red), so syntect's
/// scope matching sorts the code into kinds and the colours are chosen when painting.
fn kinds_theme() -> &'static Theme {
    static THEME: OnceLock<Theme> = OnceLock::new();
    THEME.get_or_init(|| {
        let kind = |token: Token| Color { r: token as u8, g: 0, b: 0, a: 255 };
        let rules: &[(&str, Token)] = &[
            ("comment, punctuation.definition.comment", Token::Comment),
            ("string, punctuation.definition.string, string.regexp, markup.inline.raw, markup.raw", Token::String),
            ("constant.character.escape", Token::Constant),
            ("constant.numeric", Token::Number),
            ("constant.language, constant.character, constant.other, support.constant, variable.other.constant, variable.other.enummember, markup.underline.link", Token::Constant),
            ("keyword, storage, storage.type, storage.modifier, variable.language, keyword.operator.new, keyword.operator.expression, keyword.operator.word, keyword.other.unit", Token::Keyword),
            ("keyword.control, keyword.other.import, keyword.other.use, meta.preprocessor, keyword.control.directive", Token::Control),
            ("keyword.operator, punctuation.separator, punctuation.terminator", Token::Operator),
            ("entity.name.type, entity.name.class, entity.name.struct, entity.name.enum, entity.name.union, entity.name.trait, entity.name.interface, entity.name.impl, entity.other.inherited-class, support.type, support.class, storage.type.primitive, storage.type.numeric, storage.type.built-in, entity.name.namespace, entity.name.module", Token::Type),
            ("entity.name.function, support.function, variable.function, meta.function-call.identifier, entity.name.macro, support.macro, meta.attribute, entity.name.function.decorator", Token::Function),
            ("variable.parameter, variable.other.readwrite, variable.other.member, variable.other.property, meta.definition.variable, support.variable, entity.name.variable", Token::Variable),
            ("entity.name.tag, punctuation.definition.tag", Token::Tag),
            ("entity.other.attribute-name, support.type.property-name, meta.object-literal.key", Token::Attribute),
            ("markup.heading, entity.name.section, markup.bold, markup.italic", Token::Heading),
        ];
        Theme {
            name: None,
            author: None,
            settings: ThemeSettings { foreground: Some(kind(Token::Plain)), ..ThemeSettings::default() },
            scopes: rules
                .iter()
                .filter_map(|(selectors, token)| {
                    Some(ThemeItem {
                        scope: ScopeSelectors::from_str(selectors).ok()?,
                        style: StyleModifier { foreground: Some(kind(*token)), background: None, font_style: None },
                    })
                })
                .collect(),
        }
    })
}

/// The grammar for a file: by its name (`Makefile`, `Dockerfile`), its extension, or a
/// `#!` line at its start.
pub fn syntax_for<'a>(set: &'a SyntaxSet, path: &str, first_line: &str) -> Option<&'a SyntaxReference> {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    set.find_syntax_by_extension(name)
        .or_else(|| {
            let ext = name.rsplit_once('.').map(|(_, ext)| ext)?;
            set.find_syntax_by_extension(ext)
                .or_else(|| set.find_syntax_by_extension(&ext.to_ascii_lowercase()))
        })
        .or_else(|| set.find_syntax_by_first_line(first_line))
        .filter(|syntax| syntax.name != "Plain Text")
}

/// Lines longer than this, in bytes, are not highlighted (minified files): drawn plain, as
/// VS Code stops tokenizing very long lines.
const MAX_LINE_BYTES: usize = 4_000;

/// Documents larger than this are not highlighted at all.
const MAX_DOCUMENT_BYTES: usize = 16 << 20;

/// The highlighted parts of one line: byte ranges of its raw text (tabs not expanded) and
/// their kinds. Plain text between them is left out.
pub type LineTokens = Box<[(u32, u32, Token)]>;

/// One line to highlight: where it is in the document's text, which stream it continues
/// (a diff's old and new side are two streams), and whether the grammar starts over at it
/// (the first line of a diff hunk: what came before it is not in the diff).
#[derive(Debug, Clone)]
pub struct SyntaxLine {
    pub range: Range<u32>,
    pub stream: u8,
    pub restart: bool,
    /// Its tokens are wanted; a line read only to carry the grammar's state on (a diff's
    /// context line on its old side) gives none.
    pub keep: bool,
}

/// The tokens of each line of `text` that `lines` keeps, in their order, highlighted with
/// `syntax`.
pub fn highlight_lines(text: &str, lines: &[SyntaxLine], syntax: &SyntaxReference) -> Vec<LineTokens> {
    highlight_lines_while(text, lines, syntax, || true).unwrap_or_default()
}

/// [`highlight_lines`], asking `wanted` every few hundred lines and giving up (`None`) when
/// nobody wants the colours any more.
fn highlight_lines_while(
    text: &str,
    lines: &[SyntaxLine],
    syntax: &SyntaxReference,
    wanted: impl Fn() -> bool,
) -> Option<Vec<LineTokens>> {
    let set = syntaxes();
    let highlighter = Highlighter::new(kinds_theme());
    let fresh = || (ParseState::new(syntax), HighlightState::new(&highlighter, ScopeStack::new()));
    let mut streams: HashMap<u8, (ParseState, HighlightState)> = HashMap::new();
    let mut out = Vec::with_capacity(lines.len());
    let mut buffer = String::new();
    for (index, line) in lines.iter().enumerate() {
        if index % 256 == 255 && !wanted() {
            return None;
        }
        let raw = text.get(line.range.start as usize..line.range.end as usize).unwrap_or("");
        let raw = raw.trim_end_matches(['\n', '\r']);
        if line.restart {
            streams.insert(line.stream, fresh());
        }
        let (parse, state) = streams.entry(line.stream).or_insert_with(fresh);
        if raw.len() > MAX_LINE_BYTES {
            if line.keep {
                out.push(Box::default());
            }
            continue;
        }
        buffer.clear();
        buffer.push_str(raw);
        buffer.push('\n');
        let Ok(ops) = parse.parse_line(&buffer, set) else {
            // A grammar the regex engine cannot run: the rest of the stream stays plain.
            *parse = ParseState::new(syntaxes().find_syntax_plain_text());
            if line.keep {
                out.push(Box::default());
            }
            continue;
        };
        if !line.keep {
            // Only the state matters; the highlight state follows the scopes.
            for _ in RangedHighlightIterator::new(state, &ops, &buffer, &highlighter) {}
            continue;
        }
        let mut tokens = Vec::new();
        for (style, _, range) in RangedHighlightIterator::new(state, &ops, &buffer, &highlighter) {
            let token = Token::from_index(style.foreground.r);
            let end = range.end.min(raw.len());
            if token != Token::Plain && range.start < end {
                match tokens.last_mut() {
                    Some((_, last_end, last)) if *last == token && *last_end == range.start as u32 => *last_end = end as u32,
                    _ => tokens.push((range.start as u32, end as u32, token)),
                }
            }
        }
        out.push(tokens.into_boxed_slice());
    }
    Some(out)
}

/// The highlighted lines of a document, or the reason there are none yet.
pub struct Highlights {
    source: Weak<str>,
    pub lines: Vec<LineTokens>,
}

#[cfg(test)]
impl Highlights {
    pub fn for_test(text: &str, lines: Vec<Vec<(u32, u32, Token)>>) -> Self {
        let source: Arc<str> = Arc::from(text);
        Highlights { source: Arc::downgrade(&source), lines: lines.into_iter().map(Vec::into_boxed_slice).collect() }
    }
}

enum Entry {
    /// Being highlighted from this text.
    Pending(Weak<str>),
    Ready(Arc<Highlights>),
    /// No grammar for the file, or too large: drawn plain.
    None(Weak<str>),
}

impl Entry {
    fn is_for(&self, text: &Arc<str>) -> bool {
        let source = match self {
            Entry::Pending(source) | Entry::None(source) => source,
            Entry::Ready(found) => &found.source,
        };
        std::ptr::addr_eq(source.as_ptr(), Arc::as_ptr(text))
    }
}

type Store = Arc<Mutex<Vec<(Id, Entry)>>>;

/// How many highlighted documents are kept, the least recently drawn dropped first.
const KEPT: usize = 12;

/// The highlighted lines of `text` (a file at `path`), shown in the view `id`; `None` until a
/// worker has highlighted them, or when the file has no grammar. `lines` lists the lines to
/// highlight, called once, when the work starts.
pub fn highlights(
    ctx: &egui::Context,
    id: Id,
    text: &Arc<str>,
    path: &str,
    lines: impl FnOnce() -> Vec<SyntaxLine>,
) -> Option<Arc<Highlights>> {
    let store: Store = ctx.data_mut(|d| d.get_temp_mut_or_default::<Store>(Id::unique("syntax_highlights")).clone());
    {
        let mut entries = store.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(at) = entries.iter().position(|(key, entry)| *key == id && entry.is_for(text)) {
            let entry = entries.remove(at);
            let found = match &entry.1 {
                Entry::Ready(found) => Some(found.clone()),
                _ => None,
            };
            entries.push(entry);
            return found;
        }
        entries.retain(|(key, _)| *key != id);
        if text.len() > MAX_DOCUMENT_BYTES {
            entries.push((id, Entry::None(Arc::downgrade(text))));
            return None;
        }
        entries.push((id, Entry::Pending(Arc::downgrade(text))));
        while entries.len() > KEPT {
            entries.remove(0);
        }
    }
    queue_job(Job { id, text: text.clone(), path: path.to_string(), lines: lines(), store, ctx: ctx.clone() });
    None
}

/// A document to highlight, and where its answer goes.
struct Job {
    id: Id,
    text: Arc<str>,
    path: String,
    lines: Vec<SyntaxLine>,
    store: Store,
    ctx: egui::Context,
}

/// Documents waiting for the worker, newest first (what was just scrolled into view); at most
/// `KEPT`, the oldest requests dropped (their views ask again if they are drawn again).
static QUEUE: Mutex<Vec<Job>> = Mutex::new(Vec::new());
static WAKE: std::sync::Condvar = std::sync::Condvar::new();

fn queue_job(job: Job) {
    static WORKER: OnceLock<bool> = OnceLock::new();
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    queue.push(job);
    if queue.len() > KEPT {
        let dropped = queue.remove(0);
        // Forget it, so that its view asks again.
        let mut entries = dropped.store.lock().unwrap_or_else(|e| e.into_inner());
        entries.retain(|(key, entry)| !(*key == dropped.id && entry.is_for(&dropped.text)));
    }
    drop(queue);
    WAKE.notify_one();
    WORKER.get_or_init(|| {
        let started = std::thread::Builder::new().name("ctrlgit-syntax".into()).spawn(|| {
            loop {
                let job = {
                    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
                    loop {
                        if let Some(job) = queue.pop() {
                            break job;
                        }
                        queue = WAKE.wait(queue).unwrap_or_else(|e| e.into_inner());
                    }
                };
                run_job(job);
            }
        });
        if started.is_err() {
            log::warn!("could not start the syntax highlighting thread");
        }
        true
    });
}

fn run_job(job: Job) {
    let Job { id, text, path, lines, store, ctx } = job;
    // Dropped meanwhile: another text in the view, pushed out of the store, the text no longer
    // held by anyone but this job, or the window gone (only this job holds the store).
    let wanted = || {
        Arc::strong_count(&text) > 1
            && Arc::strong_count(&store) > 1
            && store
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .any(|(key, entry)| *key == id && entry.is_for(&text))
    };
    if !wanted() {
        return;
    }
    let set = syntaxes();
    let first = lines
        .first()
        .and_then(|l| text.get(l.range.start as usize..l.range.end as usize))
        .unwrap_or("");
    let entry = match syntax_for(set, &path, first) {
        Some(syntax) => match highlight_lines_while(&text, &lines, syntax, wanted) {
            Some(lines) => Entry::Ready(Arc::new(Highlights { source: Arc::downgrade(&text), lines })),
            None => return,
        },
        None => Entry::None(Arc::downgrade(&text)),
    };
    let mut entries = store.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(slot) = entries.iter_mut().find(|(key, e)| *key == id && e.is_for(&text)) {
        slot.1 = entry;
        drop(entries);
        ctx.request_repaint();
    }
}

/// The lines of a plain document (a file): one stream from its first line.
pub fn document_lines(text: &str) -> Vec<SyntaxLine> {
    let mut lines = Vec::new();
    let mut start = 0;
    for (index, line) in text.split_inclusive('\n').enumerate() {
        let end = start + line.len();
        lines.push(SyntaxLine { range: start as u32..end as u32, stream: 0, restart: index == 0, keep: true });
        start = end;
    }
    lines
}

/// The highlighted parts of a line as byte ranges of its text with tabs expanded (as drawn),
/// with their colours.
pub fn colored_ranges(raw: &str, tokens: &[(u32, u32, Token)]) -> Vec<(Range<usize>, Color32)> {
    if tokens.is_empty() {
        return Vec::new();
    }
    let tab = editor_tab_size().max(1);
    // Expanded offset of each raw byte boundary, computed only when the line has tabs.
    let expanded = |at: usize| -> usize {
        if !raw.contains('\t') {
            return at;
        }
        let (mut column, mut bytes) = (0usize, 0usize);
        for c in raw[..at.min(raw.len())].chars() {
            if c == '\t' {
                let spaces = tab - column % tab;
                column += spaces;
                bytes += spaces;
            } else {
                column += 1;
                bytes += c.len_utf8();
            }
        }
        bytes
    };
    tokens
        .iter()
        .filter_map(|&(start, end, token)| {
            let (start, end) = (start as usize, end as usize);
            if !raw.is_char_boundary(start) || !raw.is_char_boundary(end.min(raw.len())) {
                return None;
            }
            Some((expanded(start)..expanded(end), token.color()?))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(path: &str, code: &str) -> Vec<(String, Token)> {
        let set = syntaxes();
        let syntax = syntax_for(set, path, code.lines().next().unwrap_or("")).expect("a grammar");
        let lines = document_lines(code);
        let tokens = highlight_lines(code, &lines, syntax);
        lines
            .iter()
            .zip(tokens)
            .flat_map(|(line, tokens)| {
                let text = &code[line.range.start as usize..line.range.end as usize];
                tokens.iter().map(|&(s, e, t)| (text[s as usize..e as usize].to_string(), t)).collect::<Vec<_>>()
            })
            .collect()
    }

    #[test]
    fn common_languages_are_recognised_and_coloured() {
        let rust = kinds("src/main.rs", "fn main() {\n    // greet\n    let s = \"hi\";\n    if s.len() > 1 { return; }\n}\n");
        assert!(rust.contains(&("fn".into(), Token::Keyword)), "{rust:?}");
        assert!(rust.iter().any(|(t, k)| t.contains("greet") && *k == Token::Comment), "{rust:?}");
        assert!(rust.iter().any(|(t, k)| t.contains("hi") && *k == Token::String), "{rust:?}");
        assert!(rust.contains(&("main".into(), Token::Function)), "{rust:?}");
        assert!(rust.contains(&("1".into(), Token::Number)), "{rust:?}");
        assert!(rust.contains(&("if".into(), Token::Control)), "{rust:?}");

        // From bat's extra grammars, beyond Sublime's defaults.
        let ts = kinds("app.ts", "const x: number = 1;\n");
        assert!(ts.contains(&("const".into(), Token::Keyword)), "{ts:?}");
        let toml = kinds("Cargo.toml", "[package]\nname = \"ctrlgit\"\n");
        assert!(toml.iter().any(|(t, k)| t.contains("ctrlgit") && *k == Token::String), "{toml:?}");
        for path in ["a.py", "a.go", "a.java", "a.c", "a.cpp", "a.cs", "a.js", "a.tsx", "a.kt", "a.swift", "a.rb", "a.php",
            "a.sh", "a.html", "a.css", "a.scss", "a.json", "a.yaml", "a.md", "a.sql", "a.lua", "a.zig", "a.dart", "Dockerfile", "Makefile", "CMakeLists.txt", "a.vue", "a.svelte"] {
            assert!(syntax_for(syntaxes(), path, "").is_some(), "no grammar for {path}");
        }
        assert!(syntax_for(syntaxes(), "script", "#!/usr/bin/env python3").is_some(), "found by its #! line");
        assert!(syntax_for(syntaxes(), "notes.unknownext", "hello").is_none());
    }

    #[test]
    #[ignore = "compiles every grammar, 18 s in a debug build: run with --ignored after updating two-face"]
    fn every_grammar_runs_with_the_pure_rust_regex_engine() {
        // A grammar fancy-regex cannot compile would fail on its first line and leave the file
        // plain; this lists any, rather than finding out in front of a user.
        let set = syntaxes();
        let mut broken = Vec::new();
        for syntax in set.syntaxes() {
            let mut state = ParseState::new(syntax);
            if state.parse_line("a = \"b\" // c 1 <d> {e}\n", set).is_err() {
                broken.push(syntax.name.clone());
            }
        }
        assert!(broken.len() <= 3, "grammars that fail: {broken:?}");
    }

    #[test]
    fn a_new_hunk_starts_the_grammar_over_and_streams_are_separate() {
        let text = "/* open comment\nstill comment\nlet x = 1;\n";
        let syntax = syntax_for(syntaxes(), "a.js", "").unwrap();
        let line = |range: Range<u32>, stream, restart| SyntaxLine { range, stream, restart, keep: true };
        // Line 2 continues the comment of line 1 on stream 0; on stream 1 it starts over.
        let tokens = highlight_lines(text, &[line(0..16, 0, true), line(16..30, 0, false), line(16..30, 1, true)], syntax);
        assert_eq!(tokens[1].first().map(|t| t.2), Some(Token::Comment));
        assert_ne!(tokens[2].first().map(|t| t.2), Some(Token::Comment));
    }

    #[test]
    fn ranges_follow_expanded_tabs() {
        let tab = editor_tab_size();
        let raw = "\tx\"s\"";
        let ranges = colored_ranges(raw, &[(2, 5, Token::String)]);
        assert_eq!(ranges[0].0, tab + 1..tab + 4, "the tab became {tab} spaces");
    }
}
