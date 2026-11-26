//! The Markdown preview of a file: its text read into blocks on a worker ([`parse`]), drawn by
//! our own code with the theme's colours ([`render`]), its links decided before anything opens
//! ([`links`]), the repository's images read at the same revision ([`images`]).

pub mod html;
pub mod images;
pub mod links;
pub mod mermaid;
pub mod parse;
pub mod render;

pub use links::{LinkTarget, is_markdown_path};
pub use render::{PreviewAction, PreviewState, Source};

use crossbeam_channel::Receiver;
use parse::Doc;
use std::sync::{Arc, Weak};

/// *Open Markdown Preview* in a file's menu, for a Markdown file only. Closes the menu when
/// clicked.
pub fn preview_entry(ui: &mut egui::Ui, path: &str) -> bool {
    if !is_markdown_path(path) {
        return false;
    }
    let clicked = ui
        .add(
            egui::Button::new(PREVIEW_ENTRY)
                .shortcut_text(crate::keys::Shortcut::MarkdownPreview.label()),
        )
        .on_hover_text("Show the file as it reads, with its links and images")
        .clicked();
    if clicked {
        crate::popup::close(ui);
    }
    clicked
}

/// A file's bytes as the commit `rev` has them, `None` when the commit has no such path. Asked
/// of the in-process reader first: a link or an image to a file that isn't there is common in
/// old revisions, and `git show` would log it as a failed command. A folder, or anything the
/// reader can't answer, goes to git (`read_file_raw_bytes`).
pub fn read_at_revision(root: &str, rev: &str, path: &str) -> Result<Option<Vec<u8>>, String> {
    use ctrlgit_core::git::inproc;
    if inproc::enabled() && rev.len() == 40 && rev.bytes().all(|b| b.is_ascii_hexdigit()) {
        match inproc::blob_at(root, rev, path) {
            Ok(bytes) => return Ok(Some(bytes)),
            Err(error) if error.starts_with("no '") => return Ok(None),
            Err(error) if error.starts_with(inproc::SUBMODULE_AT) => {
                return Err(format!("{path} {}", ctrlgit_core::repo::NOT_A_FILE));
            }
            Err(_) => {}
        }
    }
    ctrlgit_core::repo::read_file_raw_bytes(root, Some(rev), path)
        .map(Some)
        .map_err(|e| e.to_string())
}

/// The files' menu entry that opens the preview.
pub const PREVIEW_ENTRY: &str = "Open Markdown Preview";

/// Documents kept read, the most recent last: going back and forth between linked files
/// doesn't read them again.
const KEPT_DOCS: usize = 4;

/// The preview's documents, its place in the one on screen, its images and diagrams.
#[derive(Default)]
pub struct Markdown {
    docs: Vec<(Weak<str>, Arc<Doc>)>,
    parsing: Option<(Weak<str>, Receiver<Doc>)>,
    pub view: PreviewState,
    pub images: images::ImageCache,
    pub mermaid: mermaid::MermaidCache,
    /// Mermaid blocks are drawn as diagrams (the setting, or the view's switch since).
    pub diagrams: bool,
}

impl Markdown {
    /// The blocks of `text`, read on a worker the first time: `None` while it reads.
    pub fn doc(&mut self, ctx: &egui::Context, text: &Arc<str>) -> Option<Arc<Doc>> {
        let same = |weak: &Weak<str>| std::ptr::addr_eq(weak.as_ptr(), Arc::as_ptr(text));
        self.docs.retain(|(weak, _)| weak.strong_count() > 0);
        if let Some(index) = self.docs.iter().position(|(weak, _)| same(weak)) {
            let entry = self.docs.remove(index);
            let doc = entry.1.clone();
            self.docs.push(entry);
            return Some(doc);
        }
        if let Some((weak, rx)) = &self.parsing
            && same(weak)
        {
            let answer = crate::worker::answer_or(rx, Doc::default)?;
            self.parsing = None;
            let doc = Arc::new(answer);
            if self.docs.len() >= KEPT_DOCS {
                let old = self.docs.remove(0);
                crate::worker::free_on_thread(old);
            }
            self.docs.push((Arc::downgrade(text), doc.clone()));
            return Some(doc);
        }
        let owned = text.clone();
        let rx = crate::worker::on_thread(ctx, "ctrlgit-markdown", move || parse::parse(&owned));
        self.parsing = Some((Arc::downgrade(text), rx));
        None
    }

    /// Draws `text` as Markdown filling `ui`: a word while it is read, then the document.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        text: &Arc<str>,
        source: &Source,
    ) -> Option<PreviewAction> {
        let Some(doc) = self.doc(ui.ctx(), text) else {
            ui.centered_and_justified(|ui| {
                ui.label(
                    egui::RichText::new("Reading the Markdown…")
                        .font(crate::theme::font_body())
                        .color(crate::theme::text_dim()),
                );
            });
            return None;
        };
        if doc.too_large {
            ui.centered_and_justified(|ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "This file is too large to preview ({} MB): turn the preview off (the eye) for its source",
                        doc.source_len >> 20
                    ))
                    .font(crate::theme::font_body())
                    .color(crate::theme::text_dim()),
                );
            });
            return None;
        }
        render::show(
            ui,
            &doc,
            &mut self.view,
            &mut self.images,
            &mut self.mermaid,
            self.diagrams,
            source,
        )
    }

    /// Lets go of everything read: the preview closed.
    pub fn release(&mut self) {
        let docs = std::mem::take(&mut self.docs);
        crate::worker::free_on_thread(docs);
        self.parsing = None;
        self.view = PreviewState::default();
        self.images.clear();
        self.mermaid.clear();
    }

    /// How many documents are kept read, for tests.
    pub fn kept_docs(&self) -> usize {
        self.docs.len()
    }

    /// Whether `text` has been read, so the next frame draws it, for tests.
    #[cfg(test)]
    pub fn has_doc(&self, text: &Arc<str>) -> bool {
        self.docs
            .iter()
            .any(|(weak, _)| std::ptr::addr_eq(weak.as_ptr(), Arc::as_ptr(text)))
    }
}
