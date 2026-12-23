//! Syntax highlighting for the diff, file and editor views: Sublime Text grammars (`syntect`)
//! with bat's extra ones (`two-face`, about 200 languages), read with a theme of our own whose
//! colours are token kinds, painted with VS Code's Dark+ or Light+ colours to suit the theme.
//!
//! Highlighting a long file takes a while, so documents are highlighted by one worker thread,
//! the most recently requested first, helped by the other cores on a long one, and drawn as
//! plain text until their colours arrive, the first lines' early; at most a few documents are
//! kept.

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
        Token::ALL
            .get(index as usize)
            .copied()
            .unwrap_or(Token::Plain)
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
pub fn syntax_for<'a>(
    set: &'a SyntaxSet,
    path: &str,
    first_line: &str,
) -> Option<&'a SyntaxReference> {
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
/// editors usually stop tokenizing very long lines.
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
pub fn highlight_lines(
    text: &str,
    lines: &[SyntaxLine],
    syntax: &SyntaxReference,
) -> Vec<LineTokens> {
    highlight_lines_on(text, lines, syntax, 1)
}

/// [`highlight_lines`] on up to `threads` threads: the same tokens.
pub fn highlight_lines_on(
    text: &str,
    lines: &[SyntaxLine],
    syntax: &SyntaxReference,
    threads: usize,
) -> Vec<LineTokens> {
    highlight_lines_showing(text, lines, syntax, threads, &mut |_| {})
}

/// [`highlight_lines_on`], handing the first lines' colours to `publish` while the rest is
/// being found, as the app does when that takes long.
pub fn highlight_lines_showing(
    text: &str,
    lines: &[SyntaxLine],
    syntax: &SyntaxReference,
    threads: usize,
    publish: &mut dyn FnMut(&[LineTokens]),
) -> Vec<LineTokens> {
    highlight_in_parts(text, lines, syntax, threads, CUTTING, &|| true, publish).unwrap_or_default()
}

/// How many threads highlight one document: the cores but one, left to the window, up to 8.
pub fn highlight_threads() -> usize {
    std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .saturating_sub(1)
        .clamp(1, 8)
}

/// The grammar's state of one stream.
type State = (ParseState, HighlightState);

/// The grammar's state of each stream, where a run of lines left it.
type Streams = HashMap<u8, State>;

/// How a document is cut into parts, and when other threads help reading them.
#[derive(Debug, Clone, Copy)]
struct Cutting {
    /// Parts have at least this many lines.
    min_lines: usize,
    /// The other threads start reading parts this long after the document's first line: one
    /// highlighted sooner never takes the cores the window and the next diff's reading need.
    helpers_after: std::time::Duration,
}

const CUTTING: Cutting = Cutting {
    min_lines: 100,
    helpers_after: std::time::Duration::from_millis(25),
};

/// Documents shorter than this many parts (1 000 lines) are highlighted on one thread: it
/// takes a few tens of milliseconds, and the other cores stay free for the window and for
/// reading the next diff.
const MIN_PARTS_FOR_HELPERS: usize = 10;

/// Even on one thread, a long document is cut into this many parts, for the first ones'
/// colours to be shown early.
const MIN_PARTS: usize = 16;

/// When the first lines' colours are shown while the rest is being found, and how often
/// after that: a document highlighted faster shows all its colours at once.
const FIRST_PUBLISH: std::time::Duration = std::time::Duration::from_millis(40);
const PUBLISH_EVERY: std::time::Duration = std::time::Duration::from_millis(150);

/// How many parts per thread at most: the threads take them as they get free, so a slower
/// core (an efficiency core, a busy one) holds up the others for one short part at most.
const PARTS_PER_THREAD: usize = 4;

/// After this many parts in a row whose guess was wrong for more than half of them, the rest
/// of the document is read on one thread.
const GIVE_UP_AFTER_LOST: usize = 3;

/// How often a part read from a guess keeps its state, for the part's real reading to stop
/// at once it reaches the same state.
const CHECKPOINT_LINES: usize = 16;

