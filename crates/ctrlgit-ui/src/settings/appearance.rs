//! *Appearance*, *Graph View* and *Diff, Blame & Merge*.

use super::*;

/// The day order and the clock of the graph's Date column, with how a commit made now looks.
fn render_date_format_rows(ui: &mut Ui, config: &mut CtrlGitConfig) -> bool {
    let mut changed = false;
    ui.add_space(4.0);
    setting_label(
        ui,
        "Date format",
        "How the Date column writes a commit's day",
        Key::App("ctrlgit.graph.dateFormat"),
    );
    ui.horizontal_wrapped(|ui| {
        for (value, label) in [
            ("yyyy-mm-dd", "yyyy-mm-dd"),
            ("dd/mm/yyyy", "dd/mm/yyyy"),
            ("mm/dd/yyyy", "mm/dd/yyyy"),
        ] {
            changed |= ui
                .radio_value(&mut config.graph_date_format, value.to_string(), label)
                .changed();
        }
    });
    ui.add_space(4.0);
    setting_label(
        ui,
        "Time",
        "The time after the day, in this computer's time zone",
        Key::App("ctrlgit.graph.timeFormat"),
    );
    ui.horizontal_wrapped(|ui| {
        for (value, label) in [
            ("none", "No time"),
            ("24h", "24-hour (HH:mm)"),
            ("12h", "12-hour (hh:mm AM/PM)"),
        ] {
            changed |= ui
                .radio_value(&mut config.graph_time_format, value.to_string(), label)
                .changed();
        }
    });
    let pattern = crate::graph::canvas::commit_date_pattern(
        &config.graph_date_format,
        &config.graph_time_format,
    );
    ui.label(
        egui::RichText::new(format!(
            "Example: {}",
            chrono::Local::now().format(&pattern)
        ))
        .font(font_small())
        .color(text_muted()),
    );
    changed
}

