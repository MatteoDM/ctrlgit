---
name: feature-completeness
description: The bar every user-facing CtrlGit feature must meet before it is done — reachable from the command palette where it makes sense (with when it can run, a categorized title and the shortcut from the single source), set up entirely inside the app, its prerequisites said before the action fails, and a menu entry where users look for it. Use when adding or changing any action, setting or panel, when reviewing a feature, or when asked whether a feature is "complete", "professional" or exposed in the palette.
---

# Feature completeness

Decided on 2026-11-14 after an audit found features reachable only by drag and drop (Create
Pull Request), a toggle with no setup (commit signing), a palette that offered every command in
every state, and shortcut names written by hand in three places. These rules are permanent:
a feature that misses one is not done. Each rule has a test that holds it; keep it green and
extend it for the new feature.

## 1. The command palette

Every action a user may want to run by name gets a `PaletteCommand`
(`crates/ctrlgit-ui/src/modals/command_palette.rs`), unless it only makes sense on something
pointed at with the mouse (a line of a diff, one commit of the graph) — and even then, when it
has a sensible target without the mouse (the branch checked out, the latest stash, HEAD), it
gets the command for that target.

- **In `ALL`**, in the group it belongs to; the title starts with one of `TITLE_PREFIXES`
  (`Git:`, `Git LFS:`, `Bisect:`, `File:`, `Edit:`, `View:`, `Tabs:`, `Preferences:`, `AI:`, `Help:`),
  is unique, and ends with `…` when a dialog or a second step comes before anything runs.
  Test: `every_command_is_listed_once_with_a_category_and_its_own_title`.
- **When it can run**: an arm in `PaletteCommand::unavailable` returning the sentence the user
  reads ("This repository has no remote", "Nothing is staged"), from a field of
  `PaletteContext` — filled by `CtrlGitApp::palette_context` from state the app already holds,
  never git or the disk (it runs every frame the palette is open). With nothing typed, what can
  run is listed first and the rest after it, dimmed with the reason (interface review 0.33, C5:
  hiding them left a user who opened the palette to learn what CtrlGit does with no Push and no
  why); a search lists them the same way, and choosing a dimmed one only says why. Test: `every_command_says_when_it_can_run` (every command runs in some context; without
  a repository only `File:`, `View:`, `Tabs:`, `Preferences:` are offered).
- **Something to choose** (a branch, a repository) is a second step of the palette:
  `CommandPaletteModal::open_pick` with a `PickKind`, answered in `handle_palette_pick`. Never
  a command that guesses.
- **A toggle** shows its state (`PaletteCommand::state`): On / Off beside it.
- **The same code path as the button**: the palette calls the method the toolbar, menu or
  inspector calls (`commit_staged`, `request_destructive`, `run_git_action_async("Push", …)`),
  so confirmations, push refusals and status messages are the same. A destructive command
  ends with `…` and goes through `request_destructive`.
- Nothing slow on the UI thread: a read goes through `read_then`, a write through
  `queue_local_job` or `run_git_action_async` (`performance` skill).

## 2. Shortcuts: one source

A shortcut's name is written once, in `crate::keys::Shortcut` (`crates/ctrlgit-ui/src/keys.rs`),
which names it for the platform (`Ctrl+Shift+P`, `⇧⌘P` on macOS). Menus use
`.shortcut_text(Shortcut::X.label())`, tooltips `Shortcut::X.hint("Text")`, the palette
`PaletteCommand::shortcut`, the Shortcuts page `Keys::Of(&[Shortcut::X])`. Never a `"Ctrl+…"`
literal in a label. A new shortcut: the variant and its keys in `keys.rs`, the handling in
`app/shortcuts.rs`, a row on the Shortcuts page, the README table. Tests:
`every_shortcut_of_the_window_is_on_the_shortcuts_page`, `no_two_shortcuts_share_keys`,
`shortcuts_are_named_for_each_platform`. Tests that find a widget by a label with keys build
the label the same way (`crate::inspector::commit_message_hint()`,
`Shortcut::Find.hint("Find")`), so they pass on macOS too.

## 3. Set up inside the app

Whatever a feature needs configured (a key, an account, a path, a git setting it reads) can be
set in Settings, on the page a user would look on, with the git key named in the description
and *Apply* to the repository and globally when git has both scopes (`Commit Signing` in
`settings/git.rs`, `ops::set_signing_settings`). A toggle in the UI that depends on such a
setting reflects it (the commit box's *Sign* follows `commit.gpgSign` until ticked by hand).
The palette has a `Preferences:` command for each Settings page a feature sends people to.

## 4. Prerequisites said before the action fails

What an action needs and may lack — git itself (`app/git_check.rs`), a name and email, a
signing key, a remote, an account, a CLI — is checked from what is already known and said
where the action is, with the button that fixes it, before the user tries: the commit box's
setup note (`inspector::setup_note`, with room reserved so the commit button stays in the
window), the git banner above the graph, the palette's reasons. A refusal from git after the
fact still gets its hint (`commit_failure_hint`), but is not the only place it is said. Tests:
`e2e_the_commit_box_asks_for_a_name_before_git_refuses_the_commit`,
`e2e_the_first_screen_lists_the_recent_repositories_and_says_when_git_is_missing`.

## 5. Where users look for it

Besides the palette, an action is in the menu of what it acts on (the branch's menu has
*Create Pull Request…*), and a choice made often is kept (`ctrlgit.commit.pushAfterCommit`).
The first screen offers what a user does first (open, clone, create, the recent repositories).

## 6. Named, reachable with the keyboard, readable at any text size

- Every text field has the name of the label beside it (`icons::name_field`), and every row
  painted by hand that acts on a click has a role and a name (`icons::accessible`): a screen
  reader says it, and a test finds it by it. Test:
  `e2e_dialog_fields_palette_rows_and_settings_pages_are_named`.
- A list a user goes through takes the arrows and Enter as its click and double-click do (the
  graph, the sidebar's `sidebar/keys.rs`, the palette), and gives them back with `Esc`.
- Sizes come from the theme's tokens (`RADIUS*`, `list_row_h()`, `icon_px()`), so they follow
  the interface's text size; text in a row that can be narrow is shortened with "…"
  (`fit.rs`), never cut. Test: `e2e_icons_grow_with_the_interface_text_and_nothing_overlaps`.
- A Settings row built with the row helpers (`setting_toggle_row`, `setting_text_row`, ...) is
  found by the words of its name and description (`widgets::row_shown`).

## 7. Review checklist

- [ ] `PaletteCommand` with a prefixed title, an `unavailable` rule, the same code path as the
      button, a second step for a choice, a state for a toggle.
- [ ] Shortcut names from `crate::keys`, none written by hand; the Shortcuts page lists it.
- [ ] Every setting the feature needs is on a Settings page, with a `Preferences:` command.
- [ ] Missing prerequisites are said before the action, with the button that fixes them, and
      the layout keeps the main button in the window (`d.layout_problems()`, `d.has(...)`).
- [ ] A menu entry where the object of the action is; a frequent choice is remembered.
- [ ] Fields named, painted rows named, keyboard reachable, sizes from the theme's tokens,
      no overlap at the largest interface text.
- [ ] e2e tests for the palette path and the setup path (`app/e2e_tests/palette.rs`), and the
      `verify`, `git-semantics` and `performance` skills.
