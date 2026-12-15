//! The information card of the selected commit: message, who wrote and committed it and when,
//! the branches and tags on it, its parents and a summary of the changed files.

use crate::icons::*;
use crate::inspector::{InspectorAction, InspectorState};
use crate::theme::*;
use chrono::{DateTime, Local};
use ctrlgit_core::types::{CommitDetail, RepoState};
use egui::{Color32, Sense, Stroke, Ui, vec2};

/// "Wed 22 Oct 2026, 19:48" in local time.
pub fn format_date(timestamp: i64) -> String {
    DateTime::from_timestamp(timestamp, 0)
        .map(|date| {
            date.with_timezone(&Local)
                .format("%a %d %b %Y, %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

/// "just now", "5 minutes ago", "3 hours ago", "2 days ago", "4 months ago", "2 years ago".
pub fn relative_age(timestamp: i64, now: i64) -> String {
    let seconds = (now - timestamp).max(0);
    let (value, unit) = match seconds {
        0..60 => return "just now".to_string(),
        60..3_600 => (seconds / 60, "minute"),
        3_600..86_400 => (seconds / 3_600, "hour"),
        86_400..2_592_000 => (seconds / 86_400, "day"),
        2_592_000..31_536_000 => (seconds / 2_592_000, "month"),
        _ => (seconds / 31_536_000, "year"),
    };
    format!("{value} {unit}{} ago", if value == 1 { "" } else { "s" })
}

/// The part of a commit message after its subject line.
pub fn message_description(message: &str) -> &str {
    message
        .split_once('\n')
        .map(|(_, rest)| rest.trim())
        .unwrap_or("")
}

pub fn avatar(ui: &mut Ui, name: &str, email: &str, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    crate::avatars::paint_avatar(ui.painter(), rect.center(), size / 2.0, name, email);
}

/// One person row: avatar, name and email, and the date with its age underneath.
fn person_row(ui: &mut Ui, role: &str, name: &str, email: &str, date: i64, now: i64) {
    ui.horizontal(|ui| {
        avatar(ui, name, email, 32.0);
        ui.add_space(4.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.horizontal(|ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(name)
                            .font(font_body())
                            .strong()
                            .color(text_bright()),
                    )
                    .truncate(),
                )
                .on_hover_text(format!("{role}: {name} <{email}>"));
            });
            ui.add(
                egui::Label::new(
                    egui::RichText::new(email)
                        .font(font_small())
                        .color(text_muted()),
                )
                .truncate(),
            );
            ui.add(
                egui::Label::new(
                    egui::RichText::new(format!(
                        "{role} {} · {}",
                        format_date(date),
                        relative_age(date, now)
                    ))
                    .font(font_small())
                    .color(text_dim()),
                )
                .truncate(),
            );
        });
    });
}

fn chip(ui: &mut Ui, icon: Codicon, text: &str, color: Color32) -> egui::Response {
    crate::fit::chip(ui, icon, text, color, font_small())
}

fn small_heading(ui: &mut Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .font(font_small())
            .color(text_dim()),
    );
}

