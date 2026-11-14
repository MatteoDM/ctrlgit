---
name: add-setting
description: Add, rename or remove a persistent CtrlGit preference — the AppConfig field in ctrlgit-core/src/config.rs, its serde key and default, the Settings page row in ctrlgit-ui/src/settings/, the code that reads it, and the tests and docs. Use when asked for a new option, toggle, preference, confirmation switch, default value, or when changing config.json.
---

# Add a setting

Settings are one struct, `AppConfig` (alias `CtrlGitConfig`) in
`crates/ctrlgit-core/src/config.rs`, saved as pretty JSON at `get_config_path()`
(`<OS config dir>/ctrlgit/config.json`). Users already have config files, so every change must load
an older file without losing their other values.

## 1. Field in `AppConfig`

```rust
#[serde(rename = "ctrlgit.confirm.hardReset", default = "default_true")]
pub confirm_hard_reset: bool,
```

- Serde key: dotted, `ctrlgit.<area>.<camelCaseName>` (look at the neighbours in the same area:
  `ctrlgit.confirm.*`, `ctrlgit.pull.*`, `ctrlgit.graph.*`, `ctrlgit.submodules.*`, ...).
- **Always** give `default = "..."`. Without it, every existing config file fails to deserialize
  and `load_config` silently falls back to `AppConfig::default()`, wiping the user's settings.
  Reuse `default_true` / `default_false`, or add a `fn default_xxx() -> T` next to the others.
- Set the same value in `impl Default for AppConfig` (call the default fn, don't duplicate the
  literal).
- Renaming a key: keep the old one readable with `#[serde(alias = "old.key")]`.
- Numbers the UI depends on are clamped where they are read (e.g.
  `repository_refresh_interval_seconds.clamp(1, 60)`, `ui_zoom_factor.clamp(0.8, 2.0)`), because
  users can edit the JSON by hand.

## 2. Settings page (`crates/ctrlgit-ui/src/settings/`)

`settings/mod.rs` holds the categories, `SettingsState`, the sidebar and the content; the
sections are grouped in `general.rs` (General, Confirmations), `appearance.rs` (Appearance, Graph
View, Diff & Blame), `git.rs` (Git & Identity, Editor, Submodules & Worktrees), `lfs.rs`,
`shortcuts.rs`, `ai.rs` and `integrations.rs`; the rows they are made of (`setting_toggle_row`,
`card_frame`, `matches_filter`, ...) are in `widgets.rs`.

Categories are `SettingsCategory` (General, Appearance, Git & Identity, Graph View,
Submodules & Worktrees, Diff & Blame, Editor, Confirmations, Shortcuts). Each has a
`render_<category>_section(ui, config, ..., filter: Option<&str>) -> bool` that returns whether
something changed; the caller saves the config when it is `true`. Add the row inside the right
section:

```rust
changed |= setting_toggle_row(
    ui,
    "Hard reset",                                             // label (also what e2e tests click)
    "Confirm before resetting the current branch with --hard", // one-line description
    &mut config.confirm_hard_reset,
);
```

- If the section's `matches_filter(filter, &[...])` keyword list doesn't cover words a user would
  search for, add them — the Settings search box uses that list.
- Use the existing row builders (`card_frame`, `setting_toggle_row`, `setting_slider_row`,
  `setting_u32_slider_row`, `setting_text_row`) instead of raw widgets, so spacing and colours
  stay consistent. A setting whose controls sit under its title (radio buttons, a path with
  **Browse…**) starts with `setting_label` and says what it resolves to with `setting_status`
  (see `render_git_executable_row`).
- Anything that checks the value against the system (a file exists, a program is on PATH) is
  a filesystem probe: do it when the value changes and keep the answer
  (`SettingsState::git_executable_check`), never on every frame (`performance` skill).
- `modals/preferences.rs` is a smaller quick-preferences modal; add the option there too only if
  it belongs with the few it already shows.
- Layout values the user drags (column widths, sidebar width) are written from the panel code
  with `save_config`, not from the Settings page; copy that pattern for similar values.

A setting a feature needs follows the `feature-completeness` skill: on the Settings page a
user would look on, reachable by a `Preferences:` command of the palette, and a UI toggle that
depends on it shows what it resolves to.

## 3. Read it

Read the value from `self.config` in `app.rs` (or pass it into the panel). Settings needed by
background work must be cloned into the closure (see how `refresh_state_with_status` clones
`config`). For a destructive-action confirmation, map it in `request_destructive`.

## 4. Tests

- Core, in `config.rs`'s `mod tests`: deserialize an older JSON that lacks the key and assert the
  default, like `older_config_files_get_the_readable_default_zoom`.
- UI, in `crates/ctrlgit-ui/src/app/e2e_tests/settings.rs`: open Settings (`d.key(Key::Comma, Modifiers::CTRL)`),
  click the category and the row label, assert `d.app.config.<field>`, then check the behaviour
  changed (see `e2e_settings_can_disable_a_confirmation_and_the_action_runs_directly`). These tests
  run under `run_isolated!`, so saving never touches the real config — never call `save_config` from
  a test outside it.

## 5. Docs

Update the configuration section of `README.md` (keys are the serde names) and the Preferences
section of `docs/USER_GUIDE.md`. Then run the `verify` skill.
