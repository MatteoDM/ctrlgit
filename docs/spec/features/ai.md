# AI assistant

The AI assistant: turning it on or off, the AI provider, its key and its model (listed by the provider itself), the
commit message it writes from the changes,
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
Ollama, or a custom endpoint, and the model, whose name goes to it as it is.

- **Kind**: Derivation
- **Function**: `ctrlgit_core::ai::ai_recipient(config) -> Result<AiRecipient, String>`,
  `AiRecipient::describe(config)`, `recipient_note`, `AiConfig::chosen_model()`, `AiConfig::missing_model()`,
  `AiConfig::stays_on_this_computer()`, `detect_best_default_provider()`.
- **Implemented in**: `crates/ctrlgit-core/src/ai.rs`; `crates/ctrlgit-ui/src/settings/ai.rs` (card **AI Provider &
  Model**: provider, **Model Identifier** with the list of `ai.models`, **API Endpoint URL**, **API Key / Secret
  Token** with *Using detected {VAR} from environment*).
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
  - **The model goes as it is**, trimmed: in the request's `model` (OpenAI, Custom, Anthropic, Ollama) or its address
    (`/models/{model}:generateContent`, Gemini), and to a CLI with its own option: `--model` (`agy`, `claude`,
    `copilot`), `-m` (`gemini`, `codex exec`). No name is rewritten, and none is written in CtrlGit: a name the
    provider does not know is refused in its words, followed by *To use another model, choose it in Settings → AI
    Assistant.* when they speak of a model.
  - **An empty model** (the default; `default`, which versions before 0.33 wrote, counts as empty): a CLI gets no
    option and uses its own default; Gemini's API gets `gemini-flash-latest`, Google's alias for its latest Flash; a
    custom endpoint gets no `model` and its server decides. OpenAI, Anthropic and Ollama want a name and have no such
    alias: nothing is read or sent, and the palette, **AI Generate** (dimmed, its tooltip) and Settings say why. The
    page says it in its own words (`recipient_note`, `said_on_the_page`): without *nothing was sent*, which belongs
    to a request refused, and with *below* for *in Settings → AI Assistant*: *No model is chosen for OpenAI: choose
    one below.* (targeted review of 0.33, minor 14).
  - `sanitize` repairs the endpoint and the numbers, never a model; a saved configuration is never moved to another
    provider.
  - Only Ollama at a loopback address with a local model *stays on this computer*.
  - Switching provider loads that provider's key from the keychain.
  - Refusals: "The Antigravity CLI ('agy') is not installed: nothing was sent.", "The GitHub Copilot CLI ('copilot') is
    not installed: nothing was sent.", "No API key for {provider} and its CLI is not installed: nothing was sent.
    Configure it in Settings → AI Assistant or set {VAR}.", "No model is chosen for {OpenAI|Anthropic|Ollama}:
    choose one in Settings → AI Assistant. Nothing was sent."
  - Example: OpenAI, no key, `codex` missing, `copilot` installed → `copilot`; with `OPENAI_API_KEY` set → the endpoint,
    described *OpenAI ({model}) at api.openai.com*; Claude without a key and no model, *Claude Code CLI (Anthropic), its
    own default model*.
- **Settings**: `ctrlgit.ai` → `provider`, `model` (empty), `endpoint`, `max_tokens` (300), `temperature` (0.2); the
  key in the keychain.
- **Thread**: the programs are looked for on `PATH` and in their install folders once per process, on the thread of the
  tool lookups (`tool_probe.rs`, `ai_programs.rs`); until then the page says *Looking for the programs…*.
- **Uses**: `account.secret-storage`.
- **Tested by**: `crates/ctrlgit-core/src/ai.rs::the_recipient_is_the_one_named_and_never_another_vendor`,
  `ai.rs::every_provider_has_one_recipient_with_and_without_a_key`,
  `ai.rs::antigravity_is_never_the_default_and_a_saved_choice_stays_as_it_is`,
  `ai.rs::a_key_in_the_settings_counts_for_the_route`,
  `ai.rs::ai_provider__no_model_is_a_default_and_each_api_says_when_it_needs_one`,
  `ai.rs::ai_provider__a_model_typed_reaches_every_api_as_it_is`,
  `ai.rs::ai_provider__a_model_typed_reaches_every_cli_as_it_is_and_none_leaves_it_its_own`,
  `ai.rs::ai_provider__sanitize_repairs_the_numbers_and_never_a_model`,
  `ai.rs::ai_provider__a_refusal_that_speaks_of_the_model_says_where_to_choose_another`,
  `ai.rs::ai_provider__the_page_says_why_nothing_can_go_without_a_refused_sends_words`,
  `crates/ctrlgit-core/tests/ai_recipient.rs::ai_provider__a_model_typed_reaches_each_cli_as_it_is_and_their_lists_come_from_them`,
  `crates/ctrlgit-ui/src/app/e2e_tests/file_views.rs::settings_ai__e2e_the_programs_are_looked_for_off_the_window_thread`,
  `crates/ctrlgit-core/src/secrets.rs::each_ai_provider_keeps_its_own_key`.

