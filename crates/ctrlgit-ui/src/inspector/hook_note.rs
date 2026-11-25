//! The note that says a repository hook stopped what CtrlGit asked git to do: which hook, the
//! last lines it printed, and the ways on — run it again without the hooks this once, open the
//! folder the hooks are in, the whole output in the Git Console. Drawn in line, in the warning
//! colour, where the user is looking (the operation panel, above the graph): never a dialog.
//! CtrlGit never removes or changes a hook: they belong to the repository.

use crate::buttons::tinted_button;
use crate::icons::*;
use crate::theme::*;
use ctrlgit_core::hooks::{HookStop, HookedOperation, RepoHooks};
use egui::{CornerRadius, Sense, Stroke, Ui, vec2};

/// What was clicked in the note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookNoteClick {
    /// *Continue / Commit / Push / Retry without hooks*.
    WithoutHooks,
    OpenFolder,
    ShowOutput,
    /// "Always skip hooks when replaying commits…": the setting's page.
    Settings,
    Dismiss,
}

/// The way on the note offers first.
pub struct WithoutHooks<'a> {
    pub label: &'a str,
    pub tooltip: &'a str,
    pub enabled: bool,
}

/// The sentence under the title: what hooks are, and the two ways on.
pub const HOOKS_BELONG_TO_THE_REPOSITORY: &str = "Hooks are scripts of this repository: CtrlGit never removes or changes them. Skip them this once, or change them in their folder.";

/// Draws the note: `title` ("The 'commit-msg' hook (husky) stopped Continue Rebase"), the hook's
/// last lines, `detail` (what *Retry* runs with), then the buttons. `settings_link` adds the
/// link to *Skip hooks when replaying commits*; `dismiss` a *Dismiss* button.
pub fn hook_note(
    ui: &mut Ui,
    title: &str,
    stop: &HookStop,
    detail: Option<&str>,
    without: Option<WithoutHooks<'_>>,
    settings_link: bool,
    dismiss: bool,
) -> Option<HookNoteClick> {
    let mut clicked = None;
    egui::Frame::new()
        .fill(mix(bg_primary(), warning(), 0.12))
        .stroke(Stroke::new(1.0, mix(bg_primary(), warning(), 0.55)))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (icon, _) = ui.allocate_exact_size(icon_size(), Sense::hover());
                paint_codicon(ui.painter(), icon, Codicon::Warning, warning());
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(title)
                            .font(font_body())
                            .strong()
                            .color(text_bright()),
                    )
                    .wrap(),
                );
            });
            if !stop.tail.is_empty() {
                ui.add_space(2.0);
                for line in &stop.tail {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(line)
                                .font(font_code())
                                .color(text_primary()),
                        )
                        .truncate(),
                    )
                    .on_hover_text(line);
                }
            }
            if let Some(detail) = detail {
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(detail)
                            .font(font_small())
                            .color(text_primary()),
                    )
                    .truncate(),
                )
                .on_hover_text(detail);
            }
            ui.add_space(2.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(HOOKS_BELONG_TO_THE_REPOSITORY)
                        .font(font_small())
                        .color(text_muted()),
                )
                .wrap(),
            );
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if let Some(without) = without
                    && ui
                        .add_enabled(without.enabled, tinted_button(without.label, warning()))
                        .on_hover_text(without.tooltip)
                        .on_disabled_hover_text(without.tooltip)
                        .clicked()
                {
                    clicked = Some(HookNoteClick::WithoutHooks);
                }
                if ui
                    .button("Open Hooks Folder")
                    .on_hover_text(
                        "Open the folder of this repository's hooks, to read or change them",
                    )
                    .clicked()
                {
                    clicked = Some(HookNoteClick::OpenFolder);
                }
                if ui
                    .button("Show Output")
                    .on_hover_text("Open the Git Console, with everything git and the hook printed")
                    .clicked()
                {
                    clicked = Some(HookNoteClick::ShowOutput);
                }
                if dismiss && ui.button("Dismiss").clicked() {
                    clicked = Some(HookNoteClick::Dismiss);
                }
            });
            if settings_link {
                ui.add_space(2.0);
                if ui
                    .link(
                        egui::RichText::new("Always skip hooks when replaying commits…")
                            .font(font_small()),
                    )
                    .on_hover_text(
                        "Settings → Git & Identity → Skip hooks when replaying commits: rebase, \
                         cherry-pick and revert then run without the repository's hooks",
                    )
                    .clicked()
                {
                    clicked = Some(HookNoteClick::Settings);
                }
            }
        });
    clicked
}

/// The discreet line shown before anything fails: "Hooks run here: prepare-commit-msg,
/// commit-msg", with what they are in the tooltip. Nothing when none of `operation`'s run here.
pub fn hooks_run_here(ui: &mut Ui, hooks: &RepoHooks, operation: HookedOperation) {
    let run = hooks.run_by(operation);
    if run.is_empty() {
        return;
    }
    let names: Vec<&str> = run.iter().map(|hook| hook.name.as_str()).collect();
    let text = format!("Hooks run here: {}", names.join(", "));
    let detail: Vec<String> = run
        .iter()
        .map(|hook| match hook.manager {
            Some(manager) => format!("{} — {} ({})", hook.name, hook.path, manager.label()),
            None => format!("{} — {}", hook.name, hook.path),
        })
        .collect();
    let tooltip = format!(
        "Git runs these hooks of the repository for this operation; one that fails stops it, and \
         CtrlGit then says which, with the way on.\n\n{}",
        detail.join("\n")
    );
    ui.horizontal(|ui| {
        let (icon, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
        paint_codicon(ui.painter(), icon, Codicon::Info, text_dim());
        ui.add(
            egui::Label::new(
                egui::RichText::new(&text)
                    .font(font_small())
                    .color(text_dim()),
            )
            .truncate(),
        )
        .on_hover_text(tooltip);
    });
}
