//! The Compare tab's revision picker: a field with the references and commits that match what is
//! typed, best first.

use super::*;

fn ref_match_rank(name: &str, query: &str) -> Option<(u8, usize)> {
    if query.is_empty() {
        return Some((3, 0));
    }
    let lower = name.to_lowercase();
    if lower == query {
        Some((0, 0))
    } else if lower.starts_with(query) {
        Some((1, lower.len()))
    } else {
        lower.find(query).map(|pos| (2, pos))
    }
}

fn commit_match_rank(c: &Row, query: &str) -> Option<(u8, usize)> {
    if query.is_empty() {
        return Some((3, 0));
    }
    let hash_lower = c.hash.to_lowercase();
    if hash_lower.starts_with(query) {
        return Some((0, 0));
    }
    let subj_lower = c.subject.to_lowercase();
    if subj_lower.starts_with(query) {
        return Some((1, 0));
    }
    if let Some(pos) = subj_lower.find(query) {
        return Some((2, pos));
    }
    let auth_lower = c.author.to_lowercase();
    if auth_lower.starts_with(query) {
        return Some((2, 10));
    }
    if let Some(pos) = auth_lower.find(query) {
        return Some((3, pos));
    }
    None
}

/// One choice of the Compare tab's revision picker.
struct RefChoice {
    group: &'static str,
    icon: Codicon,
    color: egui::Color32,
    label: String,
    /// What picking it puts in the field.
    value: String,
}

