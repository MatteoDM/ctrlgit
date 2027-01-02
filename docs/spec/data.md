# Stored data

Every file CtrlGit writes and reads again on a later run, as the code writes it today. These files are already on
users' machines: a change to any of them from now on needs a migration and a test that reads a recorded old file.

## Where the folders are

| Folder | Linux | macOS | Windows |
| --- | --- | --- | --- |
| **config folder** | `$XDG_CONFIG_HOME/ctrlgit/` or `~/.config/ctrlgit/` | `~/Library/Application Support/ctrlgit/` | `%APPDATA%\ctrlgit\` (roaming) |
| **cache folder** | `$XDG_CACHE_HOME/ctrlgit/` or `~/.cache/ctrlgit/` | `~/Library/Caches/ctrlgit/` | `%LOCALAPPDATA%\ctrlgit\` |
| **temporary folder** | `$TMPDIR` or `/tmp` | `$TMPDIR` | `%TEMP%` |

Both the config and the cache folder come from the `directories` crate (`BaseDirs::config_dir`, `cache_dir`). When
`CTRLGIT_CONFIG_DIR` is set and not empty, the config folder is that folder, and the avatars go to
`$CTRLGIT_CONFIG_DIR/avatars/` instead of the cache folder (`config::get_config_path`, `avatars::cache_dir`). On
Windows and macOS only that variable isolates a run: `APPDATA`, `HOME` and `XDG_CONFIG_HOME` do not. The temporary
folder is not moved by it.

## What is stored

| What | Where | Format | Written by | Read by | May it be lost? |
| --- | --- | --- | --- | --- | --- |
| **Settings** | config folder, `config.json` | JSON object, pretty-printed; keys `ctrlgit.<area>.<name>` (see [What never changes](#what-never-changes)); `ctrlgit.configVersion` (now 4) and `ctrlgit.appVersion` | `config::save_config`, on every change the window makes to `AppConfig` and in `on_exit`; Settings *Import* and *Reset Defaults* through the same save | `config::load_config_checked_without_waiting` when the window opens (`CtrlGitApp::new`), `load_config` elsewhere | **No**: the user's preferences, the recent repositories and their categories, the open tabs, which repositories are trusted, what each repository hides in the graph |
| Settings as they were before a repair or an import | config folder, `config.<YYYYMMDD-HHMMSS>.json.bak`, the ten latest kept (an older version's `config.json.bak` is left alone) | the original bytes (secrets removed) | `read_config_file`, when a value was unreadable, clamped or repaired, or the file was not JSON or not UTF-8 (unless the latest copy holds the same bytes); `back_up_config_file`, before Settings *Import* | the user, by hand, or *Import* | Yes, past the ten latest |
| Settings before a version migration | config folder, `config.v<N>.json.bak` (`N` = the file's old version) | the original text (secrets removed) | `read_config_file`, at each load of an older version until the next save rewrites it | the user, by hand | Yes, once the migrated file is saved |
| Settings being written | config folder, `config.json.tmp` | the new text | `write_atomic_json`, renamed over `config.json` at once | nobody | Yes; left only by a crash between write and rename |
| **Commit messages written** | config folder, `commit-messages.json`; its copies `commit-messages.<YYYYMMDD-HHMMSS>.json.bak` | JSON `{"version":2,"repositories":[{"root":…,"messages":[…]}]}`, newest first; at most 64 KB a repository and 1 MB in all | `MessageHistory::save` on a thread of its own (`app/message_history.rs`), when a commit is asked for, under the lock of `commit-messages.json.lock`, merged with the file | `MessageHistory::load`, once at startup | Not without asking: they are the user's text (↑ / ↓ in the summary, the history menu) |
| The commands a stopped rebase may run without a question | config folder, `rebase-commands.json` | JSON `{"version":1,"operations":[{"gitDir":…,"from":…,"commands":[…]}]}`: the worktree's Git directory, the commit the operation started from and the SHA-256 of each command, never the command (it may hold a password); newest first, the 64 newest | `ops::commands_ahead`, before a plan with **+ exec** starts and after **Run them and continue**, under the lock of `rebase-commands.json.lock`; taken out when the operation ends in CtrlGit | the same, at *Continue* and *Skip* of an operation that runs commands | Yes: the question is asked once more |
| Window place and size | config folder, `window.ron` | RON, eframe's storage: key `window` holding egui-winit's `WindowSettings` (`normal_geometry`, `fullscreen`, `maximized`); egui's own memory is not saved (`persist_egui_memory` is `false`) | the app's `WindowState::save` through eframe's storage, on exit and every 30 seconds when it changed | eframe, before the first frame | Yes: the window opens maximized, as the first time |
| Secrets: forge tokens, the AI key, SSH passphrases (when the user chooses) | the system's keychain (Secret Service, macOS Keychain, Windows Credential Manager), service `CtrlGit` (with `CTRLGIT_CONFIG_DIR`, `CtrlGit (<absolute folder>)`), entries `forge:<host>`, `ai:<provider>`, `ssh-passphrase:<fingerprint>`, and the list `settings:saved` | the secret as text | `secrets` on its own thread (`ctrlgit-secrets`), 400 ms after the last change, only what changed | `secrets::use_keychain` once at startup, on that thread | **No**; an unreachable keychain keeps them in memory for the session and Settings says so |
| HTTPS credentials a remote accepted | the system's keychain, the same service as the secrets, entries `git:<protocol>://<host>[/<path>]` | user name and password or token | `credential_cache` (CtrlGit as git's last `credential.helper`), with `ctrlgit.git.saveCredentials` (on by default); erased when the remote refuses them | the same, for every git CtrlGit starts | Yes: git asks again |
| **Authors' pictures** | cache folder, `avatars/<sha256 of the URL>.img` (a picture), `.none` (the service has none), `.part` (a download in progress) | the image as the server sent it (PNG, JPEG or GIF); empty marker files | `avatars::pictures_cached_first`, on the `ctrlgit-avatars` thread; a download goes to `.part` and is renamed | the same; a picture is fresh 7 days, "no picture" 12 hours, a stale one is shown until the new one arrives | Yes. **No bound and no eviction**: the folder only grows |
| Tags on remotes | the repository's common Git directory, `ctrlgit/remote-tags` | text: the line `# ctrlgit remote-tags 2`, then, sorted, one `remote<TAB>` (two fields, the second empty) for each remote whose list was read, tags or not, and one `remote<TAB>tag<TAB>commit` a line; **the first line is its version** | `remote_tags` after every fetch, background fetch and clone (`git ls-remote --tags` per remote; a remote that does not answer keeps its lines) and pull that fetched (its remote only), and after pushing or deleting a remote tag; written only when its content changed (its mtime is part of the history fingerprint) | the refresh (`RepoState::remote_only_tags`, `tags_on_remotes`, `remote_tag_lists_read`) | Yes: rebuilt at the next fetch |
| A stash applied in conflict, for *Undo Stash Apply* | the (per-worktree) Git directory, `ctrlgit-stash-applied` | NUL-separated fields; first field `ctrlgit-stash-applied 3` | `ops::stash` after an apply, a pop, or the autostash put back, that git left in conflict | `ops::undo_stash_apply`, `stash_apply_undo_plan` | Yes, at the cost of the undo of that apply |
| **The text of a file being saved, or the files a patch is written over** | the (per-worktree) Git directory, `ctrlgit-saving/<pid>-<n>-<name>`, and `<pid>-<n>-files/` (hard links to the files, `ops::held_files`) | the whole new text, readable by its user alone | `whole_files::overwrite`, before it writes a file of the working tree | deleted once the file is written; one left by a CtrlGit killed meanwhile is named when the repository opens, never deleted | **No**, once the file is seen to be whole |
| A commit message over 10,000 bytes (4,096 for a merge concluded and a reword), while git commits it | the (per-worktree) Git directory, `ctrlgit-message-<pid>-<n>` | the message as typed, readable by its user alone | `whole_files::MessageFile`: a commit, an amend, a merge concluded, the last commit's reword | deleted when git ends; one left by a CtrlGit closed meanwhile stays, for the git still running | **Yes**, once that commit is made |
| **Untracked files set aside during a rebase** | the (per-worktree) Git directory, `ctrlgit-set-aside/<n>/` with `list` (paths, NUL-ended), `files/` (the files at their paths), `kept` | the user's files, moved | `ops::set_aside` before a rebase whose commits track a path only on the way | the same, when no rebase is in progress any more: each file goes back if its place is free; `kept` marks a run whose files could not all go back | **No**: they are the user's files while the rebase runs |
| Work folders of a plan in progress | the Git directory: `ctrlgit-rebase/` (interactive rebase or cherry-pick plan), `ctrlgit-reword/`, `rebase-merge/ctrlgit-drop` (a drop of commits), `rebase-merge/ctrlgit-cherry-pick` (a cherry-pick of the graph stopped, D27), `ctrlgit-integrate` (*Integrate and Replace*) | text (todo lists, messages, commit ids) | `interactive_rebase`, `ops::reword`, `ops::remote` | the same, to continue, Undo (the drop) and the operation's name on screen (the drop, the cherry-pick) | Only once the operation is over or aborted |
| Undo and Redo marks | `HEAD`'s reflog, through git | the reflog messages `[ctrlgit-undo]`, `[ctrlgit-redo]`, `ctrlgit-undo reset`, `ctrlgit-redo reset`, and the action `ctrlgit-drop` | git, on the commands of `ops::undo` and the drop | `ops::undo::last_head_action` (the last 50 entries) | Expiring with the reflog only makes the action not undoable |
| Discarded files | the system's Recycle Bin / Trash (tests: a stand-in folder, `CTRLGIT_TRASH_DIR`) | the files | `ctrlgit_core::trash`, on the `ctrlgit-trash` thread, before git deletes them (`ctrlgit.discard.moveToTrash`) | the user, through the system | It is the user's own recovery; the system's bin decides how long |
| Crash report | temporary folder, `ctrlgit_crash.log` | text: `PANIC: …` and the backtrace | the panic hook `ctrlgit_core::crash_log`, installed by `apps/ctrlgit/src/main.rs`, overwriting the file at every panic; the backtrace whatever `RUST_BACKTRACE` says | the user, the `run-app` skill | Yes, but only the last panic is kept, and it is shared by every CtrlGit of the machine (tests included) |