Acceptance:

- [ ] Opening *Settings → AI Assistant* looks for no program on the window's thread.
- [ ] Claude without a key and without the `claude` CLI refuses with "No API key for Anthropic Claude and its CLI is
      not installed: nothing was sent. Configure it in Settings → AI Assistant or set ANTHROPIC_API_KEY."
- [ ] Claude with a key in Settings goes to `https://api.anthropic.com/v1` with the key in `x-api-key`.
- [ ] Copilot without `copilot` installed refuses and names `copilot`.
- [ ] The key typed for OpenAI is not shown when switching to Claude.
- [ ] `config.json` never contains the key.
- [ ] A model typed by hand, `My-Own Model:7b`, reaches Ollama's `/api/generate` as it is, and `agy` after `--model`.
- [ ] OpenAI with a key and no model: *AI: Generate Commit Message* is dimmed with "No model is chosen for OpenAI:
      choose one in Settings → AI Assistant. Nothing was sent.", and no request goes.
- [ ] A saved `claude-3-haiku-20240307` stays in `config.json` after a restart.

### `ai.models` — List the provider's models

Asks the provider, or its CLI, for the models it offers, and shows them beside the model fields to choose from. A name
not in the list can still be typed.

- **Kind**: Read
- **Function**: `ctrlgit_core::ai::list_ai_models(config) -> Result<Vec<AiModel>, String>`,
  `AiRecipient::lists_models()`, `AiRecipient::unlisted_models()`.
- **Implemented in**: `crates/ctrlgit-core/src/ai/models.rs`; `crates/ctrlgit-ui/src/settings/ai.rs` (the list button
  beside **Model Identifier** and **Model for Conflicts**, named *Models for {field}*, **Refresh Models**, thread
  `ctrlgit-ai-models`; `SettingsState::ai_models`).
- **Entry points**: the list button beside **Model Identifier** or **Model for Conflicts**; **Refresh Models** under
  **Model Identifier**.
- **Offered when**: the recipient (`ai.provider`) is an API, Antigravity or Codex. The CLIs of Claude, Gemini and
  Copilot have no command that lists their models: the page says "{CLI} has no command that lists its models: type the
  name of one, or leave the field empty for its own default." and shows no button.
- **Reads**: one request, or one per page, to the recipient of the settings, the key in a header:
  - OpenAI and a custom endpoint: `GET {base}/models` (`Authorization: Bearer`, none without a key), the endpoint
    without a final `/chat/completions`. Models whose name has a word of a kind that writes no text (`embedding`,
    `embed`, `tts`, `whisper`, `transcribe`, `image`, `dall`, `moderation`, `realtime`, `audio`, `live`, `sora`,
    `video`) are left out, as the list has no field that says it; the newest first by `created`.
  - Anthropic: `GET {base}/models?limit=1000`, then `&after_id={last_id}` while `has_more` (`x-api-key`,
    `anthropic-version: 2023-06-01`), the endpoint without a final `/messages`; in its order, the most recent first.
  - Gemini: `GET {endpoint}/models?pageSize=1000`, then `&pageToken=` while `nextPageToken` (`x-goog-api-key`); only
    the models whose `supportedGenerationMethods` has `generateContent`, without the `models/` of their names.
  - Ollama: `GET {base}/api/tags`, the endpoint without a final `/api/generate`: the models pulled to this computer,
    and those of Ollama's cloud signed in to.
  - Antigravity: `agy models` (a line per model: its name, then its description after two spaces or more; a page that
    asks to sign in, with a link, is no list); Codex: `codex debug models` (the JSON catalog, found among what else
    it prints, only those of `visibility` `list` (or of none), in its `priority` order). Each in an
    empty folder of its own, with no prompt.
  - At most 20 pages, and none after one that repeats the last cursor; a model listed twice is shown once; 30 seconds for each request or program.
- **Plan**: nothing changes; the list is kept for the session, by provider, endpoint and recipient.
- **Thread**: background (`ctrlgit-ai-models`): *Asking for the models…* in the list and under the field.
- **After**: the list, with a filter, each model by its name and its provider's description on hover; a click fills
  the field. Under **Model Identifier**: *{n} models listed: open the list beside the field. A name not in it can be
  typed*. Opening Settings asks nobody: the list is asked the first time it is opened, and again by **Refresh
  Models**. What leaves the computer: the key, to the provider of the settings only.
- **Refuses**: "The provider refused the list of models: {its words}", "The provider answered HTTP {status} to the list
  of models.", "The provider's list of models is not JSON.", "{CLI} could not list its models: {reason}", "{CLI}
  listed no models in 30 seconds."; the refusals of `ai.provider` (no key and no CLI).
- **Settings**: `ctrlgit.ai` → `provider`, `endpoint`, `model`, `conflict_model`; the key in the keychain. The
  tooltip of each field's title names its own key, `ctrlgit.ai.model` and `ctrlgit.ai.conflict_model` (targeted
  review of 0.33, minor 11).
