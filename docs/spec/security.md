# Security

*Source: the Threat Modeling Manifesto (2020) for the four questions; STRIDE (Adam Shostack, "Threat Modeling", 2014)
for finding threats; CWE-88 for argument injection.* Written 2026-12-11 from the code, the
[code rules](code-rules.md#14-secrets-and-untrusted-input) (theme 14) and the cards of the [catalog](features/README.md).

## What we are working on

CtrlGit runs on the user's machine with the user's rights. It reads repositories it did not write (cloned from anyone),
runs `git`, `ssh`, `git-lfs` and the user's tools on them, talks to hosting services and AI providers over HTTPS with
the user's tokens, and keeps those tokens.

```mermaid
flowchart LR
  user([Person: the user])
  app[CtrlGit<br/>Rust, desktop]
  subgraph machine [The user's machine: trusted]
    keychain[(OS keychain)]
    config[(config.json)]
    git[git, ssh, git-lfs<br/>installed]
  end
  subgraph untrusted [Not trusted]
    repo[A repository's content and configuration<br/>hooks, filters, .gitmodules, files]
    remote[Remotes<br/>git over HTTPS or SSH]
    forge[Hosting service APIs<br/>HTTPS, JSON]
    ai[AI providers and CLIs]
  end
  user -->|clicks, keys, answers| app
  app -->|secrets| keychain
  app -->|settings, no secrets| config
  app -->|runs, reads output| git
  git -->|reads, may run its programs| repo
  git -->|fetch, push| remote
  app -->|curl, token on stdin| forge
  app -->|diff or conflict text, after asking| ai
```

What is worth protecting: the user's **secrets** (hosting tokens, AI API keys, SSH passphrases, git credentials), the
user's **machine** (no program of a repository runs without consent), the user's **work** (no change lost or sent
without asking), and the **content** of the user's repositories (it leaves the machine only where the user sends it).

## What can go wrong

| ID | STRIDE | The threat | Where | Mitigation | Status |
| --- | --- | --- | --- | --- | --- |
| T1 | E | A cloned repository's configuration makes git run its own programs (hooks, `core.fsmonitor`, filters, credential helpers, `core.sshCommand`) when CtrlGit only reads it. | repository → git | `repo.trust`: the repository opens only once the user trusts it (D12, R14.4), its submodules included; a nested repository that runs commands of its own is known from the opening, and no git enters it as a submodule before the question (`trust_nested.rs`); the commands a stopped rebase has left are asked about when it goes on (D33), and a stopped patch goes on only with options git writes; what a merge strategy starts counts at the opening, and the list of a new rebase is fixed (D34); every git ignores fsmonitor (D13). | Mitigated |
| T2 | E | A branch, tag, remote or file name that looks like an option (`--upload-pack=…`) is passed to git. | every card that runs git | Argument lists, never a shell; `--` and literal pathspecs; option-like names refused (R9.2, CWE-88; test `option_like_names.rs`). | Mitigated |
| T3 | T | Environment variables (`GIT_DIR`, `GIT_CONFIG_*`) inherited at start redirect git to another repository or configuration. | app start → git | Removed at start; `safe.bareRepository` (R14.5; tests `repository_environment.rs`, `hidden_bare_repository.rs`). | Mitigated |
| T4 | I | A secret is written to `config.json`, the Git Console, a crash log or a performance report. | `account.secret-storage`, `ssh.remember-passphrase`, `ai.provider`, `account.credential-prompt` | Secrets only in the keychain (`forge:<host>`, `ai:<provider>`, `ssh-passphrase:<fingerprint>`, `git:<url>`), or in memory for the session; prompt answers never logged; passwords in URLs masked in the Git Console (D10, R14.1, R14.2). | Mitigated |
| T5 | I | A token is sent to another host than the one it belongs to (a redirect, a self-hosted server URL). | `account.api-token`, `pr.*`, `ci.status` | The token goes to curl on standard input, never on its command line, and is not sent again after a redirect (QA53; `forge_redirects.rs`, `forge_env_tokens.rs`). | Mitigated |
| T6 | I | The user's changes, or a secret in them, are sent to an AI provider unasked, or to a second provider when the first fails. | `ai.commit-message`, `conflict.resolve-with-ai` | *Ask before sending* (`ai.confirm-send`), one recipient only (QA54), credential files and clear secrets never sent to a remote model, possible secrets asked about (`ai.secret-check`; D22, R14.8). | Mitigated |
| T7 | I | Content read for a preview leaves the repository's folder (a symlink, `..`) and shows another file of the machine. | `diff.show`, `history.file-as-committed` | Repository files read through `contained.rs` (R14.6; test `contained_reads.rs`). | Mitigated |
| T8 | S | An SSH host met for the first time is trusted without the user checking it. | `ssh.known-host-prompt` | The prompt shows the fingerprint and adds it to `known_hosts` only on **Trust and Connect**. | Mitigated |
| T9 | T | An SSH key of the user is overwritten, or its passphrase shows in the list of processes. | `ssh.generate-key`, `ssh.passphrase-prompt` | Keys never overwritten, made in process, passphrase never on a command line, files readable by the user only (D23, R14.7). | Mitigated |
| T10 | I | On Windows, the text given to the Antigravity CLI (`agy`) is an argument, visible in the list of running programs. | `ai.provider` | Said in Settings and before sending; `agy` is used only when chosen. | Accepted |
| T11 | R | What CtrlGit ran cannot be seen afterwards: `gh`, `glab` and `az` run outside `git/exec.rs` and never reach the Git Console. | `pr.list`, `pr.checkout` | None yet (RS10 of the [risks](risks.md), Q2). | Open |
| T12 | T | Several CtrlGit processes write `config.json`; an unreadable file is replaced by defaults. | `settings.read`, `settings.save` | A lock between processes and a three-way merge at each save (D28); a file that cannot be read is never written (D29). | Mitigated |
| T13 | D | A repository built to be slow (millions of refs, huge files) stops the window. | `graph.show`, `diff.file-view`, `history.blame` | Virtualized lists, background reads (D5), a file over 50 MB read only when asked. | Mitigated |
| T14 | E | A network call is made without the user or a setting asking for it. | `sync.background-fetch`, `app.update-check`, `forge.avatars`, `ci.status` | Each one has its setting, off or on as Settings shows (R14.9). The background fetch never fetches inside submodules, so a submodule's own settings and hooks never run unasked. | Mitigated |

## What we do about it

Each mitigation above is a code rule of theme 14, an acceptance line of the cards named in its row, or a decision
(D10, D12, D13, D22, D23). A new feature that adds an arrow across a boundary of the picture adds its row here.

## Secrets

| Secret | Kept in | Read by | Never in |
| --- | --- | --- | --- |
| Hosting token | Keychain `forge:<host>`; a token from Git Credential Manager or `gh auth token` in memory only | `account.api-token`, `account.token-for-git` | `config.json`, the Git Console, curl's command line |
| AI API key | Keychain `ai:<provider>`, or the provider's environment variable | `ai.provider` | `config.json`, logs |
| SSH passphrase | Keychain `ssh-passphrase:<fingerprint>` when remembered, else memory | `ssh.passphrase-prompt` | Command lines, logs |
| git credentials | Keychain `git:<url>` (CtrlGit as the last credential helper, R14.3) | `account.credential-prompt`, `account.saved-credentials` | The Git Console |

When the keychain cannot be reached, a secret is kept for the session only and Settings says so.

## Input that is not trusted

- **A repository's content and configuration**: hooks, filters, `.gitmodules` URLs, attributes, symlinks, names of
  refs and files. Trust (T1), argument lists (T2), contained reads (T7).
- **git's output**: parsed from machine-readable formats (`-z`, `--porcelain`), never shown as markup (R9.3).
- **Replies of hosting services and AI providers**: parsed as JSON or text; an AI answer is shown for the user to
  accept, never applied unseen.
- **Files the user opens**: patches, archives, imported settings (`settings.import`).

## What is not defended

- A user, or a program, with the user's rights on the machine: it can read the keychain, `config.json` and the
  repositories as CtrlGit can.
- A repository the user chose to trust (T1): its hooks and filters then run, as they would in a terminal.
- The installed `git`, `ssh`, `git-lfs` and the tools set in Settings: CtrlGit runs what is on the `PATH`.
- What an AI provider or a hosting service does with what the user sent it.

## Did we do a good enough job

Review this page when a feature adds a boundary (a new service, a new kind of file read from a repository, a new
program run), a new secret, or before a release; and when a card's **Differs** touches a row above.
