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
        cells: Vec<Inline>,
    },
    Rule,
    /// An image of the repository (a relative address), drawn as itself.
    Image {
        url: String,
        alt: String,
        /// The link it is inside, if any.
        link: Option<String>,
    },
    /// A block of raw HTML: shown as the text it is, never run.
    Html(String),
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
}

/// A table's columns: how each is aligned and its longest text, in characters (capped), to
/// share the width out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub align: Vec<Alignment>,
    pub chars: Vec<u32>,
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
                        Kind::Image { url, alt, link } => {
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
    Cell,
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
    table: Option<u32>,
    row: Vec<Inline>,
    slugs: HashMap<String, usize>,
    highlighted: usize,
    /// The previous block ended a list item or quote of the same list.
    tight_next: bool,
}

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
        match target {
            Target::Cell => self.row.push(text),
            Target::Heading(level) => {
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
            Event::InlineHtml(text) => self.text(&text, Style::HTML),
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
            TagEnd::Paragraph | TagEnd::Heading(_) => self.flush(),
            TagEnd::BlockQuote(_) => {
                self.flush();
                self.pop_container();
                self.tight_next = true;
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
                        self.start_item_if_needed();
                        self.push_block(Kind::Html(html));
                    }
                }
            }
            TagEnd::List(_) => {
                self.flush();
                self.pop_container();
                self.tight_next = true;
            }
            TagEnd::Item => {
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
                    if let Some(columns) = self.doc.tables.get_mut(table as usize) {
                        for (column, cell) in columns.chars.iter_mut().zip(&cells) {
                            *column = (*column).max(cell.text.chars().count().min(120) as u32);
                        }
                    }
                    self.push_block(Kind::TableRow {
                        table,
                        header,
                        cells,
                    });
                }
            }
            TagEnd::TableCell => self.flush(),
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
                if is_repository_image(&url) {
                    // Drawn as itself, between the text before and after it.
                    let link = self.links.last().map(|(_, url)| url.clone());
                    let pending = self
                        .inline
                        .as_ref()
                        .is_some_and(|(text, _)| !text.is_empty());
                    let in_cell = matches!(self.inline, Some((_, Target::Cell)));
                    if in_cell {
                        // A table cell keeps one line: the image is named there.
                        self.push_image_text(&url, &alt);
                        return;
                    }
                    if pending {
                        self.flush();
                    } else {
                        self.inline = None;
                        self.start_item_if_needed();
                    }
                    self.push_block(Kind::Image { url, alt, link });
                    // The link goes on in the text after the image, if any.
                    if let Some((start, _)) = self.links.last_mut() {
                        *start = 0;
                    }
                } else {
                    self.push_image_text(&url, &alt);
                }
            }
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
            .map(|block| match &block.kind {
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
                Kind::Image { url, alt, link } => format!("img {url} {alt} {link:?}"),
                Kind::Html(text) => format!("html {text}"),
            })
            .collect()
    }

    #[test]
    fn a_document_reads_into_blocks_with_their_styles_and_links() {
        let doc = parse(
            "# Title\n\nSome **bold** and *it* with a [link](docs/A.md#x) and `code`.\n\n\
             - one\n- two\n  - nested\n\n1. first\n2. second\n\n- [x] done\n- [ ] todo\n\n\
             ```rust\nfn main() {}\n```\n\n| A | B |\n|:--|--:|\n| 1 | 2 |\n\n---\n\n\
             > [!NOTE]\n> Careful.\n\n<div>raw</div>\n\n## Title\n",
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
                "html <div>raw</div>",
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
                "p Logo: ",
                "img assets/logo.png the logo None",
                "p  after.",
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

    #[test]
    fn a_text_too_long_is_not_read() {
        let text = "x".repeat(MAX_PREVIEW_BYTES + 1);
        let doc = parse(&text);
        assert!(doc.too_large);
        assert!(doc.blocks.is_empty());
    }
}
