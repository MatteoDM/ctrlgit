# Settings

Where CtrlGit's settings come from, how they are written back, the Settings page and what it does besides the settings
of each feature, and the table of every setting. The settings are one JSON file, `config.json`, in the platform's
configuration folder (`~/.config/ctrlgit/` on Linux, `~/Library/Application Support/ctrlgit/` on macOS,
`%APPDATA%\ctrlgit\` on Windows), or in the folder named by `CTRLGIT_CONFIG_DIR` when it is set and not empty. Every
key is optional and starts with `ctrlgit.`; the declaration is the `AppConfig` struct of
`crates/ctrlgit-core/src/config.rs`. Secrets (forge tokens, the AI key, SSH passphrases) are never in it: they are in
the system's keychain, under the service `CtrlGit`, or `CtrlGit (<absolute folder>)` with `CTRLGIT_CONFIG_DIR`
(`credential_cache::keychain_service_for`), so settings in another folder never read or write the user's secrets. Some
state is kept per repository inside the same file (hidden refs, first-parent view, trust,
AI instructions). See [product.md](../product.md#settings) for the naming and [stored data](../data.md) for the files,
their versions and what may be lost. The guide describes the page in
[§11 Preferences & Settings](../../USER_GUIDE.md#11-preferences--settings).

### `settings.read` — Read the settings

Reads `config.json` when CtrlGit starts, keeping every value it can and saying what it could not keep; a file that is
there but cannot be read is never written over ([D29](../decisions.md#d29--a-settings-file-that-cannot-be-read-is-never-written-over)).

- **Kind**: Read
- **Function**: `ctrlgit_core::config::load_config_checked() -> (AppConfig, Option<ConfigProblem>)`, with
  `load_config_checked_without_waiting()` for the window's first load, `load_config() -> AppConfig` elsewhere and
  `retry_reading_config(&mut AppConfig)` for **Retry**; inside them `load_config_at(path)`, `read_with_retries`,
  `read_config_file(path, bytes)`, `migrate_config_object(file)`, `parse_config_checked(content)`,
  `write_dated_backup` and `AppConfig::sanitize()` (`crates/ctrlgit-core/src/config.rs`).
- **Implemented in**: `CtrlGitApp::new` (`crates/ctrlgit-ui/src/app.rs`), which says `config_problem_message` through
  `say_at_startup`;
  `CtrlGitApp::fill_pending_secrets` once the keychain answered; the banner and **Retry** in
  `crates/ctrlgit-ui/src/app/config_file.rs` (`retry_reading_settings`, which gives the window the file's graph columns,
  `graph_columns_from_config`, and sidebar sections, `SidebarState::take_saved_sections`); the forge reads (`forge.rs`, `forge/create_pr.rs`) call `load_config`
  on their own threads.
- **Entry points**: starting CtrlGit; **Retry** in the banner *Settings are not being saved*.
- **Commands**: `PaletteCommand::RetryReadingSettings` (*Preferences: Retry Reading the Settings File*), offered while
  the file could not be read; otherwise it says *The settings file was read: the settings are saved*.
- **Reads**, in order:
  1. the path: `$CTRLGIT_CONFIG_DIR/config.json`, else `<config folder>/ctrlgit/config.json` (`get_config_path`);
  2. the bytes, read again up to 5 times, 100 ms apart, while the read fails or gives what is not a JSON object (on
     Windows, a file another instance is renaming into place); a missing file is not waited for;
  3. no file: every default, saved at once with the secrets the keychain holds;
  4. a file still not read (permissions, a lock): every default, `AppConfig::file_unread` set, and the file never
     written until it is read (`settings.save`);
  5. bytes that are not UTF-8 become `�`, the rest is read;
  6. the migrations, on the JSON object before it is read: `ctrlgit.theme`, `ctrlgit.zoomFactor`,
     `ctrlgit.customTheme` and `ctrlgit.ui.customTheme1` renamed to their `ctrlgit.ui.` keys, a
     `ctrlgit.ui.customThemeSlots` array split into the three slots, `custom-1` becoming `custom`; below version 3, a
     file on the old defaults (zoom 1.2, fonts 13 and 12) takes the new ones, any other zoom is divided by 1.1; below
     version 4, the AI model of Copilot and Antigravity (a custom `cli://agy` too) is emptied, and that of OpenAI once a
     keychain that answered and the environment have no key (CtrlGit had chosen it, the field hidden); with no keychain
     at all (`SecretsStatus::SessionOnly` for a Linux without a Secret Service, `config::keychain_answered`) there is
     no key to wait for, and the model is emptied at once; one that did not answer in time or is locked keeps it for a
     later start (targeted review of 0.33, minor 27);
  7. the whole object read at once; when that fails, key by key, and each key that cannot be read takes its default
     and is named; in a file of a newer version (`ctrlgit.configVersion` above 4) such a key is not named: its value
     is written back as it was (D29), and when it is `ctrlgit.integrations` the keychain's tokens of its servers are
     kept too (`account.secret-storage`); `ctrlgit.ai` that cannot be read whole is read field by field, each
     field that cannot be read named `ctrlgit.ai.<field>` and taking its default, and an unreadable `enabled`,
     `provider` or `endpoint` keeps the AI off (nothing goes to a provider the user never chose; in a newer version's
     file the switch and the field are written back as they were);
  8. `sanitize`: numbers clamped to their bounds (the table below), an unknown value of a choice set to its default,
     Windows `\\?\` repository paths written plainly, recent repositories without a category put in *Repositories*,
     `ctrlgit.configVersion` raised to 4 (a newer number kept);
  9. keys this version does not know are kept to be written back (`unknown_settings`);
  10. the secrets from the keychain; the window's first load does not wait for it (`secrets_pending`), and the tokens
     and the AI key come a moment later; secrets an older version wrote in the file move to the keychain and are
     removed from `config.json` and every `config.*.json.bak`;
  11. the settings as read become the base of the next save's merge (`AppConfig::file_base`).
- **Thread**: *window*, once, in `CtrlGitApp::new` before the first frame (at most 0.4 s more for a file that keeps
  failing), and at **Retry**; the keychain on its own thread.
- **After**: when a value was lost, repaired or the file was not UTF-8, the file as it was is copied to a dated backup,
  `config.<YYYYMMDD-HHMMSS>.json.bak` next to it (byte for byte when not UTF-8), unless the latest backup holds the
  same bytes; the ten latest are kept, and an older `config.json.bak` is left alone. When only the version is older,
  to `config.v<N>.json.bak`. A loss whose backup cannot be written leaves the file unwritten, as one that cannot be
  read. A loss is said in the status message, as a failure (15 seconds): *Could not read config.json: the settings are
  back to their defaults.*, *Could not read some settings in config.json (<keys>): they are back to their defaults.*
  or *Could not read all of config.json: characters not in UTF-8 were replaced.*, each followed by *The file as it was
  is in <path>.* when the backup was written. These warnings, and that of `commit-messages.json`
  (`commit.previous-messages`), are said once the repository being opened is read (after the check of its commands
  when it is not trusted yet, or after the answer to *Trust This Repository?*), joined in one message with any
  other warning of the start, so *Repository refreshed* does not cover them (`say_at_startup`); with no repository
  being read, at once. A clamped value writes the backup but says nothing. A file not read
  says *Could not read config.json (<error>): CtrlGit started with the default settings and will not write over the
  file until it is read (Retry, above the graph).*, and the banner **Settings are not being saved** stays above the
  graph and the first screen, with the path, the error, **Retry** and **Show in Folder**, until a Retry reads it.
  A Retry that reads it takes the file's settings with the changes made since CtrlGit started laid over them (the
  merge of `settings.save`, the window's keys merged too: the file's tabs and layout stay unless changed meanwhile;
  the tokens typed or removed meanwhile, which the keychain did not take, as they are in the session),
  gives the window the file's graph columns (widths, which are shown, the date and time formats) and the sidebar
  sections open or closed (not the file's repository tabs: `ctrlgit.openRepoTabs` is kept, but the tabs are not
  opened), saves them and says *Read the settings from <path>: they are saved again.*; one that cannot read it says
  *Could not read <path> (<error>): the settings are still not saved.*, one that read it but cannot write it *Read
  <path>, but could not write it (<error>): the settings are still not saved.*
- **Refuses**: nothing: a damaged file never stops CtrlGit from opening.
- **Settings**: `ctrlgit.configVersion`, `ctrlgit.appVersion`, and every key of the table below.
- **Uses**: `settings.save`, `app.status-message`.
- **Tested by**: `crates/ctrlgit-core/src/config.rs::one_unreadable_value_keeps_the_other_settings`,
  `config.rs::settings_read__a_file_of_before_0_33_forgets_the_ai_models_the_user_never_chose`,
  `config.rs::settings_read__a_keyless_openai_model_of_0_32_is_forgotten_without_a_keychain`,
  `config.rs::settings_read__a_keychain_that_did_not_answer_or_is_locked_keeps_the_0_32_model_for_later`,
  `config.rs::a_file_cut_short_is_kept_and_said_to_be_unreadable`, `config.rs::a_setting_of_the_wrong_type_is_named`,
  `config.rs::settings_read__a_partial_ai_section_keeps_what_it_has_and_never_turns_the_ai_on`,
  `credential_cache.rs::settings_read__a_config_folder_of_its_own_has_a_keychain_service_of_its_own`,
  `config.rs::a_file_not_utf8_costs_only_its_wrong_character_and_is_kept_byte_for_byte`,
  `config.rs::version_2_files_on_the_old_sizes_take_the_new_defaults`,
  `config.rs::version_hardening_clamps_bounds_migrates_legacy_keys_and_preserves_future_keys`,
  `config.rs::settings_read__a_file_that_fails_is_read_again_a_few_times`,
  `config.rs::settings_read__backups_are_dated_and_only_the_ten_latest_are_kept`,
  `config.rs::settings_read__a_retry_reads_the_file_and_keeps_what_was_changed_meanwhile`,
  `crates/ctrlgit-core/src/config_merge.rs::settings_read__a_retry_keeps_the_files_window_unless_changed_meanwhile`,
  `config.rs::settings_save__a_file_that_cannot_be_read_is_never_written`,
  `config.rs::settings_save__a_newer_versions_value_this_one_cannot_read_is_written_back_as_it_was`,
  `crates/ctrlgit-ui/src/app.rs::a_config_file_not_read_in_full_is_said_as_a_failure_with_its_backup`,
  `crates/ctrlgit-ui/src/app/e2e_tests/config_file.rs::settings_read__a_file_that_cannot_be_read_is_said_kept_on_exit_and_read_by_retry`,
  `crates/ctrlgit-core/tests/secrets_pending.rs::the_first_load_does_not_wait_for_the_keychain_and_a_save_meanwhile_keeps_its_tokens`,
  `crates/ctrlgit-ui/src/app/e2e_tests/config_file.rs::settings_read__retry_gives_back_the_columns_and_the_sections_of_the_file`,
  `crates/ctrlgit-ui/src/app/e2e_tests/commit_box.rs::commit_previous_messages__e2e_the_warning_of_a_damaged_file_outlasts_the_first_read`.

Acceptance:

- [ ] A `config.json` whose `ctrlgit.diff.style` is `{"mode": "unified"}` keeps its recent repositories, reads
      `ctrlgit.diff.style` as `unified`, writes a dated backup, and says *Could not read some settings in config.json
      (ctrlgit.diff.style): they are back to their defaults. The file as it was is in …*
- [ ] A file cut in half gives every default, its text in a dated backup, and a message that starts *Could not read
      config.json: the settings are back to their defaults.*
- [ ] A byte `0xE9` in a repository path reads that path with `�` in its place, every other setting kept, and the
      backup holds the original bytes.
- [ ] A version-2 file with zoom `1.2`, fonts `13` and `12` reads zoom `1.0`, fonts `16` and `14`; with zoom `1.32` it
      reads `1.2`.
- [ ] `"ctrlgit.editor.tabSize": 99` reads `8`, `"ctrlgit.diff.style": "diagonal"` reads `unified`, and a key
      `ctrlgit.futureVersion.experimentalFlag` is written back by the next save.
- [ ] With no `config.json`, the file is written at once with the defaults, `ctrlgit.graph.timeFormat` `24h`; a file
      without that key reads `none`.
- [ ] With `CTRLGIT_CONFIG_DIR=/tmp/x`, the file read is `/tmp/x/config.json`, and the secrets are those of the
      keychain service `CtrlGit (/tmp/x)`.
- [ ] A `ctrlgit.ai` whose `model` is a number keeps its provider and its other fields and names `ctrlgit.ai.model`; one
      whose `enabled` is `"yes"`, or whose `provider` is one this version does not know, reads the AI off.
- [ ] A `config.json` that cannot be read gives the defaults and the banner *Settings are not being saved*; every save,
      the one on exit too, leaves the file byte for byte as it was; **Retry**, once it can be read, gives its recent
      repositories, `ctrlgit.openRepoTabs` and panel widths with the change made meanwhile, and saves again.
- [ ] A file with the graph's *Author* column hidden, the SHA column 123 px wide and the sidebar's *Branches* closed,
      not read at start: after **Retry** the graph has no *Author* column, the SHA column is 123 px, *Branches* is
      closed, and the file still says so.
- [ ] A damaged `config.json` or `commit-messages.json` at start: its warning is on the status bar once the repository
      is read, said once, joined after any other warning of the start.
- [ ] A read that fails twice and then gives a JSON object is read; one that always fails is tried 5 times; a missing
      file once.
- [ ] With twelve dated backups there, a damaged file adds one and the ten latest are kept; the same damage read again
      adds none; `config.json.bak` is left alone.
- [ ] A file of version 99 whose `ctrlgit.diff.style` is an object says nothing and is saved with that object until
      the style is changed here.

### `settings.save` — Save the settings

Writes what this instance changed to `config.json` each time it changes, and once more on exit, merged with what other
instances wrote meanwhile ([D28](../decisions.md#d28--instances-merge-their-settings-when-they-save)).

- **Kind**: Operation
- **Function**: `ctrlgit_core::config::save_config(config: &mut AppConfig) -> AppResult<()>`, through
  `save_config_at(path, config)`, `lock_config_file(path)`, `normalized_file(content)`,
  `config_merge::merge(base, theirs, mine, WindowKeys::Mine)` and `write_atomic_json(path, json)`
  (`crates/ctrlgit-core/src/config.rs`, `config_merge.rs`); the secrets through `ctrlgit_core::secrets::save(config)`.
- **Implemented in**: `render_settings_content` (`crates/ctrlgit-ui/src/settings/mod.rs`, once a frame in which a row
  changed, or once the mouse button is up after a drag: `save_after_a_drag`) and `SettingsState::saved`; every handler
  that changes `self.config` outside Settings (a panel toggle, the end of a splitter drag, the Fetch button's mode, a
  column width once the mouse button is up, the passphrase dialog's choice, …) through `CtrlGitApp::save_settings` or
  `settings::save_settings`, whose failure `CtrlGitApp::say_failed_saves` says; `CtrlGitApp::on_exit`.
- **Entry points**: none of its own: any change of a setting.
- **Plan**: no git. Refused, the file and the keychain untouched, while `config.json` could not be read
  (`AppConfig::file_unread`, `settings.read`). Otherwise: the secrets to the keychain, whose list of entries
  (`settings:saved`) is read again first, so an entry another instance added meanwhile is kept (no lock between the
  processes: two saves at the very same moment can still drop one from the list); this
  instance's settings as they
  are written (`mine`: sanitized, `ctrlgit.configVersion` at least 4, `ctrlgit.appVersion` the running version, the
  unknown keys kept, the empty `ctrlgit.graph.hiddenRefs`, `ctrlgit.graph.firstParent` and
  `ctrlgit.ai.repositoryInstructions` left out, no token or API key); then, under the `CONFIG_FILE` mutex and the
  lock of `config.json.lock` (the system's lock, waited for at most 2 seconds, released when the file closes, a crash
  too), the file read again (5 tries, as `settings.read`; `normalized_file`, what depends on the keychain, the AI model
  of an older version, settled as in `mine`, so a model typed after an update from 0.32 is not marked again) and merged
  with three sides: the settings as this instance last read or wrote them (`file_base`), the file now, and `mine`:
  - a setting changed on one side takes that side's value, a list in its order; changed on both, `mine`; removed on
    one side and changed on the other, the change;
  - changed on both sides, item by item: `ctrlgit.recentRepos`, `ctrlgit.security.trustedRepositories`, `ctrlgit.repo.speedupNoteDismissed`,
    `ctrlgit.graph.firstParent`, `ctrlgit.worktrees.linkFolders`, `ctrlgit.worktrees.copyFiles`,
    `ctrlgit.forge.autolinks`, `mine`'s order with what the file added where the file has it; `ctrlgit.repoGroups` by
    name (trimmed, case aside, as the app tells groups apart), each group's repositories item by item, a repository
    left in two groups kept in the saver's; `ctrlgit.graph.hiddenRefs` and `ctrlgit.ai.repositoryInstructions` per
    repository (what a repository hides, item by item, a repository left out of the file hiding nothing; *hide every
    tag* or *every stash* with its list of exceptions as one, from the side that flipped it); a value of another
    shape than this version's on a side (a newer version's) as one value; `ctrlgit.integrations` field by field, its
    `custom_hosts` by host; `ctrlgit.ai` field by field; a custom theme as one whole;
  - the window's keys always `mine`: `ctrlgit.openRepoTabs`, `ctrlgit.lastOpenedRepo`, `ctrlgit.sidebarWidth`,
    `ctrlgit.inspectorWidth`, `ctrlgit.inspector.commitMessageHeight`, `ctrlgit.graph.graphWidth`, `refsWidth`,
    `authorWidth`, `dateWidth`, `shaWidth`, `ctrlgit.showSidebar`, `ctrlgit.showInspector`,
    `ctrlgit.sidebar.openSections`, `ctrlgit.conflicts.panesShare`;
  - `ctrlgit.configVersion` the larger of the file's and `mine`, `ctrlgit.appVersion` `mine`.

  The merge, pretty-printed with its keys in alphabetical order, goes to `config.json.tmp`, renamed over `config.json`;
  a rename that fails is tried 5 times, 100 ms apart, then the temporary file is removed and the save fails, the file
  as it was. A file that is no longer there is written whole; one that is not JSON is copied to a dated backup first
  (no backup, no save), and so is one where a value of this version's has the wrong type (written by hand meanwhile): that
  setting then stays as this instance has it, the others are merged. `mine` becomes the next base; the merge is not taken into memory: this instance sees another's
  changes at its next start. Settings never read from the file (`file_base` empty) are written whole.
- **Thread**: *window* (a small file, read and written once per save); the keychain is written on the
  `ctrlgit-secrets` thread, 400 ms after the last change, and flushed for at most 2 seconds on exit.
- **Danger**: None.
- **Undo**: not applicable: the file before the save is not kept (a damaged one is, in its dated backup).
- **After**: in Settings, **Saved** beside **Exit Settings (Esc)** for 3 seconds; when the write fails, **Settings not
  saved** in red, kept until a save works, whose tooltip says *The settings file could not be written, so these
  changes last only until CtrlGit closes.* and the path with the error. Outside Settings, a save that fails says
  *Could not save the settings: <error>. The changes last until CtrlGit closes.* in the status bar; a refusal because
  the file could not be read is said by the banner of `settings.read`, not at every change.
- **Settings**: `ctrlgit.configVersion`, `ctrlgit.appVersion`.
- **Uses**: `settings.read`.
- **Tested by**: `crates/ctrlgit-core/src/config.rs::a_file_of_a_newer_version_keeps_its_version_when_saved`,
  `config.rs::hidden_refs_are_kept_per_repository_and_written_only_when_there_are_some`,
  `config.rs::instructions_of_a_repository_are_written_only_when_there_are_some`,
  `config.rs::settings_save__two_instances_keep_each_others_changes_to_the_same_lists`,
  `config.rs::settings_save__a_file_that_cannot_be_read_is_never_written`,
  `config.rs::settings_save__a_rename_that_fails_leaves_the_file_as_it_was`,
  `config.rs::settings_save__a_file_held_open_on_windows_is_not_written_in_place` (Windows),
  `config.rs::settings_save__a_newer_versions_value_this_one_cannot_read_is_written_back_as_it_was`,
  `config.rs::settings_save__a_value_of_the_wrong_type_written_meanwhile_is_kept_in_a_dated_backup`,
  `crates/ctrlgit-core/src/config_merge.rs::settings_save__a_setting_changed_on_one_side_keeps_that_sides_value`,
  `config_merge.rs::settings_save__lists_keep_what_each_side_added_and_drop_what_each_removed`,
  `config_merge.rs::settings_save__the_window_keys_are_those_of_the_instance_saving`,
  `config_merge.rs::settings_save__one_thing_changed_both_ways_keeps_the_savers_and_a_change_beats_a_removal`,
  `config_merge.rs::settings_save__what_a_repository_hides_is_merged_item_by_item`,
  `config_merge.rs::settings_save__a_repository_moved_to_two_groups_stays_in_the_savers`,
  `config_merge.rs::settings_save__a_custom_theme_is_one_whole`,
  `config_merge.rs::settings_save__servers_are_known_by_their_host`,
  `config_merge.rs::settings_save__the_version_written_is_the_larger_and_the_app_version_the_savers`,
  `config_merge.rs::settings_save__a_list_only_the_other_side_changed_keeps_its_order`,
  `config_merge.rs::settings_save__what_a_repository_no_longer_hides_is_merged_item_by_item`,
  `config_merge.rs::settings_save__items_added_in_a_row_stay_in_a_row`,
  `config_merge.rs::settings_save__groups_named_alike_are_one`,
  `config_merge.rs::settings_save__a_hidden_tags_switch_keeps_its_list`,
  `config_merge.rs::settings_save__a_newer_versions_list_of_another_shape_is_one_value`,
  `crates/ctrlgit-core/src/secrets.rs::settings_save__a_newer_versions_servers_keep_their_tokens`,
  `secrets.rs::settings_save__a_token_another_instance_saved_meanwhile_is_kept`,
  `crates/ctrlgit-core/tests/config_instances.rs::settings_save__instances_saving_at_once_keep_every_change`,
  `crates/ctrlgit-ui/src/app/e2e_tests/config_file.rs::settings_save__a_slider_dragged_writes_the_file_once_when_released`,
  `config_file.rs::settings_save__a_save_that_fails_outside_settings_is_said`,
  `crates/ctrlgit-ui/src/app/e2e_tests/layout.rs::e2e_dragged_sidebar_width_is_saved`,
  `app/e2e_tests/settings.rs::e2e_settings_pick_a_theme_and_customize_its_colors`,
  `crates/ctrlgit-core/tests/secrets_pending.rs::the_first_load_does_not_wait_for_the_keychain_and_a_save_meanwhile_keeps_its_tokens`,
  `config.rs::settings_save__the_ai_model_typed_after_an_update_from_0_32_is_kept`.

Acceptance:

- [ ] Flipping a switch in Settings writes `config.json` in that frame and shows **Saved**.
- [ ] With `config.json` read-only, flipping a switch shows **Settings not saved**, whose tooltip names the file.
- [ ] A saved file has `"ctrlgit.configVersion": 4`, the running `ctrlgit.appVersion`, and no `token` or `api_key`.
- [ ] A file read with `"ctrlgit.configVersion": 99` and a key `ctrlgit.future.thing` is saved with `99` and that key.
- [ ] Dragging the sidebar's edge writes `config.json` once, when the button is released.
- [ ] Dragging the *Scroll Speed* slider of Settings over many frames writes `config.json` once, when it is released.
- [ ] No `config.json.tmp` is left after a save, a failed one too.
- [ ] Two instances that read the same file, one trusting and opening `/home/u/a`, the other `/home/u/b` and hiding a
      branch, keep both repositories, both trusts and the hidden branch; the open tabs are those of the last to save,
      and a theme only the first changed stays.
- [ ] Two processes saving 15 times each at the same moment keep all 30 repositories they trusted.
- [ ] A token another instance saved in the keychain after this one read it is still there after this one saves.
- [ ] A branch shown again in one instance while another hides a second one leaves only the second hidden; a
      repository moved to the top of the recent list by the other instance stays there when this one saves.
- [ ] A rename that keeps failing leaves the file as it was and the save fails; on Windows, a file held open without
      sharing its deletion is not written in place.
- [ ] A sidebar toggled while the settings folder cannot be written says *Could not save the settings: …* in the
      status bar.
- [ ] A file of 0.32 with an OpenAI model and no key, a model typed in *Settings → AI Assistant*: the model is there at
      each of three starts after, and the file never gets the mark of an older version's model again; the same after
      the provider is changed and changed back.

### `settings.open` — The Settings page

The one page of preferences, which takes the place of the workbench: its categories, a search across all of them, and
the commands that open a given category. The window that the code still had for preferences
(`"CtrlGit Preferences"`), never opened, is gone (interface review 0.33).

- **Kind**: View
- **Function**: `render_settings_sidebar(ui, state, config)` and
  `render_settings_content(ui, config, state, repo_state, repo_root) -> bool` (`crates/ctrlgit-ui/src/settings/mod.rs`),
  with `SettingsCategory` and `SettingsState`.
- **Implemented in**: `AppTab::Settings`; `CtrlGitApp::open_settings_page(category)` (`app/actions.rs:1030`), which also
  clears the search; `open_large_repo_settings` (`app/large_repo.rs:221`); `Ctrl+,` in `app/shortcuts.rs`; the gear
  and the *File* menu in `app/top_bar.rs`.
- **Entry points**: `Ctrl+,` (`⌘,` on macOS), in and out again; the gear at the right of the top bar (*Settings
  (Ctrl+,)*, inside Settings *Exit Settings (Ctrl+,)*); *File → Settings*; the command palette; the buttons of other
  features that send to a category (the commit box's **Set Name and Email…**, **Choose a Signing Key…** and **Commit
  Template Settings…**, the PULL REQUESTS header's *<Pull Request> & Cloud Settings…* and the section's **Add Account…**, which open
  Cloud & Forge Integrations with the search `pull`, an account card's **SSH Key…**, which opens SSH, the speed-up
  note and *Repository → Large Repository Settings…*, which open General at its Large Repositories section).
- **Commands**: `PaletteCommand::OpenSettings` (*Preferences: Toggle Settings*, Ctrl+, in and out again),
  `PaletteCommand::OpenIdentitySettings` (*Preferences: Git Identity, Commit Signing and Template*),
  `PaletteCommand::OpenAccountsSettings` (*Preferences: Cloud & Forge Integrations (Accounts, CI Status, Links)*),
  `PaletteCommand::OpenSshSettings` (*Preferences: SSH Keys and Connections*),
  `PaletteCommand::OpenConfirmationsSettings` (*Preferences: Confirmations*),
  `PaletteCommand::OpenSubmodulesSettings` (*Preferences: Submodules & Worktrees (Submodule Status)*),
  `PaletteCommand::OpenThemeSettings` (*Preferences: Color Theme and Appearance (Zoom, Scroll Speed)*),
  `PaletteCommand::OpenAiSettings` (*Preferences: AI Assistant*),
  `PaletteCommand::OpenExternalToolsSettings` (*Preferences: External Tools (Editor, Diff Tool, Merge Tool)*),
  `PaletteCommand::OpenDiffSettings` (*Preferences: Diff, Blame & Merge (Merge Tool, Markdown Preview)*),
  `PaletteCommand::OpenGeneralSettings` (*Preferences: General (Pull, Fetch, Discard to the Recycle Bin)* on Windows,
  *Preferences: General (Pull, Fetch, Discard to the Trash)* elsewhere),
  `PaletteCommand::OpenGraphSettings` (*Preferences: Graph View*),
  `PaletteCommand::OpenEditorSettings` (*Preferences: Editor & Line Endings*),
  `PaletteCommand::OpenLargeRepoSettings` (*Preferences: Large Repositories (Speed-Ups, Sparse Checkout)*),
  `PaletteCommand::LfsOpenSettings` (*Preferences: Git LFS*).
- **Offered when**: always, with or without a repository (none of these commands has an unavailable reason);
  `Ctrl+,` does nothing while a dialog, the palette or a menu is open.
- **What it shows**: on the left *Settings*, *Preferences & Options*, the field *Filter settings...*, the fourteen
  categories in this order: **General**, **Appearance**, **Git & Identity**, **Cloud & Forge Integrations**, **SSH**,
  **Graph View**, **Submodules & Worktrees**, **Git LFS**, **Diff, Blame & Merge**, **Editor & Line Endings**,
  **External Tools**, **Confirmations**, **AI Assistant**, **Keyboard Shortcuts**; under them a button that opens the
  configuration folder (*Open the configuration folder in the file manager*), *CtrlGit v<version> · Schema v4*
  (`CONFIG_SCHEMA_VERSION`), **Export…**, **Import…** and **Reset Defaults**. The column is as wide as the longest page
  name with its icon (`settings_column_width`), at most a third of the window (where the names are shortened with
  "…"), and never narrower than the sidebar; its edge doesn't move it. On the right **Exit Settings (Esc)**, *Settings › <category>* with
  the category's description, then its cards (the description of **Diff, Blame & Merge** names the merge tool and the
  Markdown preview, which it holds; targeted review of 0.33, minor 24). Each category opens at its top. Where the cards moved in 0.33 (interface
  review, D1–D5): **General** has, besides its own cards, *Remote Updates* with the row **Fetch button**
  (`ctrlgit.toolbar.fetchAction`: *Fetch All*, *Pull (as set in Settings)*, *Pull (merge)*, *Pull (fast-forward
  only)*, *Pull (rebase)*, the choices of the arrow beside the action bar's Fetch; `ToolbarFetchMode`, whose `pullMerge`
  is new), *Discarded Files* with *Move discarded files to the Recycle Bin* (*Trash* off Windows; it was on
  Confirmations), and at its end the **Large Repositories** section (it was at the end of Git & Identity); **Diff,
  Blame & Merge** (it was *Diff & Blame*) has the card **Merge Tool**, *Auto-resolve trivial conflicts* and *Merge Tool
  Fills the Window*, for CtrlGit's own merge tool (the rows of the latter were on Appearance too, and are gone from
  there); the *Settings Backup & Portability* card of General is gone, **Export…** and **Import…** stay under the
  categories; the key of an account is added on the SSH page only (`ssh.add-key-to-account`), each account card of
  Cloud & Forge Integrations has **SSH Key…** to go there; Git LFS has one button that pulls, **Pull LFS Files**
  (`lfs.pull`).
- **Rows**: the title of every setting's row has a tooltip with its key, *ctrlgit.<key> in config.json* for CtrlGit's
  own (`Key::App`, `Key::Apps`), *git config <key>* for git's (`Key::Git`); no description writes a CtrlGit key (`ctrlgit.…`): git's own keys
  stay where a description explains them (*gpg.format*, *commit.template*).
- **Search**: the words typed filter every category at once (*Showing search results for '<words>'*), every page
  included, Cloud & Forge Integrations, SSH, Git LFS and Keyboard Shortcuts too: a card shows when its keywords match,
  or when the title or description of one of its rows does, and a card found by its rows alone shows only those rows;
  the first search draws every page once, invisibly, to learn their rows (Git LFS without the repository, which would
  read the locks). Nothing found: *No setting matches*, *Try a word of its name, such as "font", "fetch" or "confirm".*
  and **Clear Search**.
- **Leaving**: `Esc` (a dialog open over Settings closes first), `Ctrl+,`, the gear, **Exit Settings (Esc)**, *File →
  Exit Settings*, the mouse's back button or `Alt+←`; leaving closes the question of **Reset Defaults**.
- **Thread**: *window*, drawing from the configuration in memory; the external tools are looked up off the window's
  thread and the Git LFS state on a thread of its own. The git settings the pages show (`core.autocrlf`,
  `rebase.updateRefs`, `push.recurseSubmodules`, here and globally) and the git version are read together on a thread
  for the repository shown (`GitConfigShown::read`), once, when a card first needs them; their cards say *Reading git's
  configuration…* until then. A change is written by a job of the repository's queue (`GitConfigWrite`), shown at once,
  and the values are read again when it ends.
- **Uses**: `settings.read`, `settings.save`, `settings.shortcuts`, `settings.export`, `settings.import`,
  `settings.reset`, `settings.clear-recent`, `settings.theme`, `settings.identity`, `settings.autocrlf`,
  `large-repo.settings`, `account.connect`, `ssh.connection-mode`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/settings.rs::e2e_tabs_menu_and_settings_round_trip`,
  `crates/ctrlgit-ui/src/settings/tests.rs::settings_open__the_diff_page_says_it_holds_the_merge_tool`,
  `settings.rs::e2e_a_settings_page_opens_at_its_top`, `settings.rs::e2e_a_settings_search_without_results_says_so`,
  `settings.rs::e2e_a_settings_search_finds_rows_by_their_words_and_shows_only_them`,
  `settings.rs::e2e_every_settings_page_fits_the_narrowest_window`,
  `app/e2e_tests/large_repos.rs::e2e_large_repository_settings_name_the_keys_and_apply_them`,
  `crates/ctrlgit-ui/src/settings/tests.rs::test_settings_categories_coverage`,
  `app/e2e_tests/palette.rs::stash_drop__e2e_the_palette_drops_a_stash_and_deletes_a_tag_asking_first` (*Preferences:
  General*, *Graph View*, *Editor & Line Endings*),
  `settings.rs::settings_open__every_setting_is_on_the_page_the_reference_names_with_its_key_in_a_tooltip`,
  `settings.rs::settings_open__every_reference_to_settings_names_a_page_and_a_card_that_exist`,
  `settings.rs::settings_open__the_search_finds_the_rows_of_every_page`,
  `settings.rs::settings_open__every_page_name_is_whole_in_the_column`,
  `settings.rs::settings_open__there_is_one_page_of_preferences`,
  `settings.rs::settings_open__no_description_promises_what_the_code_does_not_do`,
  `app/e2e_tests/window_thread.rs::settings_open__e2e_every_page_and_the_search_run_no_git_on_the_window_thread`.

Acceptance:

- [ ] `Ctrl+,` shows Settings with one **Exit Settings (Esc)** button; `Esc` goes back to the graph; `Ctrl+,` again
      shows Settings.
- [ ] Drawing every page, and the first search, start no git on the window's thread; the git settings come from one
      read on a thread.
- [ ] The gear stays where it was clicked when Settings opens, and clicking it again leaves Settings.
- [ ] *Preferences: Git Identity, Commit Signing and Template* opens Git & Identity with the search empty, with or
      without a repository open.
- [ ] Scrolled down in Appearance, choosing General then Appearance again shows Appearance's first card, *Theme*.
- [ ] Typing `file views` shows *Hide Left Sidebar in File Views* but not *Show Left Sidebar*; typing `sidebar` shows
      both.
- [ ] Typing `zzqqxx` shows *No setting matches*; **Clear Search** empties the field.
- [ ] *Preferences: Large Repositories (Speed-Ups, Sparse Checkout)* opens General scrolled to *Large Repositories*.
- [ ] Hovering the title of *Auto-Prune* shows *ctrlgit.fetch.autoPrune in config.json*; that of *Sign every commit*,
      *git config commit.gpgSign*.
- [ ] Typing a word of a row of Cloud & Forge Integrations, SSH, Git LFS or Keyboard Shortcuts shows that row.
- [ ] Every page name is whole in the column of a 1366-pixel window.
- [ ] The **Fetch button** row of General offers five choices; picking *Pull (merge)* writes
      `ctrlgit.toolbar.fetchAction` = `pullMerge`.

### `settings.shortcuts` — Keyboard shortcuts cheat sheet

The list of every shortcut of the window and of the gestures, with where each works and what it does.

- **Kind**: View
- **Function**: `render_shortcuts_section(ui, filter)` over `SHORTCUTS: &[ShortcutDef]`
  (`crates/ctrlgit-ui/src/settings/shortcuts.rs`).
- **Implemented in**: `SettingsCategory::Shortcuts`; the `PaletteCommand::OpenShortcuts` arm
  (`app/actions.rs`), *Help → Keyboard Shortcuts* (`app/top_bar.rs`).
- **Entry points**: the category **Keyboard Shortcuts** (one name for the page, the Help entry and the palette;
  interface review 0.33, D3); *Help → Keyboard Shortcuts*; the command palette.
- **Commands**: `PaletteCommand::OpenShortcuts` (*Preferences: Keyboard Shortcuts*).
- **Offered when**: always.
- **What it shows**: one card, *Keyboard Shortcuts*, with 46 entries (`ShortcutDef`), in the words of the interface: the
  keys as chips, as `keys.rs` names them for the platform (`Ctrl+,`, `⌘,`), the context (*Global*, *Splitters*,
  *Startup*, …), the action and what it does, its `Ctrl` written `⌘` on macOS. Every key the window reads is a
  `Shortcut` of `keys.rs`: those of one view (`KeyScope`: F7 and Shift+F7 in a diff, Space in Working Changes, G / B / S
  in Bisect, the rebase editor's letters, Shift+Enter in a find bar) and the second keys of Redo (`Ctrl+Shift+Z`) and
  Zoom In (`Ctrl+=`); every tooltip or label that names a key takes it from there. The Settings search filters the
  entries; with none matching, the card is not drawn.
- **Thread**: *window*, from constants.
- **Uses**: `settings.open`.
- **Tested by**: `crates/ctrlgit-ui/src/settings/tests.rs::every_shortcut_of_the_window_is_on_the_shortcuts_page`,
  `settings/tests.rs::test_shortcuts_definitions`, `crates/ctrlgit-ui/src/keys.rs::shortcuts_are_named_for_each_platform`,
  `keys.rs::no_two_shortcuts_share_keys`, `app/e2e_tests/layout.rs::e2e_the_view_menu_does_what_its_keys_do`,
  `keys.rs::settings_shortcuts__no_text_writes_ctrl_by_hand`,
  `crates/ctrlgit-ui/src/settings/shortcuts.rs::settings_shortcuts__the_page_has_one_name_and_the_words_of_the_interface`.

Acceptance:

- [ ] Every `Shortcut` of `keys.rs` is on the page, and no entry writes one of them by hand.
- [ ] Two shortcuts share keys only in two views of their own (S skips in Bisect and squashes in the rebase editor),
      never with a key of the window; no literal of `ctrlgit-ui` outside `keys.rs` and the tests writes `Ctrl+`.
- [ ] The first entry is *Open / Exit Settings* with `Ctrl+,` (`⌘,` on macOS).
- [ ] *Help → Keyboard Shortcuts* shows Settings on **Keyboard Shortcuts**.
- [ ] A search that no shortcut matches draws no *Keyboard Shortcuts* card.

### `settings.export` — Export the settings to a file

Saves every setting, the three custom themes included, to a JSON file of the user's choice.

- **Kind**: Operation
- **Function**: `ctrlgit_core::config::export_config_to_path(config, path) -> AppResult<()>`
  (`crates/ctrlgit-core/src/config.rs`).
- **Implemented in**: `SettingsState::export_settings_to_path` (`settings/mod.rs`); the picker opened in
  `crates/ctrlgit-ui/src/app.rs` (`request_export_settings_picker`) and its answer in `app/messages.rs`.
- **Entry points**: **Export…** under the categories (*Export all settings and custom themes to a versioned JSON
  file*), the one place for it: the card *Settings Backup & Portability* of General, which repeated it, is gone
  (interface review 0.33).
- **Asks**: the system's save dialog, *Export CtrlGit Settings*, named `ctrlgit-settings.json`, starting in the
  configuration folder.
- **Plan**: no git; the same text as `settings.save` (sanitized, version-stamped, no secret), written to
  `<name>.json.tmp` and renamed.
- **Thread**: *window*; the dialog in another process.
- **Danger**: None.
- **Undo**: not applicable.
- **After**: *Exported settings to <path>* in the Settings header and the status message; *Failed to export settings:
  <error>* when it cannot be written. The file holds the repository paths, categories, trusted repositories and the
  forge accounts' names and servers, not their tokens.
- **Refuses**: nothing.
- **Settings**: every key.
- **Uses**: `settings.save`.
- **Tested by**: `crates/ctrlgit-core/src/config.rs::disk_export_and_import_round_trip_with_file_paths`,
  `config.rs::version_hardening_clamps_bounds_migrates_legacy_keys_and_preserves_future_keys`,
  `crates/ctrlgit-ui/src/app/e2e_tests/settings.rs::e2e_settings_three_theme_slots_and_export_import_portability`.
- **Differs**: no palette command exports the settings, which the `feature-completeness` skill wants for an action
  run by name (`modals/command_palette.rs`).

Acceptance:

- [ ] **Export…** opens the system's save dialog once.
- [ ] Exporting with the theme `custom-3` named *Solar Custom* and `ctrlgit.pull.mode` `rebase` writes a file that
      imports back with both, and `ctrlgit.configVersion` 4.
- [ ] The file has no `token` and no `api_key`.
- [ ] An unknown key read from `config.json` is in the exported file.

### `settings.import` — Import the settings from a file

Takes the preferences of a JSON file exported before or shared by someone, after asking, and keeps what belongs to this
machine, as *Reset Defaults* does.

- **Kind**: Operation
- **Function**: `ctrlgit_core::config::import_config_from_path(path, current: Option<&AppConfig>) ->
  AppResult<ConfigImportReport>` and `import_config_from_str`, which lays the file over the current settings
  (`imported_over`); `back_up_config_file()` for the copy (`crates/ctrlgit-core/src/config.rs`).
- **Implemented in**: `SettingsState::ask_to_import` and `SettingsState::import_confirmed` (`settings/mod.rs`), which
  apply the zoom, theme, fonts and tab size and save; the question in the Settings footer; the picker in
  `crates/ctrlgit-ui/src/app.rs` and its answer in `app/messages.rs`, which rebuilds the sidebar's open sections.
- **Entry points**: **Import…** under the categories (*Import settings and custom themes from a JSON file*); the
  command palette.
- **Commands**: `PaletteCommand::ImportSettings` (*Preferences: Import Settings…*), which opens Settings and the
  picker; dimmed while the settings file could not be read, with *The settings file could not be read: retry reading
  it first*.
- **Asks**: the system's open dialog, *Import CtrlGit Settings*, starting in the configuration folder; then, in the
  Settings footer, *Import the settings of <file>? Your preferences, themes included, are replaced; repositories,
  categories, trusted repositories, what each repository hides and forge accounts are kept.* with **Cancel** and
  **Import settings**. Leaving Settings or *Reset Defaults* cancels the question.
- **Reads**: the file, secrets left out (a token or key in it is never taken); it goes through the same migrations,
  key-by-key reading and bounds as `settings.read`; read again when the question is answered.
- **Plan**: no git. Kept from this machine: the recent repositories and their categories, the last repository, the
  open tabs, the update check, the trusted repositories (`ctrlgit.security.trustedRepositories`), the speedup notes,
  what each repository hides, its first-parent view, its AI instructions, and the forge accounts and servers
  (`ctrlgit.integrations`), with their tokens in the keychain. Added from the file only where this machine has
  nothing: its recent repositories, its categories whose name is new (without repositories already in a category
  here), the per-repository entries of repositories with none here, and its self-hosted servers (without a token).
  The rest is the file's, its unknown keys too: those a newer version wrote here and the file lacks are dropped (the
  copy keeps them). Then `config.json` is copied to `config.<YYYYMMDD-HHMMSS>.json.bak` (secrets left out), and
  `settings.save`.
- **Thread**: *window*; the dialog in another process.
- **Danger**: Destructive: the preferences are replaced; asked first, and the copy is made before.
- **Undo**: the dated copy named in the status message: import it, or put it back as `config.json` with CtrlGit
  closed.
- **After**: in the Settings header *Imported settings from <file> (schema v<N>)*, or *Imported settings (schema v<N>,
  invalid values repaired)*; in the status message *Imported settings from <path>. The settings as they were are in
  <copy>.* (without the second sentence when there was no `config.json`).
- **Refuses**: a file that is not a JSON object: *Failed to import settings: Error: The selected file is not a valid
  CtrlGit JSON settings object*; an object with no `ctrlgit.` key, another program's file: *Failed to import settings: Error:
  The selected file has no setting of CtrlGit (their names start with 'ctrlgit.'). Nothing was changed*; a file that cannot be read: *Failed to import settings: I/O error: …*; a
  `config.json` that cannot be copied: *Failed to import settings: Could not keep a copy of …*, nothing changed;
  while `config.json` could not be read (`settings.read`): *Failed to import settings: the settings file could not be
  read: retry reading it first*.
- **Settings**: every key.
- **Uses**: `settings.read`, `settings.save`, `settings.theme`.
- **Tested by**: `crates/ctrlgit-core/src/config.rs::export_and_import_preserve_local_repos_when_profile_omits_them`,
  `config.rs::disk_export_and_import_round_trip_with_file_paths`,
  `config.rs::settings_import__keeps_what_belongs_here_and_adds_only_what_is_missing`,
  `crates/ctrlgit-core/src/secrets.rs::settings_save__a_token_another_instance_saved_meanwhile_is_kept`,
  `crates/ctrlgit-ui/src/app/e2e_tests/settings.rs::e2e_settings_three_theme_slots_and_export_import_portability`,
  `app/e2e_tests/settings.rs::settings_import__e2e_asks_first_keeps_a_copy_and_what_belongs_here`.

Acceptance:

- [ ] Importing `{"ctrlgit.configVersion": 2, "ctrlgit.ui.theme": "custom-2", "ctrlgit.ui.customTheme2": {"name":
      "Cyberpunk", "accent": "#ff007f"}}` asks first, then selects *Cyberpunk* and keeps the recent repositories and
      the last repository.
- [ ] **Cancel** changes nothing; **Import settings** leaves a dated copy of `config.json` and names it.
- [ ] Importing `not json`, `[1, 2, 3]` or a `package.json` changes nothing, asks nothing and says *Failed to import settings: …*.
- [ ] After *Reset preferences*, importing a file exported before brings back the theme `custom-2`, its name and its
      accent.
- [ ] A file with `"ctrlgit.editor.tabSize": 99` imports with `8` and says *(schema v…, invalid values repaired)*.
- [ ] A file without this machine's trusted repositories, forge accounts or hidden refs leaves them as they were, and
      a self-hosted server's token stays in the keychain.
- [ ] *Preferences: Import Settings…* opens Settings and the picker.

### `settings.reset` — Reset preferences

Puts every preference back to its default, keeping what belongs to the repositories and the accounts.

- **Kind**: Operation
- **Function**: `ctrlgit_core::config::preferences_reset(current: &AppConfig) -> AppConfig`
  (`crates/ctrlgit-core/src/config.rs`).
- **Implemented in**: `render_settings_footer` (`crates/ctrlgit-ui/src/settings/mod.rs`), which applies the zoom,
  theme and font size and saves; `app.rs` closes the question when Settings is left.
- **Entry points**: **Reset Defaults** under the categories (*Reset all application settings to factory defaults*).
- **Asks**: in place, *Reset every preference to its default? Repositories, categories, trusted repositories and forge
  accounts are kept.*, with **Cancel** and **Reset preferences**.
- **Plan**: no git; every key to its default except `ctrlgit.recentRepos`, `ctrlgit.repoGroups`,
  `ctrlgit.lastOpenedRepo`, `ctrlgit.openRepoTabs`, `ctrlgit.updates.lastCheck`, `ctrlgit.updates.latest`,
  `ctrlgit.security.trustedRepositories`, `ctrlgit.repo.speedupNoteDismissed`, `ctrlgit.graph.hiddenRefs`,
  `ctrlgit.graph.firstParent`, `ctrlgit.ai.repositoryInstructions` and `ctrlgit.integrations`; the default AI
  provider's key is taken from the keychain again; then `settings.save`.
- **Thread**: *window*.
- **Danger**: Confirm, because the preferences, the three custom themes among them, cannot be brought back.
- **Undo**: none; an export made before can be imported (`settings.import`).
- **After**: *Reset the preferences to their defaults* in the Settings header; the theme, zoom and font size change at
  once.
- **Uses**: `settings.save`, `settings.import`.
- **Tested by**: `crates/ctrlgit-core/src/config.rs::a_reset_to_defaults_keeps_what_belongs_to_the_repositories`,
  `crates/ctrlgit-ui/src/app/e2e_tests/settings.rs::e2e_leaving_settings_closes_the_question_of_reset_defaults`,
  `settings.rs::e2e_settings_three_theme_slots_and_export_import_portability`.
- **Differs**: no palette command resets the preferences (`feature-completeness` skill).

Acceptance:

- [ ] **Reset Defaults** then **Cancel** changes nothing.
- [ ] **Reset Defaults** then **Reset preferences** sets the theme to `dark-plus`, empties `ctrlgit.ui.customTheme2`,
      and keeps the recent repositories, the category *Work* and the trusted repository.
- [ ] **Reset Defaults**, then `Esc` and `Ctrl+,`: the question is gone and nothing was reset.
- [ ] The forge accounts and their tokens are still there after a reset.

### `settings.clear-recent` — Clear the recent repositories

Takes one repository, or all of them, off the list of recent repositories kept in the settings.

- **Kind**: Operation
- **Function**: `CtrlGitConfig::remove_repo(path)` for one; for all, `ctrlgit.recentRepos` and `ctrlgit.repoGroups`
  emptied (`crates/ctrlgit-ui/src/settings/general.rs`, `render_general_section`).
- **Implemented in**: General → *Recent Repositories* (`settings/general.rs`).
- **Entry points**: the ✕ of a path (*Remove from recent list*); **Clear All Recent Repositories**.
- **Offered when**: the list is not empty (*No recent repositories recorded.* otherwise).
- **Asks**: for **Clear All Recent Repositories** only, in place: *Remove every repository from CtrlGit's list? The
  folders stay on disk.*, or with categories *Remove every repository from CtrlGit's list, and its <N> categories? The
  folders stay on disk.*, with **Cancel** and **Clear the list**. The ✕ asks nothing.
- **Plan**: no git; `settings.save`.
- **Thread**: *window*.
- **Danger**: Confirm, because the categories are lost with the list; nothing on disk is touched.
- **Undo**: none; a repository comes back when opened again (`repo.open`), its category does not.
- **After**: the list and the Repositories view are empty; the repository tabs open stay open. The ✕ also takes the
  path out of its category, the open tabs list and `ctrlgit.lastOpenedRepo`, without closing its tab, where
  `repo.remove-from-list` closes it.
- **Settings**: `ctrlgit.recentRepos`, `ctrlgit.repoGroups`, `ctrlgit.openRepoTabs`, `ctrlgit.lastOpenedRepo`.
- **Uses**: `repo.repositories-view`, `repo.remove-from-list`.
- **Tested by**: `crates/ctrlgit-core/src/config.rs::older_config_files_reopen_their_tabs_and_a_removed_repository_leaves_them`.
- **Differs**: no palette command clears the recent repositories (`feature-completeness` skill).

Acceptance:

- [ ] With two recent repositories in one category, **Clear All Recent Repositories** asks *Remove every repository from
      CtrlGit's list, and its 1 categories? The folders stay on disk.*
- [ ] **Clear the list** empties `ctrlgit.recentRepos` and `ctrlgit.repoGroups` and leaves both folders on disk.
- [ ] **Cancel** keeps the list.
- [ ] The ✕ of a path removes it from the list and from its category at once, without a question.

### `settings.theme` — Color theme

Chooses the colors of the whole window among the presets, or makes up to three themes of one's own.

- **Kind**: Operation
- **Function**: `crate::theme_picker::render_theme_picker(ui, config) -> bool` and `custom_theme_editor`
  (`crates/ctrlgit-ui/src/theme_picker.rs`); `crate::theme::resolve_theme(theme_id, custom) -> ThemeColors`,
  `resolve_config_theme`, `apply_theme`, `PRESETS`, `update_custom_slot_colors` (`crates/ctrlgit-ui/src/theme.rs`).
- **Implemented in**: Appearance → *Theme* (`settings/appearance.rs`); applied in `app/messages.rs` when the resolved
  colors differ from those applied.
- **Entry points**: Appearance → *Theme*: a preview card per preset and per custom slot; under it, for a preset,
  *Want to tweak a color?* **Customize <preset>** and **Save to Custom 2**, **Save to Custom 3** (or the slots' names);
  for a custom slot, the editor: *Slot:* **Custom 1** / **Custom 2** / **Custom 3**, *Slot name:*, **Copy → <other
  slot>**, *Start from* *Choose a preset…*, the colors in the groups *Surfaces*, *Text* and *Accents* (*Click a color to
  pick it, or type its #rrggbb.*) and the set of graph lane colors.
- **Commands**: none of its own; *Preferences: Color Theme and Appearance* opens the page, as settings.open says.
- **Offered when**: always.
- **What there is**: 13 presets, *Dark+* (`dark-plus`, the default), *GitHub Dark*, *One Dark*, *Dracula*, *Monokai*,
  *Nord*, *Gruvbox Dark*, *Catppuccin Mocha*, *Tokyo Night*, *Solarized Dark*, *Matrix*, *Minghie* and *GitHub Light*;
  three custom slots `custom`, `custom-2`, `custom-3`, each a map of `#rrggbb` by color key (`background`, `accent`, …)
  with an optional `name` and `lanes`; a key it lacks takes Dark+'s color. An unknown theme id shows Dark+. CtrlGit
  keeps the theme whatever the system's light or dark mode.
- **Asks**: **Customize <preset>**, **Save to <slot>**, **Copy → <slot>** and *Start from*, over a custom slot whose
  colors are its own (not empty, not those written), ask in place under the previews: *Replace the colors of
  '<slot>'? They are kept nowhere else.* **Cancel** / **Replace**; an empty slot or one with those colors is written
  without a question. The question goes with the page, as *Reset Defaults*' does: another tab, another page of
  Settings or *Reset Defaults* drops it, nothing written.
- **Thread**: *window*; the colors are applied in the next frame and saved (`settings.save`).
- **Danger**: None for choosing a theme; **Replace** replaces the colors of a custom slot (its name is kept).
- **Undo**: choosing another theme keeps the custom colors for later; a slot's colors replaced are not kept, which
  the question says.
- **After**: the window takes the colors at once; a custom slot chosen empty starts from the theme in use.
- **Settings**: `ctrlgit.ui.theme`, `ctrlgit.ui.customTheme`, `ctrlgit.ui.customTheme2`, `ctrlgit.ui.customTheme3`.
- **Uses**: `settings.save`, `app.material-file-icons`, `graph.lanes`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/settings.rs::e2e_settings_pick_a_theme_and_customize_its_colors`,
  `settings.rs::e2e_settings_three_theme_slots_and_export_import_portability`,
  `settings.rs::e2e_custom_theme_hex_fields_show_their_whole_value`,
  `crates/ctrlgit-core/src/config.rs::three_custom_theme_slots_round_trip_and_resolve_by_id`,
  `config.rs::corrupt_single_theme_slot_or_non_finite_numbers_recover_without_losing_other_slots`,
  `app/e2e_tests/settings.rs::settings_theme__replacing_the_colors_of_a_custom_slot_asks_first`.

Acceptance:

- [ ] Clicking *Dracula* sets `ctrlgit.ui.theme` to `dracula`, the window's background to Dracula's, and saves it.
- [ ] **Customize Dracula** selects `custom` with Dracula's colors; typing `#ff8800` in *Accent hex* changes the accent
      only.
- [ ] Choosing *Dark+* afterwards shows Dark+'s accent and keeps `ctrlgit.ui.customTheme` `accent` `#ff8800`.
- [ ] *Nord*, **Save to Custom 2**, the slot name *Aurora Nord*: the card reads *Aurora Nord* and
      `ctrlgit.ui.customTheme2.name` is `Aurora Nord`; **Copy → Custom 3** copies its accent to `custom-3`.
- [ ] A file with `"ctrlgit.theme": "custom-1"` reads `ctrlgit.ui.theme` `custom`.
- [ ] With *Aurora Nord*'s accent changed, *Dracula* then **Save to Aurora Nord** asks *Replace the colors of 'Aurora
      Nord'? They are kept nowhere else.*; **Cancel** keeps the accent, **Replace** writes Dracula's colors and keeps
      the name.
- [ ] A question left open, then Settings left and opened again, is gone and the slot's colors are unchanged.

### `settings.interface-text` — Interface font size and scroll speed

Two sliders of Appearance that change the whole window: the size of the interface's text, apart from the code's, and
how far the wheel and the trackpad scroll.

- **Kind**: Operation
- **Function**: the rows *Interface Font Size* (`setting_slider_row`) and *Scroll Speed* (`render_scroll_speed_row`)
  of `render_appearance_section` (`crates/ctrlgit-ui/src/settings/appearance.rs`); `crate::theme::set_ui_font_size`;
  the scroll speed applied in `app.rs` to every scroll area.
- **Implemented in**: Appearance → *Panel Sizing & Dimensions* and *Scrolling*.
- **Entry points**: the two sliders; `PaletteCommand::OpenThemeSettings` opens the page (`settings.open`).
- **What it does**: *Interface Font Size*, 10 to 22 px in half pixels, default 16, sizes the text of toolbars, lists,
  panels and menus (rows, columns, badges and icons grow with it), the code keeping Editor → *Font size* (9 to 24 px,
  default 14). *Scroll Speed*, 50 % to 300 % in steps of 10 %, default 100 % (a wheel notch scrolls 100 points, as a
  browser), whatever the interface zoom.
- **Thread**: *window*; saved (`settings.save`).
- **Danger**: None.
- **Undo**: move the slider back; **Reset Defaults**.
- **Settings**: `ctrlgit.ui.fontSize`, `ctrlgit.ui.scrollSpeed`, `ctrlgit.editor.fontSize`.
- **Uses**: `settings.save`, `app.zoom`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/settings.rs::e2e_the_interface_font_size_is_set_apart_from_the_code`,
  `app/e2e_tests/scrolling.rs::e2e_the_scroll_speed_is_set_in_appearance_and_saved`,
  `crates/ctrlgit-core/src/config.rs::a_scroll_speed_edited_by_hand_is_held_to_the_slider`,
  `config.rs::older_config_files_get_the_default_sizes`.

Acceptance:

- [ ] A new installation has `ctrlgit.ui.fontSize` 16, `ctrlgit.editor.fontSize` 14 and `ctrlgit.ui.scrollSpeed` 1.0.
- [ ] Setting *Interface Font Size* to 19 leaves the code at 14.
- [ ] *Scroll Speed* moves in steps of 10 % and is saved.
- [ ] `"ctrlgit.ui.scrollSpeed": 9` in the file reads 3.0; `"ctrlgit.ui.fontSize": 40` reads 22.

### `settings.identity` — Set the git identity

Writes the name and email git puts in commits, for the repository open or for every repository.

- **Kind**: Operation
- **Function**: `CtrlGitApp::apply_identity(scope: IdentityScope)` (`crates/ctrlgit-ui/src/app.rs`), which runs
  `git_exec(dir, ["config", …])` in a queued job.
- **Implemented in**: Git & Identity → *Repository Git Author Identity* (`settings/git.rs`,
  `render_git_identity_section`); `SettingsState::identity_applied` (`settings/mod.rs`).
- **Entry points**: *Author Name:* and *Author Email:*, filled from the identity of the repository open (as git reads
  it); **Apply to Current Repository** (with a repository open); **Apply Globally (--global)**. The commit box's
  **Set Name and Email…** and `PaletteCommand::OpenIdentitySettings` open the page (`settings.open`).
- **Offered when**: **Apply to Current Repository** with a repository shown; **Apply Globally (--global)** always.
- **Plan**: `git config user.name <name>`, then `git config user.email <email>`; with **Apply Globally (--global)**,
  `git config --global user.name <name>`, then `git config --global user.email <email>`, run in the temporary folder
  when no repository is open.
- **Thread**: *background*, the repository's job queue (*Setting the repository's git identity*, *Setting the global
  git identity*).
- **Danger**: None (the values before are replaced, as `git config` does).
- **Undo**: none; the value before is not kept.
- **After**: *Updated the repository's git identity* or *Updated the global git identity* in the Settings header.
- **Refuses**: an empty name or email: *Could not set the git identity: type a name and an email*; git's refusal:
  *Could not set the git identity: <error>*; a job that cannot start: *Could not start <label>*.
- **Uses**: `commit.setup-note`, `commit.create`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/settings.rs::e2e_the_identity_applied_from_settings_says_when_git_refuses_it`,
  `app/e2e_tests/palette.rs::e2e_the_commit_box_asks_for_a_name_before_git_refuses_the_commit`.

Acceptance:

- [ ] With *Author Name:* `Someone Else`, **Apply to Current Repository** runs `git config user.name "Someone Else"`
      and says *Updated the repository's git identity*.
- [ ] With `.git/config.lock` present, it says a message starting *Could not set the git identity* and `user.name` is
      unchanged.
- [ ] An empty email says *Could not set the git identity: type a name and an email* and runs no git.
- [ ] With no repository open, **Apply to Current Repository** is not shown and **Apply Globally (--global)** runs
      `git config --global user.email <email>`.

### `settings.autocrlf` — Git's line ending conversion

Sets git's `core.autocrlf` for the repository open or for every repository.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ops::set_autocrlf(root, global, value: Option<&str>) -> AppResult<()>` after
  `ops::get_autocrlf(root, global) -> Option<String>` (`crates/ctrlgit-core/src/ops/conflict.rs`).
- **Implemented in**: Editor & Line Endings → *Git Line Ending Conversion (core.autocrlf)* (`settings/git.rs`,
  `render_editor_section`).
- **Entry points**: the rows *This repository:* (with a repository open) and *All repositories (--global):*, each with
  *Not set*, *true*, *input* and *false*.
- **Reads**: `git config --local --get core.autocrlf` and `git config --global --get core.autocrlf`, with the page's
  other git settings on a thread (`settings.open`), when the card is first drawn for a repository and after each
  change; *Reading git's configuration…* until they come.
- **Plan**: `git config --local core.autocrlf <value>` or `git config --global core.autocrlf <value>`; *Not set*:
  `git config --local --unset core.autocrlf` (or `--global`), only when it is set.
- **Thread**: *background*: the reads on a thread, the write a job of the repository's queue (`GitConfigWrite`,
  `JobFollowUp::GitConfigSettings`); the choice shows at once.
- **Danger**: None: files already checked out are not rewritten; checkouts and commits from then on are converted.
- **Undo**: choose the value before (shown until the change).
- **After**: in the Settings header *core.autocrlf in this repository set to <value>*, *core.autocrlf globally set to
  <value>*, or *… removed*.
- **Refuses**: *Could not change core.autocrlf: <error>*; a value other than `true`, `input` or `false`: *Invalid
  core.autocrlf value: <value>* (not reachable from the page).
- **Uses**: `diff.edit-file`, `conflict.save`.
- **Tested by**: `crates/ctrlgit-core/src/ops/tests.rs::autocrlf_is_set_and_removed_in_the_repository_config`,
  `crates/ctrlgit-ui/src/app/e2e_tests/diffs.rs::e2e_settings_editor_sets_autocrlf_for_the_repository`,
  `app/e2e_tests/window_thread.rs::settings_autocrlf__e2e_a_choice_is_written_off_the_window_thread`.

Acceptance:

- [ ] Choosing *input* under *This repository:* writes `core.autocrlf=input` in the repository's config and says
      *core.autocrlf in this repository set to input*; the click starts no git on the window's thread.
- [ ] Choosing *Not set* then removes it, and choosing *Not set* again runs no `--unset`.
- [ ] With no repository open, only *All repositories (--global):* is shown.
- [ ] `set_autocrlf(root, false, Some("yes"))` fails with *Invalid core.autocrlf value: yes*.

## Every setting

Bounds are those `AppConfig::sanitize` holds a value to; the Settings page may offer less. *Not shown* means the app
keeps the value itself (a size dragged, a choice made elsewhere, state). Cards in the last column that are not written
yet, or that do not name the key yet, are the ones that should.

| Setting | Default | Section | What it does | Cards |
| --- | --- | --- | --- | --- |
| `ctrlgit.ai` | the first installed of Claude, Gemini, OpenAI (Codex), Copilot, else Ollama, with its endpoint and no model (`model` and `conflict_model` empty: a CLI's own default, Gemini's `gemini-flash-latest`, a custom server's own; OpenAI, Anthropic and Ollama ask for one); Conventional Commits, 300 tokens, temperature 0.2; on, commit messages and conflicts on, ask before sending | AI Assistant | The AI assistant: provider, models (sent as they are, chosen from the provider's list or typed), endpoint, limits, what it may do and the confirmation before sending; its key is in the keychain (`ai:<provider>`) | `ai.toggle`, `ai.provider`, `ai.models`, `ai.commit-message`, `ai.confirm-send`, `ai.test-connection`, `conflict.resolve-with-ai` |
| `ctrlgit.ai.repositoryInstructions` | `{}`, left out when empty | AI Assistant | What the AI keeps in mind on the conflicts of a repository, by its path | `conflict.resolve-with-ai` |
| `ctrlgit.appVersion` | the running version | *not shown* (the footer shows the running one) | The CtrlGit that last saved or exported the file | `settings.read`, `settings.save`, `settings.export` |
| `ctrlgit.avatars.download` | `true` | Graph View | Download the authors' pictures (Gravatar, GitHub); off, initials and no email leaves the computer | `graph.avatars`, `forge.avatars` |
| `ctrlgit.blame.enabled` | `true` | Diff, Blame & Merge | *Show the blame button*: **Toggle Git Blame** in the diff and file views, and the palette's command | `history.blame` |
| `ctrlgit.blame.ignoreWhitespaceAndMoves` | `false` | Diff, Blame & Merge | Blame with `-w -M` | `history.blame` |
| `ctrlgit.branches.openIn` | `checkout` | *not shown* | Read into `RepoState::open_branches` (`types.rs:751`) and used nowhere | `settings.read` |
| `ctrlgit.checkout.autostash` | `true` | General | A checkout git refuses over uncommitted changes stashes them, checks out and applies them back; off, it fails as with git | `branch.checkout`, `branch.checkout-with-changes`, `branch.create`, `branch.track-remote`, `branch.reset-local-to-remote`, `reflog.checkout`, `reset.checkout-commit`, `tag.checkout` |
| `ctrlgit.cherryPick.promptConfirmation` | `true` | General | Review the commits in the cherry-pick editor before they are applied | `pick.cherry-pick` |
| `ctrlgit.clone.defaultFolder` | empty | General | The folder the Clone dialog proposes, and where *Open* starts with no repository | `repo.clone`, `repo.open` |
| `ctrlgit.clone.recurseSubmodules` | `true` | General | Clone the submodules with the repository | `repo.clone`, `submodule.recurse-on-clone` |
| `ctrlgit.commit.pushAfterCommit` | `false` | *not shown* (chosen beside the commit button) | Push after each commit | `commit.commit-and-push` |
| `ctrlgit.configVersion` | `4` | *not shown* (the footer shows *Schema v4*) | The file's schema version: older ones are migrated when read, a newer one is kept | `settings.read`, `settings.save` |
| `ctrlgit.confirm.clearStashes` | `true` | Confirmations | Ask before clearing every stash | `stash.clear` |
| `ctrlgit.confirm.deleteBranch` | `true` | Confirmations | Ask before deleting one local branch (`git branch -d`); a branch not merged asks again before `-D` either way | `branch.delete` |
| `ctrlgit.confirm.discardAll` | `true` | Confirmations | Ask before discarding all the working changes | `changes.discard-all`, `changes.discard` |
| `ctrlgit.confirm.discardFiles` | `true` | Confirmations | Ask before discarding files | `changes.discard`, `changes.restore-file` |
| `ctrlgit.confirm.discardSelectedLines` | `true` | Confirmations | Ask before discarding selected lines | `changes.discard-lines` |
| `ctrlgit.confirm.dropStash` | `true` | Confirmations | Ask before dropping a stash | `stash.drop` |
| `ctrlgit.confirm.hardReset` | `true` | Confirmations | Ask before a hard reset; off, a reset that would lose uncommitted work is refused | `reset.hard`, `reflog.reset` |
| `ctrlgit.conflicts.autoResolve` | `false` | Diff, Blame & Merge (*Merge Tool*) | The merge tool picks a side when both sides agree or only one changed | `conflict.resolve` |
| `ctrlgit.conflicts.fillWindow` | `true` | Diff, Blame & Merge (*Merge Tool*) | The merge tool fills the window: the sidebar and the inspector step aside while it is open; read from `ctrlgit.conflicts.hideSidebar` in files saved before 0.32 | `conflict.resolve`, `app.toggle-sidebar`, `app.toggle-inspector` |
| `ctrlgit.conflicts.panesShare` | `0.5` (0.1–0.9) | *not shown* (the merge tool's splitter) | The share of the merge tool's height for its panes | `conflict.resolve` |
| `ctrlgit.diff.hideSidebar` | `true` | Diff, Blame & Merge | Hide the sidebar while a diff, a file, its history or Compare fills the centre | `diff.show`, `app.toggle-sidebar` |
| `ctrlgit.diff.ignoreTrimWhitespace` | `false` | Diff, Blame & Merge (*Show leading/trailing whitespace differences*, the other way round) | Hide changes that are only whitespace at the start or end of lines | `diff.show`, `compare.show`, `history.file-history` |
| `ctrlgit.diff.style` | `unified` | Diff, Blame & Merge | `unified` or `side-by-side` | `diff.show`, `compare.show` |
| `ctrlgit.diff.wordWrap` | `false` | Diff, Blame & Merge | Wrap long lines in the diff and file views and in Compare | `diff.word-wrap`, `diff.file-view`, `diff.edit-file`, `compare.show`, `history.file-history` |
| `ctrlgit.diffTool.command` | empty: git's `diff.tool`, else the first preset installed | External Tools | The diff tool, with `$LOCAL` and `$REMOTE` | `diff.open-in-diff-tool`, `diff.open-folders-in-diff-tool` |
| `ctrlgit.discard.moveToTrash` | `true` | General (*Discarded Files*) | Discarded files go to the Recycle Bin / Trash first | `changes.discard`, `changes.discard-all`, `changes.discard-lines`, `changes.restore-file`, `conflict.save`, `conflict.use-side`, `conflict.keep-base`, `conflict.restart`, `reset.hard`, `stash.save`, `stash.undo-apply`, `submodule.discard`, `submodule.deinit`, `submodule.delete` |
| `ctrlgit.editor.autoOpen` | `false` | External Tools | Open the external editor when a repository opens | `repo.open`, `repo.open-in-editor` |
| `ctrlgit.editor.command` | `code` | External Tools | The external editor | `repo.open-in-editor`, `diff.open-in-editor`, `repo.open` |
| `ctrlgit.editor.fontSize` | `14` (9–24) | Editor & Line Endings | Size of code in the diff viewer, blame and merge tool | `diff.show`, `diff.file-view`, `diff.edit-file`, `settings.interface-text` |
| `ctrlgit.editor.lineEnding` | `auto` | Editor & Line Endings | Line endings of the merge tool's Output when it is saved: `auto` (the file's), `lf` or `crlf`; the file editor keeps each file's own | `conflict.save` |
| `ctrlgit.editor.tabSize` | `4` (1–8) | Editor & Line Endings | Columns a tab advances to | `diff.show`, `diff.file-view`, `diff.edit-file` |
| `ctrlgit.fetch.autoIntervalMinutes` | `5` (0 off, at most 1440; Settings 0–60) | General | Minutes between background fetches | `sync.background-fetch` |
| `ctrlgit.fetch.autoPrune` | `true` | General | Every fetch and pull passes `--prune`, for the remote branches alone; off, git's `fetch.prune` decides | `sync.fetch`, `sync.background-fetch`, `sync.pull`, `sync.pull-from`, `remote.fetch` |
| `ctrlgit.fileBlame.age.enabled` | `true` | Diff, Blame & Merge | The blame's age heat-map | `history.blame-age` |
| `ctrlgit.fileBlame.age.oldAfterDays` | `730` (1–36,500; Settings 30–3650) | Diff, Blame & Merge | Days after which a line counts as old | `history.blame-age` |
| `ctrlgit.fileBlame.age.oldColor` | `#316dca` | *not shown* (the file only) | Color of the oldest lines | `history.blame-age` |
| `ctrlgit.fileBlame.age.recentColor` | `#e5534b` | *not shown* (the file only) | Color of the newest lines | `history.blame-age` |
| `ctrlgit.files.treeView` | `true` | Diff, Blame & Merge (*Default File List*) | Lists of changed files as a tree of folders, else one path per file | `compare.show`, `changes.show` |
| `ctrlgit.flowDiff.collapseUnchanged` | `true` | Diff, Blame & Merge | Collapse the unchanged regions of a diff | `diff.show`, `diff.read-file-diff`, `compare.show` |
| `ctrlgit.forge.autolinks` | `[]` | Cloud & Forge Integrations | Link rules for commit messages: a prefix and an address with `<num>` | `forge.message-links` |
| `ctrlgit.forge.ciStatus` | `true` | Cloud & Forge Integrations | Show the CI status of commits, branches and pull requests | `ci.status`, `ci.marks`, `ci.toggle` |
| `ctrlgit.forge.pullRequests` | `true` | Cloud & Forge Integrations | The pull requests: list, create, check out; off, no request is sent for them | `pr.list`, `pr.toggle`, `pr.create`, `branch.drag-and-drop` |
| `ctrlgit.forge.pullRequestsAutoLoad` | `true` | Cloud & Forge Integrations | Read the pull requests when a repository opens and refreshes; off, only when asked | `pr.auto-load` |
| `ctrlgit.git.executablePath` | empty | General | The `git` run when `ctrlgit.git.useCustomExecutable` is on; the one on `PATH` is looked for on a thread (*Looking for git on PATH…*) | `repo.git-check` |
| `ctrlgit.git.inProcessReads` | `true` | General (*Read backend*) | Read history, status, details and diffs in-process (gitoxide); `CTRLGIT_NO_INPROC=1` overrides it | `repo.refresh`, `diff.read-file-diff`, `compare.read-diffs` |
| `ctrlgit.git.saveCredentials` | `true` | Git & Identity (*Credentials*) | Save the HTTPS credentials a remote accepted in the keychain; off, kept for the session | `account.saved-credentials`, `account.credential-prompt`, `account.token-for-git` |
| `ctrlgit.git.skipHooksWhenReplaying` | `false` | Git & Identity (*Git Hooks*) | Rebase, cherry-pick and revert without the repository's hooks | `hooks.stop-note`, `rebase.onto`, `rebase.interactive`, `rebase.drop-commits`, `rebase.squash-commits`, `pick.cherry-pick`, `pick.revert`, `operation.continue-operation` |
| `ctrlgit.git.useCustomExecutable` | `false` | General | Run the `git` of `ctrlgit.git.executablePath` instead of the one on `PATH` | `repo.git-check` |
| `ctrlgit.graph.authorWidth` | `130` (80–300) | Graph View | Width of the Author column | `graph.columns` |
| `ctrlgit.graph.avatars` | `true` | Graph View | Draw each commit as its author's avatar | `graph.avatars`, `forge.avatars` |
| `ctrlgit.graph.branchLabelColors` | `true` | Graph View (*Dynamic Branch Label Colors*) | A branch chip takes its lane's color | `graph.ref-labels` |
| `ctrlgit.graph.dateFormat` | `yyyy-mm-dd` | Graph View | Day order of the Date column: `yyyy-mm-dd`, `dd/mm/yyyy` or `mm/dd/yyyy` | `graph.columns` |
| `ctrlgit.graph.dateWidth` | `85` (60–220) | Graph View | Width of the Date column | `graph.columns` |
| `ctrlgit.graph.firstParent` | `[]` by repository, left out when empty | *not shown* | The repositories whose graph follows first parents only | `graph.first-parent` |
| `ctrlgit.graph.graphWidth` | none: fitted (40–1200) | *not shown* (the graph column's splitter) | Width of the lanes column | `graph.columns` |
| `ctrlgit.graph.hiddenRefs` | `{}` by repository, left out when empty | *not shown* | What each repository's graph hides | `graph.hide-ref`, `graph.show-all-hidden` |
| `ctrlgit.graph.initialLoadCommits` | `1000` (50–50,000) | Graph View | Commits loaded when a repository opens | `graph.load-more`, `repo.refresh` |
| `ctrlgit.graph.refsWidth` | `170` (30–600) | Graph View | Width of the Branch / Tag column | `graph.ref-labels`, `graph.columns` |
| `ctrlgit.graph.shaWidth` | `68` (50–160) | Graph View | Width of the SHA column | `graph.columns` |
| `ctrlgit.graph.showAuthor` | `true` | Graph View | Show the Author column | `graph.columns` |
| `ctrlgit.graph.showDate` | `true` | Graph View | Show the Date column | `graph.columns` |
| `ctrlgit.graph.showRefs` | `true` | Graph View | Show the Branch / Tag column; off, the chips go before the message | `graph.ref-labels`, `graph.columns` |
| `ctrlgit.graph.showSha` | `true` | Graph View | Show the SHA column | `graph.columns` |
| `ctrlgit.graph.timeFormat` | `24h` for a new installation; `none` for a file without the key | Graph View (*Time*) | The time after the day: `none`, `24h` or `12h` | `graph.columns` |
| `ctrlgit.inspector.commitMessageHeight` | `140` (60–600) | *not shown* (dragged in the inspector) | Most height the selected commit's message takes before it scrolls | `app.window-state` |
| `ctrlgit.inspectorWidth` | `340` (200–750) | Appearance | Width of the inspector | `app.window-state`, `compare.show` |
| `ctrlgit.integrations` | the four cloud accounts (`github.com`, `gitlab.com`, `dev.azure.com`, `bitbucket.org`), no server of one's own; pull requests `open`, 25, drafts included | Cloud & Forge Integrations | Hosting accounts and self-hosted servers (their tokens in the keychain) and the pull request list's filter | `account.connect`, `account.self-hosted-server`, `account.token-for-git`, `forge.service-of-remote`, `ci.status`, `pr.create` |
| `ctrlgit.lastOpenedRepo` | none | *not shown* | The repository shown when the window last switched, opened at startup | `repo.open`, `repo.reopen-tabs`, `repo.remove-from-list` |
| `ctrlgit.lfs.autoPrune` | `false` | Git LFS | Prune the LFS cache after a fetch | `lfs.auto-prune` |
| `ctrlgit.lfs.pruneOlderThanDays` | `30` (1–3650; Settings 1–180) | Git LFS | Age of the LFS objects a prune removes | `lfs.prune`, `lfs.auto-prune` |
| `ctrlgit.markdown.mermaidDiagrams` | `true` | Diff, Blame & Merge (*Markdown Preview*) | Draw Mermaid blocks as diagrams | `diff.markdown-preview`, `diff.mermaid-diagrams` |
| `ctrlgit.mergeTool.command` | empty: the first preset installed | External Tools | The external merge tool, with `$BASE`, `$LOCAL`, `$REMOTE` and `$MERGED` | `conflict.open-in-merge-tool` |
| `ctrlgit.openRepoTabs` | `[]` | *not shown* | The repository tabs open, in order | `repo.reopen-tabs`, `repo.open`, `repo.open-in-background-tab`, `repo.close-tab`, `repo.remove-from-list` |
| `ctrlgit.pull.autostash` | `true` | General | Pull with `--autostash` | `sync.pull`, `sync.pull-from` |
| `ctrlgit.pull.mode` | `gitConfig` | General (*Pull mode*) | `gitConfig`, `merge`, `rebase` or `ffOnly` | `sync.pull`, `sync.pull-from` |
| `ctrlgit.recentRepos` | `[]` | General (*Recent Repositories*) | The repositories opened before | `repo.open-recent`, `repo.repositories-view`, `repo.remove-from-list`, `repo.open`, `settings.clear-recent` |
| `ctrlgit.repoGroups` | `[]`; recent repositories without one go in *Repositories* | General (cleared with *Recent Repositories*) | The categories of the Repositories view | `repo.repositories-view`, `repo.categories`, `repo.move-to-category`, `repo.remove-from-list`, `repo.open`, `settings.clear-recent` |
| `ctrlgit.repo.speedupNoteDismissed` | `[]` | *not shown* | The repositories whose *Git can be faster here* note was dismissed | `large-repo.speedup-note` |
| `ctrlgit.repository.refreshIntervalSeconds` | `5` (1–3600; Settings 1–60) | General | Seconds between refreshes of the repository | `repo.auto-refresh` |
| `ctrlgit.scm.stashButtons` | `true` | Appearance (*Git Action Bar*) | The Stash button of the action bar | `stash.save` |
| `ctrlgit.security.trustedRepositories` | `[]` | Git & Identity (*Trusted Repositories*) | The repositories trusted to run commands of their own | `repo.trust` |
| `ctrlgit.showInspector` | `true` | Appearance | Show the inspector | `app.toggle-inspector` |
| `ctrlgit.showSidebar` | `true` | Appearance | Show the sidebar | `app.toggle-sidebar` |
| `ctrlgit.sidebar.openSections` | `{}`: each section's default | *not shown* | Which sections of the sidebar are expanded | `app.window-state` |
| `ctrlgit.sidebarWidth` | `240` (140–600) | Appearance | Width of the sidebar | `app.window-state` |
| `ctrlgit.ssh.mode` | `system` | SSH (*Connect with*) | `system`, `localAgent` or `ctrlgitKey` | `ssh.connection-mode`, `ssh.generate-key` |
| `ctrlgit.ssh.passphraseStorage` | `ask` | SSH | What becomes of the key's passphrase: `ask`, `session` or `keychain` | `ssh.passphrase-prompt`, `ssh.remember-passphrase` |
| `ctrlgit.ssh.privateKeyPath` | empty | SSH | The private key of `ctrlgitKey` | `ssh.key`, `ssh.connection-mode`, `ssh.generate-key` |
| `ctrlgit.ssh.publicKeyPath` | empty | SSH | Its public key, shown, copied and given to the services | `ssh.key`, `ssh.connection-mode`, `ssh.generate-key`, `commit.sign` |
| `ctrlgit.ssh.strictHostKeyChecking` | `ask` | SSH | An unknown host: `ask`, `acceptNew` or `yes` | `ssh.connection-mode`, `ssh.known-host-prompt` |
| `ctrlgit.startup.reopenTabs` | `true` | General (*Startup & Updates*) | Reopen the last session's tabs at startup | `repo.reopen-tabs` |
| `ctrlgit.submodules.recurse` | `true` | Submodules & Worktrees | Update submodules recursively | `submodule.update`, `submodule.update-from-remote` |
| `ctrlgit.submodules.showStatusBadges` | `true` | Submodules & Worktrees (*Show submodule status*) | The submodules' status in the sidebar | `submodule.status`, `submodule.url-drift` |
| `ctrlgit.submodules.statusIntervalSeconds` | `5` (5–3600) | Submodules & Worktrees | Seconds between reads of the submodules' changes | `submodule.status` |
| `ctrlgit.submodules.updateAfterCheckout` | `false` | Submodules & Worktrees | `git submodule update` after a checkout, initialised submodules only | `branch.checkout`, `branch.create`, `submodule.update` |
| `ctrlgit.toolbar.fetchAction` | `fetchAll` | General (*Fetch button*, the same as the arrow beside the Fetch button) | What the Fetch button runs: `fetchAll`, `pull` (as `ctrlgit.pull.mode` says), `pullMerge`, `pullFfOnly` or `pullRebase` | `sync.fetch-button` |
| `ctrlgit.ui.customTheme` | `{}` | Appearance (*Theme*) | Colors of the custom slot `custom` (*Custom 1*), its name and lanes | `settings.theme` |
| `ctrlgit.ui.customTheme2` | `{}` | Appearance (*Theme*) | Colors of the slot `custom-2` | `settings.theme` |
| `ctrlgit.ui.customTheme3` | `{}` | Appearance (*Theme*) | Colors of the slot `custom-3` | `settings.theme` |
| `ctrlgit.ui.fontSize` | `16` (10–22) | Appearance (*Interface Font Size*) | Size of the interface's text, apart from the code's | `settings.interface-text` |
| `ctrlgit.ui.materialFileIcons` | `true` | Appearance (*Theme*) | File and folder icons by type | `app.material-file-icons`, `app.quick-open` |
| `ctrlgit.ui.scrollSpeed` | `1.0` (0.5–3.0) | Appearance (*Scrolling*) | How far the wheel and the trackpad scroll | `settings.interface-text` |
| `ctrlgit.ui.startupAnimation` | `cinematic` | Appearance (*Startup*) | `cinematic`, `quick` or `off` | `app.startup-animation` |
| `ctrlgit.ui.startupAnimationNext` | `0` | *not shown* | Which seal the next start shows | `app.startup-animation` |
| `ctrlgit.ui.theme` | `dark-plus` | Appearance (*Theme*) | A preset's id or a custom slot's (`custom`, `custom-2`, `custom-3`) | `settings.theme` |
| `ctrlgit.ui.zoomFactor` | `1.0` (0.7–1.8) | Appearance (*Interface Zoom*) | Scale of the window, from 1.1 | `app.zoom` |
| `ctrlgit.updates.check` | `true` | General (*Startup & Updates*) | Look for a newer release once a day | `app.update-check` |
| `ctrlgit.updates.lastCheck` | `0` | *not shown* | When the latest release was last asked for | `app.update-check` |
| `ctrlgit.updates.latest` | none | *not shown* | The latest release found | `app.update-check` |
| `ctrlgit.worktrees.copyFiles` | `[]` | Submodules & Worktrees | Untracked files or folders copied into a new worktree (`.env`) | `worktree.add` |
| `ctrlgit.worktrees.folder` | `${repo}.worktrees` | Submodules & Worktrees | Where new worktrees go | `worktree.add` |
| `ctrlgit.worktrees.linkFolders` | `[]` | Submodules & Worktrees | Folders of the main worktree linked into a new worktree (`node_modules`) | `worktree.add` |

Keys that have no place: `ctrlgit.branches.openIn` is read and used by nothing. Keys older versions wrote are read once
and renamed or moved (`settings.read`): `ctrlgit.theme`, `ctrlgit.zoomFactor`, `ctrlgit.customTheme`,
`ctrlgit.ui.customTheme1`, `ctrlgit.ui.customThemeSlots`, and the secrets `ctrlgit.integrations.<account>.token`,
`custom_hosts[].token` and `ctrlgit.ai.api_key`, which go to the keychain.

**Settings kept in git's own configuration.** Settings writes these with `git config`, in the repository open or with
`--global`; they are not in `config.json`.

| Git setting | Section | Cards |
| --- | --- | --- |
| git: `user.name`, `user.email` | Git & Identity (*Repository Git Author Identity*) | `settings.identity`, `commit.setup-note` |
| git: `gpg.format`, `user.signingKey`, `commit.gpgSign` | Git & Identity (*Commit Signing*) | `commit.sign`, `commit.setup-note` |
| git: `commit.template` | Git & Identity (*Commit Template*) | `commit.template` |
| git: `rebase.updateRefs` | Git & Identity (*Stacked Branches on Rebase*) | `rebase.update-refs` |
| git: `core.fsmonitor` | General → *Large Repositories* | `large-repo.fsmonitor`, `large-repo.settings` |
| git: `core.untrackedCache` | General → *Large Repositories* | `large-repo.untracked-cache`, `large-repo.settings` |
| git: `maintenance.repo` (`git maintenance start`, `unregister`), `maintenance.auto`, `maintenance.strategy` | General → *Large Repositories* (*Background Maintenance*) | `large-repo.maintenance`, `large-repo.settings` |
| git: `push.recurseSubmodules` | Submodules & Worktrees (*Submodules on Push*) | `submodule.push-first` |
| git: `core.autocrlf` | Editor & Line Endings (*Git Line Ending Conversion*) | `settings.autocrlf` |
| git: `filter.lfs.*` (`git lfs install --local`) | Git LFS | `lfs.install` |
| git: `rerere.enabled` | not in Settings: the command palette only | `conflict.rerere-toggle` |
