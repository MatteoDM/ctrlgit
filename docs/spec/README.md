# The specification of CtrlGit

CtrlGit is a desktop git client in Rust for people who use git every day on very large repositories, on Windows,
Linux and macOS. These documents describe what it does, feature by feature, and how its code is shaped, for whoever
changes it, person or agent, and for whoever reviews the change. The user's documentation stays in the
[README](../../README.md) and the [user guide](../USER_GUIDE.md); the product's plans, in Italian, in
[ROADMAP.md](../ROADMAP.md).

**State**: written on 2026-12-11 from the code of 0.31, as it is; the cards that differ, the rules marked *Target* and
the risks checked again against the code of 2026-12-13 (phase 6 of the 0.32 plan,
[`PASSATA_SPECIFICA_0.32.md`](../reviews/PASSATA_SPECIFICA_0.32.md), in Italian). 331 cards described 331 features, and 89
of them said where the code breaks a promise (*Differs*). After the pass over the documents for the user of
2026-12-16 (rule R2.9), 335 cards describe 335 features and 66 of them differ; the [roadmap](roadmap.md) takes those
in milestones M1 to M6. Milestone [M0](roadmap.md#m0--the-workshop) is done.

## The documents, in the order to read them

| Document | Says |
| --- | --- |
| [product.md](product.md) | The product as the user meets it: who it is for, the parts of the window, where the settings live, the promises every change keeps. |
| [glossary.md](glossary.md) | Each word of the product with one meaning, what it is not, the words to avoid, its name in the code. |
| [feature-contract.md](feature-contract.md) | The kinds of feature, how a feature is shaped today and the target shape, the identifiers and the 35 areas, the template of a card. |
| [features/](features/README.md) | The catalog: one card per feature, by area, with its index, status and milestone. |
| [features/settings.md](features/settings.md) | The Settings page and every setting: default, section, the cards it changes. |
| [ARCHITECTURE.md](../ARCHITECTURE.md) | The crates and modules, who may use whom, from an action to its effect, threads, state, cancellation, where things are, the context and containers diagrams. |
| [code-rules.md](code-rules.md) | The numbered rules of the code, each with its source and whether a tool enforces it. |
| [platform.md](platform.md) | What is asked of Windows, Linux and macOS, and how. |
| [testing.md](testing.md) | The kinds of tests, throwaway repositories, what a change runs before it is committed, what no test reaches. |
| [decisions.md](decisions.md) | The decisions (D1–D27), reconstructed from the history, and the open questions (Q1–Q10). |
| [security.md](security.md) | The threat model: boundaries, threats, mitigations, secrets, what is not defended. |
| [data.md](data.md) | What CtrlGit keeps between runs, where, in which format, and what happens to a damaged or newer file. |
| [quality.md](quality.md) | The qualities that matter most and their scenarios (QA1–QA66), each with its test or "no test". |
| [risks.md](risks.md) | What is known to be weak: the cards that differ, the rules not yet true, the data and security risks. |
| [roadmap.md](roadmap.md) | The milestones that close the gaps, each card in exactly one. |

What to read first: product, glossary, the feature contract, then the cards of the area you change.

Left out: no clean room (this is not a rewrite), no proposals folder yet (a change too big for one card is discussed in
`docs/reviews/` as today). The repository's [`SECURITY.md`](../../SECURITY.md) says how to report a vulnerability
(GitHub's private vulnerability reporting) and points to [security.md](security.md).

## Keeping it true

- A change the user can see updates its card in the same commit (rule R2.7); [AGENTS.md](../../AGENTS.md) says so to
  every agent.
- The documents for the user (`README.md`, the user guide, the release notes) are derived from the specification
  (rule R2.9): they promise only what a card or [quality.md](quality.md) says, and a number of a quality cites its
  measured QA row. `user_docs.py` checks the numbers, the `config.json` example, the shortcuts and the palette titles
  they write.
- `docs/spec/check.sh` checks the catalog against itself and the code: card format, identifiers, links, the words the
  glossary avoids, every palette command on one card, every setting on the settings page, every card that differs
  planned once in the roadmap, and the documents for the user against the cards, `quality.md` and the code
  (`user_docs.py`). It rewrites the catalog's index. The `verify` skill runs it before every commit;
  `docs/spec/check.sh --tests` also lists the cards with no test named after them.
- `catalog.py` is the checker of the project-spec skill, copied here so that anyone can run it (Python 3, standard
  library only). The skill itself, which says how these documents are written and kept, is in
  `.claude/skills/project-spec/`; its `scripts/catalog.py` and this copy stay the same file.

## Build

The documents need nothing to build. The product: [DEVELOPMENT.md](../DEVELOPMENT.md).