pub(super) fn render_appearance_section(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    filter: Option<&str>,
) -> bool {
    let mut changed = false;

    if matches_filter(
        filter,
        &[
            "theme",
            "dark",
            "light",
            "palette",
            "colors",
            "custom",
            "preset",
            "lane",
            "icons",
            "file icons",
            "folder",
            "material",
        ],
    ) {
        keyed_card_frame(
            ui,
            "Theme",
            "Pick a color theme, or make your own: CtrlGit keeps it whatever the system's light or dark mode",
            Key::Apps(&[
                "ctrlgit.ui.theme",
                "ctrlgit.ui.customTheme",
                "ctrlgit.ui.customTheme2",
                "ctrlgit.ui.customTheme3",
            ]),
            |ui| {
                changed |= crate::theme_picker::render_theme_picker(ui, config);
                ui.add_space(8.0);
                changed |= setting_toggle_row(
                    ui,
                    "Material file and folder icons",
                    "Icons by file type and folder name (src, tests, docs…), in the style of VS Code's Material Icon Theme; off, one file icon colored by extension and one folder icon",
                    Key::App("ctrlgit.ui.materialFileIcons"),
                    &mut config.material_file_icons,
                );
                ui.add_space(4.0);
                // Wrapped: sixteen swatches on one line, at a large font in a narrow window,
                // made the page wider than the window and cut the cards below at its right edge.
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new("Graph lanes")
                            .font(font_small())
                            .color(text_muted()),
                    );
                    for i in 0..16 {
                        let (rect, _) =
                            ui.allocate_exact_size(crate::theme::icon_size(), Sense::hover());
                        ui.painter().rect_filled(
                            rect,
                            CornerRadius::same(crate::theme::RADIUS_ROW),
                            lane_color(i),
                        );
                    }
                });
            },
        );
    }

    if matches_filter(
        filter,
        &[
            "sidebar",
            "inspector",
            "width",
            "layout",
            "panel",
            "size",
            "zoom",
            "scale",
            "font",
            "text",
            "conflict",
            "fills the window",
        ],
    ) {
        card_frame(
            ui,
            "Panel Sizing & Dimensions",
            "Adjust default workbench layout widths, visibility, splitter positions, and UI scale",
            |ui| {
                let zoom_range =
                    ctrlgit_core::config::UI_ZOOM_MIN..=ctrlgit_core::config::UI_ZOOM_MAX;
                let mut zoom_percent = (config
                    .ui_zoom_factor
                    .clamp(*zoom_range.start(), *zoom_range.end())
                    * 100.0)
                    .round();
                let zoom_percent_range = *zoom_range.start() * 100.0..=*zoom_range.end() * 100.0;
                let control_w = slider_width(
                    ui,
                    // Whole percents, as the slider steps them.
                    [
                        format!("{:.0}", zoom_percent_range.start()),
                        format!("{:.0}", zoom_percent_range.end()),
                    ],
                    "%",
                );
                labeled_row(
                    ui,
                    "Interface Zoom",
                    &format!(
                        "Scale of the whole window, at once and at the next start; each {} / {} step is 10%",
                        crate::keys::Shortcut::ZoomIn.label(),
                        crate::keys::Shortcut::ZoomOut.label()
                    ),
                    Key::App("ctrlgit.ui.zoomFactor"),
                    control_w,
                    |ui| {
                        let response = ui.add(
                            egui::Slider::new(&mut zoom_percent, zoom_percent_range)
                                .step_by(10.0)
                                .suffix("%"),
                        );
                        if response.changed() {
                            let rounded = (zoom_percent / 10.0).round() / 10.0;
                            config.ui_zoom_factor = rounded;
                            crate::theme::apply_zoom(ui.ctx(), rounded);
                            changed = true;
                        }
                    },
                );
                ui.add_space(6.0);
                // The zoom scales everything; this balances the interface's text against the
                // code's (Editor & Line Endings → Font size).
                if setting_slider_row(
                    ui,
                    "Interface Font Size",
                    "Text of toolbars, lists, panels and menus, apart from the code (Editor & Line Endings → Font size)",
                    Key::App("ctrlgit.ui.fontSize"),
                    &mut config.ui_font_size,
                    ctrlgit_core::config::UI_FONT_SIZE_RANGE,
                    " px",
                ) {
                    config.ui_font_size = (config.ui_font_size * 2.0).round() / 2.0;
                    crate::theme::set_ui_font_size(ui.ctx(), config.ui_font_size);
                    changed = true;
                }
                ui.add_space(6.0);
                changed |= setting_toggle_row(
                    ui,
                    "Show Left Sidebar",
                    &crate::keys::Shortcut::ToggleSidebar
                        .hint("Display the left sidebar for branches, remotes, tags, and stashes"),
                    Key::App("ctrlgit.showSidebar"),
                    &mut config.show_sidebar,
                );
                changed |= setting_slider_row(
                    ui,
                    "Left Sidebar Default Width",
                    "Initial width of the left navigation sidebar (branches, worktrees, remotes)",
                    Key::App("ctrlgit.sidebarWidth"),
                    &mut config.sidebar_width,
                    140.0..=600.0,
                    " px",
                );
                ui.add_space(6.0);
                changed |= setting_toggle_row(
                    ui,
                    "Show Right Inspector",
                    &crate::keys::Shortcut::ToggleInspector.hint(
                        "Display the right inspector panel for commit details and file diffs",
                    ),
                    Key::App("ctrlgit.showInspector"),
                    &mut config.show_inspector,
                );
                changed |= setting_slider_row(
                    ui,
                    "Right Inspector Default Width",
                    "Initial width of the right inspector panel (commit details, working changes)",
                    Key::App("ctrlgit.inspectorWidth"),
                    &mut config.inspector_width,
                    200.0..=750.0,
                    " px",
                );
            },
        );
    }

    if matches_filter(
        filter,
        &[
            "scroll",
            "scrolling",
            "wheel",
            "mouse",
            "trackpad",
            "touchpad",
            "speed",
        ],
    ) {
        card_frame(
            ui,
            "Scrolling",
            "How far the mouse wheel and the trackpad move the graph, lists, diffs, the editor and the terminal",
            |ui| changed |= render_scroll_speed_row(ui, config),
        );
    }

    if matches_filter(filter, &["stash", "toolbar", "scm", "quick actions"]) {
        card_frame(
            ui,
            "Git Action Bar",
            "The row of buttons under the top bar",
            |ui| {
                changed |= setting_toggle_row(
                    ui,
                    "Show Stash and Pop",
                    "The Stash and Pop buttons of the action bar (Stash's right-click offers Quick Stash and Stash Changes…)",
                    Key::App("ctrlgit.scm.stashButtons"),
                    &mut config.scm_stash_buttons,
                );
            },
        );
    }

    if matches_filter(
        filter,
        &["startup animation", "splash", "intro", "logo", "motion"],
    ) {
        card_frame(
            ui,
            "Startup",
            "What the window shows while CtrlGit starts",
            |ui| {
                changed |= render_startup_animation_row(ui, config);
            },
        );
    }

    changed
}