### Written only for the session

Kept in memory and gone when CtrlGit closes: the Git Console (the last 120 commands, `exec::MAX_LOG_ENTRIES`), the
in-process reads' cache (`inproc_cache`, 256 MB), the CI statuses (`CiCache`, bounded by `CI_CACHE_BYTES`), the status
reader's timings (`status_choice`, 32 repositories), the last 16 repositories left (`REPO_CACHE_SIZE`), the
credentials when `ctrlgit.git.saveCredentials` is off. The *Performance Report* goes to the clipboard only. The debug
log (`env_logger`, `RUST_LOG`) goes to standard error, never to a file.

Temporary folders removed by CtrlGit itself: the askpass socket's folder (`0700`, on exit), `ctrlgit-no-hooks-*` (the
empty hooks folder of a replay on Windows, on exit: `exec::remove_no_hooks_dir`), the merge tool's copies of a
conflicted file (`ctrlgit-merge-*`, `0700`), and the answers of a `curl` batch (`ctrlgit-api-*`, read and removed at
once).

### Files of git and ssh that CtrlGit writes when asked

They belong to git or ssh, in their formats; CtrlGit writes them only on an explicit action: git's configuration
(identity, signing, `core.autocrlf`, `rebase.updateRefs`, `push.recurseSubmodules`, `commit.template`, rerere,
`core.sshCommand` is never written: `GIT_SSH_COMMAND` is set per process), `.gitignore`, `~/.ssh/ctrlgit_ed25519` and
its `.pub` (never replacing a file; the private half `0600` or an owner-only ACL), and `~/.ssh/known_hosts` (a host
removed, every other byte kept, the file replaced at once).