/// [`highlight_lines`], asking `wanted` every few hundred lines and giving up (`None`) when
/// nobody wants the colours any more.
///
/// A long document is cut into parts highlighted on several threads, every part after the
/// first from a guess of the grammar's state: its top level, as after a blank first line. In
/// order, each part is then read again from the state the part before really ended in, until
/// that state is one the guessed reading also went through at the same line (at once, when the
/// guess was right): from there on both readings are the same. So the colours are always those
/// of one thread reading the whole document.
///
/// The first lines' colours are handed to `publish` as they are found, every so often, when
/// the whole takes long enough for it to matter.
fn highlight_lines_while(
    text: &str,
    lines: &[SyntaxLine],
    syntax: &SyntaxReference,
    wanted: impl Fn() -> bool + Sync,
    publish: &mut dyn FnMut(&[LineTokens]),
) -> Option<Vec<LineTokens>> {
    highlight_in_parts(
        text,
        lines,
        syntax,
        highlight_threads(),
        CUTTING,
        &wanted,
        publish,
    )
}

fn highlight_in_parts(
    text: &str,
    lines: &[SyntaxLine],
    syntax: &SyntaxReference,
    threads: usize,
    cutting: Cutting,
    wanted: &(impl Fn() -> bool + Sync),
    publish: &mut dyn FnMut(&[LineTokens]),
) -> Option<Vec<LineTokens>> {
    let min_lines = cutting.min_lines.max(1);
    let highlighter = Highlighter::new(kinds_theme());
    let fresh: State = (
        ParseState::new(syntax),
        HighlightState::new(&highlighter, ScopeStack::new()),
    );
    let parts = (lines.len() / min_lines).clamp(1, (threads * PARTS_PER_THREAD).max(MIN_PARTS));
    let long = lines.len() >= min_lines * MIN_PARTS_FOR_HELPERS;
    let guess = if threads > 1 && parts > 1 && long {
        top_level_state(syntax, &highlighter)
    } else {
        None
    };
    let helpers = if guess.is_some() {
        threads.min(parts) - 1
    } else {
        0
    };
    let guess = guess.unwrap_or_else(|| fresh.clone());
    let cuts = split_points(text, lines, parts);
    let ranges: Vec<Range<usize>> = cuts.windows(2).map(|w| w[0]..w[1]).collect();
    // What a part's first line starts with: its indentation and first word.
    let opening = |part: usize| {
        let line = &lines[ranges[part].start];
        let raw = text
            .get(line.range.start as usize..line.range.end as usize)
            .unwrap_or("");
        let code = raw.trim_start_matches([' ', '\t']);
        let word = code
            .find(|c: char| c.is_whitespace() || c == '(')
            .unwrap_or(code.len());
        &raw[..raw.len() - code.len() + word]
    };
    let shared = Mutex::new(Parts {
        slots: (0..ranges.len())
            .map(|part| if part == 0 { Slot::Real } else { Slot::Waiting })
            .collect(),
        rounds: vec![0; ranges.len()],
        learned: Vec::new(),
        no_more_guesses: false,
        chain: 0,
    });
    let changed = std::sync::Condvar::new();
    let lock = || shared.lock().unwrap_or_else(|e| e.into_inner());
    // The other threads read the parts after the first from a guess, the earliest waiting one
    // ahead of this thread each time one gets free (so faster cores read more).
    let guessing = || {
        {
            let parts = lock();
            let wait = changed
                .wait_timeout_while(parts, cutting.helpers_after, |parts| !parts.no_more_guesses);
            drop(wait.unwrap_or_else(|e| e.into_inner()));
        }
        loop {
            if !wanted() {
                break;
            }
            let (part, round, start) = {
                let mut parts = lock();
                // Not the part this thread reads next: it would wait for it rather than read it.
                let ahead = parts.chain + 2;
                let next = parts
                    .slots
                    .iter()
                    .skip(ahead)
                    .position(|slot| matches!(slot, Slot::Waiting))
                    .map(|i| ahead + i);
                let Some(part) = next.filter(|_| !parts.no_more_guesses) else {
                    break;
                };
                parts.slots[part] = Slot::Reading;
                (part, parts.rounds[part], parts.learned_start(opening(part)))
            };
            // Given up when the part is to be read again from a better guess.
            let current = || wanted() && lock().rounds[part] == round;
            let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                highlight_run(
                    text,
                    &lines[ranges[part].clone()],
                    syntax,
                    start,
                    &guess,
                    Some(Vec::new()),
                    &current,
                )
            }))
            .ok()
            .flatten();
            let mut parts = lock();
            if parts.rounds[part] == round && matches!(parts.slots[part], Slot::Reading) {
                parts.slots[part] = Slot::Read(run);
                changed.notify_all();
            }
        }
    };
    let started = std::time::Instant::now();
    let mut next_publish = FIRST_PUBLISH;
    std::thread::scope(|scope| {
        for _ in 0..helpers {
            scope.spawn(guessing);
        }
        let mut read = || {
            // This thread reads the document for real, in order: a part read from a guess is
            // checked and, as far as the guess was wrong, read again; a part nobody took yet is
            // read here. However wrong the guesses, the document is read about as fast as on one
            // thread.
            let first = highlight_run(
                text,
                &lines[ranges[0].clone()],
                syntax,
                Streams::new(),
                &fresh,
                None,
                wanted,
            )?;
            let mut out = first.tokens;
            out.reserve(lines.len().saturating_sub(out.len()));
            let mut streams = first.streams;
            if ranges.len() > 1 && started.elapsed() >= next_publish {
                publish(&out);
                next_publish = started.elapsed() + PUBLISH_EVERY;
            }
            let mut lost = 0;
            for (part, range) in ranges.iter().enumerate().skip(1) {
                let part_lines = &lines[range.clone()];
                let guessed = {
                    let mut parts = lock();
                    parts.chain = part;
                    loop {
                        match std::mem::replace(&mut parts.slots[part], Slot::Real) {
                            Slot::Waiting => break None,
                            Slot::Read(run) => break Some(run),
                            reading => {
                                parts.slots[part] = reading;
                                parts = changed.wait(parts).unwrap_or_else(|e| e.into_inner());
                            }
                        }
                    }
                };
                let Some(guessed) = guessed else {
                    let run =
                        highlight_run(text, part_lines, syntax, streams, &fresh, None, wanted)?;
                    out.extend(run.tokens);
                    streams = run.streams;
                    if part + 1 < ranges.len() && started.elapsed() >= next_publish {
                        publish(&out);
                        next_publish = started.elapsed() + PUBLISH_EVERY;
                    }
                    continue;
                };
                let guessed = guessed?;
                let first = guessed.checkpoints.first();
                if !first.is_some_and(|start| {
                    same_state(part_lines, 0, &streams, &fresh, &start.streams, &guess)
                }) {
                    // Parts whose first line starts like this one's likely start in the same
                    // state: those read from another guess are read again from this one.
                    let mut parts = lock();
                    parts.learned.retain(|(at, _)| *at != opening(part));
                    parts.learned.push((opening(part), streams.clone()));
                    for later in part + 1..ranges.len() {
                        let start = parts.learned_start(opening(later));
                        if matches!(parts.slots[later], Slot::Reading | Slot::Read(_))
                            && start == streams
                        {
                            parts.rounds[later] += 1;
                            parts.slots[later] = Slot::Waiting;
                        }
                    }
                }
                let (run, same_from) = reread(
                    text, part_lines, syntax, streams, &fresh, guessed, &guess, wanted,
                )?;
                if same_from.is_some_and(|line| line * 2 <= part_lines.len()) {
                    lost = 0;
                } else {
                    lost += 1;
                }
                if lost == GIVE_UP_AFTER_LOST {
                    // The guesses don't fit this document: read the rest here alone, at the speed
                    // of one thread, rather than share the cores with guesses.
                    let mut parts = lock();
                    parts.no_more_guesses = true;
                    for later in part + 1..ranges.len() {
                        if matches!(parts.slots[later], Slot::Reading) {
                            parts.rounds[later] += 1;
                            parts.slots[later] = Slot::Waiting;
                        }
                    }
                }
                out.extend(run.tokens);
                streams = run.streams;
                if part + 1 < ranges.len() && started.elapsed() >= next_publish {
                    publish(&out);
                    next_publish = started.elapsed() + PUBLISH_EVERY;
                }
            }
            Some(out)
        };
        let read = read();
        // The helpers waiting to start, or about to take a part, stop.
        lock().no_more_guesses = true;
        changed.notify_all();
        read
    })
}