pub(super) fn render_graph_view_section(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    filter: Option<&str>,
) -> bool {
    let mut changed = false;

    if matches_filter(
        filter,
        &["graph", "commits", "history", "load", "limit", "pagination"],
    ) {
        card_frame(
            ui,
            "Commit History Loading",
            "Control number of commits fetched and drawn in the graph canvas",
            |ui| {
                changed |= setting_u32_slider_row_scaled(
                    ui,
                    "Initial Commits to Load",
                    "Maximum number of commits parsed and rendered on repository open",
                    Key::App("ctrlgit.graph.initialLoadCommits"),
                    &mut config.initial_load_commits,
                    50..=50_000,
                    " commits",
                    true,
                );
            },
        );
    }

    if matches_filter(
        filter,
        &[
            "column",
            "author",
            "date",
            "time",
            "format",
            "clock",
            "12h",
            "24h",
            "am/pm",
            "sha",
            "hash",
            "visibility",
            "width",
            "branch",
            "tag",
            "label",
            "ref",
        ],
    ) {
        card_frame(
            ui,
            "Graph Table Columns",
            "Toggle and resize individual table columns in the graph view",
            |ui| {
                changed |= setting_toggle_row(
                    ui,
                    "Show Branch / Tag Column",
                    "Each commit's branches and tags in a column left of the graph; off, they come before the commit message",
                    Key::App("ctrlgit.graph.showRefs"),
                    &mut config.show_refs,
                );
                if config.show_refs {
                    changed |= setting_slider_row(
                        ui,
                        "Branch / Tag Column Width",
                        "Narrower, a commit's first label is shortened, then shown as its icon; hover it for all of them",
                        Key::App("ctrlgit.graph.refsWidth"),
                        &mut config.refs_width,
                        30.0..=600.0,
                        " px",
                    );
                }

                ui.add_space(4.0);
                changed |= setting_toggle_row(
                    ui,
                    "Show Author Column",
                    "Display the commit author name column next to the commit message",
                    Key::App("ctrlgit.graph.showAuthor"),
                    &mut config.show_author,
                );
                if config.show_author {
                    changed |= setting_slider_row(
                        ui,
                        "Author Column Width",
                        "Width allocated for the commit author text",
                        Key::App("ctrlgit.graph.authorWidth"),
                        &mut config.author_width,
                        80.0..=300.0,
                        " px",
                    );
                }

                ui.add_space(4.0);
                changed |= setting_toggle_row(
                    ui,
                    "Show Date Column",
                    "The commit date beside each commit of the graph, in the date and time formats below",
                    Key::App("ctrlgit.graph.showDate"),
                    &mut config.show_date,
                );
                if config.show_date {
                    changed |= setting_slider_row(
                        ui,
                        "Date Column Width",
                        "Width allocated for the commit date text",
                        Key::App("ctrlgit.graph.dateWidth"),
                        &mut config.date_width,
                        60.0..=220.0,
                        " px",
                    );
                    changed |= render_date_format_rows(ui, config);
                }

                ui.add_space(4.0);
                changed |= setting_toggle_row(
                    ui,
                    "Show Commit SHA Column",
                    "Display the abbreviated 7-character commit hash column",
                    Key::App("ctrlgit.graph.showSha"),
                    &mut config.show_sha,
                );
                if config.show_sha {
                    changed |= setting_slider_row(
                        ui,
                        "SHA Column Width",
                        "Width allocated for the commit hash badge",
                        Key::App("ctrlgit.graph.shaWidth"),
                        &mut config.sha_width,
                        50.0..=160.0,
                        " px",
                    );
                }
            },
        );
    }

    if matches_filter(
        filter,
        &[
            "avatar", "avatars", "picture", "photo", "profile", "gravatar", "author", "initials",
            "privacy", "offline",
        ],
    ) {
        card_frame(
            ui,
            "Author Avatars",
            "Who wrote each commit at a glance",
            |ui| {
                changed |= setting_toggle_row(
                    ui,
                    "Avatars in the graph",
                    "Draw each commit as its author's round avatar in a ring of the lane's colour; merge commits stay small dots",
                    Key::App("ctrlgit.graph.avatars"),
                    &mut config.graph_avatars,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Download profile pictures",
                    "Show the picture the author set on Gravatar (or their GitHub account for GitHub's private addresses). Off, avatars show initials and no email address leaves this computer",
                    Key::App("ctrlgit.avatars.download"),
                    &mut config.avatars_download,
                );
            },
        );
    }

    if matches_filter(filter, &["branch", "color", "label", "lane"]) {
        card_frame(
            ui,
            "Branch & Lane Styling",
            "Visual decoration for branch heads and graph lines",
            |ui| {
                changed |= setting_toggle_row(
                    ui,
                    "Dynamic Branch Label Colors",
                    "Match the background of branch tags to the color of their respective graph lane",
                    Key::App("ctrlgit.graph.branchLabelColors"),
                    &mut config.graph_branch_label_colors,
                );
            },
        );
    }

    changed
}

