# A repository's hosting service

What CtrlGit takes from the hosting service of a repository's remote, outside pull requests and CI status: the page of a
commit, opened or copied; the links of commit messages (`#123`, `!45`, Jira keys); the authors' profile pictures; and
which remote names the service. The guide describes them in
[§2, *A commit on its service and the links of its message*](../../USER_GUIDE.md#a-commit-on-its-service-and-the-links-of-its-message),
[§2, *Author avatars*](../../USER_GUIDE.md#author-avatars) and
[§20](../../USER_GUIDE.md#20-cloud--forge-integrations-github-gitlab-bitbucket-azure-devops).

No card of this area sends a token or a password. What leaves the computer is said on each card: a commit's address
goes to the browser the user opens; the avatars send a hash of each author's email (or a GitHub user id) to Gravatar
or GitHub.

### `forge.open-commit` — Open a commit on its service

Opens the page of a commit on GitHub, GitLab, Bitbucket or Azure DevOps (or their servers) in the browser.

- **Kind**: Operation
- **Function**: `ctrlgit_core::autolinks::commit_url(info, sha) -> Option<String>` with
  `ctrlgit_core::forge::forge_remote_from_remotes(remotes)`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/commit_links.rs` (`commit_web_url`, `open_commit_on_service`,
  `open_web_link`, `commit_for_links`); `crates/ctrlgit-ui/src/graph/canvas.rs` (a commit's menu);
  `crates/ctrlgit-ui/src/inspector/commit_info.rs` (the **Links** row).
- **Entry points**: a commit's right-click menu in the graph, **Open Commit on {service}**; the commit's card in the
  inspector, **Links** → **On {service}**; the palette, *Git: Open Commit on GitHub / GitLab / Bitbucket / Azure
  DevOps*.
- **Commands**: `PaletteCommand::OpenCommitOnService`.
- **Offered when**: the repository has a commit and a remote on a hosting service (a cloud service, or a server of an
  account in Settings). The palette acts on the one commit selected in the graph, else `HEAD`.
- **Reads**: the remotes the app holds and the servers of the accounts: in memory, no process.
- **Thread**: window (no git, no disk); the browser is started by `external::open`.
- **Danger**: None.
- **Undo**: nothing to undo.
- **After**: the browser opens `https://github.com/<owner>/<repo>/commit/<sha>` (GitLab `/-/commit/`, Bitbucket Cloud
  `/commits/`, Bitbucket Data Center `projects/<KEY>/repos/<repo>/commits/`, Azure DevOps `/_git/<repo>/commit/`).
  What leaves the computer: that address, to the browser.
- **Refuses**: the palette: "Open a repository first", "The repository has no commit yet", "No GitHub, GitLab,
  Bitbucket or Azure DevOps remote"; the handler: "No remote on GitHub, GitLab, Bitbucket or Azure DevOps: add the
  server's account in Settings → Cloud & Forge Integrations", "{provider} has no page for commits", "Not opened:
  '{url}' is not a web address", "Could not open the browser for {url}: {e}".
- **Uses**: `forge.service-of-remote`.
- **Tested by**: `crates/ctrlgit-core/src/autolinks.rs::each_service_names_the_page_of_a_commit`,
  `crates/ctrlgit-ui/src/app/e2e_tests/remotes.rs::e2e_a_commit_opens_on_its_service_and_its_message_links_its_references`.

Acceptance:

- [ ] With `origin` at `git@github.com:o/r.git`, **Open Commit on GitHub** opens
      `https://github.com/o/r/commit/<sha>`.
- [ ] A GitLab remote opens `https://gitlab.com/o/r/-/commit/<sha>`.
- [ ] With no remote on a service, the palette lists the command dimmed with "No GitHub, GitLab, Bitbucket or Azure
      DevOps remote".
- [ ] With nothing selected, the palette opens `HEAD`'s page.

### `forge.copy-commit-link` — Copy the link of a commit

Copies the address of a commit's page on its service, to paste in a chat or an issue.

- **Kind**: Operation
- **Function**: `ctrlgit_core::autolinks::commit_url(info, sha)`.
- **Implemented in**: `crates/ctrlgit-ui/src/app/commit_links.rs` (`copy_commit_link`);
  `crates/ctrlgit-ui/src/graph/canvas.rs` (**Copy Commit Link**); `crates/ctrlgit-ui/src/inspector/commit_info.rs`
  (**Copy Commit Link**); one name, `labels::COPY_COMMIT_LINK` (rule R10.12).
- **Entry points**: a commit's right-click menu in the graph, **Copy Commit Link**; the **Links** row of the commit's
  card, **Copy Commit Link** (it was `Copy Link`); the palette, *Git: Copy Commit Link (Its Page on the Service)*.
- **Commands**: `PaletteCommand::CopyCommitLink`.
- **Offered when**: as `forge.open-commit`.
- **Thread**: window (in memory).
- **Danger**: None.
- **Undo**: nothing to undo.
- **After**: the address is on the clipboard and the status message says *Copied the commit link: {url}*. Nothing leaves the computer.
- **Refuses**: as `forge.open-commit`, but "Not opened".
- **Uses**: `forge.service-of-remote`.
- **Tested by**: `remotes.rs::e2e_a_commit_opens_on_its_service_and_its_message_links_its_references`.

Acceptance:

- [ ] **Copy Commit Link** on a GitHub repository copies `https://github.com/o/r/commit/<sha>` and says *Copied
      the commit link: https://github.com/o/r/commit/<sha>*.
- [ ] The palette's command copies the selected commit's link, or `HEAD`'s with nothing selected.
- [ ] Without a hosting service remote it copies nothing and says why.

### `forge.message-links` — Links in commit messages

Turns the references of a commit message into links: the service's `#123` and `!45`, and the user's own rules (a Jira
key `ABC-123`).

- **Kind**: Derivation
- **Function**: `ctrlgit_core::autolinks::autolinks(message, info, rules) -> Vec<Autolink>`,
  `AutolinkRule::problem()`.
- **Implemented in**: `crates/ctrlgit-ui/src/inspector/commit_info.rs` (the **Links** row, cached per commit);
  `crates/ctrlgit-ui/src/settings/integrations.rs` (card **Links in Commit Messages**, **Add Link Rule**).
- Rules of its result:
  - `#n`: GitHub `/issues/n`, GitLab `/-/issues/n`, Bitbucket `/pull-requests/n`, Azure DevOps `/_workitems/edit/n`.
    `!n`: GitLab `/-/merge_requests/n`.
  - A user rule (`prefix`, `url` with `<num>`) wins over the service, and matches without case; a reference must
    start a word.
  - Each reference once, in the order of the message.
  - A rule `problem` refuses links nothing: "Type the text before the number, such as ABC-", "The prefix can't contain
    spaces", "The address needs <num> where the number goes", "The address must start with https:// or http://".
  - Example: message `Fix abc-12, see #7` on GitHub with the rule `ABC-` → `https://jira.example.com/browse/<num>`
    gives `abc-12` → `https://jira.example.com/browse/12` and `#7` → `https://github.com/o/r/issues/7`.
- **Settings**: `ctrlgit.forge.autolinks`.
- **Uses**: `forge.service-of-remote`.
- **Tested by**: `crates/ctrlgit-core/src/autolinks.rs::the_services_references_link_to_their_pages`,
  `autolinks.rs::the_users_rules_link_jira_keys_without_case`,
  `remotes.rs::e2e_a_commit_opens_on_its_service_and_its_message_links_its_references`.

Acceptance:

- [ ] `#12` in a GitLab repository links `/-/issues/12`; `!3` links `/-/merge_requests/3`.
- [ ] A rule `ABC-` links `abc-5` too.
- [ ] `x#12` (not at the start of a word) links nothing.
- [ ] A rule whose address has no `<num>` is refused with "The address needs <num> where the number goes".

### `forge.avatars` — Author avatars

Downloads the profile pictures of commit authors, once, and keeps them on disk for a week; without them the graph shows
initials.

- **Kind**: Read
- **Function**: `ctrlgit_core::avatars::picture_url(email)`, `pictures_cached_first`, `curl_fetch(jobs, proxy)`,
  `git_http_proxy(repo_root)`.
- **Implemented in**: `crates/ctrlgit-ui/src/avatars.rs` (`sync(ctx, download, repo_root)`, at most 512 pictures in
  memory, a missing one tried again after 5 minutes); `crates/ctrlgit-ui/src/settings/appearance.rs` (**Download
  profile pictures**).
- **Entry points**: the graph's author column and the commit's card, whenever an author is shown.
- **Reads**: the cache folder; then HTTPS: a GitHub noreply address goes to
  `https://avatars.githubusercontent.com/u/{id}` or `https://github.com/{login}.png`, any other email to
  `https://gravatar.com/avatar/{sha256 of the email}?s=64&d=404`; by 40 at a time, through
  `curl -q --silent --show-error --fail --location --proto =https --proto-redir =https --connect-timeout 8 --max-time 20
  --parallel --parallel-max 8`, with git's `http.proxy` (`git config --get http.proxy`).
- **Thread**: background; turning the setting off stops the thread.
- **After**: a picture is kept 7 days, a missing one 12 hours; offline nothing is remembered and the last picture is
  kept. What leaves the computer: the SHA-256 of each author's email to Gravatar, or the GitHub user id or login to
  GitHub; no token.
- **Settings**: `ctrlgit.avatars.download` (download), `ctrlgit.graph.avatars` (show).
- **Uses**: `graph.show`.
- **Tested by**: `crates/ctrlgit-core/src/avatars.rs::github_private_addresses_go_straight_to_the_account_picture`,
  `avatars.rs::a_picture_is_downloaded_once_and_then_read_from_the_cache`,
  `avatars.rs::offline_nothing_is_remembered_and_the_last_picture_is_kept`,
  `avatars.rs::curl_downloads_pictures_and_tells_a_missing_one`,
  `crates/ctrlgit-ui/src/avatars.rs::pictures_arrive_as_textures_and_offline_authors_keep_their_initials`,
  `avatars.rs::forge_avatars__a_picture_in_a_format_of_the_image_diff_only_is_not_decoded`,
  `crates/ctrlgit-ui/src/app/e2e_tests/settings.rs::e2e_commits_show_their_author_avatar_and_settings_turn_it_off`.

Acceptance:

- [ ] `12345+login@users.noreply.github.com` is fetched from `https://avatars.githubusercontent.com/u/12345?s=64&v=4`.
- [ ] Any other email is fetched from Gravatar by the SHA-256 of the address, never the address itself.
- [ ] A picture downloaded once is read from the cache for 7 days.
- [ ] With **Download profile pictures** off, no request is sent and initials are shown.
- [ ] A downloaded picture is decoded only as PNG, JPEG, GIF or WebP: a BMP or a TIFF, which the image diff reads,
      shows initials.

### `forge.service-of-remote` — The service of a repository

Finds which hosting service, server and project a repository is on, from its remotes: what the pull requests, CI
status and commit links use.

- **Kind**: Derivation
- **Function**: `ctrlgit_core::forge::parse_forge_url_with(url, hosts)`, `forge_remote_from_remotes(remotes) ->
  Option<ForgeRemoteInfo>`, `detect_repo_forge(root)` (reads `.git/config` when the remotes are not loaded),
  `ForgeHosts` (the servers of the accounts).
- **Implemented in**: `crates/ctrlgit-core/src/forge.rs`.
- Rules of its result:
  - Remote order: `origin`, then `upstream`, then the first remote.
  - Every URL form: `https://`, `ssh://`, `git@host:owner/repo.git`, with or without `.git`, with a port; Azure DevOps
    `dev.azure.com/<org>/<project>/_git/<repo>` and `git@ssh.dev.azure.com:v3/<org>/<project>/<repo>`.
  - A host that is a server of an account in Settings counts as its kind.
  - Example: `origin` at `git@gitlab.com:g/p.git` and `upstream` at GitHub → GitLab, host `gitlab.com`, project `g/p`.
- **Settings**: `ctrlgit.integrations`.
- **Tested by**: `crates/ctrlgit-core/src/forge.rs::remote_urls_of_every_form_give_their_provider_host_and_project`,
  `forge.rs::origin_then_upstream_name_the_provider_before_the_other_remotes`,
  `forge.rs::the_repository_forge_comes_from_origin_then_upstream_then_the_first_remote`,
  `crates/ctrlgit-core/tests/config_forge_hosts.rs::a_settings_file_that_cannot_be_read_keeps_the_servers_of_the_accounts`.

Acceptance:

- [ ] `origin` on GitLab and `upstream` on GitHub give GitLab.
- [ ] Without `origin` or `upstream`, the first remote names the service.
- [ ] `git@github.com:o/r.git` and `https://github.com/o/r` give GitHub, project `o/r`.
- [ ] A remote on an unknown host gives no service until its server is added in Settings.
