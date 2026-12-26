# Hosting accounts and credentials

The accounts CtrlGit keeps for the hosting services (GitHub, GitLab, Bitbucket, Azure DevOps and their self-hosted
servers), the tokens it keeps for them, how git gets them over HTTPS, and the dialog that answers git's questions for
a user name and a password. Every card says where its secret is kept and what leaves the computer. The guide describes
them in [§1, *Passwords, passphrases and unknown hosts*](../../USER_GUIDE.md#1-workbench-overview) and
[§20, *Accounts in Settings*](../../USER_GUIDE.md#accounts-in-settings).

Where the secrets of this area live, for every card below:

- **Tokens of accounts**: the system keychain (Secret Service, macOS Keychain, Windows Credential Manager), service
  `CtrlGit`, one entry per server, `forge:<host>` (`crates/ctrlgit-core/src/secrets.rs`). The `token` field of an
  account is `skip_serializing`: it never reaches `config.json`. A keychain that cannot be used (or does not answer in
  5 s) keeps them in memory for the session only (`SecretsStatus::SessionOnly`), and Settings says so.
- **Credentials git was given**: the keychain, entries `git:<protocol>://<host>[/<path>]`, or memory only when
  `ctrlgit.git.saveCredentials` is off or the keychain cannot be used (`crates/ctrlgit-core/src/credential_cache.rs`).
- **Git Console and logs**: a URL's password and a user name that looks like a token (`ghp_`, `gho_`, `ghu_`, `ghs_`,
  `ghr_`, `github_pat_`, `glpat-`, or 32 letters and digits or more) are masked (`without_url_secrets`); the askpass
  answers are never logged; Git Credential Manager's output (`credential fill`) is never logged; the crash log
  (`ctrlgit_crash.log` in the temporary folder) holds the panic message and the backtrace only. None of the cards
  below was found to put a secret in the Git Console, `config.json` or the crash log.

### `account.connect` — Connect a hosting account

Adds an account for a hosting service or a self-hosted server: its token (or Git Credential Manager), its user name
or email where the service needs one, its server URL, so that CtrlGit can read its API and give git its token.
Bitbucket (Cloud and Data Center) and Azure DevOps (and Azure DevOps Server), never tried with a real account, are
marked *Preview* wherever the service is chosen (`HostingKind::is_preview`, criterion 5 of the 1.0; GitHub and
GitLab.com were tried with real accounts in the 0.33, `docs/reviews/ACCOUNT_VERI_0.33.md`).

- **Kind**: Operation
- **Function**: `ctrlgit_core::config::IntegrationsConfig` (the accounts: `github`, `gitlab`, `bitbucket`,
  `azure_devops`, `custom_hosts`, each a `ForgeAccountConfig`) and `ctrlgit_core::secrets` (the token, entry
  `forge:<host>`); `ctrlgit_core::hosting::token_help(kind)` for the page that makes a token.
- **Implemented in**: `crates/ctrlgit-ui/src/settings/integrations.rs` (card *Cloud & Forge Accounts*,
  `connect_account_form`, reused by the clone window); `crates/ctrlgit-ui/src/modals/hosting_browser.rs`
  (`connect_pane`: **Connect {label}**); `crates/ctrlgit-ui/src/settings/widgets.rs` (`secrets_storage_status`).
- **Entry points**: *Settings → Cloud & Forge Integrations*, card **Cloud & Forge Accounts**, tabs **GitHub**,
  **GitLab**, **Bitbucket**, **Azure DevOps**, **Self-hosted servers** (**Add a server**); the palette's
  *Preferences: Cloud & Forge Integrations (Accounts, CI Status, Links)* opens that page; **Add Account…** in the
  Create Pull Request window and in the sidebar's pull request section; **Account…** and **Connect {label}** in the
  clone window's list of a service.
- **Offered when**: always (no repository needed).
- **Asks**: **Enable Integration**; the token (**Personal Access Token (PAT)**; **API Token** on Bitbucket Cloud;
  **HTTP Access Token** on Bitbucket Data Center), a password field with **Show**/**Hide**; **Atlassian Account
  Email** (Bitbucket Cloud); **Organization** (Azure DevOps); **Server URL** and, on Azure DevOps Server, **Project
  Collection** (usually `DefaultCollection`) and **REST API Version**; **Preferred Remote Protocol** (**HTTPS (with
  token)** or **SSH (with keys)**). **Generate New Token in Browser...** opens the service's page with the scopes
  filled in (GitHub: `/settings/tokens/new?scopes=repo,read:org,admin:public_key&description=CtrlGit`). Under the
  protocol, **SSH Key…** opens *Settings → SSH*, where the key is made and added to the account
  (`ssh.add-key-to-account`; the one place for it, interface review 0.33, D2). A *Preview* service has the mark
  **Preview** beside its tab and its server kind (`fit::preview_badge`, its meaning on hover) and, on its page and in
  the clone window's connect form (the mark also beside its account in the *Init* tab's **Create on a service** and in
  the SSH page's **Add the Key to Your Accounts**), the note *Preview: CtrlGit has not been tried with a real {label} account yet.
  Cloning, pull requests and CI status may not work as described.* (`HostingKind::preview_note`).
- **Reads**: the keychain, once, on a thread of its own (*Reading the system keychain…* meanwhile).
- **Thread**: window for the form; the keychain is written by the secrets' own thread (`secrets::flush` on exit
  waits up to 2 s).
- **Danger**: Confirm. **Clear Token…** asks in place first (*Clear the saved token? It is not revoked on <service>: to
  use this account again, paste it or make a new one there.*, **Cancel** / **Clear Token**; interface review 0.33,
  B4), then removes the token from the keychain.
- **Undo**: none in CtrlGit: a cleared token is pasted again; the account is turned off with **Enable Integration**.
- **After**: the badge says **Configured**, **No token set** or **Disabled**; the line under the token says
  *Saved in the system keychain (Secret Service, Keychain or Credential Manager), never in config.json*, with no token
  yet *What you type here is saved in the system keychain (…), never in config.json*, or *The system keychain can't be
  used ({why}): kept in memory for this session only*. What leaves the computer: nothing
  until a card that uses the account sends a request (`account.test-connection`, `account.api-token`).
- **Settings**: `ctrlgit.integrations` (the accounts, without their tokens).
- **Uses**: `account.secret-storage`, `account.sign-in-with-browser`, `account.test-connection`,
  `account.self-hosted-server`, `settings.save`.
- **Tested by**: `crates/ctrlgit-core/src/secrets.rs::tokens_and_keys_are_saved_in_the_keychain_and_never_in_the_config_file`,
  `secrets.rs::old_config_files_move_their_secrets_to_the_keychain`,
  `crates/ctrlgit-ui/src/app/e2e_tests/remotes.rs::e2e_settings_cloud_and_forge_integrations`,
  `remotes.rs::e2e_settings_say_when_the_keychain_cannot_keep_a_token`,
  `repo_management.rs::e2e_repository_management_shows_the_form_of_an_account_not_connected`,
  `settings.rs::account_connect__e2e_clear_token_and_remove_server_ask_first`,
  `settings.rs::account_connect__e2e_bitbucket_and_azure_devops_say_preview_where_the_service_is_chosen`,
  `crates/ctrlgit-core/src/hosting/tests.rs::account_connect__only_bitbucket_and_azure_devops_are_preview`.

Acceptance:

- [ ] A token pasted for GitHub is in the keychain entry `forge:github.com` and `config.json` has no `token` field.
- [ ] A `config.json` of an older version with a token in it moves the token to the keychain and saves the file
      without it.
- [ ] With the keychain unavailable, the token works until CtrlGit closes and Settings says *kept in memory for this
      session only*.
- [ ] **Clear Token…** asks first; **Clear Token** in the question leaves the badge **No token set**, **Cancel** keeps
      the token.
- [ ] The clone window's **Connect {label}** form and the Settings tab edit the same account.
- [ ] Bitbucket, Bitbucket Data Center, Azure DevOps and Azure DevOps Server show **Preview** in the clone window's
      list, on their Settings tab or server kind, and their note on their page; GitHub and GitLab show neither.

### `account.sign-in-with-browser` — Sign in with Git Credential Manager

Signs in to GitHub, Bitbucket Cloud or Azure DevOps in the browser through Git Credential Manager instead of pasting
a token; CtrlGit asks GCM for the token each time it needs one and keeps it in memory only.

- **Kind**: Operation
- **Function**: `ctrlgit_core::hosting::gcm` (`shared().call(kind, account, interactive, cancel, f)`), account field
  `auth = CredentialManager`.
- **Implemented in**: `crates/ctrlgit-ui/src/settings/integrations.rs` (**Sign in with browser (Git Credential
  Manager)**, **Sign in again**, **Use a token instead**, **Check Again**).
- **Entry points**: the GitHub, Bitbucket and Azure DevOps tabs of *Cloud & Forge Accounts*.
- **Offered when**: Git Credential Manager is installed (checked on a thread; **Check Again** looks again); never for
  GitLab or a self-hosted GitLab.
- **Plan**: `git -c credential.helper= -c credential.helper=manager -c credential.useHttpPath=true credential fill`,
  then `credential approve` once the service accepted the token, `credential reject` when it refused it. The Git
  Console shows the command and its error output, never its output (the token).
- **Thread**: background; a sign-in waiting for the browser can be cancelled and gives up after 5 minutes; reads that
  run on their own (CI status, the pull request list) never open a window and wait 30 s at most.
- **Danger**: None.
- **Undo**: **Use a token instead** goes back to a token; the token stays in GCM's own store.
- **After**: the token is held in memory for the session only; CtrlGit writes it nowhere. What leaves the computer:
  the browser sign-in, between GCM and the service.
- **Refuses**: without GCM the sign-in says so and a typed token still works.
- **Uses**: `account.connect`, `account.api-token`.
- **Tested by**: `crates/ctrlgit-core/src/hosting/gcm/tests.rs::the_token_comes_from_gcm_and_is_approved_once_after_the_service_accepts_it`,
  `gcm/tests.rs::a_refused_token_is_rejected_and_asked_for_again_once`,
  `gcm/tests.rs::a_sign_in_waiting_for_the_browser_can_be_cancelled`,
  `gcm/tests.rs::reads_that_run_on_their_own_never_open_a_window_and_wait_after_a_miss`,
  `gcm/tests.rs::gitlab_and_self_hosted_servers_are_not_offered_the_browser`,
  `remotes.rs::e2e_cloud_accounts_sign_in_with_git_credential_manager`.

Acceptance:

- [ ] The sign-in runs `git -c credential.helper= -c credential.helper=manager -c credential.useHttpPath=true
      credential fill` and, once the API accepted the token, `credential approve` once.
- [ ] A token the API refuses is rejected (`credential reject`) and asked for again once.
- [ ] The GitLab tab has no **Sign in with browser** button.
- [ ] A background read with a GCM account opens no window.
- [ ] Without GCM the check is no error in the Git Console
      (`remotes.rs::e2e_the_check_for_git_credential_manager_is_no_error_in_the_console`).

### `account.test-connection` — Test an account's connection

Asks the service who the token belongs to, so the user knows the account works before using it.

- **Kind**: Read
- **Function**: `ctrlgit_core::hosting::test_account(kind, account, token) -> Result<(String, Option<String>),
  String>` (through `whoami`: GitHub and GitLab `GET /user`).
- **Implemented in**: `crates/ctrlgit-ui/src/settings/integrations.rs` (**Test Connection**, thread
  `ctrlgit-forge-test`).
- **Entry points**: **Test Connection** on each account.
- **Plan**: one HTTPS request to the service's API with the token in an `Authorization` header, through curl with the
  URL, headers and body on its standard input (`--config -`, `-q`); the certificate is always checked.
- **Thread**: background.
- **After**: *Connected to {label} as @login (Name)*. Azure DevOps Server finds its REST API version.
  What leaves the computer: the token, to the server of that account only.
- **Refuses**: "Paste a token first"; "{label}: enter the server's URL first"; "Azure DevOps Server: enter the project
  collection (usually DefaultCollection)"; a refused or strange answer says what to check; a Bitbucket API token
  without its email is said.
- **Tested by**: `crates/ctrlgit-core/src/hosting/tests.rs::a_refused_or_strange_answer_says_what_to_check`,
  `hosting/tests.rs::testing_an_azure_server_account_finds_its_api_version`,
  `hosting/tests.rs::github_and_github_enterprise_name_the_user_with_a_bearer_token`,
  `hosting/tests.rs::a_bitbucket_api_token_without_its_email_is_said`,
  `crates/ctrlgit-core/src/forge.rs::a_request_reaches_curl_as_a_config_with_its_secrets_quoted`.

Acceptance:

- [ ] With no token, **Test Connection** says "Paste a token first" and sends nothing.
- [ ] A self-hosted account without a server URL says "{label}: enter the server's URL first".
- [ ] A GitHub token accepted by `GET /user` shows *Connected to GitHub as @login*.
- [ ] The token reaches curl on its standard input, never on its command line.

### `account.self-hosted-server` — Add a self-hosted server

An account for GitHub Enterprise, GitLab Self-Managed, Bitbucket Data Center or Azure DevOps Server, by its address.

- **Kind**: Derivation
- **Function**: `ctrlgit_core::config::IntegrationsConfig::custom_hosts`, `ctrlgit_core::config::forge_host_name`,
  `ctrlgit_core::forge::ForgeHosts` (the servers that make a remote's host a service).
- **Implemented in**: `crates/ctrlgit-ui/src/settings/integrations.rs` (tab **Self-hosted servers**, **Add a
  server**, each server's **Remove…**, which asks in place first: *Remove the server <host>? Its address, token and
  settings go from CtrlGit; the token is not revoked on the server.*, **Cancel** / **Remove Server**; B4).
- Rules of its result:
  - A server page pasted from the browser gives the server's API address (`https://git.example.com/org/repo` →
    the server `git.example.com`).
  - The server's host makes every remote on that host a remote of that kind (pull requests, CI status, links).
  - A settings file that cannot be read still keeps the servers of the accounts for the session.
- **Settings**: `ctrlgit.integrations` (`custom_hosts`, with `kind`, `host`, `collection`, `api_version`).
- **Uses**: `account.connect`, `forge.service-of-remote`.
- **Tested by**: `crates/ctrlgit-core/src/hosting/tests.rs::a_server_page_pasted_from_the_browser_gives_the_servers_api`,
  `crates/ctrlgit-core/tests/config_forge_hosts.rs::a_settings_file_that_cannot_be_read_keeps_the_servers_of_the_accounts`,
  `crates/ctrlgit-ui/src/app/e2e_tests/settings.rs::account_connect__e2e_clear_token_and_remove_server_ask_first`.

Acceptance:

- [ ] A GitLab Self-Managed server at `git.example.com` makes `https://git.example.com/a/b.git` a GitLab remote.
- [ ] A URL pasted with a path keeps only the server.
- [ ] An unreadable `config.json` still knows the servers of the accounts.
- [ ] A server's **Remove…** asks first; **Cancel** keeps it.

### `account.token-for-git` — The account's token for git over HTTPS

Gives git the account's token when a fetch, pull, push or clone of that server asks for a password, so the user is
not asked.

- **Kind**: Derivation
- **Function**: `ctrlgit_core::account_credentials` (answers git's `credential` questions),
  `ctrlgit_core::hosting::git_username(kind, asked)`.
- **Implemented in**: the askpass server's credential helper (`crates/ctrlgit-core/src/askpass.rs`,
  `credential_cache.rs`); CtrlGit is the last `credential.helper`, set through `GIT_CONFIG_COUNT` (not on the command
  line).
- Rules of its result:
  - Only for the exact host and the account's protocol; never over plain `http://`.
  - After the user's own helpers and after a credential typed in the dialog; the token is not stored as typed.
  - User names: `x-access-token` (GitHub, GitHub Enterprise), `oauth2` (GitLab), `x-bitbucket-api-token-auth`
    (Bitbucket Cloud), the user in the remote's URL or none (Bitbucket Data Center), `pat` (Azure DevOps); a user name
    already in the URL wins.
  - A token the server refused is not given again until it changes; git then asks (`account.credential-prompt`).
  - What leaves the computer: the token, to that server only, by git.
- **Settings**: `ctrlgit.integrations`, `ctrlgit.git.saveCredentials`.
- **Uses**: `account.connect`, `account.saved-credentials`.
- **Tested by**: `crates/ctrlgit-core/src/account_credentials.rs::each_service_gets_its_token_with_a_user_name_it_takes`,
  `account_credentials.rs::a_token_goes_only_to_its_own_server_and_protocol`,
  `account_credentials.rs::two_services_on_one_machine_each_get_their_own_token`,
  `account_credentials.rs::a_typed_credential_comes_first_and_the_token_is_not_stored_as_typed`,
  `account_credentials.rs::a_refused_token_is_not_given_again_until_it_changes`,
  `apps/ctrlgit/tests/askpass.rs::a_clone_from_an_accounts_server_uses_its_token_and_asks_once_it_is_refused`.

Acceptance:

- [ ] A clone of `https://github.com/o/r.git` with a GitHub account asks nothing and sends `x-access-token` and the
      token.
- [ ] The GitHub token is not given to `https://gitlab.com` nor to `http://github.com`.
- [ ] Once the server refuses the token, git's next question opens the dialog, and the token is not given again until
      it changes.

### `account.api-token` — The token of a service's API

Finds the token CtrlGit sends with a request to a service's API (pull requests, CI status, creating a pull request,
adding an SSH key).

- **Kind**: Read
- **Function**: `ctrlgit_core::forge::get_saved_forge_token(provider, host) -> Option<String>`.
- **Implemented in**: called by `forge.rs`, `ci_status.rs`, `forge/create_pr.rs`, `hosting/` on their background
  threads.
- **Reads**, in order: a GCM account's token without any window (`account.sign-in-with-browser`) or the token in
  Settings; then the environment, never over plain `http://`: `GH_TOKEN`/`GITHUB_TOKEN` for `github.com`,
  `GH_ENTERPRISE_TOKEN`/`GITHUB_ENTERPRISE_TOKEN` for a configured GitHub Enterprise server or `GH_HOST`,
  `GITLAB_TOKEN`/`GLAB_TOKEN` for `gitlab.com`, a configured server or `GITLAB_HOST`,
  `AZURE_DEVOPS_EXT_PAT`/`AZURE_DEVOPS_TOKEN` for Azure DevOps; then the HTTPS password saved in the keychain for that
  host (`credential_cache::saved_password`).
- **Thread**: background only (it reads `config.json` and the keychain); a keychain that does not answer leaves the
  token out in bounded time.
- **After**: the token goes in a header of an HTTPS request to that host only; a redirect to another server does not
  take it.
- **Tested by**: `crates/ctrlgit-core/tests/forge_env_tokens.rs::the_enterprise_token_goes_only_to_the_configured_server`,
  `forge_env_tokens.rs::a_cloud_service_is_always_reached_on_https`,
  `crates/ctrlgit-core/tests/forge_redirects.rs::a_gitlab_token_does_not_follow_a_redirect_to_another_server`,
  `crates/ctrlgit-core/src/forge.rs::a_keychain_that_does_not_answer_leaves_the_token_out_in_bounded_time`,
  `crates/ctrlgit-core/src/secrets.rs::a_saved_token_is_given_back_only_to_the_server_it_was_saved_for`.

Acceptance:

- [ ] `GH_ENTERPRISE_TOKEN` reaches only the configured GitHub Enterprise server, never `github.com`.
- [ ] A GitLab request redirected to another server is sent there without the token.
- [ ] A keychain that does not answer leaves the request without a token, in bounded time.

### `account.credential-prompt` — Git asks a user name or a password

When git or a credential helper needs a user name or a password, CtrlGit asks it in a dialog of its own and hands the
answer to that git process only.

- **Kind**: View
- **Function**: `ctrlgit_core::askpass` (`AskpassServer`, `classify` → `PromptKind::Username { url }`,
  `Password { account }`, `Confirm`, `Retry`, `Notice`, `Other`).
- **Implemented in**: `crates/ctrlgit-ui/src/askpass_dialog.rs` (the dialog); `crates/ctrlgit-ui/src/app.rs`
  (`take_askpass_question`, one question at a time; a `Notice` goes to the status message).
- **Entry points**: any git command CtrlGit runs that asks (`GIT_ASKPASS`, `SSH_ASKPASS` with
  `SSH_ASKPASS_REQUIRE=force`, `GIT_ASK_YESNO` point at CtrlGit's own executable, which reaches the app through a
  private socket: a Unix socket in a `0700` folder, loopback TCP on Windows, with a token compared whole).
- **Offered when**: a command the user started; the background fetch and other work nobody asked for never ask
  (`GCM_INTERACTIVE=never`, `SSH_ASKPASS_REQUIRE=never`).
- **Asks**: title **Git Credentials**: *Git needs your user name for* {url} (hint **User name**), *Git needs the
  password for* {account} (hint **Password or token**, masked); **Continue** (Enter) or **Cancel** (Esc). A yes/no
  question of git is **Confirm**; on Windows a file git cannot replace is **File in Use**.
- **Thread**: window for the dialog; the git process waits on its own thread. The window asks for attention when it is
  not focused.
- **After**: the answer is written to that git process only, wiped from memory and never logged. The note says
  *Passed to Git only: CtrlGit doesn't save or log it.* What git keeps afterwards is `account.saved-credentials`.
  When the command ends first, the dialog closes: *Closed {title}: the Git command that asked has ended*.
- **Refuses**: **Cancel** answers nothing and git fails as it would at a terminal.
- **Settings**: `ctrlgit.git.saveCredentials`.
- **Uses**: `account.saved-credentials`, `account.token-for-git`, `ssh.passphrase-prompt`, `ssh.known-host-prompt`.
- **Tested by**: `crates/ctrlgit-core/src/askpass.rs::questions_are_read_from_what_git_and_ssh_ask`,
  `askpass.rs::tokens_are_compared_whole`,
  `apps/ctrlgit/tests/askpass.rs::an_https_remote_asks_the_user_name_and_password_in_ctrlgit`,
  `apps/ctrlgit/tests/askpass.rs::the_background_fetch_and_the_answering_thread_never_ask`,
  `apps/ctrlgit/tests/askpass.rs::only_the_holder_of_the_token_is_answered`,
  `crates/ctrlgit-ui/src/app/e2e_tests/remotes.rs::e2e_git_and_ssh_questions_are_answered_in_a_dialog`.

Acceptance:

- [ ] A push to an HTTPS remote without a credential opens **Git Credentials** with *Git needs your user name for*,
      then *Git needs the password for*, the password masked.
- [ ] Enter sends the answer; **Cancel** sends none and the push fails.
- [ ] The password typed is not in the Git Console nor in any file of CtrlGit.
- [ ] The background fetch of the same remote opens no dialog.
- [ ] A dialog whose git ended closes with *Closed Git Credentials: the Git command that asked has ended*.
- [ ] A caller without the socket's token gets no answer.

### `account.saved-credentials` — Saved credentials and Forget Saved Credentials

What a remote accepted is saved in the keychain and given again without asking, until the remote refuses it; **Forget
Saved Credentials** forgets every one.

- **Kind**: Operation
- **Function**: `ctrlgit_core::credential_cache` (entries `git:<protocol>://<host>[/<path>]`, user and password),
  `AskpassServer::forget_credentials`, `ctrlgit_core::ssh::passphrase::forget()`.
- **Implemented in**: `crates/ctrlgit-ui/src/settings/git.rs` (card **Credentials**: **Save credentials in the system
  keychain**, **Forget Saved Credentials**); `crates/ctrlgit-ui/src/app.rs` (`request_forget_credentials`, the
  outcome from the keychain's thread); `crates/ctrlgit-ui/src/app/messages.rs`.
- **Entry points**: *Settings → Git & Identity*, card **Credentials**.
- **Commands**: none.
- **Plan**: no git command: git asks CtrlGit's helper `get`, and tells it `store` and `erase`.
- **Thread**: background (the keychain's thread); a keychain that does not answer in 5 s is given up for the session
  and said once.
- **Danger**: None: forgetting asks no confirmation; the next command asks again.
- **Undo**: none: the credentials are typed again.
- **After**: *Forgot the saved credentials: the next command asks again*, or *Could not forget the saved credentials:
  {e}*. The passphrases of SSH keys are forgotten too. Off, **Save credentials in the system keychain** keeps them in
  memory until CtrlGit closes. With `credential.useHttpPath`, each repository has its own entry.
- **Refuses**: "No credentials to forget: CtrlGit could not start asking for them".
- **Settings**: `ctrlgit.git.saveCredentials` (default on).
- **Uses**: `account.credential-prompt`, `ssh.remember-passphrase`.
- **Tested by**: `crates/ctrlgit-core/src/credential_cache.rs::a_saved_credential_answers_after_a_restart_until_it_is_refused`,
  `credential_cache.rs::forgetting_removes_every_saved_entry`,
  `credential_cache.rs::a_keychain_that_does_not_answer_is_given_up_on_for_the_session`,
  `credential_cache.rs::with_use_http_path_each_repository_has_its_own_credential`,
  `apps/ctrlgit/tests/askpass.rs::a_credential_the_remote_accepted_is_not_asked_again_until_it_is_refused`,
  `remotes.rs::e2e_saving_credentials_in_the_keychain_can_be_turned_off`.
- **Differs**: the `feature-completeness` skill wants a palette command for an action users run by name; **Forget
  Saved Credentials** has none (only the Settings button, `crates/ctrlgit-ui/src/settings/git.rs:593`).

Acceptance:

- [ ] A password the remote accepted is not asked again after a restart, until the remote refuses it.
- [ ] Submodules on the same host ask the password once.
- [ ] **Forget Saved Credentials** removes every `git:` entry and says *Forgot the saved credentials: the next command
      asks again*.
- [ ] With **Save credentials in the system keychain** off, nothing is written to the keychain and a restart asks
      again.
- [ ] A keychain that does not answer is said once and the session goes on in memory.

### `account.secret-storage` — Where the secrets are kept

The one place every secret of CtrlGit goes: tokens, AI keys and SSH passphrases, in the system keychain, never in
`config.json`.

- **Kind**: Derivation
- **Function**: `ctrlgit_core::secrets` (`forge_account(host)` → `forge:<host>`, `ai_account(provider)` →
  `ai:<provider>`, passphrases `ssh-passphrase:<fingerprint>`; service `CtrlGit`), `SecretsStatus`.
- **Implemented in**: `crates/ctrlgit-core/src/secrets.rs`; shown by `crates/ctrlgit-ui/src/settings/widgets.rs`
  (`secrets_storage_status`).
- Rules of its result:
  - A secret field of the settings is `skip_serializing`: `config.json` never has it.
  - Only what changed is written; a token is given back only for the server it was saved for.
  - A server's token is removed only when the settings being saved had it (`AppConfig::servers_had`) and it was cleared, or
    when its server is removed in *Settings*: a server missing from `config.json` (damaged, deleted, an older copy, a newer
    version's, one another CtrlGit added) keeps its token, and has it again at the next start after it is back in the settings.
  - Each AI provider keeps its own key.
  - An unreachable keychain keeps the secrets in memory for this session only, and Settings says *The system keychain
    can't be used ({why}): kept in memory for this session only*.
  - An old `config.json` with secrets in it moves them to the keychain.
- **Settings**: none of its own.
- **Uses**: `settings.save`.
- **Tested by**: `crates/ctrlgit-core/src/secrets.rs::tokens_and_keys_are_saved_in_the_keychain_and_never_in_the_config_file`,
  `secrets.rs::only_what_changed_is_written`, `secrets.rs::each_ai_provider_keeps_its_own_key`,
  `secrets.rs::an_unreachable_keychain_keeps_the_secrets_for_this_session_only`,
  `secrets.rs::settings_save__a_server_the_file_lost_keeps_its_token`,
  `tests/tokens_of_a_damaged_config.rs::account_secret_storage__a_config_cut_short_keeps_the_tokens_of_its_servers`,
  `tests/tokens_of_a_damaged_config.rs::account_secret_storage__another_read_of_the_settings_takes_no_token_away`,
  `tests/tokens_of_a_damaged_config.rs::account_secret_storage__a_server_removed_in_settings_loses_its_token`,
  `remotes.rs::e2e_a_keychain_that_does_not_answer_is_said_once_and_in_settings`.

Acceptance:

- [ ] After saving a GitHub token and an OpenAI key, `config.json` contains neither.
- [ ] With a self-hosted server and its token saved, `config.json` cut in half with CtrlGit closed: after a start and an exit
      the keychain still has `forge:<host>`, and the server has its token once the dated backup is put back. Removed in
      *Settings*, the entry goes.
- [ ] The keychain has `forge:github.com` and `ai:openai`.
- [ ] With no keychain, both work until CtrlGit closes, and Settings says *kept in memory for this session only*.

### `account.browse-repositories` — Repositories of an account

The clone window lists the repositories of an account (its own and its organizations'), to clone one without typing
its URL.

- **Kind**: View
- **Function**: `ctrlgit_core::hosting` (each service's listing, page by page, at most `MAX_PAGES` = 50 pages, 5 000
  repositories).
- **Implemented in**: `crates/ctrlgit-ui/src/modals/hosting_browser.rs` (the list, the search, `connect_pane`; a cache
  of 16 MB, `CACHE_BYTES`).
- **Entry points**: the clone window (`repo.clone`), one entry per cloud service and per server, or the form to add
  one.
- **Thread**: background; closing the window frees the cache and stops the reads.
- **After**: a *Preview* service (`account.connect`) has the mark **Preview** at the right of its row, its meaning on
  hover; rows grouped by owner, the search keeps the best first; *No repositories here*; *Only the first {}
  repositories are listed: {} has more. Clone the others with their URL.* What leaves the computer: the account's
  token, to its service.
- **Uses**: `account.connect`, `account.api-token`, `repo.clone`.
- **Tested by**: `crates/ctrlgit-ui/src/modals/hosting_browser.rs::rows_group_the_repositories_and_the_search_keeps_the_best_first`,
  `hosting_browser.rs::the_cache_stays_under_its_bound_and_keeps_what_is_shown`,
  `hosting_browser.rs::releasing_the_window_frees_the_cache_and_stops_the_reads`,
  `crates/ctrlgit-core/src/hosting/tests.rs::github_lists_the_account_and_every_organization_page_by_page`,
  `hosting/tests.rs::a_listing_stops_after_its_last_page_or_at_the_page_limit`,
  `repo_management.rs::e2e_repository_management_clones_from_an_account`.

Acceptance:

- [ ] A GitHub account lists its own repositories and those of every organization, page by page.
- [ ] A listing stops after its last page or after 50 pages, and says that more exist.
- [ ] An account not connected shows **Connect {label}** with the same form as Settings.
- [ ] Closing the window frees its cache.