/// The parts of a document being highlighted on several threads: where each is, how many
/// times each was given back to be read again, and the states the parts whose guess was wrong
/// really started in, by how their first line starts (its indentation and first word).
struct Parts<'a> {
    slots: Vec<Slot>,
    rounds: Vec<u32>,
    learned: Vec<(&'a str, Streams)>,
    /// No more parts are read from a guess: the guesses were wrong too many times in a row,
    /// or the document is read.
    no_more_guesses: bool,
    /// The part this thread reads for real.
    chain: usize,
}

impl Parts<'_> {
    /// What to read a part whose first line starts with `opening` from: the state learned for
    /// lines that start the same, else for lines as indented, else nothing (the guess).
    fn learned_start(&self, opening: &str) -> Streams {
        let indent = |opening: &str| opening.len() - opening.trim_start_matches([' ', '\t']).len();
        let same = self.learned.iter().rev().find(|(at, _)| *at == opening);
        let as_indented = || {
            self.learned
                .iter()
                .rev()
                .find(|(at, _)| at[..indent(at)] == opening[..indent(opening)])
        };
        same.or_else(as_indented)
            .map(|(_, start)| start.clone())
            .unwrap_or_default()
    }
}

enum Slot {
    /// To be read from a guess.
    Waiting,
    Reading,
    /// Read from a guess (`None`: given up).
    Read(Option<Run>),
    /// Read for real.
    Real,
}