pub(super) fn render_diff_blame_section(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    filter: Option<&str>,
) -> bool {
    let mut changed = false;

    if matches_filter(
        filter,
        &[
            "diff",
            "unified",
            "side-by-side",
            "compare",
            "context",
            "wrap",
            "word wrap",
            "lines",
            "whitespace",
            "trim",
            "tree",
            "path",
            "flat",
            "file list",
            "changed files",
            "conflict",
        ],
    ) {
        let mut show_trim_whitespace = !config.diff_ignore_trim_whitespace;
        card_frame(
            ui,
            "Diff Viewer Defaults",
            "Presentation style for file changes and commit comparisons",
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    title_label(
                        ui,
                        "Default Diff Presentation:",
                        Key::App("ctrlgit.diff.style"),
                    );
                    if ui
                        .radio_value(&mut config.diff_style, "unified".to_string(), "Unified")
                        .changed()
                    {
                        changed = true;
                    }
                    if ui
                        .radio_value(
                            &mut config.diff_style,
                            "side-by-side".to_string(),
                            "Side-by-Side (Split)",
                        )
                        .changed()
                    {
                        changed = true;
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    title_label(ui, "Default File List:", Key::App("ctrlgit.files.treeView"));
                    changed |= ui
                        .radio_value(&mut config.files_tree_view, true, "Tree")
                        .changed();
                    changed |= ui
                        .radio_value(&mut config.files_tree_view, false, "Path")
                        .changed();
                });
                ui.add_space(6.0);
                changed |= setting_toggle_row(
                    ui,
                    "Word wrap",
                    &crate::keys::Shortcut::WordWrap.hint("Wrap long lines in the diff and file views and in Compare instead of scrolling sideways"),
                    Key::App("ctrlgit.diff.wordWrap"),
                    &mut config.diff_word_wrap,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Show leading/trailing whitespace differences",
                    "Off hides changes that are only whitespace at the start or end of lines (staging single lines then needs it on)",
                    Key::App("ctrlgit.diff.ignoreTrimWhitespace"),
                    &mut show_trim_whitespace,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Collapse unchanged regions",
                    "Show 5 lines around each change; off shows the whole file with its changes",
                    Key::App("ctrlgit.flowDiff.collapseUnchanged"),
                    &mut config.flow_diff_collapse_unchanged,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Hide Left Sidebar in File Views",
                    "Hide the left sidebar while a diff, a file, its history or a comparison fills the centre; it comes back with the graph (Esc), and its button brings it back for this time",
                    Key::App("ctrlgit.diff.hideSidebar"),
                    &mut config.diff_hide_sidebar,
                );
            },
        );
        config.diff_ignore_trim_whitespace = !show_trim_whitespace;
    }

    // CtrlGit's own merge tool; the external one is in External Tools.
    if matches_filter(
        filter,
        &[
            "merge tool",
            "conflict",
            "resolve",
            "auto-resolve",
            "fill",
            "window",
        ],
    ) {
        card_frame(
            ui,
            "Merge Tool",
            "CtrlGit's merge tool, where a conflicted file opens (the external merge tool is in External Tools)",
            |ui| {
                changed |= setting_toggle_row(
                    ui,
                    "Auto-resolve trivial conflicts",
                    "Pre-select a side in the merge tool when both sides agree or only one side changed (saved only when you save)",
                    Key::App("ctrlgit.conflicts.autoResolve"),
                    &mut config.conflicts_auto_resolve,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Merge Tool Fills the Window",
                    "While a conflicted file is open in the merge tool, the left sidebar and the inspector step aside; they come back when it closes (Esc) or after the last file, and their buttons bring them back for this time",
                    Key::App("ctrlgit.conflicts.fillWindow"),
                    &mut config.conflicts_fill_window,
                );
            },
        );
    }

    if matches_filter(
        filter,
        &["markdown", "preview", "mermaid", "diagram", "readme", "md"],
    ) {
        card_frame(
            ui,
            "Markdown Preview",
            &crate::keys::Shortcut::MarkdownPreview.hint(
                "How a .md file reads in its preview (Toggle Markdown Preview in the file view)",
            ),
            |ui| {
                changed |= setting_toggle_row(
                    ui,
                    "Draw Mermaid diagrams",
                    "Show ```mermaid blocks as diagrams, drawn in the background with a time limit; off, they show as code. The preview's toolbar switches them for the session",
                    Key::App("ctrlgit.markdown.mermaidDiagrams"),
                    &mut config.markdown_mermaid_diagrams,
                );
            },
        );
    }

    if matches_filter(filter, &["blame", "author", "age", "heatmap", "whitespace"]) {
        card_frame(
            ui,
            "Git Blame",
            "Who last changed each line, with the commit and its date: Toggle Git Blame in the diff and in the file view",
            |ui| {
                changed |= setting_toggle_row(
                    ui,
                    "Show the blame button",
                    "Off, the Toggle Git Blame button of the diff and the file view is hidden, and the palette's command is off",
                    Key::App("ctrlgit.blame.enabled"),
                    &mut config.blame_enabled,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Ignore whitespace and moves in blame (-w -M)",
                    "Ignore trivial whitespace changes and moved lines when tracing commit origin",
                    Key::App("ctrlgit.blame.ignoreWhitespaceAndMoves"),
                    &mut config.blame_ignore_whitespace_and_moves,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Blame age heat-map color scale",
                    "Color-code commit lines according to recency (recent commits red/amber, older blue)",
                    Key::App("ctrlgit.fileBlame.age.enabled"),
                    &mut config.file_blame_age_enabled,
                );
                if config.file_blame_age_enabled {
                    changed |= setting_u32_slider_row(
                        ui,
                        "Blame old age threshold",
                        "Days after which a commit line is considered old in the heat-map",
                        Key::App("ctrlgit.fileBlame.age.oldAfterDays"),
                        &mut config.file_blame_age_old_after_days,
                        30..=3650,
                        " days",
                    );
                }
            },
        );
    }

    changed
}

