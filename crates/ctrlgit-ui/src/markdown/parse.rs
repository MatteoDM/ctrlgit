//! A Markdown text read into the blocks the preview draws: headings, paragraphs, list items,
//! code blocks, table rows, quotes, rules and images, each with its text and the styles and
//! links inside it. Built on a worker thread by [`parse`]; nothing here touches egui.

use crate::syntax::LineTokens;
use pulldown_cmark::{
    Alignment, BlockQuoteKind, CodeBlockKind, Event, HeadingLevel, Options, Tag, TagEnd,
};
use std::collections::HashMap;
use std::ops::Range;

/// Texts longer than this are not previewed (the source view still shows them).
pub const MAX_PREVIEW_BYTES: usize = 32 << 20;

/// Code blocks are coloured up to this many bytes in all, so a document of code samples is read
/// in about a second at most; the rest are drawn plain.
const MAX_HIGHLIGHTED_BYTES: usize = 4 << 20;

/// How a piece of text is drawn: bits of [`Style`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Style(pub u8);

impl Style {
    pub const BOLD: u8 = 1;
    pub const ITALIC: u8 = 2;
    pub const STRIKE: u8 = 4;
    pub const CODE: u8 = 8;
    pub const LINK: u8 = 16;
    /// Raw HTML inside a paragraph: shown as the text it is.
    pub const HTML: u8 = 32;
    /// The stand-in for an image that is not shown here (a remote one).
    pub const IMAGE: u8 = 64;
    pub const SMALL: u8 = 128;

    pub fn has(self, bit: u8) -> bool {
        self.0 & bit != 0
    }
}

/// A stretch of an [`Inline`]'s text drawn in one style: from the previous run's end to `end`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    pub end: u32,
    pub style: Style,
}

/// A link inside a text: its bytes in the text and where it points, as written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkSpan {
    pub range: Range<u32>,
    pub url: String,
}

/// Text with its styles and links: a paragraph, a heading, a list item's text, a table cell.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inline {
    pub text: String,
    pub runs: Vec<Run>,
    pub links: Vec<LinkSpan>,
    /// Images that are not loaded (remote ones), drawn as their alt text: their bytes in the
    /// text and their address.
    pub images: Vec<LinkSpan>,
}

impl Inline {
    fn push(&mut self, text: &str, style: Style) {
        if text.is_empty() {
            return;
        }
        self.text.push_str(text);
        let end = self.text.len() as u32;
        match self.runs.last_mut() {
            Some(run) if run.style == style => run.end = end,
            _ => self.runs.push(Run { end, style }),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty() && self.images.is_empty()
    }

    /// Without the spaces and line breaks at its ends, its styles and links moved with it.
    fn trim(&mut self) {
        let end = self.text.trim_end().len();
        let start = self.text.len() - self.text.trim_start().len();
        if start == 0 && end == self.text.len() {
            return;
        }
        let start = start.min(end);
        let (start32, end32) = (start as u32, end as u32);
        let span = |range: &Range<u32>| {
            range.start.clamp(start32, end32) - start32..range.end.clamp(start32, end32) - start32
        };
        self.text = self.text[start..end].to_string();
        let mut runs = Vec::with_capacity(self.runs.len());
        let mut from = 0u32;
        for run in &self.runs {
            let kept = span(&(from..run.end));
            from = run.end;
            if !kept.is_empty() {
                runs.push(Run {
                    end: kept.end,
                    style: run.style,
                });
            }
        }
        self.runs = runs;
        for list in [&mut self.links, &mut self.images] {
            list.retain_mut(|link| {
                link.range = span(&link.range);
                !link.range.is_empty()
            });
        }
    }

    /// The runs with their byte ranges.
    pub fn styled(&self) -> impl Iterator<Item = (Range<usize>, Style)> + '_ {
        let mut start = 0usize;
        self.runs.iter().map(move |run| {
            let range = start..run.end as usize;
            start = run.end as usize;
            (range, run.style)
        })
    }
}

/// What starts a list item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Marker {
    /// A bullet, by how deep the list is (•, ◦, ▪).
    Bullet(u8),
    Number(u64),
    /// A task list's box, ticked or not.
    Task(bool),
    /// A footnote's label.
    Footnote(String),
}