/// The description scrolls once it is taller than `state.message_height` and shrinks to fit when
/// it is shorter. The handle below it sets that height; double-click restores the default.
/// Whatever the saved height, it never takes more than `room`, so the people, the parents and the
/// changed files stay on screen.
fn message_body(ui: &mut Ui, state: &mut InspectorState, hash: &str, description: &str, room: f32) {
    let max_height = state
        .message_height
        .clamp(MESSAGE_MIN_HEIGHT, MESSAGE_MAX_HEIGHT)
        .min(room.max(MESSAGE_MIN_HEIGHT));
    let output = ui
        .scope(|ui| {
            // A solid bar, shown whenever the message is cut off, not only on hover.
            ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
            egui::ScrollArea::vertical()
                .id_salt(("commit_message", hash))
                .max_height(max_height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(description)
                                .font(font_small())
                                .color(text_muted()),
                        )
                        .wrap(),
                    );
                })
        })
        .inner;
    let overflows = output.content_size.y > output.inner_rect.height() + 1.0;

    let (rect, handle) =
        ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::click_and_drag());
    handle.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Splitter, true, "Resize commit message")
    });
    let handle =
        handle.on_hover_text("Drag to show more or less of the message (double-click to reset)");
    let active = handle.hovered() || handle.dragged();
    if active {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    // A short grip, more visible while the message is cut off or the handle is in use.
    let color = if active {
        accent()
    } else if overflows {
        text_dim()
    } else {
        border()
    };
    let center = rect.center();
    ui.painter().line_segment(
        [center - vec2(14.0, 0.0), center + vec2(14.0, 0.0)],
        Stroke::new(if active { 2.0 } else { 1.5 }, color),
    );
    // The height follows the pointer from where the drag began, not frame deltas: egui may lay a
    // frame out twice, and adding the delta on each pass would run ahead of the mouse.
    let start_id = handle.id.with("start_height");
    if handle.drag_started() {
        // Starting from what is shown, so a short message does not need a long drag to react.
        let shown = output.inner_rect.height().min(max_height);
        ui.data_mut(|data| data.insert_temp(start_id, shown));
    }
    if handle.dragged() {
        let start = ui
            .data(|data| data.get_temp::<f32>(start_id))
            .unwrap_or(max_height);
        let origin = ui.input(|input| input.pointer.press_origin());
        if let (Some(origin), Some(pointer)) = (origin, handle.interact_pointer_pos()) {
            state.message_height =
                (start + pointer.y - origin.y).clamp(MESSAGE_MIN_HEIGHT, MESSAGE_MAX_HEIGHT);
        }
    }
    if handle.drag_stopped() {
        state.message_height_changed = true;
    }
    if handle.double_clicked() {
        state.message_height = ctrlgit_core::config::default_commit_message_height();
        state.message_height_changed = true;
    }
}

/// The links of a commit's card, found once: its page on the repository's service and the
/// references of its message (`#123`, `!45`, the user's Jira keys).
#[derive(Debug, Clone, PartialEq)]
pub struct CommitLinks {
    hash: String,
    rules: Vec<ctrlgit_core::autolinks::AutolinkRule>,
    remotes: Vec<ctrlgit_core::types::RemoteDetail>,
    /// The service the commit has a page on (`GitHub`), if any.
    service: Option<&'static str>,
    links: Vec<ctrlgit_core::autolinks::Autolink>,
}

impl CommitLinks {
    fn of(state: &InspectorState, repo: &RepoState, d: &CommitDetail) -> Self {
        let info = ctrlgit_core::forge::forge_remote_from_remotes(&repo.remote_details)
            .filter(|info| info.provider != ctrlgit_core::ForgeProvider::None);
        let message = if d.body.is_empty() {
            &d.subject
        } else {
            &d.body
        };
        Self {
            hash: d.hash.clone(),
            rules: state.autolink_rules.clone(),
            remotes: repo.remote_details.clone(),
            service: info.as_ref().map(|info| info.provider.name()),
            links: ctrlgit_core::autolinks::autolinks(
                message,
                info.as_ref(),
                &state.autolink_rules,
            ),
        }
    }

    fn fresh(&self, state: &InspectorState, repo: &RepoState, hash: &str) -> bool {
        self.hash == hash
            && self.rules == state.autolink_rules
            && self.remotes == repo.remote_details
    }
}

/// The card's *Links* row: the commit on its service (open, copy its address) and the
/// references of its message, each opened in the browser.
fn links_row(
    ui: &mut Ui,
    state: &mut InspectorState,
    repo: &RepoState,
    d: &CommitDetail,
) -> Option<InspectorAction> {
    if !state
        .commit_links
        .as_ref()
        .is_some_and(|links| links.fresh(state, repo, &d.hash))
    {
        state.commit_links = Some(CommitLinks::of(state, repo, d));
    }
    let found = state.commit_links.as_ref()?;
    if found.service.is_none() && found.links.is_empty() {
        return None;
    }
    let mut action = None;
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        small_heading(ui, "Links");
        if let Some(service) = found.service {
            let open = ui
                .link(format!("On {service}"))
                .on_hover_text(format!("Open the commit's page on {service}"));
            if open.clicked() {
                action = Some(InspectorAction::OpenCommitOnService(d.hash.clone()));
            }
            let copy = ui.small_button(COPY_LINK).on_hover_text(format!(
                "Copy the address of the commit's page on {service}"
            ));
            if copy.clicked() {
                action = Some(InspectorAction::CopyCommitLink(d.hash.clone()));
            }
        }
        for link in &found.links {
            if ui.link(&link.text).on_hover_text(&link.url).clicked() {
                action = Some(InspectorAction::OpenLink(link.url.clone()));
            }
        }
    });
    action
}

