# AI assistant

The AI assistant: turning it on or off, the AI provider and its key, the commit message it writes from the changes,
what is sent and to whom, the confirmation before anything leaves the computer, what is never sent, and the connection
test. Resolving conflicts with AI is `conflict.resolve-with-ai`. The guide describes it in
[§13](../../USER_GUIDE.md#13-ai-assistant--cli-bridges).

Where the secrets of this area live: an API key typed in Settings goes to the system keychain, entry `ai:<provider>`
(one per provider), never to `config.json` (`api_key` is `skip_serializing`); a keychain that cannot be used keeps it
for the session only (`account.secret-storage`). A key may also come from the environment (`ANTHROPIC_API_KEY`,
`OPENAI_API_KEY`, `GEMINI_API_KEY` or `GOOGLE_API_KEY`, `AI_API_KEY` for a custom endpoint), read and never stored.
The key goes in a header (`Authorization: Bearer`, `x-api-key`, `x-goog-api-key`) through curl's standard input, never
on a command line, to the endpoint of the provider chosen only. The description of a recipient never shows a user name
or password written in an endpoint URL.

### `ai.toggle` — Turn the AI on or off

One switch that hides every AI button and sends nothing to any AI.

- **Kind**: Operation
- **Function**: `AiConfig::feature_off(feature) -> Option<&'static str>` (`ctrlgit_core::ai`).
- **Implemented in**: `crates/ctrlgit-ui/src/app/actions.rs` (the palette); `crates/ctrlgit-ui/src/settings/ai.rs`
  (card **AI Features**: **Use AI**, **AI commit messages**, **Auto-resolve conflicts with AI**, **Ask before
  sending**).
- **Entry points**: *Settings → AI Assistant*; the palette, *Preferences: Toggle AI Features* (shows On/Off).
- **Commands**: `PaletteCommand::ToggleAi`.
- **Offered when**: always (no repository needed).
- **Thread**: window (saves `config.json`).
- **Danger**: None.
- **Undo**: toggle again.
- **After**: *AI features turned on* or *AI features turned off: nothing is sent to an AI*; off, **AI Generate** and the
  merge tool's AI buttons are hidden. A request asked before it was turned off and still behind the confirmation is
  not sent: *Nothing was sent: {reason}*.
- **Settings**: `ctrlgit.ai` → `enabled`, `commit_messages`, `conflicts` (all on by default).
- **Uses**: `ai.commit-message`, `conflict.resolve-with-ai`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/tools.rs::e2e_ai_switches_hide_the_buttons_and_every_send_is_confirmed_first`.

Acceptance:

- [ ] The palette's toggle off says *AI features turned off: nothing is sent to an AI* and **AI Generate** is hidden.
- [ ] Off, *AI: Generate Commit Message* is dimmed with "AI is off: turn it on in Settings → AI Assistant".
- [ ] With **AI commit messages** off it is dimmed with "AI commit messages are off: turn them on in Settings → AI
      Assistant".

### `ai.provider` — Choose the AI provider

Chooses who gets what the AI is sent: a cloud API with a key, the CLI of a provider installed on the computer, a local
Ollama, or a custom endpoint, and the model.

- **Kind**: Derivation
- **Function**: `ctrlgit_core::ai::ai_recipient(config) -> Result<AiRecipient, String>`,
  `AiRecipient::describe(config)`, `recipient_note`, `AiConfig::stays_on_this_computer()`,
  `detect_best_default_provider()`.
- **Implemented in**: `crates/ctrlgit-core/src/ai.rs`; `crates/ctrlgit-ui/src/settings/ai.rs` (card **AI Provider &
  Model**: provider, **Model Identifier**, **API Endpoint URL**, **API Key / Secret Token** with *Using detected
  {VAR} from environment*).
- Rules of its result:
  - Providers: **Anthropic Claude**, **Google Gemini**, **GitHub Copilot**, **OpenAI / Codex**, **Ollama (Local
    Offline)**, **Custom Endpoint / BYOK**, **Antigravity (Gemini Pro / Claude)**. Default endpoints:
    `https://api.anthropic.com/v1`, `https://generativelanguage.googleapis.com/v1beta`, `https://api.openai.com/v1`,
    `http://127.0.0.1:11434`.
  - With a key (Settings or environment), Claude, Gemini, OpenAI, Ollama and Custom go to the endpoint.
  - Without a key: Claude goes to the `claude` CLI, Gemini to `gemini`, OpenAI to `codex` then `copilot`; Copilot
    always to `copilot`, Antigravity always to `agy`, a custom endpoint `cli://agy` to `agy`. The recipient is the one
    named, never another vendor.
  - Antigravity is never the default, and a saved choice stays as it is.
  - Only Ollama at a loopback address with a local model *stays on this computer*.
  - Switching provider loads that provider's key from the keychain.
  - Refusals: "The Antigravity CLI ('agy') is not installed: nothing was sent.", "The GitHub Copilot CLI ('copilot') is
    not installed: nothing was sent.", "No API key for {provider} and its CLI is not installed: nothing was sent.
    Configure it in Settings > AI Assistant or set {VAR}."
  - Example: OpenAI, no key, `codex` missing, `copilot` installed → `copilot`; with `OPENAI_API_KEY` set → the endpoint,
    described *OpenAI ({model}) at api.openai.com*.
- **Settings**: `ctrlgit.ai` → `provider`, `model`, `endpoint`, `max_tokens` (300), `temperature` (0.2); the key in
  the keychain.
- **Uses**: `account.secret-storage`.
- **Tested by**: `crates/ctrlgit-core/src/ai.rs::the_recipient_is_the_one_named_and_never_another_vendor`,
  `ai.rs::every_provider_has_one_recipient_with_and_without_a_key`,
  `ai.rs::antigravity_is_never_the_default_and_a_saved_choice_stays_as_it_is`,
  `ai.rs::a_key_in_the_settings_counts_for_the_route`, `ai.rs::test_ai_provider_defaults_and_env_keys`,
  `crates/ctrlgit-core/src/secrets.rs::each_ai_provider_keeps_its_own_key`.

Acceptance:

- [ ] Claude without a key and without the `claude` CLI refuses with "No API key for Anthropic Claude and its CLI is
      not installed: nothing was sent. Configure it in Settings > AI Assistant or set ANTHROPIC_API_KEY."
- [ ] Claude with a key in Settings goes to `https://api.anthropic.com/v1` with the key in `x-api-key`.
- [ ] Copilot without `copilot` installed refuses and names `copilot`.
- [ ] The key typed for OpenAI is not shown when switching to Claude.
- [ ] `config.json` never contains the key.

### `ai.commit-message` — Generate a commit message with AI

Writes the commit message and description from the staged changes (or the working tree's when nothing is staged),
after saying who will get them.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ai::prepare_ai_commit_message(repo_root, config, recipient) ->
  Result<AiCommitSend, String>`, `send_ai_commit_message(config, send) -> Result<(String, String), String>`,
  `build_commit_prompt(style, diff)`, `split_commit_message(raw)`.
- **Implemented in**: `crates/ctrlgit-ui/src/app.rs` (`trigger_ai_commit_generation`, `send_ai_commit_message`);
  `crates/ctrlgit-ui/src/app/messages.rs` (the answer); the commit box in the inspector (**AI Generate**).
- **Entry points**: **AI Generate** in the commit box; the palette, *AI: Generate Commit Message*.
- **Commands**: `PaletteCommand::AiGenerateCommitMessage`.
- **Offered when**: a repository with changes, AI and AI commit messages on.
- **Asks**: `ai.confirm-send`, unless **Ask before sending** is off and nothing may be a secret.
- **Reads**: `git diff --cached --stat`, `git diff --cached -U2`, `git diff --cached --name-only`; with nothing staged,
  `git diff --stat`, `git diff -U2`, `git diff --name-only` and `git ls-files --others --exclude-standard` (the first
  25 names). These are logged in the Git Console like any git command, with their output (the user's own changes).
- **Plan**: no git command changes anything; one request to the recipient (`ai.provider`): the endpoint over HTTPS
  (key in a header, through curl's standard input) or the CLI with the prompt on its standard input. At most
  `commit_max_diff_kb` of diff (32 KB, 4 to 100) is sent, cut with *[Diff truncated to fit context limit...]*; the
  request waits `commit_timeout_seconds` (120, 30 to 300) and cannot be cancelled.
- **Thread**: background (a `std::thread`) for the diff and the request. Finding the recipient runs on the window
  thread at the click.
- **Danger**: None for the repository; the changes leave the computer, which `ai.confirm-send` asks first.
- **Undo**: the commit box is edited by hand; nothing is committed.
- **After**: *Reading the changes to show what would go to {who}...* or *Sending the changes to {who}{tools} for a
  commit message...*; the answer replaces the commit box's summary and description, and the status says *AI generated
  commit message: "{summary}"*. What leaves the computer: the stat and the diff (and the names of up to 25 untracked
  files), with the prompt, to the one recipient named, and nobody after a failure.
- **Refuses**: the palette: "Open a repository first", "The working tree is clean", "AI is off: turn it on in Settings
  → AI Assistant", "AI commit messages are off: turn them on in Settings → AI Assistant". The handler: *No repository
  open to generate commit message*, *AI commit generation already in progress...*, *AI generation not started:
  {error}* (the recipient's refusals), *AI generation not started: another dialog is open. Nothing was sent.*, *No
  staged or modified changes found in repository.*, the secret refusal of `ai.secret-check`, *AI generation failed:
  {err}*.
- **Settings**: `ctrlgit.ai` → `commit_messages`, `prompt_style` (**Conventional Commits** or **Standard**),
  `commit_max_diff_kb`, `commit_timeout_seconds`, `ask_before_sending`.
- **Uses**: `ai.provider`, `ai.confirm-send`, `ai.secret-check`, `commit.create`.
- **Tested by**: `crates/ctrlgit-ui/src/app/e2e_tests/tools.rs::e2e_ai_commit_assistant_config_and_actions`,
  `crates/ctrlgit-ui/src/app/e2e_tests/diffs.rs::e2e_a_commit_message_names_who_gets_the_diff`,
  `crates/ctrlgit-core/tests/ai_recipient.rs::a_diff_reaches_one_recipient_on_its_standard_input_and_nobody_after_a_failure`,
  `crates/ctrlgit-core/src/ai.rs::a_diff_stays_within_what_can_reach_its_recipient`,
  `ai.rs::test_build_commit_prompt`, `ai.rs::test_split_commit_message`.
- **Differs**: `ai_recipient` looks for the CLI (`which` over every PATH folder, then `is_file` probes of the install
  folders, `find_cli_binary`) on the window thread at each click (`crates/ctrlgit-ui/src/app.rs:1904`,
  `crates/ctrlgit-core/src/ai.rs:1525`), for Antigravity, Copilot and a provider without a key: the `performance`
  skill's "Never block the UI thread on git or disk".

Acceptance:

- [ ] With staged changes, **AI Generate** reads `git diff --cached -U2` and, once confirmed, sends it to the recipient
      named, and fills the summary and description with the answer.
- [ ] With nothing staged it sends the working tree's diff and the untracked file names.
- [ ] A clean working tree: the palette lists the command dimmed with "The working tree is clean".
- [ ] A diff larger than 32 KB is cut and ends with *[Diff truncated to fit context limit...]*.
- [ ] A recipient that fails sends nothing to another one.
- [ ] A second click while one runs says *AI commit generation already in progress...*.

### `ai.confirm-send` — Confirm before sending to the AI

Shows who will get the changes and how many lines, with the exact text, before anything leaves the computer; a setting
turns the question off except when something may be a secret.

- **Kind**: View
- **Function**: `PromptModal::SendCommitToAi(Box<AiCommitSend>)` (`AiCommitSend::doubtful`, `who`, `caution`).
- **Implemented in**: `crates/ctrlgit-ui/src/app/prompt_modal.rs` (title **AI Commit Message**);
  `crates/ctrlgit-ui/src/app/messages.rs` (`AiCommitAnswer::Confirm`); `crates/ctrlgit-ui/src/app/actions.rs` (the
  palette toggle).
- **Entry points**: opens by itself before `ai.commit-message` sends; the setting **Ask before sending** in *Settings →
  AI Assistant*; the palette, *Preferences: Toggle Ask Before Sending to AI* (shows On/Off).
- **Commands**: `PaletteCommand::ToggleAiAskBeforeSending`.
- **Offered when**: **Ask before sending** is on, or a file may hold a secret (then always).
- **Asks**: *Send the changes ({n} lines) to {who} for a commit message? They will leave this computer unless the model
  runs on it. Settings → AI Assistant → Ask before sending turns this question off.*; with a doubtful file: *The
  changes to '{file}' may hold a password or a key: a value given to something named like one.* and *Send them to
  {who} for a commit message? They will leave this computer. Send them only if it is a placeholder, or may go there.*;
  **Show exactly what is sent**; **Cancel** (Esc) or **Send to AI**.
- **Thread**: window; the request goes on a thread once agreed.
- **After**: **Cancel** says *AI generation cancelled: nothing was sent.* The status meanwhile says *Nothing sent yet:
  confirm what goes to the AI.* (*… may hold a password or a key.* with a doubtful file). The palette toggle says
  *CtrlGit asks before sending anything to the AI* or *CtrlGit sends to the AI without asking, unless a secret may be
  in it*. The conflicts' own confirmation is `conflict.resolve-with-ai`'s.
- **Refuses**: the palette toggle: "AI is off: turn it on in Settings → AI Assistant".
- **Settings**: `ctrlgit.ai` → `ask_before_sending` (default on).
- **Uses**: `ai.commit-message`, `ai.secret-check`.
- **Tested by**: `diffs.rs::e2e_what_may_be_a_secret_goes_to_the_ai_only_once_agreed_to`,
  `tools.rs::e2e_ai_switches_hide_the_buttons_and_every_send_is_confirmed_first`,
  `tools.rs::e2e_antigravity_is_named_with_the_tools_it_keeps_before_anything_goes`,
  `diffs.rs::e2e_a_commit_message_names_who_gets_the_diff`.

Acceptance:

- [ ] With **Ask before sending** on, nothing reaches the recipient until **Send to AI**.
- [ ] **Cancel** sends nothing and says *AI generation cancelled: nothing was sent.*
- [ ] **Show exactly what is sent** shows the prompt as sent.
- [ ] With **Ask before sending** off and a file `config.yml` setting `password: x`, the question still opens and
      names the file.
- [ ] Antigravity is named with the tools it keeps (web search and subagents) before anything goes.

### `ai.secret-check` — What is never sent to the AI

Keeps files of credentials and values that look like secrets on the computer: refused outright, or asked about when
they only may be a secret.

- **Kind**: Derivation
- **Function**: `ctrlgit_core::ai::secret_in_changes(names, diff)` (with `secret_file_kind` and `certain_secrets`),
  `doubtful_files(diff)`.
- **Implemented in**: `crates/ctrlgit-core/src/ai.rs`, called by `prepare_ai_commit_message` before anything is sent.
- Rules of its result:
  - A file of credentials is refused by its name: `.env` and `.env.*` (but `.example`, `.sample`, `.template`,
    `.dist`), `.netrc`, `.npmrc`, `.pypirc`, `credentials`, `credentials.json`, `id_rsa` and its kind,
    `secrets.json`/`.yaml`/`.yml`, and `*.pem`, `*.key`, `*.p12`, `*.pfx`, `*.jks`, `*.keystore`.
  - A secret told apart by its form is refused: a private key block, an AWS access key, a GitHub token, and the like.
  - Refusal: *{found}: it stays on this computer, and nothing was sent. Unstage it, or use a model on this computer.*;
    the secret itself is never repeated.
  - What only may be a secret (a value given to something named like a password or a key) is named by its file, for
    the user to agree to (`ai.confirm-send`).
  - A model on this computer (`stays_on_this_computer`) skips both checks.
  - The whole diff is checked, past the cut too.
- **Uses**: `ai.commit-message`, `ai.confirm-send`.
- **Tested by**: `crates/ctrlgit-core/src/ai.rs::a_diff_with_a_secret_is_told_apart_without_being_repeated`,
  `ai.rs::what_only_may_be_a_secret_is_named_by_its_file`,
  `tools.rs::e2e_what_cannot_go_to_the_ai_is_said_before_any_confirmation`,
  `diffs.rs::e2e_what_may_be_a_secret_goes_to_the_ai_only_once_agreed_to`.

Acceptance:

- [ ] A staged `.env` is refused before any confirmation, and nothing is sent.
- [ ] A staged `.env.example` is not refused by its name.
- [ ] A diff that adds `ghp_` followed by 36 letters and digits is refused, and the message does not contain the token.
- [ ] With Ollama at `127.0.0.1`, the same `.env` is sent after the usual confirmation.

### `ai.test-connection` — Test the AI connection

Sends a one-word question to the recipient chosen, to check the key, the endpoint or the CLI before using it.

- **Kind**: Read
- **Function**: `ctrlgit_core::ai::test_ai_connection(config) -> Result<String, String>`.
- **Implemented in**: `crates/ctrlgit-ui/src/settings/ai.rs` (**Test Connection**, thread `ctrlgit-ai-test`).
- **Entry points**: **Test Connection** in the card **AI Provider & Model**.
- **Plan**: one request to the recipient (`ai.provider`) with *You are a test assistant.* and *Respond with exactly the
  single word 'OK'.*; it waits `commit_timeout_seconds` and cannot be cancelled.
- **Thread**: background (*Testing...*, *Connecting to provider...*).
- **After**: *Connected to {who}. It replied: "{first line}"*, or the error with *{who}:* before it. What leaves the
  computer: that fixed text and the key (in a header), to the recipient named only; no repository content.
- **Refuses**: the recipient's refusals of `ai.provider`.
- **Settings**: `ctrlgit.ai`.
- **Uses**: `ai.provider`.
- **Tested by**: `crates/ctrlgit-core/tests/ai_recipient.rs::a_diff_reaches_one_recipient_on_its_standard_input_and_nobody_after_a_failure`
  (it also runs `test_ai_connection` against a stand-in CLI and an endpoint where nothing listens).

Acceptance:

- [ ] **Test Connection** with the Claude CLI shows *Connected to Claude Code CLI (Anthropic), model haiku. It replied:
      "{answer}"*.
- [ ] Without a key or a CLI it shows the refusal of `ai.provider` and sends nothing.
- [ ] No file of the repository is sent.
