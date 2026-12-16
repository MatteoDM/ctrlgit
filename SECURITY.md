# Security policy

CtrlGit runs on your machine with your rights, opens repositories cloned from anyone, runs `git`, `ssh` and `git-lfs`
on them, and keeps your hosting tokens and AI keys in the system keychain. A flaw in any of that can harm the people
who use it, so please report one privately.

## Supported versions

CtrlGit is maintained by one person and released often. Security fixes go into the next release; older versions get
none, so the fix for a flaw is to update.

| Version | Gets security fixes |
| --- | --- |
| The latest release | yes |
| Any older release | no |

## Reporting a vulnerability

Use GitHub's private vulnerability reporting: on this repository, **Security → Report a vulnerability**. The report is
seen only by the maintainer until a fix is published.

Never open a public issue, discussion or pull request for a vulnerability before it is fixed.

Say what you can of:

- what an attacker gets, and what they need first (a repository you clone, a server you connect to, access to your
  machine);
- the steps, or a repository or file that shows it;
- the CtrlGit version (under the list of categories in *Settings*, `Ctrl + ,`: *CtrlGit vX.Y.Z*), the system, and
  the git version.

What CtrlGit defends against, and what it leaves to git, the system or the user, is written in
[docs/spec/security.md](docs/spec/security.md): a report about something it says is not defended is still welcome,
and may change that page.

## What happens next

- You usually hear back within a week, with whether the report is taken as a vulnerability.
- A fix is released as a new version; its `CHANGELOG.md` entry and the GitHub security advisory say what was fixed,
  and credit you by the name you choose (or not at all, if you prefer).
- You are told before the advisory is published.