/// The card's button that copies the address of the commit's page.
pub const COPY_LINK: &str = crate::labels::COPY_COMMIT_LINK;

const MESSAGE_MIN_HEIGHT: f32 = 32.0;
const MESSAGE_MAX_HEIGHT: f32 = 1200.0;

/// Renders the card; clicking a parent asks to select it.
pub fn render_commit_info(
    ui: &mut Ui,
    state: &mut InspectorState,
    repo: &RepoState,
    d: &CommitDetail,
) -> Option<InspectorAction> {
    let mut action = None;
    let now = chrono::Utc::now().timestamp();

    ui.add_space(4.0);
    // A huge subject or description scrolls inside a share of the panel instead of pushing the rest
    // of the card (and the file list) out of view.
    let panel_height = ui.available_height();
    let subject_room = (panel_height * 0.2).clamp(MESSAGE_MIN_HEIGHT, 120.0);
    // A stash's title is what was typed for it; what git adds goes below, quieter.
    let (title, git_part) = if repo.stashes.iter().any(|stash| stash.hash == d.hash) {
        ctrlgit_core::types::split_stash_message(&d.subject)
    } else {
        (d.subject.as_str(), "")
    };
    ui.scope(|ui| {
        ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
        egui::ScrollArea::vertical()
            .id_salt(("commit_subject", &d.hash))
            .max_height(subject_room)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(title)
                            .font(font_heading())
                            .strong()
                            .color(text_bright()),
                    )
                    .wrap(),
                );
                if !git_part.is_empty() {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(git_part)
                                .font(font_small())
                                .color(text_dim()),
                        )
                        .wrap(),
                    );
                }
            });
    });
    let description = message_description(&d.body);
    if !description.is_empty() {
        ui.add_space(2.0);
        message_body(ui, state, &d.hash, description, panel_height * 0.35);
    }
    // A stash has no page, and its message is git's.
    if !repo.stashes.iter().any(|stash| stash.hash == d.hash)
        && let Some(chosen) = links_row(ui, state, repo, d)
    {
        action = Some(chosen);
    }
    ui.add_space(8.0);

    person_row(ui, "Authored", &d.author, &d.email, d.date, now);
    // The committer only differs after a rebase, cherry-pick or amend by someone else.
    let committed_apart = d.committer != d.author
        || d.committer_email != d.email
        || (d.commit_date - d.date).abs() > 60;
    if committed_apart && !d.committer.is_empty() {
        ui.add_space(6.0);
        person_row(
            ui,
            "Committed",
            &d.committer,
            &d.committer_email,
            d.commit_date,
            now,
        );
    }

    // Signature status (GPG / SSH verification badge)
    if d.signature_status.is_signed() {
        ui.add_space(8.0);
        let (badge_label, badge_color, icon, hover_desc) = match d.signature_status {
            ctrlgit_core::types::SignatureStatus::Good => (
                "Verified",
                success(),
                Codicon::Lock,
                "Cryptographic signature is valid and trusted.",
            ),
            ctrlgit_core::types::SignatureStatus::GoodUntrusted => (
                "Signed (untrusted key)",
                text_muted(),
                Codicon::Lock,
                "Cryptographic signature is valid, but the key has unknown validity or trust.",
            ),
            ctrlgit_core::types::SignatureStatus::Bad => (
                "Invalid Signature",
                danger(),
                Codicon::Error,
                "Cryptographic signature is invalid or corrupted!",
            ),
            ctrlgit_core::types::SignatureStatus::Expired => (
                "Signature Expired",
                warning(),
                Codicon::Warning,
                "The signature has expired.",
            ),
            ctrlgit_core::types::SignatureStatus::ExpiredKey => (
                "Key Expired",
                warning(),
                Codicon::Warning,
                "Signature was made by an expired key.",
            ),
            ctrlgit_core::types::SignatureStatus::RevokedKey => (
                "Key Revoked",
                danger(),
                Codicon::Error,
                "Signature was made by a revoked key!",
            ),
            ctrlgit_core::types::SignatureStatus::Error => (
                "Unverified",
                warning(),
                Codicon::Warning,
                "The signature could not be checked. A GPG signature needs the signer's public key in your keyring (import it with gpg --import); an SSH signature needs gpg.ssh.allowedSignersFile set to a file listing the SSH keys you trust.",
            ),
            ctrlgit_core::types::SignatureStatus::None => ("", text_muted(), Codicon::Lock, ""),
        };

        ui.horizontal(|ui| {
            small_heading(ui, "Signature");
            let mut tooltip = hover_desc.to_string();
            if let Some(signer) = &d.signer {
                tooltip.push_str(&format!("\nSigner: {signer}"));
            }
            if let Some(key) = &d.key {
                tooltip.push_str(&format!("\nKey ID: {key}"));
            }
            chip(ui, icon, badge_label, badge_color).on_hover_text(tooltip);
        });
    }

    // Branches and tags on this commit.
    let branches: Vec<&str> = repo
        .branches
        .iter()
        .filter(|b| b.hash == d.hash)
        .map(|b| b.name.as_str())
        .collect();
    let remotes: Vec<&str> = repo
        .remote_branches
        .iter()
        .filter(|b| b.hash == d.hash)
        .map(|b| b.name.as_str())
        .collect();
    let tags: Vec<&str> = repo
        .tags
        .iter()
        .filter(|t| t.hash == d.hash)
        .map(|t| t.name.as_str())
        .collect();
    if !branches.is_empty() || !remotes.is_empty() || !tags.is_empty() {
        ui.add_space(8.0);
        small_heading(ui, "On");
        ui.horizontal_wrapped(|ui| {
            for name in branches {
                chip(ui, Codicon::GitBranch, name, accent());
            }
            for name in remotes {
                chip(ui, Codicon::Cloud, name, text_muted());
            }
            for name in tags {
                chip(ui, Codicon::Tag, name, warning());
            }
        });
    }

    // Parents: one, or two (or more) for a merge; clicking one selects it.
    // A stash's other parents are git's snapshots of the index and untracked files: only the
    // commit it was saved on means something.
    let is_stash = repo.stashes.iter().any(|stash| stash.hash == d.hash);
    let parents = if is_stash {
        &d.parents[..d.parents.len().min(1)]
    } else {
        &d.parents[..]
    };
    if !parents.is_empty() {
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            small_heading(
                ui,
                if is_stash {
                    "Saved on"
                } else if parents.len() > 1 {
                    "Merge of"
                } else {
                    "Parent"
                },
            );
            for parent in parents {
                let short = &parent[..7.min(parent.len())];
                let response = ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new(short).font(font_code()).color(info()),
                        )
                        .frame(false),
                    )
                    .on_hover_text(format!("Select parent {parent}"));
                if response.clicked() {
                    action = Some(InspectorAction::SelectCommit(parent.clone()));
                }
            }
        });
    }

    // What changed, by kind, in the same colours as the file list.
    let count = |status: &str| d.files.iter().filter(|file| file.status == status).count();
    let kinds = [
        ("added", count("A"), success()),
        ("modified", count("M"), warning()),
        ("deleted", count("D"), danger()),
        ("renamed", count("R"), purple()),
        (
            "untracked",
            d.untracked.as_ref().map_or(0, |u| u.files.len()),
            text_secondary(),
        ),
    ];
    if kinds.iter().any(|(_, n, _)| *n > 0) {
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            small_heading(ui, "Changes");
            for (label, n, color) in kinds {
                if n > 0 {
                    ui.label(
                        egui::RichText::new(format!("{n} {label}"))
                            .font(font_small())
                            .color(color),
                    );
                }
            }
        });
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ages_read_naturally() {
        let now = 1_000_000_000;
        assert_eq!(relative_age(now - 20, now), "just now");
        assert_eq!(relative_age(now - 60, now), "1 minute ago");
        assert_eq!(relative_age(now - 5 * 3_600, now), "5 hours ago");
        assert_eq!(relative_age(now - 2 * 86_400, now), "2 days ago");
        assert_eq!(relative_age(now - 400 * 86_400, now), "1 year ago");
        assert_eq!(
            relative_age(now + 100, now),
            "just now",
            "clock skew is not negative"
        );
    }

    #[test]
    fn the_description_leaves_the_subject_out() {
        assert_eq!(message_description("subject"), "");
        assert_eq!(
            message_description("subject\n\nwhy it changed\nmore"),
            "why it changed\nmore"
        );
    }
}
