# Exploratory tests of the review of 2026-12-01

Written by the reviewers of `docs/reviews/CODE_REVIEW_2026-12-01.md` against `185446d`. They are not
compiled from here. Each fix phase copies the tests of its findings into the real suite and turns them
into regression tests.

Two kinds of test, said by their names:

- `finding_*` (core) and `f*` (trust) assert the defect as it is on `185446d`: they **pass while the
  defect is there**. A fix phase inverts their assertions.
- `held_*` assert what held. The e2e tests (`flows1201_*`) assert the right behaviour: the four that
  fail on `185446d` are findings.

How to run them:

- `core/flows_<x>.rs`: copy to `crates/ctrlgit-core/tests/flows_<x>.rs`, run with
  `cargo test -p ctrlgit-core --test flows_<x> -- --test-threads=1`. For `flows_trust1201.rs` also set
  `TMPDIR` to a scratch folder, `GIT_CONFIG_GLOBAL` to an empty file and `GIT_CONFIG_NOSYSTEM=1`; its
  `f5b` is `#[ignore]` and meant to run under `prlimit --as=...`.
- `e2e/flows_<x>.rs`: copy to `crates/ctrlgit-ui/src/app/e2e_tests/flows_<x>.rs`, declare it in
  `e2e_tests/mod.rs` as `#[cfg(flows_<x>)] mod flows_<x>;` and build only the UI test binary with
  `cargo rustc -p ctrlgit-ui --lib --profile test --locked -- --cfg flows_<x> --check-cfg 'cfg(flows_<x>)'`.

| File | Reviewer | Tests | Findings |
| :--- | :--- | :--- | :--- |
| `core/flows_trust1201.rs` | trust and security | 8 + 1 ignored | C1 (`f1`, `f1b`, `f1c`), C2 (`f2`, `f2b`), A1 (`f3`), M2 (`f4`), M3 (`f5`, `f5b`) |
| `core/flows_guard1201.rs` | guard and discards | 7 | C3 (two `finding_*`), M1, B1; three `held_*` |
| `core/flows_adv1201.rs` | adversarial pass | 11 | C4 (three `finding_*`), M5, B3, B2; five `held_*` |
| `e2e/flows_discard1201.rs` | user flows | 14 | 4 failing: C3 (bin off, bin on), A2, M4; 10 held |