/// The grammar's state at its top level: after a blank first line.
fn top_level_state(syntax: &SyntaxReference, highlighter: &Highlighter) -> Option<State> {
    let mut parse = ParseState::new(syntax);
    let mut state = HighlightState::new(highlighter, ScopeStack::new());
    let ops = parse.parse_line("\n", syntaxes()).ok()?;
    for _ in RangedHighlightIterator::new(&mut state, &ops, "\n", highlighter) {}
    Some((parse, state))
}

/// Where to cut `lines` into `parts` of about as many bytes: the line index each part starts
/// at, and `lines.len()` last. Each cut moves, by at most half a part, to a line the grammar
/// likely reads from the same state as others: a diff hunk's first line (the grammar starts
/// over there), else the least indented line that starts with a word, an attribute or a
/// heading (a declaration, not the middle of a comment or an expression), the nearest of them.
fn split_points(text: &str, lines: &[SyntaxLine], parts: usize) -> Vec<usize> {
    let bytes = |line: &SyntaxLine| line.range.end.saturating_sub(line.range.start) as usize + 1;
    let total: usize = lines.iter().map(bytes).sum();
    let rank = |index: usize| {
        let line = &lines[index];
        let raw = text
            .get(line.range.start as usize..line.range.end as usize)
            .unwrap_or("");
        let code = raw.trim_start_matches([' ', '\t']);
        let word = code.starts_with(|c: char| c.is_alphabetic() || c == '#' || c == '@');
        (!line.restart, !word, raw.len() - code.len())
    };
    let reach = lines.len() / parts / 2;
    let mut cuts = vec![0];
    let (mut seen, mut index) = (0, 0);
    for part in 1..parts {
        let target = total * part / parts;
        while index < lines.len() && seen < target {
            seen += bytes(&lines[index]);
            index += 1;
        }
        let near = index.saturating_sub(reach).max(1)..(index + reach + 1).min(lines.len());
        let cut = near
            .min_by_key(|&i| (rank(i), i.abs_diff(index)))
            .unwrap_or(lines.len());
        if cut > cuts[cuts.len() - 1] && cut < lines.len() {
            cuts.push(cut);
        }
    }
    cuts.push(lines.len());
    cuts
}

/// Where a reading was before a line of its part: the tokens it had kept by then, and the
/// state of the streams it had read.
struct Checkpoint {
    line: usize,
    kept: usize,
    streams: Streams,
}

/// What a run of lines gave: the tokens of the lines it keeps, the state it left each stream it
/// read in, the last line it read of each, and the checkpoints it kept, if asked.
struct Run {
    tokens: Vec<LineTokens>,
    streams: Streams,
    last_read: HashMap<u8, usize>,
    checkpoints: Vec<Checkpoint>,
}

/// Whether reading `lines` from `from` on with the states `real` (a stream not there starting
/// from `real_initial`) is the same as with `guessed` (from `guessed_initial`): every stream
/// read again without starting over first is in the same state.
fn same_state(
    lines: &[SyntaxLine],
    from: usize,
    real: &Streams,
    real_initial: &State,
    guessed: &Streams,
    guessed_initial: &State,
) -> bool {
    let matters = |stream: u8| {
        lines[from..]
            .iter()
            .find(|line| line.stream == stream)
            .is_some_and(|line| !line.restart)
    };
    real.keys().chain(guessed.keys()).all(|&stream| {
        !matters(stream)
            || real.get(&stream).unwrap_or(real_initial)
                == guessed.get(&stream).unwrap_or(guessed_initial)
    })
}

