# Exploratory tests of the review of 2026-11-25

Written by the reviewers of `docs/reviews/CODE_REVIEW_2026-11-25.md` against `78a153f`. They are not
compiled from here. Each test that fails on `78a153f` is a finding of the review (section 7 lists
them); each fix phase copies the tests of its findings into the real suite as regression tests.

- `core/flows_<x>.rs`: integration tests of `ctrlgit-core`. Copy one into `crates/ctrlgit-core/tests/`
  (it uses `tests/common`); repositories go under `$CTRLGIT_REVIEW_SCRATCH`, else the system's temporary
  folder.
- `e2e/flows_<x>.rs`: headless end-to-end tests of the whole app (`app::e2e_tests`, `Driver`,
  `run_isolated!`). Move the tests into the e2e file of their area (`crates/ctrlgit-ui/src/app/e2e_tests/`).
  During the review they were declared `#[cfg(flows_<x>)] mod flows_<x>;` and built with
  `cargo rustc -p ctrlgit-ui --lib --profile test -- --cfg flows_<x> --check-cfg 'cfg(flows_<x>)'`.
