# Exploratory tests of the review of 2026-11-26

Written by the reviewers of `docs/reviews/CODE_REVIEW_2026-11-26.md` against `7c1bde4`. They are not
compiled from here. Each test that fails on `7c1bde4` is a finding of the review (its section 2 names the
test of each point); the others say what held. Each fix phase copies the tests of its findings into the
real suite as regression tests.

- `core/flows_<x>.rs`: copy to `crates/ctrlgit-core/tests/flows_<x>.rs`, run with
  `cargo test -p ctrlgit-core --test flows_<x>`. Two tests of `flows_area3.rs` are `#[ignore]` and need
  `CTRLGIT_TEST_GIT=<git 2.54>` and `--ignored --test-threads=1`.
- `e2e/flows_<x>.rs`: copy to `crates/ctrlgit-ui/src/app/e2e_tests/flows_<x>.rs`, declare it in
  `e2e_tests/mod.rs` as `#[cfg(flows_<x>)] mod flows_<x>;` and build only the UI test binary with
  `cargo rustc -p ctrlgit-ui --lib --profile test --locked -- --cfg flows_<x> --check-cfg 'cfg(flows_<x>)'`.

| File | Reviewer | Tests | Failing on `7c1bde4` |
| :--- | :--- | :--- | :--- |
| `core/flows_sec.rs` | security | 3 | 3 (C1, C2, C3) |
| `core/flows_area1.rs` | discard and stage | 17 | 10 (C4, M1, B1–B4, four roadmap entries) |
| `core/flows_area2.rs` | submodules and push | 5 | 4 (A1, A2, B9, B10) |
| `core/flows_area3.rs` | stash, hooks, half-done | 6 | 3, and 2 with Git 2.54 (M2, M3, M4, B12) |
| `core/flows_area4.rs` | conflicts, links, reads | 2 | 1 (M5) |
| `core/flows_gitsem.rs` | git semantics | 4 | 4 (C5, C6, B5, B6) |
| `e2e/flows_area4.rs` | conflicts, links, reads | 3 | 3 (B13, B14) |
| `e2e/flows_flowa.rs` | user flows A | 17 | 9 (M8, M9, M10, B19–B24) |
| `e2e/flows_flowb.rs` | user flows B | 15 | 5 (M6, M7, B17, B18, one roadmap entry) |
| `e2e/flows_adv.rs` | adversarial pass | 3 | 3 (A3, M11) |
| `core/flows_crmerge.rs` | counter-review of the wave 1 merge (27/11) | 8 | 4 on the merged `main` (U1, U2, U3; U4 is read in the UI code) |
| `core/flows_gateguard.rs` | release check of the guard module (27/11) | 17 | 15 on `97d3a49` (R1–R9; run with `GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null` and `--test-threads=1`) |
| `e2e/flows_gatedialog.rs` | release check of the dialog model (27/11) | 5 | 5 on `97d3a49` (R11–R14) |

The fix phases (27/11/2026) copied each finding's test into the real suite as its regression test, under the
names of the review (for example `sec_a_push_url_with_a_leading_space_runs_a_command_when_a_refused_push_is_explained`
in `tests/test_push_ops.rs`); these files stay as the record of what failed on `7c1bde4`.