- **Uses**: `ai.provider`.
- **Tested by**: `crates/ctrlgit-core/src/ai/models_tests.rs` (`ai_models__openai_lists_what_writes_text_newest_first_with_its_key`,
  `ai_models__a_custom_endpoint_is_asked_without_a_key_when_it_has_none`,
  `ai_models__anthropic_is_read_page_after_page_in_its_order`,
  `ai_models__gemini_keeps_what_answers_generate_content_without_the_models_prefix`,
  `ai_models__ollama_lists_its_models_beside_the_generate_address`, `ai_models__a_refusal_is_said_in_the_providers_words`,
  `ai_models__antigravity_lists_each_name_of_agy_models_as_it_is`,
  `ai_models__a_sign_in_with_a_link_is_not_a_list_of_models`,
  `ai_models__codex_lists_its_catalog_without_the_hidden_ones_in_its_order`,
  `ai_models__codex_is_read_past_what_it_prints_around_its_catalog`,
  `ai_models__a_list_whose_cursor_does_not_move_is_asked_once_more_and_not_repeated`,
  `ai_models__only_the_clis_with_a_command_that_lists_them_are_asked`),
  `crates/ctrlgit-core/tests/ai_recipient.rs::ai_provider__a_model_typed_reaches_each_cli_as_it_is_and_their_lists_come_from_them`,
  `crates/ctrlgit-ui/src/app/e2e_tests/tools.rs::ai_models__e2e_the_list_comes_from_the_provider_and_the_name_goes_as_it_is`,
  `crates/ctrlgit-ui/src/app/e2e_tests/settings.rs::ai_models__each_model_field_names_its_own_key`.

Acceptance:

- [ ] Opening *Settings → AI Assistant* sends no request; opening the list beside **Model Identifier** sends one, and
      opening it again sends none.
- [ ] With Ollama, the list shows the models of `/api/tags`; a click on one fills **Model Identifier** with its name.
- [ ] **Refresh Models** asks again.
- [ ] OpenAI's list has no `text-embedding-3-small`, `tts-1` or `gpt-image-2`.
- [ ] Gemini's list has `gemini-flash-latest`, not `models/gemini-flash-latest`.
- [ ] With the Claude CLI, the page says it has no command that lists its models, and shows no list button.

### `ai.commit-message` — Generate a commit message with AI

Writes the commit message and description from the staged changes (or the working tree's when nothing is staged),
after saying who will get them. A request
waits 120 seconds by default (*Wait for an Answer*, 30 to 300 seconds; `default_commit_timeout_seconds`).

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
- **Thread**: background (a `std::thread`): finding the recipient (a look for the CLI over the PATH folders and the
  install folders), the diff and the request; nothing is read on the window's thread at the click.
- **Danger**: None for the repository; the changes leave the computer, which `ai.confirm-send` asks first.
- **Undo**: the commit box is edited by hand; nothing is committed.
- **After**: *Preparing a commit message with AI...* while the recipient is looked for, then *Reading the changes to
  show what would go to {who}...* or *Sending the changes to {who}{tools} for a commit message...*; the answer replaces the commit box's summary and description, and the status says *AI generated
  commit message: "{summary}"*; what was typed there goes to the previous messages first (`commit.previous-messages`), and
  the status says so. Over 64 KB it can't, and the answer is not used. What leaves the computer: the stat and the diff (and the names of up to 25 untracked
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
  `ai.rs::test_build_commit_prompt`, `ai.rs::test_split_commit_message`,
  `crates/ctrlgit-ui/src/app/e2e_tests/window_thread.rs::ai_commit_message__e2e_the_cli_is_looked_up_off_the_window_thread`,
  `app/e2e_tests/written_messages.rs::commit_ai_message__what_was_typed_goes_to_the_history_and_is_said`.

Acceptance:

- [ ] With staged changes, **AI Generate** reads `git diff --cached -U2` and, once confirmed, sends it to the recipient
      named, and fills the summary and description with the answer.
- [ ] With nothing staged it sends the working tree's diff and the untracked file names.
- [ ] The click reads nothing on the window's thread: a provider without a key whose CLI is not installed says *AI
      generation not started: …* once the look on the thread ends.
- [ ] A clean working tree: the palette lists the command dimmed with "The working tree is clean".
- [ ] A diff larger than 32 KB is cut and ends with *[Diff truncated to fit context limit...]*.
- [ ] A recipient that fails sends nothing to another one.
- [ ] A title typed while the AI answers is offered by `↑` once the answer has taken its place.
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
  `diffs.rs::e2e_a_commit_message_names_who_gets_the_diff`,
  `crates/ctrlgit-core/src/ai.rs::ai_confirm_send__names_the_program_or_the_address_and_the_model_really_asked`.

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

- [ ] **Test Connection** with the Claude CLI and no model shows *Connected to Claude Code CLI (Anthropic), its own
      default model. It replied: "{answer}"*.
- [ ] Without a key or a CLI it shows the refusal of `ai.provider` and sends nothing.
- [ ] No file of the repository is sent.
