# Exploratory tests of the review of 2026-12-01b

Written by the reviewers of `docs/reviews/CODE_REVIEW_2026-12-01b.md` against `8a5766c`. They are not
compiled from here. Each fix phase copies the tests of its findings into the real suite and turns them
into regression tests.

Kinds of test, said by their names:

- `finding_*` and `roadmap_*` assert the defect as it is on `8a5766c`: they **pass while the defect is
  there**. A fix phase inverts their assertions.
- `held_*` and `probe_*` assert or record behaviour that is correct; they can join the suite as they are.

| File | Reviewer | Findings |
| :--- | :--- | :--- |
| `core/flows_r1201b_trust.rs` | area 1 (trust and opening) | C1, A1, roadmap shapes |
| `core/flows_r1201b_guard.rs` | area 2 (guard, submodules, in-process list) | C2, M1, B1, roadmap items |
| `core/flows_r1201b_adv.rs` | adversarial pass | A2 |
| `e2e/flows_r1201b_trust.rs` | area 1 | C1 in the window, roadmap items of the opening |
| `e2e/flows_r1201b_open.rs` | user flows A (opening) | M3, M5, B4, B5, B7, and the roadmap's broken `.git` |
| `e2e/flows_r1201b_ui.rs` | user flows B (panels and dialogs) | C2 in the window |

To run one again: copy a core file to `crates/ctrlgit-core/tests/` and run
`cargo test -p ctrlgit-core --locked --test <name>`; copy an e2e file to
`crates/ctrlgit-ui/src/app/e2e_tests/`, declare it in `e2e_tests/mod.rs` as
`#[cfg(<name>)] mod <name>;` and build with `--cfg <name>` as the `revisione-completa` skill says.