/// `ctrlgit.ui.startupAnimation`: its pace, or off, and *Play* to see it now.
fn render_startup_animation_row(ui: &mut Ui, config: &mut CtrlGitConfig) -> bool {
    use crate::splash::Pace;
    let mut changed = false;
    let current = Pace::from_setting(&config.startup_animation);
    let mut labels: Vec<&str> = Pace::ALL.iter().map(|pace| pace.label()).collect();
    labels.push("Play");
    let control_w = choices_width(ui, &labels);
    let title = "Startup Animation";
    let desc = "Played over the window as it opens, one of five seals in turn; any key or click skips it. Quick takes 1.3 s, Cinematic 2.4 s";
    if !row_shown(title, desc) {
        return false;
    }
    labeled_row(
        ui,
        title,
        desc,
        Key::App("ctrlgit.ui.startupAnimation"),
        control_w,
        |ui| {
            // Right to left: the last one added is the leftmost.
            if ui
                .button("Play")
                .on_hover_text("Play the next seal now")
                .clicked()
            {
                crate::splash::request_play(ui.ctx());
            }
            for pace in Pace::ALL.iter().rev() {
                let active = *pace == current;
                if ui.selectable_label(active, pace.label()).clicked() && !active {
                    config.startup_animation = pace.setting().to_string();
                    changed = true;
                }
            }
        },
    );
    changed
}

/// *Scroll Speed*: a percentage of the default distance (a wheel notch as far as a browser's),
/// in steps of 10%, applied at once.
fn render_scroll_speed_row(ui: &mut Ui, config: &mut CtrlGitConfig) -> bool {
    let title = "Scroll Speed";
    let desc = "How far one mouse-wheel notch or a trackpad swipe scrolls, in every view; 100% scrolls as far as a browser, whatever the interface zoom";
    if !row_shown(title, desc) {
        return false;
    }
    let range = ctrlgit_core::config::SCROLL_SPEED_RANGE;
    let percent_range = *range.start() * 100.0..=*range.end() * 100.0;
    let mut percent = (config.scroll_speed.clamp(*range.start(), *range.end()) * 100.0).round();
    let control_w = slider_width(
        ui,
        [
            format!("{:.0}", percent_range.start()),
            format!("{:.0}", percent_range.end()),
        ],
        "%",
    );
    let mut changed = false;
    labeled_row(
        ui,
        title,
        desc,
        Key::App("ctrlgit.ui.scrollSpeed"),
        control_w,
        |ui| {
            let response = ui.add(
                egui::Slider::new(&mut percent, percent_range)
                    .step_by(10.0)
                    .suffix("%"),
            );
            crate::icons::name_field(ui, &response, title);
            if response.changed() {
                config.scroll_speed = (percent / 10.0).round() / 10.0;
                changed = true;
            }
        },
    );
    changed
}