/// The picker's choices matching `query`, best first within each group: what was typed, tags,
/// local and remote branches, stashes and commits.
fn ref_choices(query: &str, typed: &str, repo: Option<&RepoState>) -> Vec<RefChoice> {
    let mut choices = Vec::new();
    let working_tree = ctrlgit_core::ops::WORKING_TREE;
    if typed != working_tree && (query.is_empty() || working_tree.to_lowercase().contains(query)) {
        choices.push(RefChoice {
            group: "Working Tree",
            icon: Codicon::Edit,
            color: warning(),
            label: "Working Tree (the files on disk, uncommitted changes included)".to_string(),
            value: working_tree.to_string(),
        });
    }
    if !query.is_empty() {
        choices.push(RefChoice {
            group: "",
            icon: Codicon::Check,
            color: success(),
            label: format!("Use: \"{}\"", typed),
            value: typed.to_string(),
        });
    }
    let Some(repo) = repo else { return choices };
    // A branch is picked as git reads it: in full when a tag has its name, or, for a remote
    // branch, a local branch (`crate::branch_menu::branch_revision`).
    let revisions = crate::branch_menu::BranchRevisions::new(repo);
    let mut push_refs = |group: &'static str,
                         icon: Codicon,
                         color: egui::Color32,
                         names: Vec<&str>,
                         branches: Option<bool>| {
        let mut ranked: Vec<(&str, (u8, usize))> = names
            .into_iter()
            .filter_map(|name| ref_match_rank(name, query).map(|rank| (name, rank)))
            .collect();
        ranked.sort_by(|(a, ra), (b, rb)| ra.cmp(rb).then_with(|| a.cmp(b)));
        choices.extend(ranked.into_iter().map(|(name, _)| RefChoice {
            group,
            icon,
            color,
            label: name.to_string(),
            value: match branches {
                Some(remote) => revisions.revision(name, remote),
                None => name.to_string(),
            },
        }));
    };
    push_refs(
        "Tags",
        Codicon::Tag,
        warning(),
        repo.tags.iter().map(|t| t.name.as_str()).collect(),
        None,
    );
    push_refs(
        "Local Branches",
        Codicon::GitBranch,
        accent(),
        repo.branches.iter().map(|b| b.name.as_str()).collect(),
        Some(false),
    );
    push_refs(
        "Remote Branches",
        Codicon::Cloud,
        info(),
        repo.remote_branches
            .iter()
            .map(|b| b.name.as_str())
            .collect(),
        Some(true),
    );
    let stashes = repo.stashes.iter().filter(|st| {
        query.is_empty()
            || st.r#ref.to_lowercase().contains(query)
            || st.message.to_lowercase().contains(query)
    });
    choices.extend(stashes.map(|st| RefChoice {
        group: "Stashes",
        icon: Codicon::Stash,
        color: accent(),
        label: format!("{}  {}", st.r#ref, st.message),
        value: st.r#ref.clone(),
    }));
    let mut commits: Vec<(&Row, (u8, usize))> = if query.is_empty() {
        repo.rows
            .iter()
            .filter(|r| !is_virtual_row(r))
            .take(25)
            .map(|r| (&**r, (3, 0)))
            .collect()
    } else {
        repo.rows
            .iter()
            .filter(|r| !is_virtual_row(r))
            .filter_map(|c| commit_match_rank(c, query).map(|rank| (&**c, rank)))
            .take(60)
            .collect()
    };
    commits.sort_by_key(|(_, ra)| *ra);
    choices.extend(commits.into_iter().map(|(c, _)| {
        let short = &c.hash[..7.min(c.hash.len())];
        RefChoice {
            group: "Commits",
            icon: Codicon::GitCommit,
            color: text_muted(),
            label: format!("{} {}", short, c.subject),
            value: short.to_string(),
        }
    }));
    choices
}

/// Rows of the graph that are not commits (the working tree's changes).
fn is_virtual_row(row: &Row) -> bool {
    row.hash == "WORKTREE" || row.hash.len() < 7
}

/// A revision field of the Compare tab with its list of references, filtered as it is typed:
/// Up/Down move through the list, Enter picks (what was typed, unless a row was moved to),
/// Esc closes it. Returns whether a revision was committed to.
pub(super) fn render_ref_picker(
    ui: &mut egui::Ui,
    id_source: &str,
    selected: &mut String,
    is_open: &mut bool,
    repo: Option<&RepoState>,
) -> bool {
    let mut changed = false;
    let field_w = 230.0;

    let current_icon = if selected == ctrlgit_core::ops::WORKING_TREE {
        Codicon::Edit
    } else if repo.is_some_and(|r| r.tags.iter().any(|t| &t.name == selected)) {
        Codicon::Tag
    } else if selected.starts_with("refs/remotes/")
        || repo.is_some_and(|r| {
            // A local branch named like a remote branch is what the name means.
            !r.branches.iter().any(|b| &b.name == selected)
                && r.remote_branches.iter().any(|b| &b.name == selected)
        })
    {
        Codicon::Cloud
    } else if selected.starts_with("stash@{") {
        Codicon::Stash
    } else if selected.chars().all(|c| c.is_ascii_hexdigit()) && selected.len() >= 4 {
        Codicon::GitCommit
    } else {
        Codicon::GitBranch
    };

    let start_pos = ui.cursor().min;
    let edit_id = ui.make_persistent_id(id_source);
    // The row moved to with the keyboard, if any.
    let highlight_id = edit_id.with("highlight");
    let mut highlight: Option<usize> = ui.data(|d| d.get_temp(highlight_id)).flatten();
    let s_query = selected.trim().to_lowercase();
    let choices = if *is_open {
        ref_choices(&s_query, selected.trim(), repo)
    } else {
        Vec::new()
    };
    let mut moved = false;

    ui.horizontal(|ui| {
        let (icon_rect, _) = ui.allocate_exact_size(crate::theme::icon_size(), Sense::hover());
        paint_codicon(ui.painter(), icon_rect, current_icon, accent());

        let has_focus = ui.memory(|m| m.has_focus(edit_id));
        if has_focus && *is_open && !choices.is_empty() {
            let (down, up) = ui.input_mut(|i| {
                (
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                )
            });
            if down {
                // The first move goes to the first reference, past "Use: <typed>".
                let first = usize::from(choices.len() > 1 && choices[0].group.is_empty());
                highlight = Some(highlight.map_or(first, |h| (h + 1).min(choices.len() - 1)));
                moved = true;
            } else if up {
                highlight = highlight.and_then(|h| h.checked_sub(1));
                moved = true;
            }
        }

        let text_resp = ui.add(
            egui::TextEdit::singleline(selected)
                .id(edit_id)
                .desired_width(field_w - 40.0)
                .hint_text("Branch, tag, stash or SHA..."),
        );

        // Typing only filters the list: the comparison runs on Enter, a pick or leaving the field.
        if text_resp.changed() {
            *is_open = true;
            highlight = None;
        }

        if text_resp.gained_focus() {
            *is_open = true;
            highlight = None;
        }

        if text_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            if let Some(choice) = highlight.and_then(|h| choices.get(h)) {
                *selected = choice.value.clone();
            }
            *is_open = false;
            changed = true;
        }

        let (toggle_rect, toggle_resp) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
        if toggle_resp.hovered() {
            ui.painter().rect_filled(
                toggle_rect,
                CornerRadius::same(crate::theme::RADIUS_SMALL),
                bg_hover(),
            );
        }
        paint_codicon(
            ui.painter(),
            toggle_rect,
            if *is_open {
                Codicon::ChevronUp
            } else {
                Codicon::ChevronDown
            },
            text_muted(),
        );
        if toggle_resp
            .on_hover_text("Branches, Tags, Stashes and Commits")
            .clicked()
        {
            *is_open = !*is_open;
            if *is_open {
                ui.memory_mut(|m| m.request_focus(edit_id));
            }
        }
    });

    if *is_open {
        let popup_pos = start_pos + vec2(0.0, 26.0);
        let popup_width = 380.0;
        let popup_id = ui.make_persistent_id(format!("{}_popup", id_source));
        let row_h = ui_px(20.0);
        let header_h = ui_px(18.0);
        let mut groups = 0;
        let mut last_group = None;
        for choice in &choices {
            if !choice.group.is_empty() && last_group != Some(choice.group) {
                groups += 1;
            }
            last_group = Some(choice.group);
        }
        // An area keeps the size it had: tell it the size of what it shows now.
        let content_h = (choices.len() as f32 * row_h + groups as f32 * header_h).max(row_h);
        let list_h = content_h.min(340.0);

        let area_resp = egui::Area::new(popup_id)
            .order(egui::Order::Foreground)
            .fixed_pos(popup_pos)
            .show(ui.ctx(), |ui| {
                egui::Frame::menu(ui.style())
                    .fill(chrome())
                    .stroke(Stroke::new(1.0, border()))
                    .corner_radius(CornerRadius::same(4))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 4],
                        blur: 12,
                        spread: 0,
                        color: egui::Color32::from_black_alpha(180),
                    })
                    .inner_margin(egui::Margin::same(6))
                    .show(ui, |ui| {
                        ui.set_width(popup_width);
                        ui.set_min_height(list_h);

                        egui::ScrollArea::vertical()
                            .max_height(340.0)
                            .min_scrolled_height(list_h)
                            .id_salt(format!("{}_scroll", id_source))
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                let mut last_group = None;
                                for (idx, choice) in choices.iter().enumerate() {
                                    if !choice.group.is_empty() && last_group != Some(choice.group)
                                    {
                                        let count = choices
                                            .iter()
                                            .filter(|c| c.group == choice.group)
                                            .count();
                                        let (rect, _) = ui.allocate_exact_size(
                                            vec2(ui.available_width(), header_h),
                                            Sense::hover(),
                                        );
                                        ui.painter().text(
                                            pos2(rect.left() + 2.0, rect.center().y + 1.0),
                                            Align2::LEFT_CENTER,
                                            format!("{} ({})", choice.group, count),
                                            font_small(),
                                            text_dim(),
                                        );
                                    }
                                    last_group = Some(choice.group);
                                    // "Use: <typed>" is always what was typed: not marked as picked.
                                    let is_curr = !choice.group.is_empty()
                                        && selected.as_str() == choice.value.as_str();
                                    let is_highlighted = highlight == Some(idx);
                                    let (row_r, resp) = ui.allocate_exact_size(
                                        vec2(ui.available_width(), row_h),
                                        Sense::click(),
                                    );
                                    if is_highlighted {
                                        ui.painter().rect_filled(
                                            row_r,
                                            CornerRadius::same(crate::theme::RADIUS_SMALL),
                                            bg_selected(),
                                        );
                                        ui.painter().rect_stroke(
                                            row_r,
                                            CornerRadius::same(crate::theme::RADIUS_SMALL),
                                            Stroke::new(1.0, accent()),
                                            egui::StrokeKind::Inside,
                                        );
                                        if moved {
                                            resp.scroll_to_me(None);
                                        }
                                    } else if is_curr {
                                        ui.painter().rect_filled(
                                            row_r,
                                            CornerRadius::same(crate::theme::RADIUS_SMALL),
                                            bg_selected(),
                                        );
                                    } else if resp.hovered() {
                                        ui.painter().rect_filled(
                                            row_r,
                                            CornerRadius::same(crate::theme::RADIUS_SMALL),
                                            bg_hover(),
                                        );
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    let ic_r = Rect::from_min_size(
                                        pos2(row_r.left() + 4.0, row_r.center().y - 6.0),
                                        vec2(12.0, 12.0),
                                    );
                                    paint_codicon(ui.painter(), ic_r, choice.icon, choice.color);
                                    let text_left = ic_r.right() + 6.0;
                                    let clip = ui.painter().with_clip_rect(Rect::from_min_max(
                                        pos2(text_left, row_r.top()),
                                        row_r.max,
                                    ));
                                    let font =
                                        if choice.group == "Commits" || choice.group == "Stashes" {
                                            font_small()
                                        } else {
                                            font_body()
                                        };
                                    let color = if choice.group.is_empty() {
                                        accent()
                                    } else if is_curr || is_highlighted {
                                        text_bright()
                                    } else {
                                        text_primary()
                                    };
                                    clip.text(
                                        pos2(text_left, row_r.center().y),
                                        Align2::LEFT_CENTER,
                                        &choice.label,
                                        font,
                                        color,
                                    );
                                    if resp.clicked() {
                                        *selected = choice.value.clone();
                                        *is_open = false;
                                        changed = true;
                                    }
                                }
                                if choices.is_empty() {
                                    ui.label(
                                        egui::RichText::new("No matching references")
                                            .font(font_small())
                                            .color(text_muted()),
                                    );
                                }
                            });
                    });
            });

        // Close on click outside or Escape
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            *is_open = false;
        } else if ui.input(|i| i.pointer.any_pressed())
            && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
            && !area_resp.response.rect.contains(pos)
            && (pos.x < start_pos.x
                || pos.x > start_pos.x + field_w
                || pos.y < start_pos.y
                || pos.y > start_pos.y + 26.0)
        {
            *is_open = false;
        }
    }
    if changed || !*is_open {
        highlight = None;
    }
    ui.data_mut(|d| d.insert_temp(highlight_id, highlight));

    changed
}
