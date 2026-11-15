---
name: revisione-completa
description: A full review of CtrlGit with all the project's checks at once — correctness review by areas, git semantics, feature completeness, performance with benchmarks, the full test suite on Windows and native Linux, the real window, the docs — written up in docs/reviews/ as findings and a plan of fix phases. Use when Matteo types /revisione-completa, or asks for "una review completa", "un controllo doppio di tutta l'app", "il giro di tutte le nostre skill", "regression testing con le skill solite".
disable-model-invocation: true
---

# Full review

The same review every time, so that two reviews can be compared. Earlier ones: `docs/reviews/CODE_REVIEW_2026-11.md`,
`CODE_REVIEW_2026-11-12.md`, `REVIEW_COMPLETA.md`, `UX_REVIEW_2026-11-14.md`: reuse their method, severities and
verification states.

## 0. Scope and cost, before anything runs

- Ask, if not said: the whole app, or what changed since a tag or a commit (`git diff --stat <ref>..HEAD`).
- Say the cost before launching subagents: a whole-app review by areas is several subagents and a few million
  tokens; a review of a branch is one or two. Opus at high effort for the correctness review; Fable 5.2 only when
  Matteo asks for it (it was used for the UX review); Sonnet for the docs pass.
- Write the review file first, in Italian: `docs/reviews/CODE_REVIEW_<date>.md` with the commit, the scope, why now,
  and the method below.

## 1. Baseline

- The `verify` skill in full, with the numbers (tests passed, ignored), clippy for the macOS target too.
- Commit and push the starting point, then the native Linux suite on `omarchy` in its own session (preset
  `omarchy_headless`); Docker `rust:1-trixie` only as the fallback.

## 2. The checks

| Check | How | Finds |
| --- | --- | --- |
| Correctness | `/code-review` at high effort on a branch; for the whole app, subagents by area (core git ops, gix reads, conflicts and rebase, accounts/SSH/credentials, UI views, settings and config), each with the brief to report only verified findings with file, line and a failing scenario | bugs, data loss, crashes |
| Git semantics | the `git-semantics` skill on every action that runs git or rewrites history, in scope | behaviour unlike git and the professional GUIs |
| Feature completeness | the `feature-completeness` skill and its enforcing tests | features missing from the palette, setup outside the app, prerequisites said too late |
| Performance | the `performance` skill: the benchmarks (`scripts/bench_repos.py` and the `bench_*` tests in release mode), compared with the numbers of the previous review or release | slower paths, memory kept, git calls per frame |
| Real window | the `run-app` skill with `CTRLGIT_CONFIG_DIR` set, for what the headless tests cannot show | layout, focus, dialogs |
| Docs | `README.md`, `docs/USER_GUIDE.md`, `docs/ARCHITECTURE.md`, `CHANGELOG.md` against the code (shortcuts, settings keys, menus) | stale docs |
| Security (when accounts, tokens or SSH changed) | `/security-review` on the diff | secrets in logs or config, injection in git arguments |

Every finding is checked against the code before it is written down: a finding a subagent reports and no one
verified is marked so.

## 3. The write-up

- Findings by severity (as in the earlier reviews), each with file and line, what goes wrong, and how it was
  verified.
- A fix plan in phases (one commit each), as a table with a *Stato* column, like `PIANO_CLONE_SSH_INIT.md`, so that
  the `prossima-fase` skill can take it from there.
- What could not be checked (macOS at run time, the corporate antivirus machine, real accounts).
- Ask Matteo which phases to do; fix nothing before his answer. Work outside the review goes to `docs/ROADMAP.md`.
