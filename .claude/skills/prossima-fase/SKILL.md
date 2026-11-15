---
name: prossima-fase
description: Carry on a phased plan of CtrlGit — find the plan in progress (docs/reviews/PIANO_*.md, a review's fix plan, or the plan Matteo pastes) and where it stands, close the phase just finished (verify, plan table, docs, commit when asked), and hand the next phase to a new session with a self-contained brief. Use when Matteo says "continuiamo il piano", "prossima fase", "fase N", "a che fase siamo", "quante ne mancano", "prepara la nuova sessione", or when a phase has just been committed.
---

# Next phase of a plan

CtrlGit's larger work is written as a plan with numbered phases: one phase is one commit on `main` (or on the
plan's branch), and each phase usually runs in a session of its own, started from a brief. This skill keeps that
loop the same every time.

## 1. Find the plan and where it stands

- The plan Matteo names or pastes wins. Otherwise: `grep -l "Stato:" docs/reviews/PIANO_*.md docs/reviews/CODE_REVIEW_*.md`
  and take the one whose status line is not *concluso*; its phase table says what is done.
- Check it against the repository, not only against the table: `git status`, `git log --oneline -15`
  (phase commits name the phase), the branch in use, `git worktree list`.
- Answer "a che fase siamo" with: phases done, the next one (its row of the table), the ones left, and an estimate
  from the time the last phases took (commit timestamps), said as an estimate.

## 2. Close the phase just finished

1. The `verify` skill in full; the skills the plan names for that phase (`feature-completeness`, `git-semantics`,
   `performance` with its numbers, `run-app` for what only the real window shows).
2. In the plan: the phase's row becomes *fatta: <what it does, in a few words>*, and the decisions taken during the
   phase go in its "Decisioni prese per la fase N" section, with the date. Work found and not done goes in the
   plan's open points, or in `docs/ROADMAP.md` when it is outside the plan.
3. `CHANGELOG.md` (`[Unreleased]`) and the user docs for what the user can see.
4. Commit when Matteo asks (`feat: …` / `fix: …`, English, one commit for the phase); push only when he asks.
   When the plan is done, its status line becomes *concluso il <date>*.

## 3. Hand the next phase to a new session

Matteo usually wants each phase in a fresh session ("avviamo in una nuova sessione"). If he says to prepare it but
not start it, propose the session instead of starting it. Commit first: a new session sees only what is committed.

The brief is self-contained, in Italian, and says:

- the repository (`D:\Local_projects\gitardo-app`), the branch and the commit it starts from;
- the plan file and the sections to read first (the phase's row, its decisions, the open points that touch it);
- what the phase builds and what is **not** part of it (the next phases);
- the decisions already taken that it must not reopen, and the questions it must ask Matteo instead of guessing;
- the skills to load for this phase (always `verify`; `add-git-operation`, `add-setting`, `write-tests`,
  `feature-completeness`, `git-semantics`, `performance` as the phase needs);
- what "done" means: tests named, `verify` green with numbers, the plan's row updated, a commit ready (made only
  on Matteo's OK), and what to report back;
- when the phase needs the native Linux suite: push, then a session on `omarchy` (preset `omarchy_headless`).

Context: `fresh` with this brief, not a fork of a long conversation. Model: the default (Opus) for phases that
write code; a phase that only updates documents can run on Sonnet.