/// GitHub's alerts: a quote that starts with `[!NOTE]`, `[!WARNING]`…
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alert {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

impl Alert {
    pub fn title(self) -> &'static str {
        match self {
            Alert::Note => "Note",
            Alert::Tip => "Tip",
            Alert::Important => "Important",
            Alert::Warning => "Warning",
            Alert::Caution => "Caution",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Heading {
        level: u8,
        text: Inline,
        /// The anchor `#…` that leads to it.
        slug: String,
    },
    Paragraph(Inline),
    Item {
        marker: Marker,
        text: Inline,
    },
    Code {
        /// The language written after the fence, as written (`rust`, `mermaid`); empty when none.
        lang: String,
        text: String,
        /// Each line's colours, or none when the language is unknown or the block too long.
        tokens: Vec<LineTokens>,
    },
    /// One row of a table; the table's columns are in [`Doc::tables`].
    TableRow {
        table: u32,
        header: bool,
        /// Every second body row is shaded, as GitHub shades them.
        stripe: bool,
        cells: Vec<Inline>,
    },
    Rule,
    /// An image of the repository (a relative address), drawn as itself.
    Image {
        url: String,
        alt: String,
        /// The link it is inside, if any.
        link: Option<String>,
        /// The size an `<img width height>` asks for; its own size when none.
        width: Option<Dim>,
        height: Option<Dim>,
    },
    /// A block of raw HTML this preview does not draw (a `<table>`, a `<details>`): shown as the
    /// text it is, never run.
    Html(String),
}

/// A length an HTML tag asks for: `200`, `200px` or `50%` of the column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dim {
    Points(u32),
    Percent(u32),
}

impl Dim {
    pub fn parse(text: &str) -> Option<Dim> {
        let text = text.trim();
        if let Some(percent) = text.strip_suffix('%') {
            let value: f32 = percent.trim().parse().ok()?;
            return (value.is_finite() && value > 0.0)
                .then(|| Dim::Percent(value.round().clamp(1.0, 100.0) as u32));
        }
        let value: f32 = text
            .strip_suffix("px")
            .unwrap_or(text)
            .trim()
            .parse()
            .ok()?;
        (value.is_finite() && value >= 1.0).then(|| Dim::Points(value.round().min(16_384.0) as u32))
    }

    /// In points, for a column `avail` wide.
    pub fn resolve(self, avail: f32) -> f32 {
        match self {
            Dim::Points(points) => points as f32,
            Dim::Percent(percent) => avail * percent as f32 / 100.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub kind: Kind,
    /// How deep in lists (and footnotes) it is.
    pub indent: u8,
    /// How many quotes it is inside.
    pub quote: u8,
    /// The alert of the innermost quote it is in.
    pub alert: Option<Alert>,
    /// The first block of a list item or quote that follows a block of the same list: drawn
    /// closer to the one above.
    pub tight: bool,
    /// Inside a `<p align="center">`, a `<div align="center">`, an `<h1 align="center">` or a
    /// `<center>`: drawn in the middle of the column.
    pub center: bool,
}

/// A table's columns: how each is aligned and its longest text, in characters (capped), to
/// share the width out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub align: Vec<Alignment>,
    pub chars: Vec<u32>,
    /// Its body rows read so far.
    pub rows: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Doc {
    pub blocks: Vec<Block>,
    pub tables: Vec<Table>,
    /// Each heading's anchor and the block it is.
    pub anchors: HashMap<String, usize>,
    /// The text was too long to preview: no blocks.
    pub too_large: bool,
    /// The text's length, for the cache's size.
    pub source_len: usize,
}

impl Doc {
    /// The block an anchor (`#section`, without the `#`) leads to: a heading's slug as GitHub
    /// makes it, or the same text made into one.
    pub fn anchor(&self, anchor: &str) -> Option<usize> {
        let decoded = super::links::percent_decode(anchor);
        self.anchors
            .get(decoded.as_str())
            .or_else(|| self.anchors.get(&decoded.to_lowercase()))
            .or_else(|| self.anchors.get(&slug(&decoded)))
            .copied()
    }

    /// Roughly how much memory it holds.
    pub fn heap_bytes(&self) -> usize {
        let inline = |text: &Inline| {
            text.text.capacity()
                + text.runs.capacity() * std::mem::size_of::<Run>()
                + text
                    .links
                    .iter()
                    .chain(&text.images)
                    .map(|link| link.url.capacity() + std::mem::size_of::<LinkSpan>())
                    .sum::<usize>()
        };
        let blocks: usize = self
            .blocks
            .iter()
            .map(|block| {
                std::mem::size_of::<Block>()
                    + match &block.kind {
                        Kind::Heading { text, slug, .. } => inline(text) + slug.capacity(),
                        Kind::Paragraph(text) | Kind::Item { text, .. } => inline(text),
                        Kind::Code { lang, text, tokens } => {
                            lang.capacity()
                                + text.capacity()
                                + tokens
                                    .iter()
                                    .map(|line| {
                                        line.len()
                                            * std::mem::size_of::<(u32, u32, crate::syntax::Token)>(
                                            )
                                            + 16
                                    })
                                    .sum::<usize>()
                        }
                        Kind::TableRow { cells, .. } => cells.iter().map(inline).sum(),
                        Kind::Rule => 0,
                        Kind::Image { url, alt, link, .. } => {
                            url.capacity()
                                + alt.capacity()
                                + link.as_ref().map_or(0, String::capacity)
                        }
                        Kind::Html(text) => text.capacity(),
                    }
            })
            .sum();
        blocks
            + self
                .anchors
                .keys()
                .map(|key| key.capacity() + 32)
                .sum::<usize>()
    }
}

/// GitHub's anchor for a heading: lower case, letters, digits, `-` and `_` kept, spaces made
/// `-`, the rest dropped.
pub fn slug(text: &str) -> String {
    text.trim()
        .chars()
        .flat_map(char::to_lowercase)
        .filter_map(|c| {
            if c == ' ' {
                Some('-')
            } else if c.is_alphanumeric() || c == '-' || c == '_' {
                Some(c)
            } else {
                None
            }
        })
        .collect()
}

/// Whether an image address is the repository's (a path) rather than somewhere else (a web
/// address, `data:`): only those are shown.
pub fn is_repository_image(url: &str) -> bool {
    matches!(
        super::links::classify(url, ""),
        super::links::LinkTarget::File { .. }
    )
}

/// The tags drawn inside a paragraph; a `<p>` or a `<div>` there is shown as its text.
fn is_inline_tag(name: &str) -> bool {
    super::html::is_known(name)
        && !matches!(
            name,
            "p" | "div" | "center" | "hr" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
        )
}

/// The list or container a block is inside, while reading.
enum Container {
    List { next: Option<u64>, depth: u8 },
    Item { marker: Marker, started: bool },
    Quote(Option<Alert>),
    Footnote { label: String, started: bool },
}

/// Where the text being read goes when it ends.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Paragraph,
    Heading(u8),
    /// The rest of a heading after an image in it: left out if no text follows.
    HeadingRest(u8),
    Cell,
}

/// What an HTML tag that is open does to what follows, undone when it closes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum HtmlEffect {
    None,
    /// A paragraph, a `<div>`, a heading: what is read inside ends when it closes.
    Block,
    Link,
    Bold,
    Italic,
    Strike,
    Small,
    Code,
}

struct Reader {
    doc: Doc,
    containers: Vec<Container>,
    /// What the blocks read need of `containers`, kept as they are pushed and popped: scanning
    /// the stack for each block made 20 000 nested lists take 29 s (review 2026-11-18, B11).
    items: usize,
    lists: usize,
    quotes: Vec<Option<Alert>>,
    inline: Option<(Inline, Target)>,
    bold: u32,
    italic: u32,
    strike: u32,
    small: u32,
    /// The links open around the text being read: where each starts and its address.
    links: Vec<(u32, String)>,
    /// An image being read: its address, the link around it and its alt text so far.
    image: Option<(String, String)>,
    code: Option<(String, String)>,
    html: Option<String>,
    /// The HTML tags open, as a browser keeps them: a `<div align="center">` alone on its line
    /// centers the Markdown after it, until `</div>`; any other tag closes with its block.
    html_open: Vec<(String, HtmlEffect, bool)>,
    /// How many of them center what is inside.
    center: u32,
    /// How many of them are `<code>` or `<kbd>`.
    html_code: u32,
    table: Option<u32>,
    row: Vec<Inline>,
    slugs: HashMap<String, usize>,
    highlighted: usize,
    /// The previous block ended a list item or quote of the same list.
    tight_next: bool,
}

/// The most of an image's alt text kept, in bytes: as much as a block of text shows.
pub const MAX_ALT_BYTES: usize = 64 << 10;

/// `text` cut to at most `max` bytes at a character, with `…` where it was cut.
pub fn cut_to(mut text: String, max: usize) -> String {
    if text.len() <= max {
        return text;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    text.push('…');
    text
}

/// The HTML tags kept open at once: past them, a tag has no effect (review 2026-11-25, M15).
const MAX_OPEN_TAGS: usize = 256;

/// Reads `text` into blocks. Runs on a worker: a long text takes a while.
pub fn parse(text: &str) -> Doc {
    if text.len() > MAX_PREVIEW_BYTES {
        return Doc {
            too_large: true,
            source_len: text.len(),
            ..Doc::default()
        };
    }
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_FOOTNOTES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);
    options.insert(Options::ENABLE_HEADING_ATTRIBUTES);
    options.insert(Options::ENABLE_GFM);
    options.insert(Options::ENABLE_YAML_STYLE_METADATA_BLOCKS);
    let mut reader = Reader {
        doc: Doc {
            source_len: text.len(),
            ..Doc::default()
        },
        containers: Vec::new(),
        items: 0,
        lists: 0,
        quotes: Vec::new(),
        inline: None,
        bold: 0,
        italic: 0,
        strike: 0,
        small: 0,
        links: Vec::new(),
        image: None,
        code: None,
        html: None,
        html_open: Vec::new(),
        center: 0,
        html_code: 0,
        table: None,
        row: Vec::new(),
        slugs: HashMap::new(),
        highlighted: 0,
        tight_next: false,
    };
    for event in pulldown_cmark::Parser::new_ext(text, options) {
        reader.event(event);
    }
    reader.flush();
    reader.doc.blocks.shrink_to_fit();
    reader.doc
}

impl Reader {
    fn style(&self) -> Style {
        let mut bits = 0;
        if self.bold > 0 {
            bits |= Style::BOLD;
        }
        if self.italic > 0 {
            bits |= Style::ITALIC;
        }
        if self.strike > 0 {
            bits |= Style::STRIKE;
        }
        if !self.links.is_empty() {
            bits |= Style::LINK;
        }
        if self.small > 0 {
            bits |= Style::SMALL;
        }
        if self.html_code > 0 {
            bits |= Style::CODE;
        }
        Style(bits)
    }

    fn push_container(&mut self, container: Container) {
        match &container {
            Container::Item { .. } | Container::Footnote { .. } => self.items += 1,
            Container::List { .. } => self.lists += 1,
            Container::Quote(alert) => self.quotes.push(*alert),
        }
        self.containers.push(container);
    }

    fn pop_container(&mut self) {
        match self.containers.pop() {
            Some(Container::Item { .. } | Container::Footnote { .. }) => self.items -= 1,
            Some(Container::List { .. }) => self.lists -= 1,
            Some(Container::Quote(_)) => {
                self.quotes.pop();
            }
            None => {}
        }
    }

    fn indent(&self) -> u8 {
        self.items.min(12) as u8
    }

    fn quote(&self) -> (u8, Option<Alert>) {
        (
            self.quotes.len().min(255) as u8,
            self.quotes.last().copied().flatten(),
        )
    }

    fn push_block(&mut self, kind: Kind) {
        let (quote, alert) = self.quote();
        let tight = std::mem::take(&mut self.tight_next);
        self.doc.blocks.push(Block {
            kind,
            indent: self.indent(),
            quote,
            alert,
            tight,
            center: self.center > 0,
        });
    }

    /// The inline text being read, started if none is.
    fn inline(&mut self) -> &mut Inline {
        if self.inline.is_none() {
            self.inline = Some((Inline::default(), Target::Paragraph));
        }
        &mut self.inline.as_mut().expect("just set").0
    }

    fn text(&mut self, text: &str, extra: u8) {
        if let Some((_, alt)) = self.image.as_mut() {
            alt.push_str(text);
            return;
        }
        let style = Style(self.style().0 | extra);
        self.inline().push(text, style);
    }

    /// Ends the text being read: a paragraph, a list item's text, a heading.
    fn flush(&mut self) {
        let Some((text, target)) = self.inline.take() else {
            return;
        };
        // A link still open goes on in the next text, from its start.
        for (start, _) in &mut self.links {
            *start = 0;
        }
        // The spaces around an image or a tag in the middle of a text are not drawn at the start
        // of a line (`![logo](a.png) after`).
        let mut text = text;
        if target != Target::Cell {
            text.trim();
        }
        match target {
            Target::Cell => self.row.push(text),
            Target::HeadingRest(_) if text.is_empty() => {}
            Target::Heading(level) | Target::HeadingRest(level) => {
                let base = slug(&text.text);
                let count = self.slugs.entry(base.clone()).or_insert(0);
                let slug = if *count == 0 {
                    base
                } else {
                    format!("{base}-{count}")
                };
                *count += 1;
                self.doc.anchors.insert(slug.clone(), self.doc.blocks.len());
                self.push_block(Kind::Heading { level, text, slug });
            }
            Target::Paragraph => {
                // The first text of a list item (or footnote) carries its marker.
                let marker = match self.containers.last_mut() {
                    Some(Container::Item { marker, started }) if !*started => {
                        *started = true;
                        Some(marker.clone())
                    }
                    Some(Container::Footnote { label, started }) if !*started => {
                        *started = true;
                        Some(Marker::Footnote(label.clone()))
                    }
                    _ => None,
                };
                if let Some(marker) = marker {
                    self.push_block(Kind::Item { marker, text });
                } else if !text.is_empty() {
                    self.push_block(Kind::Paragraph(text));
                }
            }
        }
    }

    /// A block inside a list item that comes before its text (a code block, a quote): the
    /// item's marker goes on an empty line of its own.
    fn start_item_if_needed(&mut self) {
        let marker = match self.containers.last_mut() {
            Some(Container::Item { marker, started }) if !*started => {
                *started = true;
                Some(marker.clone())
            }
            _ => None,
        };
        if let Some(marker) = marker {
            self.push_block(Kind::Item {
                marker,
                text: Inline::default(),
            });
        }
    }

    fn event(&mut self, event: Event) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(text) => {
                if let Some((_, code)) = self.code.as_mut() {
                    code.push_str(&text);
                } else if let Some(html) = self.html.as_mut() {
                    html.push_str(&text);
                } else {
                    self.text(&text, 0);
                }
            }
            Event::Code(text) => self.text(&text, Style::CODE),
            Event::InlineMath(text) | Event::DisplayMath(text) => self.text(&text, Style::CODE),
            Event::Html(text) => {
                if let Some(html) = self.html.as_mut() {
                    html.push_str(&text);
                } else {
                    self.text(&text, Style::HTML);
                }
            }
            Event::InlineHtml(text) => self.inline_html(&text),
            Event::FootnoteReference(label) => {
                let label = format!("[{label}]");
                self.text(&label, Style::SMALL);
            }
            Event::SoftBreak => self.text(" ", 0),
            Event::HardBreak => self.text("\n", 0),
            Event::Rule => {
                self.flush();
                self.push_block(Kind::Rule);
            }
            Event::TaskListMarker(checked) => {
                if let Some(Container::Item { marker, .. }) = self.containers.last_mut() {
                    *marker = Marker::Task(checked);
                }
            }
        }
    }

    fn start(&mut self, tag: Tag) {
        match tag {
            Tag::Paragraph => {
                self.flush();
            }
            Tag::Heading { level, id, .. } => {
                self.flush();
                let level = match level {
                    HeadingLevel::H1 => 1,
                    HeadingLevel::H2 => 2,
                    HeadingLevel::H3 => 3,
                    HeadingLevel::H4 => 4,
                    HeadingLevel::H5 => 5,
                    HeadingLevel::H6 => 6,
                };
                self.inline = Some((Inline::default(), Target::Heading(level)));
                if let Some(id) = id {
                    // `# Title {#custom}`: the anchor is the one written.
                    self.slugs.insert(id.to_string(), 0);
                    self.doc
                        .anchors
                        .insert(id.to_string(), self.doc.blocks.len());
                }
            }
            Tag::BlockQuote(kind) => {
                self.flush();
                self.start_item_if_needed();
                let alert = kind.map(|kind| match kind {
                    BlockQuoteKind::Note => Alert::Note,
                    BlockQuoteKind::Tip => Alert::Tip,
                    BlockQuoteKind::Important => Alert::Important,
                    BlockQuoteKind::Warning => Alert::Warning,
                    BlockQuoteKind::Caution => Alert::Caution,
                });
                self.push_container(Container::Quote(alert));
                if let Some(alert) = alert {
                    let mut title = Inline::default();
                    title.push(alert.title(), Style(Style::BOLD));
                    self.push_block(Kind::Paragraph(title));
                }
            }
            Tag::CodeBlock(kind) => {
                self.flush();
                self.start_item_if_needed();
                let lang = match kind {
                    CodeBlockKind::Fenced(info) => info
                        .split(|c: char| c.is_whitespace() || c == ',' || c == '{')
                        .next()
                        .unwrap_or("")
                        .to_string(),
                    CodeBlockKind::Indented => String::new(),
                };
                self.code = Some((lang, String::new()));
            }
            Tag::HtmlBlock => {
                self.flush();
                self.html = Some(String::new());
            }
            Tag::MetadataBlock(_) => {
                self.flush();
                self.code = Some(("yaml".to_string(), String::new()));
            }
            Tag::List(start) => {
                self.flush();
                let depth = self.lists.min(255) as u8;
                self.push_container(Container::List { next: start, depth });
            }
            Tag::Item => {
                self.flush();
                let marker = match self.containers.last_mut() {
                    Some(Container::List {
                        next: Some(number), ..
                    }) => {
                        let marker = Marker::Number(*number);
                        *number += 1;
                        marker
                    }
                    Some(Container::List { depth, .. }) => Marker::Bullet(*depth),
                    _ => Marker::Bullet(0),
                };
                self.push_container(Container::Item {
                    marker,
                    started: false,
                });
            }
            Tag::FootnoteDefinition(label) => {
                self.flush();
                self.push_container(Container::Footnote {
                    label: label.to_string(),
                    started: false,
                });
            }
            Tag::DefinitionList | Tag::DefinitionListTitle | Tag::DefinitionListDefinition => {
                self.flush();
            }
            Tag::Table(align) => {
                self.flush();
                self.doc.tables.push(Table {
                    chars: vec![0; align.len()],
                    align,
                    rows: 0,
                });
                self.table = Some(self.doc.tables.len() as u32 - 1);
            }
            Tag::TableHead | Tag::TableRow => {
                self.row.clear();
            }
            Tag::TableCell => {
                self.inline = Some((Inline::default(), Target::Cell));
            }
            Tag::Emphasis => self.italic += 1,
            Tag::Strong => self.bold += 1,
            Tag::Strikethrough => self.strike += 1,
            Tag::Superscript | Tag::Subscript => self.small += 1,
            Tag::Link { dest_url, .. } => {
                let at = self.inline().text.len() as u32;
                self.links.push((at, dest_url.to_string()));
            }
            Tag::Image { dest_url, .. } => {
                self.image = Some((dest_url.to_string(), String::new()));
            }
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph | TagEnd::Heading(_) => {
                self.html_close_to_container();
                self.flush();
            }
            TagEnd::BlockQuote(_) => {
                self.flush();
                self.pop_container();
                // Inside a list item, what follows is of the same list; a list after a quote
                // of its own is a block away, as in GitHub.
                self.tight_next = self.items > 0;
            }
            TagEnd::CodeBlock => {
                if let Some((lang, text)) = self.code.take() {
                    let tokens = self.highlight(&lang, &text);
                    self.push_block(Kind::Code { lang, text, tokens });
                }
            }
            TagEnd::MetadataBlock(_) => {
                if let Some((lang, text)) = self.code.take() {
                    let tokens = self.highlight(&lang, &text);
                    self.push_block(Kind::Code { lang, text, tokens });
                }
            }
            TagEnd::HtmlBlock => {
                if let Some(html) = self.html.take() {
                    let html = html.trim_end_matches('\n').to_string();
                    if !html.trim().is_empty() {
                        match super::html::tokens(&html) {
                            Some(tokens) => self.html_block(&tokens),
                            None => {
                                self.start_item_if_needed();
                                self.push_block(Kind::Html(html));
                            }
                        }
                    }
                }
            }
            TagEnd::List(_) => {
                self.flush();
                self.pop_container();
                // A nested list ends inside its item: the next item follows close. A list of
                // its own ends: the next list is a block away.
                self.tight_next = self.items > 0;
            }
            TagEnd::Item => {
                self.html_close_to_container();
                self.flush();
                self.start_item_if_needed();
                self.pop_container();
                self.tight_next = true;
            }
            TagEnd::FootnoteDefinition => {
                self.flush();
                self.pop_container();
            }
            TagEnd::DefinitionList
            | TagEnd::DefinitionListTitle
            | TagEnd::DefinitionListDefinition => self.flush(),
            TagEnd::Table => {
                self.table = None;
                self.tight_next = false;
            }
            TagEnd::TableHead | TagEnd::TableRow => {
                let header = matches!(tag, TagEnd::TableHead);
                let cells = std::mem::take(&mut self.row);
                if let Some(table) = self.table {
                    let mut stripe = false;
                    if let Some(columns) = self.doc.tables.get_mut(table as usize) {
                        for (column, cell) in columns.chars.iter_mut().zip(&cells) {
                            *column = (*column).max(cell.text.chars().count().min(120) as u32);
                        }
                        if !header {
                            columns.rows += 1;
                            stripe = columns.rows % 2 == 0;
                        }
                    }
                    self.push_block(Kind::TableRow {
                        table,
                        header,
                        stripe,
                        cells,
                    });
                }
            }
            TagEnd::TableCell => {
                self.html_close_to_container();
                self.flush();
            }
            TagEnd::Emphasis => self.italic = self.italic.saturating_sub(1),
            TagEnd::Strong => self.bold = self.bold.saturating_sub(1),
            TagEnd::Strikethrough => self.strike = self.strike.saturating_sub(1),
            TagEnd::Superscript | TagEnd::Subscript => self.small = self.small.saturating_sub(1),
            TagEnd::Link => {
                if let Some((start, url)) = self.links.pop() {
                    let end = self.inline().text.len() as u32;
                    if end > start {
                        self.inline().links.push(LinkSpan {
                            range: start..end,
                            url,
                        });
                    }
                }
            }
            TagEnd::Image => {
                let Some((url, alt)) = self.image.take() else {
                    return;
                };
                self.image(url, alt, None, None);
            }
        }
    }

    /// An image read, from Markdown or an `<img>`: a block of its own when it is the
    /// repository's, its alt text in the text otherwise.
    fn image(&mut self, url: String, alt: String, width: Option<Dim>, height: Option<Dim>) {
        // Drawn in one line where the image is not shown: a 2 MB `alt` was laid out whole on
        // every frame that showed it (review 2026-11-25, M17).
        let alt = cut_to(alt, MAX_ALT_BYTES);
        if !is_repository_image(&url) {
            self.push_image_text(&url, &alt);
            return;
        }
        // Drawn as itself, between the text before and after it.
        let link = self.links.last().map(|(_, url)| url.clone());
        let target = self.inline.as_ref().map(|(_, target)| *target);
        if target == Some(Target::Cell) {
            // A table cell keeps one line: the image is named there.
            self.push_image_text(&url, &alt);
            return;
        }
        let pending = self
            .inline
            .as_ref()
            .is_some_and(|(text, _)| !text.is_empty());
        if pending {
            self.flush();
        } else {
            self.inline = None;
            self.start_item_if_needed();
        }
        self.push_block(Kind::Image {
            url,
            alt,
            link,
            width,
            height,
        });
        // A heading's text after its image (`<h1><img src=logo.png><br>Name</h1>`) is still
        // the heading.
        if let Some(Target::Heading(level) | Target::HeadingRest(level)) = target {
            self.inline = Some((Inline::default(), Target::HeadingRest(level)));
        }
        // The link goes on in the text after the image, if any.
        if let Some((start, _)) = self.links.last_mut() {
            *start = 0;
        }
    }

    /// A tag inside a paragraph (`<img>`, `<a href>`, `<br>`, `<b>`): drawn as GitHub does; a
    /// comment is left out, any other tag shown as the text it is.
    fn inline_html(&mut self, text: &str) {
        let trimmed = text.trim();
        if trimmed.starts_with("<!--") && trimmed.ends_with("-->") {
            return;
        }
        if let Some((token, len)) = super::html::tag(trimmed)
            && len == trimmed.len()
        {
            match &token {
                super::html::Token::Open { name, .. } if is_inline_tag(name) => {
                    let name = name.clone();
                    self.html_open(&name, &token);
                    return;
                }
                super::html::Token::Close(name) if is_inline_tag(name) => {
                    let name = name.clone();
                    self.html_close(&name);
                    return;
                }
                _ => {}
            }
        }
        self.text(text, Style::HTML);
    }

    /// A block of HTML made only of tags the preview draws: its text, headings and images.
    fn html_block(&mut self, tokens: &[super::html::Token]) {
        self.flush();
        for token in tokens {
            match token {
                super::html::Token::Text(text) => self.html_text(text),
                super::html::Token::Open { name, .. } => self.html_open(name, token),
                super::html::Token::Close(name) => self.html_close(name),
            }
        }
        self.html_close_to_container();
        self.flush();
    }

    /// HTML text: its entities read and its runs of spaces and line breaks made one space.
    fn html_text(&mut self, text: &str) {
        let decoded = super::html::decode_entities(text);
        let words: Vec<&str> = decoded.split_ascii_whitespace().collect();
        let after_space = self
            .inline
            .as_ref()
            .is_none_or(|(inline, _)| inline.text.is_empty() || inline.text.ends_with([' ', '\n']));
        let mut out = String::new();
        if decoded.starts_with(|c: char| c.is_ascii_whitespace()) && !after_space {
            out.push(' ');
        }
        out.push_str(&words.join(" "));
        if !words.is_empty() && decoded.ends_with(|c: char| c.is_ascii_whitespace()) {
            out.push(' ');
        }
        if !out.is_empty() {
            self.text(&out, 0);
        }
    }

    fn html_open(&mut self, name: &str, token: &super::html::Token) {
        // A runaway document of unclosed tags: past the cap a tag has no effect. Its link, kept
        // open to the end and walked at every block, made reading quadratic (650 KB of `<a
        // href>` took minutes), and its bold styled the rest of the document, as no close took
        // it back (review 2026-11-25, M15, B14).
        if self.html_open.len() >= MAX_OPEN_TAGS && !super::html::is_void(name) {
            return;
        }
        let effect = match name {
            "img" => {
                if let Some(src) = token.attr("src").filter(|src| !src.trim().is_empty()) {
                    let alt = token.attr("alt").unwrap_or("").to_string();
                    let width = token.attr("width").and_then(Dim::parse);
                    let height = token.attr("height").and_then(Dim::parse);
                    self.image(src.trim().to_string(), alt, width, height);
                }
                return;
            }
            "br" => {
                if self
                    .inline
                    .as_ref()
                    .is_some_and(|(inline, _)| !inline.text.trim().is_empty())
                {
                    self.text("\n", 0);
                }
                return;
            }
            "hr" => {
                self.flush();
                self.push_block(Kind::Rule);
                return;
            }
            "source" => return,
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.flush();
                let level = name.as_bytes()[1] - b'0';
                self.inline = Some((Inline::default(), Target::Heading(level)));
                HtmlEffect::Block
            }
            "p" | "div" | "center" => {
                self.flush();
                HtmlEffect::Block
            }
            "a" => match token.attr("href").filter(|href| !href.trim().is_empty()) {
                Some(href) => {
                    let at = self.inline().text.len() as u32;
                    self.links.push((at, href.trim().to_string()));
                    HtmlEffect::Link
                }
                None => HtmlEffect::None,
            },
            "b" | "strong" => {
                self.bold += 1;
                HtmlEffect::Bold
            }
            "i" | "em" => {
                self.italic += 1;
                HtmlEffect::Italic
            }
            "s" | "del" | "strike" => {
                self.strike += 1;
                HtmlEffect::Strike
            }
            "sub" | "sup" | "small" => {
                self.small += 1;
                HtmlEffect::Small
            }
            "code" | "kbd" => {
                self.html_code += 1;
                HtmlEffect::Code
            }
            _ => HtmlEffect::None,
        };
        if super::html::is_void(name) {
            return;
        }
        let centers = name == "center"
            || token
                .attr("align")
                .is_some_and(|align| align.trim().eq_ignore_ascii_case("center"));
        if centers {
            self.center += 1;
        }
        self.html_open.push((name.to_string(), effect, centers));
    }

    /// Closes the innermost `name` open, and any tag left open inside it.
    fn html_close(&mut self, name: &str) {
        let Some(at) = self.html_open.iter().rposition(|(open, ..)| open == name) else {
            return;
        };
        while self.html_open.len() > at {
            self.html_pop();
        }
    }

    /// Closes what a browser closes when a block ends: every tag open since the innermost
    /// `<div>` or `<center>`, which alone wrap the Markdown after them. A `<p>`, an `<a href>` or
    /// a `<b>` left open went on to the end of the document: every paragraph after it a link.
    fn html_close_to_container(&mut self) {
        while self
            .html_open
            .last()
            .is_some_and(|(name, ..)| !matches!(name.as_str(), "div" | "center"))
        {
            self.html_pop();
        }
    }

    /// Closes the innermost tag open, undoing what it did.
    fn html_pop(&mut self) {
        let Some((_, effect, centers)) = self.html_open.pop() else {
            return;
        };
        // What it ends is drawn as it was inside it: centered by it, too.
        match effect {
            HtmlEffect::None => {}
            HtmlEffect::Block => self.flush(),
            HtmlEffect::Link => self.end(TagEnd::Link),
            HtmlEffect::Bold => self.bold = self.bold.saturating_sub(1),
            HtmlEffect::Italic => self.italic = self.italic.saturating_sub(1),
            HtmlEffect::Strike => self.strike = self.strike.saturating_sub(1),
            HtmlEffect::Small => self.small = self.small.saturating_sub(1),
            HtmlEffect::Code => self.html_code = self.html_code.saturating_sub(1),
        }
        if centers {
            self.center = self.center.saturating_sub(1);
        }
    }

    /// An image that is not shown: its alt text in its place, with its address kept.
    fn push_image_text(&mut self, url: &str, alt: &str) {
        let label = if alt.trim().is_empty() {
            "image".to_string()
        } else {
            alt.trim().to_string()
        };
        let style = Style(self.style().0 | Style::IMAGE);
        let inline = self.inline();
        let start = inline.text.len() as u32;
        inline.push(&label, style);
        let end = inline.text.len() as u32;
        inline.images.push(LinkSpan {
            range: start..end,
            url: url.to_string(),
        });
    }

    fn highlight(&mut self, lang: &str, text: &str) -> Vec<LineTokens> {
        if lang.is_empty() || self.highlighted + text.len() > MAX_HIGHLIGHTED_BYTES {
            return Vec::new();
        }
        let set = crate::syntax::syntaxes();
        let syntax = set
            .find_syntax_by_token(lang)
            .or_else(|| set.find_syntax_by_extension(&lang.to_ascii_lowercase()));
        let Some(syntax) = syntax.filter(|s| s.name != "Plain Text") else {
            return Vec::new();
        };
        self.highlighted += text.len();
        crate::syntax::highlight_lines(text, &crate::syntax::document_lines(text), syntax)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(doc: &Doc) -> Vec<String> {
        doc.blocks
            .iter()
            .map(|block| {
                let line = text_of(block);
                if block.center { line + " center" } else { line }
            })
            .collect()
    }

    fn text_of(block: &Block) -> String {
        match &block.kind {
            Kind::Heading { level, text, slug } => format!("h{level} {} #{slug}", text.text),
            Kind::Paragraph(text) => format!("p {}", text.text),
            Kind::Item { marker, text } => format!(
                "{}{marker:?} {}",
                "  ".repeat(block.indent as usize),
                text.text
            ),
            Kind::Code { lang, text, .. } => format!("code[{lang}] {}", text.trim_end()),
            Kind::TableRow { header, cells, .. } => format!(
                "{} {}",
                if *header { "th" } else { "tr" },
                cells
                    .iter()
                    .map(|c| c.text.as_str())
                    .collect::<Vec<_>>()
                    .join("|")
            ),
            Kind::Rule => "hr".to_string(),
            Kind::Image {
                url,
                alt,
                link,
                width,
                height,
            } => {
                let mut line = format!("img {url} {alt} {link:?}");
                if let Some(width) = width {
                    line += &format!(" w={width:?}");
                }
                if let Some(height) = height {
                    line += &format!(" h={height:?}");
                }
                line
            }
            Kind::Html(text) => format!("html {text}"),
        }
    }

    #[test]
    fn a_document_reads_into_blocks_with_their_styles_and_links() {
        let doc = parse(
            "# Title\n\nSome **bold** and *it* with a [link](docs/A.md#x) and `code`.\n\n\
             - one\n- two\n  - nested\n\n1. first\n2. second\n\n- [x] done\n- [ ] todo\n\n\
             ```rust\nfn main() {}\n```\n\n| A | B |\n|:--|--:|\n| 1 | 2 |\n\n---\n\n\
             > [!NOTE]\n> Careful.\n\n<details>raw</details>\n\n## Title\n",
        );
        assert_eq!(
            texts(&doc),
            [
                "h1 Title #title",
                "p Some bold and it with a link and code.",
                "  Bullet(0) one",
                "  Bullet(0) two",
                "    Bullet(1) nested",
                "  Number(1) first",
                "  Number(2) second",
                "  Task(true) done",
                "  Task(false) todo",
                "code[rust] fn main() {}",
                "th A|B",
                "tr 1|2",
                "hr",
                "p Note",
                "p Careful.",
                "html <details>raw</details>",
                "h2 Title #title-1",
            ]
        );
        let Kind::Paragraph(text) = &doc.blocks[1].kind else {
            panic!("a paragraph");
        };
        assert_eq!(text.links.len(), 1);
        assert_eq!(
            &text.text[text.links[0].range.start as usize..text.links[0].range.end as usize],
            "link"
        );
        assert_eq!(text.links[0].url, "docs/A.md#x");
        let bold = text
            .styled()
            .find(|(_, style)| style.has(Style::BOLD))
            .expect("bold");
        assert_eq!(&text.text[bold.0], "bold");
        let code = text
            .styled()
            .find(|(_, style)| style.has(Style::CODE))
            .expect("code");
        assert_eq!(&text.text[code.0], "code");
        let Kind::Code { tokens, .. } = &doc.blocks[9].kind else {
            panic!("a code block");
        };
        assert!(!tokens.is_empty(), "rust is coloured");
        assert_eq!(doc.blocks[13].alert, Some(Alert::Note));
        assert_eq!(doc.blocks[14].quote, 1);
        assert_eq!(doc.anchor("title"), Some(0));
        assert_eq!(doc.anchor("title-1"), Some(16));
        assert_eq!(doc.anchor("Title"), Some(0));
        assert_eq!(doc.tables[0].align, [Alignment::Left, Alignment::Right]);
    }

    #[test]
    fn repository_images_are_blocks_and_remote_ones_stay_their_alt_text() {
        let doc = parse(
            "Logo: ![the logo](assets/logo.png) after.\n\n\
             [![CI](https://example.com/badge.svg)](https://example.com/ci)\n",
        );
        assert_eq!(
            texts(&doc),
            [
                "p Logo:",
                "img assets/logo.png the logo None",
                "p after.",
                "p CI",
            ]
        );
        let Kind::Paragraph(badge) = &doc.blocks[3].kind else {
            panic!("a paragraph");
        };
        assert_eq!(badge.images[0].url, "https://example.com/badge.svg");
        assert_eq!(badge.links[0].url, "https://example.com/ci");
    }

    #[test]
    fn headings_get_githubs_anchors() {
        assert_eq!(slug("Hello, World!"), "hello-world");
        assert_eq!(slug("  `code` & Stuff_2 "), "code--stuff_2");
        assert_eq!(slug("Über Größe"), "über-größe");
        let doc = parse("# A\n# A\n# A\n### Custom {#mine}\n");
        assert_eq!(doc.anchor("a-2"), Some(2));
        assert_eq!(doc.anchor("mine"), Some(3));
    }

    /// The header most READMEs open with: GitHub draws its images, centered, at their size.
    #[test]
    fn a_readme_html_header_reads_into_images_headings_and_text() {
        let doc = parse(
            "<p align=\"center\">\n  <a href=\"https://x.org\"><img src=\"assets/logo.png\" width=\"200\" alt=\"Logo\"></a>\n</p>\n\n\
             <h1 align=\"center\"><img src=\"icon.svg\" height=32><br>  My &amp; App </h1>\n\n\
             <p align=\"center\">\n  <b>Fast</b> and <a href=\"docs/A.md\">small</a>.<br>\n  <img src=\"https://img.shields.io/x.svg\" alt=\"CI\">\n  <!-- a note -->\n</p>\n\n\
             <img src=\"wide.png\" width=\"50%\">\n",
        );
        assert_eq!(
            texts(&doc),
            [
                "img assets/logo.png Logo Some(\"https://x.org\") w=Points(200) center",
                "img icon.svg  None h=Points(32) center",
                "h1 My & App #my--app center",
                "p Fast and small.\nCI center",
                "img wide.png  None w=Percent(50)",
            ]
        );
        let Kind::Paragraph(text) = &doc.blocks[3].kind else {
            panic!("a paragraph");
        };
        let bold = text
            .styled()
            .find(|(_, style)| style.has(Style::BOLD))
            .expect("bold");
        assert_eq!(&text.text[bold.0], "Fast");
        assert_eq!(text.links[0].url, "docs/A.md");
        assert_eq!(
            &text.text[text.links[0].range.start as usize..text.links[0].range.end as usize],
            "small"
        );
        assert_eq!(text.images[0].url, "https://img.shields.io/x.svg");
    }

    /// A tag alone on its line opens an HTML block and the Markdown after a blank line is read
    /// inside it, as a browser reads it: `<p align="center">` centers the image until `</p>`.
    #[test]
    fn html_tags_open_around_markdown_carry_over_and_tags_inside_a_paragraph_are_drawn() {
        let doc = parse(
            "<div align=\"center\">\n\n![logo](logo.png)\n\n</div>\n\n![after](after.png)\n\n\
             Text with <img src=\"inline.png\" width=16> and <kbd>Ctrl</kbd>+<sub>x</sub> <!-- gone --> <span>kept</span> <video>shown</video>.\n\n\
             # ![logo](logo.png)\n\n# ![logo](logo.png) Name\n",
        );
        assert_eq!(
            texts(&doc),
            [
                "img logo.png logo None center",
                "img after.png after None",
                "p Text with",
                "img inline.png  None w=Points(16)",
                "p and Ctrl+x  kept <video>shown</video>.",
                "img logo.png logo None",
                "img logo.png logo None",
                "h1 Name #name",
            ]
        );
        let Kind::Paragraph(text) = &doc.blocks[4].kind else {
            panic!("a paragraph");
        };
        let styled: Vec<(&str, bool, bool, bool)> = text
            .styled()
            .map(|(range, style)| {
                (
                    &text.text[range],
                    style.has(Style::CODE),
                    style.has(Style::SMALL),
                    style.has(Style::HTML),
                )
            })
            .collect();
        assert!(styled.contains(&("Ctrl", true, false, false)), "{styled:?}");
        assert!(styled.contains(&("x", false, true, false)), "{styled:?}");
        assert!(
            styled.contains(&("<video>", false, false, true)),
            "{styled:?}"
        );
    }

    /// A tag left open ends with its block, as in a browser: a stray `<a href>` made every
    /// paragraph after it a link. A `<p align="center">` does not wrap the Markdown after it
    /// (the next paragraph closes it); a `<div align="center">` does, until it closes.
    #[test]
    fn a_tag_left_open_ends_with_its_block() {
        let doc = parse(
            "<p align=\"center\"><a href=\"https://x.org\"><b>Logo\n\nAfter the header.\n\n\
             A <a href=\"https://y.org\">link <i>never closed.\n\nPlain.\n\n\
             <div align=\"center\">\n\nCentered <b>bold\n\nStill centered.\n\n</div>\n\nLeft.\n",
        );
        assert_eq!(
            texts(&doc),
            [
                "p Logo center",
                "p After the header.",
                "p A link never closed.",
                "p Plain.",
                "p Centered bold center",
                "p Still centered. center",
                "p Left.",
            ]
        );
        let paragraph = |index: usize| match &doc.blocks[index].kind {
            Kind::Paragraph(text) => text,
            _ => panic!("a paragraph"),
        };
        assert_eq!(paragraph(0).links[0].url, "https://x.org");
        assert_eq!(paragraph(2).links[0].url, "https://y.org");
        for index in [1, 3, 5, 6] {
            let text = paragraph(index);
            assert!(text.links.is_empty(), "{:?} is no link", text.text);
            assert!(
                text.styled()
                    .all(|(_, style)| !style.has(Style::BOLD) && !style.has(Style::ITALIC)),
                "{:?} is plain",
                text.text
            );
        }
    }

    #[test]
    fn html_lengths_read_as_points_or_a_share_of_the_column() {
        assert_eq!(Dim::parse("200"), Some(Dim::Points(200)));
        assert_eq!(Dim::parse(" 64px "), Some(Dim::Points(64)));
        assert_eq!(Dim::parse("33.4%"), Some(Dim::Percent(33)));
        assert_eq!(Dim::parse("auto"), None);
        assert_eq!(Dim::parse("0"), None);
        assert_eq!(Dim::parse("-5"), None);
        assert_eq!(Dim::Percent(50).resolve(800.0), 400.0);
    }

    #[test]
    fn a_text_too_long_is_not_read() {
        let text = "x".repeat(MAX_PREVIEW_BYTES + 1);
        let doc = parse(&text);
        assert!(doc.too_large);
        assert!(doc.blocks.is_empty());
    }
}
