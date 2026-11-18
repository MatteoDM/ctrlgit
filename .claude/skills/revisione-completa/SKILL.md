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
- **What earlier reviews left open.** Read the previous review's plan and its Windows section: every point that is
  not "fatta" (deferred, "Non provato", "Parziale") must be in `docs/ROADMAP.md` or in an open plan; add what is
  missing (on 2026-11-18 five Windows checks of the third review were found only in its section 13). Then read the
  roadmap entries that name a review: close the ones fixed since, and give the ones in this review's scope to the
  reviewers of that area, so they are checked again on the new code.

## 1. Baseline

- The `verify` skill in full, with the numbers (tests passed, ignored), clippy for the macOS target too.
- Commit and push the starting point, then the native Linux suite on `omarchy` in its own session (preset
  `omarchy_headless`); Docker `rust:1-trixie` only as the fallback.

## 2. The checks

| Check | How | Finds |
| --- | --- | --- |
| Correctness | `/code-review` at high effort on a branch; for the whole app, subagents by area (core git ops, gix reads, conflicts and rebase, accounts/SSH/credentials, UI views, settings and config), each with the brief to report only verified findings with file, line and a failing scenario | bugs, data loss, crashes |
| User flows | one subagent per new or changed window, dialog or panel in scope, which *uses* it instead of reading it: a headless e2e test driving the whole app (`write-tests` skill), or the real window on Xvfb with a screenshot after each step (`run-app` skill). Open it, change every control (each combo, checkbox, field, list row, button), make it fail (no network, a refused push, a wrong input), cancel while it runs, close it, reopen it, switch repository and come back. After each step: the window still shows all its widgets, at the size it had; what it says matches what happened | a window that breaks or empties after a click, state lost on close or reopen, a step that leaves it stuck |
| Git semantics | the `git-semantics` skill on every action that runs git or rewrites history, in scope | behaviour unlike git and the professional GUIs |
| Feature completeness | the `feature-completeness` skill and its enforcing tests | features missing from the palette, setup outside the app, prerequisites said too late |
| Performance | the `performance` skill: the benchmarks (`scripts/bench_repos.py` and the `bench_*` tests in release mode), compared with the numbers of the previous review or release | slower paths, memory kept, git calls per frame |
| Real window | the `run-app` skill with `CTRLGIT_CONFIG_DIR` set, for what the headless tests cannot show | layout, focus, dialogs |
| Adversarial pass | last, after every other check: one subagent on a different model (Fable) gets the full list of findings and must find only what is missing from it, by reading the dependencies' source and writing e2e tests; aimed at egui semantics, state across time (late answers, reopened windows, tabs), interactions between features, keyboard. Trialled on 2026-11-16: 3 new reproduced findings after fourteen reviewers | what every other check missed |
| Docs | `README.md`, `docs/USER_GUIDE.md`, `docs/ARCHITECTURE.md`, `CHANGELOG.md` against the code (shortcuts, settings keys, menus) | stale docs |
| Security (when accounts, tokens or SSH changed) | `/security-review` on the diff | secrets in logs or config, injection in git arguments |

Every finding is checked against the code before it is written down: a finding a subagent reports and no one
verified is marked so.

Rules for every reviewer's brief:

- **Finish the baseline before launching the reviewers**, then let them run cargo (each with its own
  `CARGO_TARGET_DIR` in the scratchpad) to reproduce with a test: a reviewer that may only read code misses whatever
  the code does not say.
- **Read the library, not the name.** When what a call into egui, eframe, gix or another dependency does decides the
  outcome (what `ui.close()` closes, what a `Popup` does with a click, what gix leaves out of a status), read its
  source in `~/.cargo/registry/src/` at the version in `Cargo.lock`; never assume from the method's name.
- **The escaped bugs below are a checklist**: each reviewer gets the classes of its area.
- **Exploratory tests go in files of their own** (`e2e_tests/flows_<x>.rs`, declared `#[cfg(flows_<x>)] mod
  flows_<x>;` and built with `RUSTFLAGS="--cfg flows_<x>"` and their own `CARGO_TARGET_DIR`), so parallel reviewers
  never break each other's build. At the end they move to `docs/reviews/<review>_tests/` and the `mod` lines go:
  each fix phase takes the test of its finding as its regression test.

## Escaped bugs

Bugs Matteo found after a review had looked at the same code, with the class to look for next time. Add one line each
time it happens, with the review that missed it.

| Found | Missed by | Bug | Class to look for |
| --- | --- | --- | --- |
| 2026-11-16 | `CODE_REVIEW_2026-11-16.md` | Create Pull Request: choosing another *Into* branch left only the title bar and the X, until a restart | a call whose effect depends on where it runs in the UI tree: `ui.close()` outside the popup's closure closes the window's body (egui 0.37). Since then `Ui::close` is disallowed in `clippy.toml`; check the same for any egui call that acts on "the nearest parent" |
| 2026-11-18 | `CODE_REVIEW_2026-11-18.md` | File History: *Show History of Selected Lines* in the menu of a commit's diff does nothing, and the palette says "Select lines" with lines selected (M38) | an entry a shared view offers everywhere (`render_diff_viewer` puts *Show History of Selected Lines* in every diff) and a caller that drops the action the view returns, or a target function that refuses the view it is called from: for each menu entry of a shared widget, check every place that draws it handles its action, and click it there |

## 3. The write-up

- Findings by severity (as in the earlier reviews), each with file and line, what goes wrong, and how it was
  verified.
- A fix plan in phases (one commit each), as a table with a *Stato* column, like `PIANO_CLONE_SSH_INIT.md`, so that
  the `prossima-fase` skill can take it from there. Its last phase is always the **closing**: every point not done,
  deferred or not tried goes to the right section of `docs/ROADMAP.md` (or to the open plan for that area) with
  the review's reference, and the review's row in `docs/reviews/README.md` says what moved and that it is closed.
- What could not be checked (macOS at run time, the corporate antivirus machine, real accounts).
- Ask Matteo which phases to do; fix nothing before his answer. Work outside the review goes to `docs/ROADMAP.md`.