/// Reads a part again from the `streams` the part before ended in, until it is where the
/// reading from the guess was at one of its checkpoints, then takes the rest from that one;
/// and the line it did so at.
#[allow(clippy::too_many_arguments)]
fn reread(
    text: &str,
    lines: &[SyntaxLine],
    syntax: &SyntaxReference,
    streams: Streams,
    fresh: &State,
    guessed: Run,
    guess: &State,
    wanted: &(impl Fn() -> bool + Sync),
) -> Option<(Run, Option<usize>)> {
    let mut checkpoints = guessed.checkpoints.iter().peekable();
    let mut converged = None;
    let run = highlight_run_until(
        text,
        lines,
        syntax,
        streams,
        fresh,
        None,
        wanted,
        &mut |line, real| {
            while checkpoints.next_if(|c| c.line < line).is_some() {}
            let checkpoint = checkpoints.peek().filter(|c| c.line == line)?;
            same_state(lines, line, real, fresh, &checkpoint.streams, guess)
                .then(|| converged = Some((checkpoint.line, checkpoint.kept)))
        },
    )?;
    let Some((line, kept)) = converged else {
        return Some((run, None));
    };
    let mut tokens = run.tokens;
    let mut streams = run.streams;
    let Run {
        tokens: rest,
        streams: ended,
        last_read,
        ..
    } = guessed;
    tokens.extend(rest.into_iter().skip(kept));
    for (stream, state) in ended {
        if last_read.get(&stream).is_some_and(|&last| last >= line) {
            streams.insert(stream, state);
        }
    }
    Some((
        Run {
            tokens,
            streams,
            last_read: HashMap::new(),
            checkpoints: Vec::new(),
        },
        Some(line),
    ))
}

/// Highlights `lines` from the states in `streams`; a stream not there, read without starting
/// over, starts from `initial`. With `checkpoints`, it keeps one every few lines.
fn highlight_run(
    text: &str,
    lines: &[SyntaxLine],
    syntax: &SyntaxReference,
    streams: Streams,
    initial: &State,
    checkpoints: Option<Vec<Checkpoint>>,
    wanted: &(impl Fn() -> bool + Sync),
) -> Option<Run> {
    highlight_run_until(
        text,
        lines,
        syntax,
        streams,
        initial,
        checkpoints,
        wanted,
        &mut |_, _| None,
    )
}

/// [`highlight_run`], stopping before the first line `stop` answers `Some` for, given the
/// state of the streams then.
#[allow(clippy::too_many_arguments)]
fn highlight_run_until(
    text: &str,
    lines: &[SyntaxLine],
    syntax: &SyntaxReference,
    mut streams: Streams,
    initial: &State,
    mut checkpoints: Option<Vec<Checkpoint>>,
    wanted: &(impl Fn() -> bool + Sync),
    stop: &mut dyn FnMut(usize, &Streams) -> Option<()>,
) -> Option<Run> {
    let set = syntaxes();
    let highlighter = Highlighter::new(kinds_theme());
    let fresh = || {
        (
            ParseState::new(syntax),
            HighlightState::new(&highlighter, ScopeStack::new()),
        )
    };
    let mut last_read = HashMap::new();
    let mut out = Vec::with_capacity(lines.len());
    let mut buffer = String::new();
    for (index, line) in lines.iter().enumerate() {
        if index % 256 == 255 && !wanted() {
            return None;
        }
        if stop(index, &streams).is_some() {
            break;
        }
        if index % CHECKPOINT_LINES == 0
            && let Some(checkpoints) = &mut checkpoints
        {
            checkpoints.push(Checkpoint {
                line: index,
                kept: out.len(),
                streams: streams.clone(),
            });
        }
        last_read.insert(line.stream, index);
        let raw = text
            .get(line.range.start as usize..line.range.end as usize)
            .unwrap_or("");
        let raw = raw.trim_end_matches(['\n', '\r']);
        if line.restart {
            streams.insert(line.stream, fresh());
        }
        let (parse, state) = streams
            .entry(line.stream)
            .or_insert_with(|| initial.clone());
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
                    Some((_, last_end, last))
                        if *last == token && *last_end == range.start as u32 =>
                    {
                        *last_end = end as u32
                    }
                    _ => tokens.push((range.start as u32, end as u32, token)),
                }
            }
        }
        out.push(tokens.into_boxed_slice());
    }
    Some(Run {
        tokens: out,
        streams,
        last_read,
        checkpoints: checkpoints.unwrap_or_default(),
    })
}

/// The highlighted lines of a document, or the reason there are none yet.
pub struct Highlights {
    source: Weak<str>,
    /// The lines highlighted so far: the first ones, all when `complete`.
    pub lines: Vec<LineTokens>,
    pub complete: bool,
}