## Versions

| File | Version | Older | Newer | Damaged |
| --- | --- | --- | --- | --- |
| `config.json` | `ctrlgit.configVersion` (1 when missing) | migrated in memory when read ([Migrations](#migrations)); the original kept as `config.v<N>.json.bak`; written as version 4 at the next save | read: known keys are used, unknown keys kept (`unknown_settings`) and written back with the file's version number (`a_file_of_a_newer_version_keeps_its_version_when_saved`); a known key whose type the newer version changed reads as its default, says nothing, and is written back as it was until it is changed here (D29, `settings_save__a_newer_versions_value_this_one_cannot_read_is_written_back_as_it_was`). A key whose meaning changed without its type is still written back with this version's meaning when it is changed here | see below |
| `commit-messages.json` | `version` (1 when missing: 0.33 and before), 2 from 0.34 | read as it is ([Migrations](#migrations)); written as version 2 at the next commit, or when a message being written goes there (`commit.previous-messages`) | copied to a dated backup, then read: unknown fields are ignored, and the file is written as version 2 at the next commit | see below |
| `rebase-commands.json` | `version` 1, from 0.37 | — | read as far as its fields are these | read as empty, and written over: it only asks again |
| `window.ron` | eframe's, none of its own | — | — | eframe logs it and starts without it; rewritten at the next save |
| `ctrlgit-stash-applied` | first field `ctrlgit-stash-applied 3` | version 2 read (no folders); older not read, and the undo not offered | not read | not read; the undo not offered |
| `ctrlgit/remote-tags` | `# ctrlgit remote-tags 2` (first line), from 0.33 | none: a file without it was written before 0.33, and each remote it lists counts as read (that version wrote only the remotes it read) | — | lines that split in neither three nor `remote<TAB>` are skipped (a version before 0.33 skips the first line and the `remote<TAB>` lines, and reads the rest as before; it rewrites the file without them); rewritten after the next fetch |
| avatars | none | — | — | an empty `.img` counts as not cached; a picture that does not decode is not checked here |

**What the loader of `config.json` does with a damaged file** (`config::load_config_at`, `read_with_retries`,
`read_config_file`, `parse_config_checked`; [D29](decisions.md#d29--a-settings-file-that-cannot-be-read-is-never-written-over)):

- **Read again first**: a read that fails, or gives what is not a JSON object, is tried 5 times, 100 ms apart (a file
  another instance is renaming into place on Windows); a missing file is not waited for.
- **Not there**: the defaults, saved at once (`save_config`), with the secrets the keychain holds.
- **Not JSON, or not an object** (cut short, another program's file): every setting is its default; the file as it
  was is copied to a dated backup, `config.<YYYYMMDD-HHMMSS>.json.bak`; the status message says "Could not read
  config.json: the settings are back to their defaults. The file as it was is in …". The next save writes the defaults
  over `config.json`; the backup holds the file.
- **One value of the wrong type**: only that setting resets; the dated backup keeps the file; the message names the
  setting. In a file of a newer version nothing is said and the value is written back as it was. Written by hand while
  CtrlGit runs, it is found at the next save: the file goes to a dated backup and that setting stays as CtrlGit has it.
- **Not UTF-8**: the wrong bytes become `�`, the file is kept byte for byte in the dated backup.
- **There but not readable** (permissions, a lock): the defaults and the banner *Settings are not being saved*;
  `config.json` is **never written** until **Retry** reads it, the save on exit neither. A loss whose backup cannot be
  written is treated the same.

The dated backups are made only when the latest one does not hold the same bytes, and the ten latest are kept; a
`config.json.bak` of an earlier version is left alone.

**What the loader of `commit-messages.json` does** (`MessageHistory::load`,
[D30](decisions.md#d30--a-history-of-the-users-text-is-never-written-over-without-a-copy)): the status bar says the
first three cases with the copy's path.

- **Not JSON, or not its shape**: an empty history; the file is copied to `commit-messages.<YYYYMMDD-HHMMSS>.json.bak`
  (the ten latest kept, as `config.json`'s); a copy that cannot be made leaves the file unwritten.
- **Over 4 MB, or over its limits** (64 KB a repository, 1 MB in all): copied aside, then read and trimmed, the oldest
  messages first; a message over 64 KB by itself goes alone.
- **Over 64 MB**: moved aside unread (under the lock), an empty history.
- **There but not readable**: an empty history, logged; a save that cannot read it writes nothing.
- **Of a newer version**: copied aside, then read; nothing is said.

## Migrations

| From | To | What changes | Function | Test |
| --- | --- | --- | --- | --- |
| 1 (no version) | 2 | `ctrlgit.theme`, `ctrlgit.zoomFactor`, `ctrlgit.customTheme`, `ctrlgit.ui.customTheme1` renamed to their `ctrlgit.ui.` keys; a `ctrlgit.ui.customThemeSlots` array split into `customTheme`, `customTheme2`, `customTheme3`; the theme id `custom-1` becomes `custom`. Applied to every file, whatever its version | `config::migrate_config_object` | `version_hardening_clamps_bounds_migrates_legacy_keys_and_preserves_future_keys` (`config.rs`) |
| 2 | 3 | `ctrlgit.ui.zoomFactor` counts from `UI_ZOOM_BASE` (1.1). A file on all the old defaults (zoom 1.2, fonts 13 and 12) takes the new ones (100 %, 16 and 14); any other zoom is divided by 1.1 so the window keeps its size on screen | `config::migrate_config_object` | `version_2_files_on_the_old_sizes_take_the_new_defaults`, `version_2_files_with_chosen_sizes_keep_them_on_screen` |
| 3 | 4 | The AI model CtrlGit chose where the field was hidden (0.33): `ctrlgit.ai.model` and `conflict_model` emptied for the providers `Copilot` and `Antigravity`; also for `Custom` at `cli://agy`; for `OpenAi`, kept with a key (keychain or environment), emptied without one only once the keychain answered (Codex or Copilot answered), else `model_of_an_older_version` is written to the file and the decision waits for a later start. No model name is compared | `config::migrate_config_object`, `AiConfig::settle_model_of_an_older_version` (from `AppConfig::sanitize`) | `settings_read__a_file_of_before_0_33_forgets_the_ai_models_the_user_never_chose` (`config.rs`) |
| any | any | Secrets written by versions before 2026-11-02 (`ctrlgit.integrations.<account>.token`, `custom_hosts[].token`, `ctrlgit.ai.api_key`) move to the keychain and are removed from `config.json` and from every `config.*.json.bak` beside it | `secrets::migrate`, `config::remove_secrets_from_files` | `old_config_files_move_their_secrets_to_the_keychain` (`secrets.rs`) |
| any | any | Keys added since a file was written take their defaults (serde `default`); a few defaults differ for older files on purpose | `AppConfig`'s `#[serde(default = …)]`, `AppConfig::sanitize` | the `older_config_files_*` tests of `config.rs` (pull requests, file icons, startup animation, CI status, sizes, avatars, date format, AI and LFS, commit and push, tabs, update check, the bin, prune on fetch, SSH, trees) |
| any | any | Forge accounts on a server of their own become self-hosted servers; an Azure DevOps server gets the collection it was read in | `IntegrationsConfig::sanitize` | `older_accounts_on_a_server_of_their_own_become_self_hosted_servers`, `an_azure_server_of_an_older_version_gets_the_collection_it_was_read_in` |
| `commit-messages.json` 1 (no `version`) | 2 | Only the version: the repositories and their messages are read as they are, and written with `"version":2` | `commit_message::history::read_file`, `MessageHistory::save` | `commit_previous_messages__a_file_of_0_33_is_read_and_written_with_its_version` (`commit_message/history.rs`), on a file recorded with 0.33 (`tests/fixtures/commit-messages-0.33.json`) |
| `ctrlgit-stash-applied 2` | 3 | version 3 also keeps the folders the apply created; 2 is read without them; an unversioned record is not read | `ops::stash` | the *Undo Stash Apply* tests of `tests/test_stash_ops.rs` |

The old `config.json` files these tests read are JSON texts written inside the tests, not files recorded from a
release; the `commit-messages.json` of 0.33 is a file that version wrote.

## How it is written

- **`config.json`, `commit-messages.json`, an exported settings file**: `write_atomic_json` writes `<name>.json.tmp`
  and renames it over the file. A rename that fails (on Windows, the target held open) is tried 5 times, 100 ms apart;
  then the temporary file is removed and the save fails, the file left as it was: nothing is written in place. Inside
  one process the `CONFIG_FILE` mutex, and between processes the system's lock on `config.json.lock`, keep a settings
  save and the removal of old secrets from overwriting each other; `commit-messages.json` has its own lock,
  `commit-messages.json.lock`.
- **The backups** (`config.<YYYYMMDD-HHMMSS>.json.bak`, `config.v<N>.json.bak`,
  `commit-messages.<YYYYMMDD-HHMMSS>.json.bak`) are written in place (`fs::write`), not atomically; an import of the
  settings (`settings.import`) writes one of `config.json` first.
- **`window.ron`**: eframe's storage writes it in place on a thread of its own (`File::create`).
- **`remote-tags`** and **`ctrlgit-stash-applied`**: written in place (`fs::write`).
- **Avatars**: downloaded to `.part`, then renamed to `.img`.
- **Several CtrlGit processes.** There is no single-instance check (`ctrlgit <folder>` with CtrlGit open starts a
  second window; roadmap item "Una sola finestra"). Each save of `config.json` reads the file again under the lock of
  `config.json.lock` and merges three sides: the settings as this process last read or wrote them, the file now, and
  this process's settings ([D28](decisions.md#d28--instances-merge-their-settings-when-they-save), `settings.save`): a
  repository opened, trusted or hidden in one window is kept when another saves; the window's keys (tabs, widths) are
  the saver's. `commit-messages.json` is merged the same way at each save, repository by repository: what either
  process added is kept, and *Clear History* forgets a repository's messages in the file, the other process's too.
  Both windows share the keychain entries, which are written per entry; the list `settings:saved` is read again just
  before it is written, so an entry another process added is kept (without a lock between processes: two saves at the
  same moment can still drop one from the list).
- **Several tabs of one window** share one `AppConfig` and one history: no conflict.

## What never changes

These names are promises: renaming one needs a migration and a test.

- **File names**: `config.json`, `config.json.bak`, `config.v<N>.json.bak`, `commit-messages.json`,
  `commit-messages.<YYYYMMDD-HHMMSS>.json.bak`, `rebase-commands.json`, `window.ron` in
  the config folder; `avatars/` in the cache folder; `ctrlgit_crash.log` in the temporary folder; in a Git directory
  `ctrlgit/remote-tags`, `ctrlgit-stash-applied`, `ctrlgit-set-aside/`, `ctrlgit-saving/`, `ctrlgit-message-<pid>-<n>`, `ctrlgit-rebase/`, `ctrlgit-reword/`,
  `rebase-merge/ctrlgit-drop`, `ctrlgit-integrate`.
- **The variable** `CTRLGIT_CONFIG_DIR`.
- **Keychain names**: the service `CtrlGit`, and `CtrlGit (<absolute folder>)` with `CTRLGIT_CONFIG_DIR`; the entries `forge:<host>`, `ai:<provider>`,
  `ssh-passphrase:<fingerprint>`, `settings:saved`, `git:<protocol>://<host>[/<path>]`.
- **Reflog marks**: `[ctrlgit-undo]`, `[ctrlgit-redo]`, `ctrlgit-undo reset`, `ctrlgit-redo reset`, `ctrlgit-drop`.
  An older CtrlGit's entries must stay undoable.
- **Every settings key** of `AppConfig` (`crates/ctrlgit-core/src/config.rs`, 114 `ctrlgit.` names), with its meaning
  and its default. Most follow `ctrlgit.<area>.<name>` in camelCase (`ctrlgit.lfs.autoPrune`). These do not, and stay
  as they are:
  - two-level names from the first versions: `ctrlgit.sidebarWidth`, `ctrlgit.inspectorWidth`, `ctrlgit.showSidebar`,
    `ctrlgit.showInspector`, `ctrlgit.recentRepos`, `ctrlgit.repoGroups`, `ctrlgit.lastOpenedRepo`,
    `ctrlgit.openRepoTabs`, and `ctrlgit.configVersion`, `ctrlgit.appVersion`;
  - four-level names: `ctrlgit.fileBlame.age.enabled`, `.oldAfterDays`, `.oldColor`, `.recentColor`;
  - objects whose own keys are snake_case: `ctrlgit.integrations` (`github`, `gitlab`, `azure_devops`, `bitbucket`,
    `custom_hosts`, …) and `ctrlgit.ai` (`provider`, …; its `api_key` is no longer written).
- **Per-repository state kept in `config.json`**, keyed by the repository's path as the app opened it (or its shared Git
  folder, canonical, for trust): `ctrlgit.graph.hiddenRefs`, `ctrlgit.graph.firstParent`,
  `ctrlgit.ai.repositoryInstructions`, `ctrlgit.security.trustedRepositories`, `ctrlgit.repo.speedupNoteDismissed`,
  `ctrlgit.recentRepos`, `ctrlgit.repoGroups`, `ctrlgit.openRepoTabs`, `ctrlgit.lastOpenedRepo`. The same repository
  written with another path (a different case or separator on Windows) is another key (roadmap, "Lo stesso repository
  con percorsi scritti in modo diverso").
