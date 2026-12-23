# SSH keys, connections, passphrases and known hosts

How git reaches an SSH remote from CtrlGit: which ssh and which key it uses, the key CtrlGit can make and add to an
account, the passphrase of a key and where it is remembered, and the hosts ssh trusts. The guide describes them in
[§1, *Passwords, passphrases and unknown hosts*](../../USER_GUIDE.md#1-workbench-overview) and
[§20, *SSH connections*](../../USER_GUIDE.md#ssh-connections).

Where the secrets of this area live: a private key stays a file of the user's (`0600`, never read by CtrlGit except to
check a passphrase in process); a passphrase is kept as `ctrlgit.ssh.passphraseStorage` says: nowhere (*ask*, the
default), in memory until CtrlGit closes (*session*), or in the system keychain (*keychain*, entry
`ssh-passphrase:<fingerprint>`, service `CtrlGit`). A passphrase is never written to a file of CtrlGit's, never logged,
and overwritten in memory when forgotten. Only the public key leaves the computer, to an account the user chose.

### `ssh.connection-mode` — Choose how git connects with SSH

Picks the ssh git runs for every command CtrlGit starts: as the system configures it, through the local agent, or with
CtrlGit's own key only.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ssh::ssh_command(settings, windows_ssh) -> Option<String>`,
  `ctrlgit_core::ssh::set_ssh(mode, private_key_path, host_key_checking)`.
- **Implemented in**: `crates/ctrlgit-ui/src/settings/ssh.rs` (card **SSH Connection**, **Connect with**, **Strict
  host key checking**, the note `GIT_SSH_COMMAND={command}`).
- **Entry points**: *Settings → SSH*; the palette's *Preferences: SSH Keys and Connections* opens it.
- **Asks**: **Connect with**: **System (ssh as configured)** (default), **Local SSH agent**, **CtrlGit's key**;
  **Strict host key checking**: **Ask before trusting a new host** (default), **Trust new hosts, refuse changed
  keys**, **Only hosts already known**.
- **Plan**: no command; every git started afterwards gets `GIT_SSH_COMMAND`: none in System mode; `ssh` (on Windows
  the system's `OpenSSH\ssh.exe`) for the local agent; `ssh -i '<key>' -o IdentitiesOnly=yes` for CtrlGit's key;
  then ` -o StrictHostKeyChecking=ask|accept-new|yes`. Work nobody asked for adds ` -o BatchMode=yes`.
- **Thread**: window; `set_ssh` runs each frame and does work only when a setting changed.
- **Danger**: None. The page says: *It replaces a repository's own core.sshCommand: choose System to let that apply.*
- **Undo**: choose the previous mode.
- **After**: the note shows the `GIT_SSH_COMMAND` git gets. The local agent's keys are added with `ssh-add` outside
  CtrlGit (the page says so).
- **Settings**: `ctrlgit.ssh.mode` (`system`, `localAgent`, `ctrlgitKey`), `ctrlgit.ssh.privateKeyPath`,
  `ctrlgit.ssh.publicKeyPath`, `ctrlgit.ssh.strictHostKeyChecking` (`ask`, `acceptNew`, `yes`).
- **Uses**: `ssh.key`, `ssh.known-host-prompt`.
- **Tested by**: `crates/ctrlgit-core/src/ssh/mod.rs::the_system_mode_gives_git_no_ssh_command`,
  `ssh/mod.rs::the_ctrlgit_key_is_the_only_one_ssh_offers`,
  `ssh/mod.rs::the_local_agent_uses_the_system_ssh_when_there_is_one`,
  `crates/ctrlgit-core/tests/ssh_mode.rs::every_mode_reaches_the_commands_the_user_runs_and_the_background_ones`,
  `ssh_mode.rs::the_system_mode_leaves_core_ssh_command_in_charge_and_the_others_replace_it`,
  `ssh_mode.rs::an_ssh_clone_goes_through_the_mode_of_settings`.

Acceptance:

- [ ] In System mode git gets no `GIT_SSH_COMMAND` and a repository's `core.sshCommand` applies.
- [ ] With CtrlGit's key at `~/.ssh/id_ed25519`, git gets `ssh -i '<home>/.ssh/id_ed25519' -o IdentitiesOnly=yes -o
      StrictHostKeyChecking=ask`.
- [ ] **Trust new hosts, refuse changed keys** writes `-o StrictHostKeyChecking=accept-new`.
- [ ] The background fetch gets ` -o BatchMode=yes` too.

### `ssh.key` — CtrlGit's SSH key

The key pair CtrlGit's key mode uses, chosen as files, checked as a pair, with its public half to copy.

- **Kind**: View
- **Function**: `ctrlgit_core::ssh::keys::read_public_key(path)`, `check_pair(private, public)`,
  `ctrlgit_core::ssh::default_private_key_path()`.
- **Implemented in**: `crates/ctrlgit-ui/src/settings/ssh.rs` (card **SSH Key**: the paths, **Browse…**, **Copy Public
  Key**, **Generate SSH Key…**).
- **Entry points**: *Settings → SSH*, card **SSH Key**.
- **Reads**: the two key files, off the window thread.
- **After**: **Copy Public Key** says *Copied the public key*. A key ssh cannot read as it is gets a sentence that
  explains it. Nothing leaves the computer.
- **Settings**: `ctrlgit.ssh.privateKeyPath`, `ctrlgit.ssh.publicKeyPath`.
- **Uses**: `ssh.generate-key`, `ssh.add-key-to-account`.
- **Tested by**: `crates/ctrlgit-core/src/ssh/keys.rs::halves_of_two_pairs_are_not_a_pair`,
  `ssh/keys.rs::keys_ssh_cannot_read_as_they_are_are_explained`,
  `crates/ctrlgit-ui/src/app/e2e_tests/ssh.rs::e2e_a_key_made_while_settings_is_left_is_still_used`.

Acceptance:

- [ ] A private key and the public key of another pair are said not to be a pair.
- [ ] **Copy Public Key** puts the `authorized_keys` line on the clipboard and says *Copied the public key*.
- [ ] A key generated while Settings is left is still the one used.

### `ssh.generate-key` — Generate an SSH key

Makes a new ed25519 key pair in process (no `ssh-keygen` needed) and switches git to it.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ssh::keys::generate_ed25519(private_path, comment, passphrase) -> Result<KeyInfo,
  String>`.
- **Implemented in**: `crates/ctrlgit-ui/src/settings/ssh.rs` (the generate form, on a thread of its own).
- **Entry points**: **Generate SSH Key…** in the card **SSH Key** of the SSH page, and on an account of the card **Add
  the Key to Your Accounts** when there is no key yet (`ssh.add-key-to-account`): one name for both (interface review
  0.33, D2).
- **Asks**: **Save as** (a free name in `~/.ssh`), **Comment** (the Git email), **Passphrase** and **Again**.
- **Thread**: background.
- **Danger**: None: an existing key file is never replaced.
- **Undo**: none in CtrlGit; the files stay in `~/.ssh` and the mode can be set back.
- **After**: *Made {alg} {fp} at {private}: git now connects with it (CtrlGit's key)*; `ctrlgit.ssh.mode` becomes
  `ctrlgitKey`. The private key is readable by its owner only (`0600`). The passphrase is not kept. Nothing leaves the
  computer.
- **Refuses**: *The two passphrases differ*; without a passphrase the form warns *Without a passphrase, anyone who
  copies the file can use the key*.
- **Settings**: `ctrlgit.ssh.mode`, `ctrlgit.ssh.privateKeyPath`, `ctrlgit.ssh.publicKeyPath`.
- **Tested by**: `crates/ctrlgit-core/src/ssh/keys.rs::a_generated_pair_reads_back_as_a_pair_without_its_passphrase`,
  `ssh/keys.rs::a_key_is_never_replaced`, `ssh/keys.rs::the_private_key_is_readable_by_its_owner_only`,
  `crates/ctrlgit-core/tests/ssh_keys_interop.rs::ssh_keygen_reads_a_generated_key_with_its_passphrase_only`,
  `crates/ctrlgit-core/tests/ssh_keys_interop.rs::ssh_generate_key__a_key_made_by_an_earlier_version_still_opens`,
  `ssh.rs::e2e_the_ssh_page_generates_a_key_and_git_connects_with_it`.

Acceptance:

- [ ] **Generate** with a passphrase makes a pair `ssh-keygen` opens with that passphrase only.
- [ ] A key made by CtrlGit 0.34 still opens with its passphrase.
- [ ] A name already taken in `~/.ssh` is never overwritten.
- [ ] The private key file has mode `0600` (Unix).
- [ ] After generating, `ctrlgit.ssh.mode` is `ctrlgitKey` and git connects with the new key.

### `ssh.add-key-to-account` — Add the key to an account

Adds CtrlGit's public key to a connected account through the service's API, or opens the service's page with the key
copied.

- **Kind**: Operation
- **Function**: `ctrlgit_core::hosting::ssh_keys::add_ssh_key_to_account(kind, account, title, public_line, cancel)
  -> Result<SshKeyUpload, String>` (`Added`, `AlreadyThere`, `OpenPage { url, reason }`).
- **Implemented in**: `crates/ctrlgit-ui/src/settings/ssh.rs` (card **Add the Key to Your Accounts**, `start_upload`).
- **Entry points**: **Add SSH Key to <service>** for each account on the SSH page, card **Add the Key to Your
  Accounts**, the one place where a key is added to an account; **Generate SSH Key…** there when there is no key yet
  (it generates, then adds). Each account card of *Cloud & Forge Integrations* has an **SSH Key…** button (hover
  *Settings → SSH → Add the Key to Your Accounts: make a key, or add yours to this account*) that opens the SSH page
  (interface review 0.33, D2).
- **Offered when**: a key is set and the account is connected (*Connect the account first* otherwise).
- **Plan**: `POST /user/keys` (GitHub and GitHub Enterprise, scope `write:public_key`; GitLab, scope `api`),
  `POST /2.0/users/{uuid}/ssh-keys` (Bitbucket Cloud), `POST /rest/ssh/1.0/keys` (Bitbucket Data Center); Azure
  DevOps has no API: its page `/<organization>/_usersSettings/keys`.
- **Thread**: background (*Adding the SSH key…*); a GCM account may open the browser, as the user asked.
- **Danger**: None.
- **Undo**: none in CtrlGit: the key is removed on the service.
- **After**: *Added the key*; a key already there is said plainly; without the scope (GCM's GitHub token has
  `repo gist workflow`), the key is copied and the page opens: *The key is copied: paste it on the page that opened
  ({url}).* Azure DevOps adds a note that it has long accepted RSA keys only. What leaves the computer: the public key
  and the title *CtrlGit on <computer>*, with the account's token, to that service only.
- **Refuses**: a token the service refuses is an error, to sign in again.
- **Uses**: `account.connect`, `account.api-token`, `ssh.generate-key`.
- **Tested by**: `crates/ctrlgit-core/src/hosting/ssh_keys.rs::github_and_gitlab_get_the_key_with_its_title`,
  `ssh_keys.rs::bitbucket_adds_the_key_to_the_account_the_token_belongs_to`,
  `ssh_keys.rs::a_key_already_there_is_said_plainly`,
  `ssh_keys.rs::a_token_without_the_scope_opens_the_page_and_a_refused_one_is_an_error`,
  `ssh_keys.rs::azure_devops_has_its_page_and_no_request`,
  `ssh.rs::e2e_a_key_generated_from_an_account_is_added_to_it`.

Acceptance:

- [ ] GitHub gets `POST /user/keys` with `{"title": "CtrlGit on <computer>", "key": "<line>"}`.
- [ ] A GitHub token without `write:public_key` copies the key and opens `https://github.com/settings/ssh/new`.
- [ ] Azure DevOps sends no request and opens its keys page.
- [ ] A key the service already has is said, not an error.

### `ssh.passphrase-prompt` — ssh asks a key's passphrase

When ssh needs the passphrase of a key, CtrlGit asks it in its own dialog and hands it to that ssh only.

- **Kind**: View
- **Function**: `ctrlgit_core::askpass::classify` → `PromptKind::Passphrase { key }` (only ssh's own question
  `Enter passphrase for key '<path>':` names a key), `ctrlgit_core::ssh::passphrase`.
- **Implemented in**: `crates/ctrlgit-ui/src/askpass_dialog.rs` (title **SSH Key Passphrase**); `app.rs`
  (`take_askpass_question`).
- **Entry points**: a fetch, pull, push or clone over SSH with a key that has a passphrase, in any SSH mode.
- **Offered when**: a command the user started. Work nobody asked for never asks: it gets a passphrase already
  remembered for that key, or is skipped, not failed.
- **Asks**: the passphrase (hint **Passphrase**, masked); **Remember it**: **No**, **Until CtrlGit closes**, **In the
  system keychain** (the setting's value first; *For every key, as in Settings → SSH.*); **Unlock** (Enter) or
  **Cancel** (Esc).
- **Thread**: window for the dialog; checking the passphrase opens the key in process, off the window thread.
- **After**: *Passed to ssh only: CtrlGit doesn't save or log it.* with **No**; *Saved in the system keychain once it
  opens the key…* with the keychain. A choice of **Remember it** sets `ctrlgit.ssh.passphraseStorage`. Nothing leaves
  the computer.
- **Refuses**: **Cancel** answers nothing and ssh fails.
- **Settings**: `ctrlgit.ssh.passphraseStorage`.
- **Uses**: `ssh.remember-passphrase`, `account.credential-prompt`.
- **Tested by**: `crates/ctrlgit-core/src/askpass.rs::only_ssh_s_own_question_names_a_key_whose_passphrase_may_be_given`,
  `apps/ctrlgit/tests/askpass.rs::ssh_asks_the_passphrase_of_a_key_in_ctrlgit`,
  `apps/ctrlgit/tests/askpass.rs::a_question_is_withdrawn_when_its_git_is_cancelled`,
  `remotes.rs::e2e_git_and_ssh_questions_are_answered_in_a_dialog`,
  `remotes.rs::e2e_a_background_fetch_that_needs_a_passphrase_is_skipped_not_failed`.

Acceptance:

- [ ] A fetch with a key that has a passphrase opens **SSH Key Passphrase**, the passphrase masked.
- [ ] Choosing **Until CtrlGit closes** sets `ctrlgit.ssh.passphraseStorage` to `session`.
- [ ] The passphrase is in neither the Git Console nor a file of CtrlGit.
- [ ] A background fetch that needs a passphrase not remembered is skipped, not failed, and opens no dialog.

### `ssh.remember-passphrase` — Remember passphrases

Keeps the passphrase of a key in memory or in the keychain so ssh is not asked again, also for the background fetch.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ssh::passphrase` (`set_storage`, `forget`, `forget_session`, `kept_count`,
  `saved_count`); entries `ssh-passphrase:<fingerprint>`.
- **Implemented in**: `crates/ctrlgit-ui/src/settings/ssh.rs` (**Key passphrases**: the three choices and
  **Forget**); the dialog's **Remember it** (`ssh.passphrase-prompt`).
- **Entry points**: *Settings → SSH*, **Key passphrases**; the passphrase dialog.
- **Asks**: **Ask every time** (default), **Remember until CtrlGit closes**, **Remember in the system keychain**.
- **Thread**: the keychain is written and deleted on one thread of its own, in order; reading back happens on the
  thread of the question.
- **Danger**: None. **Forget** asks no confirmation: the passphrase is typed again.
- **Undo**: none: a forgotten passphrase is typed again.
- **After**: a passphrase is remembered only once it opened its key, checked again when read back from the keychain
  (one that no longer opens the key is deleted and asked again), and given only to ssh asking for that key, never to
  git's HTTPS questions. Leaving *keychain* deletes the saved copies; *ask* drops those in memory; **Forget** and
  **Forget Saved Credentials** drop both. On exit the memory copies are overwritten. Nothing leaves the computer.
- **Settings**: `ctrlgit.ssh.passphraseStorage` (`ask`, `session`, `keychain`).
- **Uses**: `account.secret-storage`, `account.saved-credentials`.
- **Tested by**: `crates/ctrlgit-core/src/ssh/passphrase.rs::the_key_is_the_file_ssh_names`,
  `ssh/passphrase.rs::the_setting_names_one_of_three_choices`,
  `ssh/passphrase.rs::the_keychain_choice_says_what_protects_it`,
  `apps/ctrlgit/tests/askpass.rs::a_kept_passphrase_answers_ssh_for_its_key_only_and_the_background_fetch_too`,
  `apps/ctrlgit/tests/askpass.rs::a_passphrase_in_the_keychain_is_checked_before_it_is_saved_and_when_it_is_read_back`.

Acceptance:

- [ ] A wrong passphrase is never remembered.
- [ ] A kept passphrase answers ssh for its key only, and lets the background fetch use that key.
- [ ] With *keychain*, a restart does not ask again; a key file replaced since asks again and the old entry is
      deleted.
- [ ] **Forget** empties memory and deletes every `ssh-passphrase:` entry.

### `ssh.known-host-prompt` — Trust an unknown SSH host

The first connection to a host ssh does not know asks, in CtrlGit, whether to trust its key, with its fingerprint.

- **Kind**: View
- **Function**: `ctrlgit_core::askpass::classify` → `PromptKind::HostKey { host, fingerprint, details }`;
  `confirm(yes)` answers `yes` or `no`.
- **Implemented in**: `crates/ctrlgit-ui/src/askpass_dialog.rs` (title **Unknown SSH Host**).
- **Entry points**: an SSH command to an unknown host with **Strict host key checking** on **Ask before trusting a new
  host**.
- **Offered when**: a command the user started; work nobody asked for runs with `BatchMode=yes` and fails instead.
- **Asks**: *First connection to {host}*, the fingerprint, and *SSH has never connected to this host. Check that the
  fingerprint matches the one your Git host publishes before trusting it: it is then added to known_hosts.*; **Trust
  and Connect** or **Cancel** (Esc).
- **Thread**: window for the dialog.
- **After**: **Trust and Connect** answers `yes` and ssh adds the host to `~/.ssh/known_hosts`; Esc answers `no`.
  A changed key is refused by ssh in every mode. Nothing leaves the computer but ssh's own handshake.
- **Settings**: `ctrlgit.ssh.strictHostKeyChecking`.
- **Uses**: `ssh.known-hosts`, `ssh.connection-mode`.
- **Tested by**: `crates/ctrlgit-core/src/askpass.rs::a_declined_ssh_question_is_answered_no_and_a_declined_confirmation_fails`,
  `askpass.rs::questions_are_read_from_what_git_and_ssh_ask`,
  `remotes.rs::e2e_git_and_ssh_questions_are_answered_in_a_dialog`.

Acceptance:

- [ ] ssh's question *Are you sure you want to continue connecting (yes/no…* opens **Unknown SSH Host** with the
      host and the fingerprint.
- [ ] **Trust and Connect** answers `yes`; Esc answers `no`.
- [ ] With **Trust new hosts, refuse changed keys** no dialog opens.

### `ssh.known-hosts` — Known hosts

Lists the servers ssh trusts, with their fingerprints, and forgets one so ssh asks again.

- **Kind**: Operation
- **Function**: `ctrlgit_core::ssh::known_hosts::list(path)`, `remove_host(path, host) -> Result<usize, String>`,
  `ctrlgit_core::ssh::known_hosts_path()`.
- **Implemented in**: `crates/ctrlgit-ui/src/settings/ssh.rs` (card **Known Hosts**, **Refresh**, **Remove**).
- **Entry points**: *Settings → SSH*, card **Known Hosts**.
- **Asks**: *Forget {host}? ssh asks to trust its key again the next time it connects.* **Forget Host** or **Cancel**.
- **Reads**: `~/.ssh/known_hosts` (of git's home), on a thread.
- **Thread**: background for the list and the removal.
- **Danger**: Confirm, because ssh no longer recognizes the host and will ask again.
- **Undo**: none in CtrlGit: the host is trusted again at the next connection.
- **After**: *Forgot {host}*. Hashed names are hidden in the list; a host on another port is a host of its own;
  removal keeps every other byte, a revoked key and a certificate authority, and a link stays a link.
- **Uses**: `ssh.known-host-prompt`.
- **Tested by**: `crates/ctrlgit-core/src/ssh/known_hosts.rs::hosts_are_listed_with_their_fingerprints_and_hashed_names_hidden`,
  `known_hosts.rs::removing_a_host_takes_its_lines_hashed_or_not_and_keeps_every_other_byte`,
  `known_hosts.rs::a_host_on_another_port_is_a_host_of_its_own`,
  `known_hosts.rs::a_revoked_key_and_a_certificate_authority_stay_when_their_host_goes`,
  `known_hosts.rs::a_known_hosts_that_is_a_link_stays_a_link`,
  `ssh.rs::e2e_the_ssh_page_lists_known_hosts_and_forgets_one`.

Acceptance:

- [ ] The list shows each host with its fingerprint; a hashed name is not shown in clear.
- [ ] **Forget Host** removes the host's lines, hashed or not, and leaves every other byte of the file.
- [ ] `[host]:2222` and `host` are different hosts.
- [ ] A `@revoked` line stays when its host is forgotten.