#[cfg(test)]
impl Highlights {
    pub fn for_test(text: &str, lines: Vec<Vec<(u32, u32, Token)>>) -> Self {
        let source: Arc<str> = Arc::from(text);
        Highlights {
            source: Arc::downgrade(&source),
            lines: lines.into_iter().map(Vec::into_boxed_slice).collect(),
            complete: true,
        }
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
    let store: Store = ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Store>(Id::unique("syntax_highlights"))
            .clone()
    });
    {
        let mut entries = store.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(at) = entries
            .iter()
            .position(|(key, entry)| *key == id && entry.is_for(text))
        {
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
    queue_job(Job {
        id,
        text: text.clone(),
        path: path.to_string(),
        lines: lines(),
        store,
        ctx: ctx.clone(),
    });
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
        let started = std::thread::Builder::new()
            .name("ctrlgit-syntax".into())
            .spawn(|| {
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
    let Job {
        id,
        text,
        path,
        lines,
        store,
        ctx,
    } = job;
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
    let show = |entry: Entry| {
        let mut entries = store.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(slot) = entries
            .iter_mut()
            .find(|(key, e)| *key == id && e.is_for(&text))
        {
            slot.1 = entry;
            drop(entries);
            ctx.request_repaint();
        }
    };
    let ready = |lines: Vec<LineTokens>, complete: bool| {
        Entry::Ready(Arc::new(Highlights {
            source: Arc::downgrade(&text),
            lines,
            complete,
        }))
    };
    let entry = match syntax_for(set, &path, first) {
        Some(syntax) => match highlight_lines_while(&text, &lines, syntax, wanted, &mut |first| {
            show(ready(first.to_vec(), false))
        }) {
            Some(lines) => ready(lines, true),
            None => return,
        },
        None => Entry::None(Arc::downgrade(&text)),
    };
    show(entry);
}

/// The lines of a plain document (a file): one stream from its first line.
pub fn document_lines(text: &str) -> Vec<SyntaxLine> {
    let mut lines = Vec::new();
    let mut start = 0;
    for (index, line) in text.split_inclusive('\n').enumerate() {
        let end = start + line.len();
        lines.push(SyntaxLine {
            range: start as u32..end as u32,
            stream: 0,
            restart: index == 0,
            keep: true,
        });
        start = end;
    }
    lines
}

/// One line in its syntax colours: `tokens` are byte ranges of `text` (as [`highlights`] gives
/// them for the line), drawn in their kind's colour at `strength` (1 in full, less to dim them
/// with a dimmed line), the rest in `color`.
pub fn line_job(
    text: &str,
    tokens: &[(u32, u32, Token)],
    font: egui::FontId,
    color: Color32,
    strength: f32,
) -> egui::text::LayoutJob {
    let format = |color| egui::TextFormat::simple(font.clone(), color);
    let mut job = egui::text::LayoutJob::default();
    let mut at = 0;
    for &(from, to, token) in tokens {
        let (from, to) = (from as usize, (to as usize).min(text.len()));
        let Some(token_color) = token.color() else {
            continue;
        };
        if from < at || from >= to || !text.is_char_boundary(from) || !text.is_char_boundary(to) {
            continue;
        }
        job.append(&text[at..from], 0.0, format(color));
        job.append(
            &text[from..to],
            0.0,
            format(token_color.gamma_multiply(strength)),
        );
        at = to;
    }
    job.append(&text[at..], 0.0, format(color));
    job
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
    use std::time::Duration;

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
                tokens
                    .iter()
                    .map(|&(s, e, t)| (text[s as usize..e as usize].to_string(), t))
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    #[test]
    fn common_languages_are_recognised_and_coloured() {
        let rust = kinds(
            "src/main.rs",
            "fn main() {\n    // greet\n    let s = \"hi\";\n    if s.len() > 1 { return; }\n}\n",
        );
        assert!(rust.contains(&("fn".into(), Token::Keyword)), "{rust:?}");
        assert!(
            rust.iter()
                .any(|(t, k)| t.contains("greet") && *k == Token::Comment),
            "{rust:?}"
        );
        assert!(
            rust.iter()
                .any(|(t, k)| t.contains("hi") && *k == Token::String),
            "{rust:?}"
        );
        assert!(rust.contains(&("main".into(), Token::Function)), "{rust:?}");
        assert!(rust.contains(&("1".into(), Token::Number)), "{rust:?}");
        assert!(rust.contains(&("if".into(), Token::Control)), "{rust:?}");

        // From bat's extra grammars, beyond Sublime's defaults.
        let ts = kinds("app.ts", "const x: number = 1;\n");
        assert!(ts.contains(&("const".into(), Token::Keyword)), "{ts:?}");
        let toml = kinds("Cargo.toml", "[package]\nname = \"ctrlgit\"\n");
        assert!(
            toml.iter()
                .any(|(t, k)| t.contains("ctrlgit") && *k == Token::String),
            "{toml:?}"
        );
        for path in [
            "a.py",
            "a.go",
            "a.java",
            "a.c",
            "a.cpp",
            "a.cs",
            "a.js",
            "a.tsx",
            "a.kt",
            "a.swift",
            "a.rb",
            "a.php",
            "a.sh",
            "a.html",
            "a.css",
            "a.scss",
            "a.json",
            "a.yaml",
            "a.md",
            "a.sql",
            "a.lua",
            "a.zig",
            "a.dart",
            "Dockerfile",
            "Makefile",
            "CMakeLists.txt",
            "a.vue",
            "a.svelte",
        ] {
            assert!(
                syntax_for(syntaxes(), path, "").is_some(),
                "no grammar for {path}"
            );
        }
        assert!(
            syntax_for(syntaxes(), "script", "#!/usr/bin/env python3").is_some(),
            "found by its #! line"
        );
        assert!(syntax_for(syntaxes(), "notes.unknownext", "hello").is_none());
    }

    /// A line of JavaScript with a comment after an expression (`a /* x */`) kept the grammar
    /// matching at one place for ever (bat 0.26, in two-face 0.5.2): the one worker thread never
    /// came back, so no file was coloured any more until a restart.
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn diff_syntax_highlighting__a_comment_after_an_expression_does_not_stop_the_colours() {
        let (done, answer) = std::sync::mpsc::channel();
        // On a thread of its own: were it to come back, the test fails instead of hanging.
        std::thread::spawn(move || {
            for (path, code) in [
                ("a.js", "a /* one */\nlet b = 2;\n"),
                ("a.js", "x = a /* one\n two */ + 1;\nlet b = 2;\n"),
                ("a.html", "<script>\na /* one */\nlet b = 2;\n</script>\n"),
                ("a.svelte", "{a /* one */}\n<script>let b = 2;</script>\n"),
            ] {
                let _ = done.send((path, kinds(path, code)));
            }
        });
        for _ in 0..4 {
            let (path, found) = answer
                .recv_timeout(Duration::from_secs(60))
                .expect("the grammar comes back");
            assert!(
                found
                    .iter()
                    .any(|(text, kind)| text.contains("one") && *kind == Token::Comment),
                "{path}: {found:?}"
            );
            assert!(
                found.contains(&("let".into(), Token::Keyword)),
                "{path}: {found:?}"
            );
        }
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
        let line = |range: Range<u32>, stream, restart| SyntaxLine {
            range,
            stream,
            restart,
            keep: true,
        };
        // Line 2 continues the comment of line 1 on stream 0; on stream 1 it starts over.
        let tokens = highlight_lines(
            text,
            &[
                line(0..16, 0, true),
                line(16..30, 0, false),
                line(16..30, 1, true),
            ],
            syntax,
        );
        assert_eq!(tokens[1].first().map(|t| t.2), Some(Token::Comment));
        assert_ne!(tokens[2].first().map(|t| t.2), Some(Token::Comment));
    }

    /// The tokens of one thread reading every line in order, without parts.
    fn one_reading(text: &str, lines: &[SyntaxLine], syntax: &SyntaxReference) -> Vec<LineTokens> {
        let highlighter = Highlighter::new(kinds_theme());
        let fresh = (
            ParseState::new(syntax),
            HighlightState::new(&highlighter, ScopeStack::new()),
        );
        highlight_run(text, lines, syntax, Streams::new(), &fresh, None, &|| true)
            .unwrap()
            .tokens
    }

    #[test]
    fn highlighting_in_parts_on_several_threads_gives_the_colours_of_one_reading() {
        // Documents where guessing the state a part starts in goes wrong: a block comment, a
        // raw string and a module across the cuts, a class around every method, a code
        // block in Markdown.
        let mut rust = String::from("/* a comment\nfn not_code() {}\n*/\n");
        for i in 0..40 {
            rust += &format!(
                "fn top{i}(x: u32) -> u32 {{\n    let s = \"str {i}\";\n    x + {i}\n}}\n"
            );
        }
        rust += "const RAW: &str = r#\"\nfn inside_a_string() {}\n#[not_an_attribute]\n\"#;\nmod tests {\n";
        for i in 0..40 {
            rust +=
                &format!("    #[test]\n    fn t{i}() {{\n        assert_eq!(1, {i});\n    }}\n");
        }
        rust += "}\n";
        let mut java = String::from("package a;\n\npublic class Big {\n");
        for i in 0..60 {
            java += &format!(
                "    /** Doc {i}. */\n    @Override\n    public int m{i}(String s) {{\n        return s.length() + {i}; // c\n    }}\n\n"
            );
        }
        java += "}\n";
        let mut markdown = String::from("# Title\n\n");
        for i in 0..40 {
            markdown += &format!(
                "Some *text* {i}.\n\n```rust\nfn f{i}() {{}}\n# not a heading\n```\n\n## Part {i}\n"
            );
        }
        for (path, text) in [("a.rs", &rust), ("A.java", &java), ("a.md", &markdown)] {
            let syntax = syntax_for(syntaxes(), path, "").unwrap();
            let lines = document_lines(text);
            let expected = one_reading(text, &lines, syntax);
            for (threads, min_lines) in [(1, 4), (2, 3), (4, 5), (8, 2), (3, 50)] {
                let found = highlight_in_parts(
                    text,
                    &lines,
                    syntax,
                    threads,
                    Cutting {
                        min_lines,
                        helpers_after: Duration::ZERO,
                    },
                    &|| true,
                    &mut |_| {},
                );
                assert!(
                    found.as_ref() == Some(&expected),
                    "{path} on {threads} threads, parts of {min_lines}+ lines"
                );
            }
        }

        // A diff's two streams, starting over at every hunk, the old side's context lines read
        // and not kept.
        let syntax = syntax_for(syntaxes(), "a.js", "").unwrap();
        let mut text = String::new();
        let mut lines = Vec::new();
        for hunk in 0..30 {
            for (index, (line, stream, keep)) in [
                ("/* open\n", 0, true),
                ("still open */ let a = 1;\n", 1, true),
                ("const s = `x\n", 0, false),
                ("y`;\n", 1, true),
            ]
            .into_iter()
            .enumerate()
            {
                let start = text.len() as u32;
                text += line;
                lines.push(SyntaxLine {
                    range: start..text.len() as u32,
                    stream,
                    restart: index < 2 && hunk % 3 == 0,
                    keep,
                });
            }
        }
        let expected = one_reading(&text, &lines, syntax);
        for (threads, min_lines) in [(2, 3), (4, 7), (8, 2)] {
            let found = highlight_in_parts(
                &text,
                &lines,
                syntax,
                threads,
                Cutting {
                    min_lines,
                    helpers_after: Duration::ZERO,
                },
                &|| true,
                &mut |_| {},
            );
            assert!(
                found.as_ref() == Some(&expected),
                "the diff on {threads} threads, parts of {min_lines}+ lines"
            );
        }
    }

    #[test]
    fn the_first_lines_shown_early_are_those_of_the_whole() {
        let mut text = String::new();
        for i in 0..3000 {
            text += &format!("fn f{i}(x: u32) -> u32 {{ x * {i} /* c */ }}\n");
        }
        let syntax = syntax_for(syntaxes(), "a.rs", "").unwrap();
        let lines = document_lines(&text);
        let mut shown = Vec::new();
        let all = highlight_in_parts(&text, &lines, syntax, 4, CUTTING, &|| true, &mut |first| {
            shown.push(first.to_vec())
        })
        .unwrap();
        assert_eq!(all, one_reading(&text, &lines, syntax));
        for first in &shown {
            assert!(
                first.len() < all.len() && all.starts_with(first),
                "{} lines shown early",
                first.len()
            );
        }
    }

    #[test]
    fn highlighting_no_longer_wanted_stops_soon() {
        let mut text = String::new();
        for i in 0..20_000 {
            text += &format!("fn f{i}(x: u32) -> u32 {{ x * {i} }}\n");
        }
        let syntax = syntax_for(syntaxes(), "a.rs", "").unwrap();
        let lines = document_lines(&text);
        let asked = std::sync::atomic::AtomicUsize::new(0);
        let wanted = || asked.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 3;
        assert!(
            highlight_in_parts(&text, &lines, syntax, 4, CUTTING, &wanted, &mut |_| {}).is_none()
        );
        // Every thread asks before each part and every 256 lines of one: none read on for
        // long once the answer is no.
        let asked = asked.into_inner();
        assert!(asked < 200, "asked {asked} times");
    }

    #[test]
    fn ranges_follow_expanded_tabs() {
        let tab = editor_tab_size();
        let raw = "\tx\"s\"";
        let ranges = colored_ranges(raw, &[(2, 5, Token::String)]);
        assert_eq!(ranges[0].0, tab + 1..tab + 4, "the tab became {tab} spaces");
    }
}
