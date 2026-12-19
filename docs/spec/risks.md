# Risks and debt

What is known to be weak and not yet fixed. A risk may go wrong; debt is already wrong and costs on every change. Each
row gathers the cards marked *Differs* in the [catalog](features/README.md), the rules marked *Target* in the
[code rules](code-rules.md), the open questions of the [decisions](decisions.md) and the risks of the
[stored data](data.md). The [roadmap](roadmap.md) says when each is dealt with; remove a row in the commit that fixes
it, and say so in the commit message.

*Source: arc42 §11.* Written 2026-12-11, from the first documentation of the code.

| ID | Kind | What it is | What happens if it bites | How likely | What we do |
| --- | --- | --- | --- | --- | --- |
| RS6 | Debt | **Actions with no palette command** where the `feature-completeness` skill wants one: `commit.reword` of `HEAD`, `hooks.commit-without-hooks`, `remote.rename`, `remote.remove`, `tag.delete`, `tag.push`, `stash.drop` and `stash.branch` of the latest stash, `patch.export` of `HEAD`, `worktree.open`, `worktree.lock`, `submodule.update-from-remote`, `submodule.return-to-parent`, `sync.cancel`, `graph.solo`, `history.file-history`, `history.file-as-committed`, `diff.show` (its modes), `conflict.resolve-with-ai`, `account.saved-credentials`. | Keyboard users cannot reach the action; the palette is not the complete list it promises. | Certain. | M4. |
| RS7 | Debt | **Palette commands offered when they cannot run**, failing with git's error instead of saying why first: stash save while files are in conflict (`stash.save`, `stash.save-staged`), *Write Commit-Graph* in a shallow clone (`large-repo.write-commit-graph`), clearing locally ignored marks with none (`changes.clear-locally-ignored`), *Show the Bisect View* with no bisect (`bisect.view`), the hex toggle over an image (`diff.hex-diff`). Toggles that show no On / Off: `app.toggle-sidebar`, `app.toggle-inspector`, `conflict.rerere-toggle`. | A confusing failure instead of a reason. | Certain. | M5. |
| RS8 | Debt | **A palette command that runs other code than its button**: `app.terminal-drawer`, `repo.reveal-in-file-manager`, `repo.open-in-terminal`, `worktree.prune`. | Different messages and behavior for the same action; fixes made in one place only. | Certain. | M5. |
| RS10 | Debt | **Commands that never reach the Git Console**: `gh`, `glab` and `az` run outside `git/exec.rs` to list and check out pull requests (`pr.list`, `pr.checkout`; Q2). | What CtrlGit ran cannot be seen or reported. | Certain when those CLIs are installed. | M5, or settled by Q2. |
| RS12 | Debt | **Rules not yet true** (*Target* in the code rules): R2.8 (the Outcome shape, D1), R5.2 (SAFETY comments checked), R7.1 for UI text, R10.6 (theme tokens: 15 files use literal colours), R11.1 (a test named after each card). | The documents and the code drift apart; the rules stay wishes. | Certain. | Each kept by the code changed anyway. |
| RS14 | Risk | **Quality scenarios with no test**: QA46 (Cancel leaves `index.lock` on Windows), QA63 (difftool over 834 paths) of the [quality page](quality.md). The defects behind QA8 (a file held open stops the bin halfway), QA17 (the work computer not measured), QA46 and QA63 are items of [`docs/ROADMAP.md`](../ROADMAP.md), which says when they are fixed; this row is only their missing test. | A regression of the product's main promise goes unseen until a user reports it. | Medium. | When their area is touched. |
| RS15 | Risk | **macOS is built, linted and tested on GitHub's runners, never opened** (D19, `platform.md`). | A macOS user meets problems nobody has seen. | Certain for a macOS user. | Not planned before 1.0 (D19). |
