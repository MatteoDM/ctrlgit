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

## Where they went (closing, 2026-11-26)

Phases 1–9 of the fix plan (section 12 of the review) copied the tests of their findings into the
suite, most of them renamed. A name below with no arrow kept its name (find it with
`grep -rn "fn <name>" crates`).

### Taken into the suite

| Exploratory test | In the suite |
| :--- | :--- |
| `core/flows_adv.rs`: the three tests | same names, `crates/ctrlgit-core/tests/inproc_clock_skew.rs` |
| `core/flows_gitsem.rs` `undo_of_a_drop_puts_the_stacked_branches_back_too` | `undo_of_a_drop_puts_a_stacked_branch_back_too` (from `core/flows_hooks.rs`) |
| `core/flows_gitsem.rs` `a_drop_is_refused_before_the_question_while_files_are_in_conflict`, `undo_stash_apply_keeps_the_work_inside_a_submodule_with_submodule_recurse` | same names |
| `core/flows_gitsem.rs` `a_nested_repository_does_not_break_the_export_of_the_working_changes` | `a_nested_repository_is_left_out_of_the_working_tree_patch` |
| `core/flows_gitview.rs` `gitview_put_back_a_file_whose_name_starts_with_a_quote` | `put_back_half_done_puts_back_a_file_whose_name_starts_with_a_quote` |
| `core/flows_gitview.rs` `gitview_a_patch_that_fails_on_one_file_leaves_the_other_untouched` | `a_patch_the_3_way_merge_refuses_on_one_file_applies_nothing_and_says_so` |
| `core/flows_gitview.rs` `gitview_the_3_way_fallback_with_stage_off_stages_and_says_so` | `the_3_way_fallback_with_stage_off_stages_and_says_so` |
| `core/flows_hooks.rs`: the five tests | same names |
| `core/flows_push.rs` `flows_push_an_empty_pick_skipped_is_not_offered_again` | `integrate_and_replace_keeps_a_colleagues_empty_commit` |
| `core/flows_push.rs` `flows_push_a_change_already_made_skipped_is_not_offered_again` | `integrate_and_replace_keeps_a_change_the_amend_already_made` |
| `core/flows_push.rs` `flows_push_a_colleagues_commit_rewritten_by_a_reword_below_it_is_not_dropped` | `a_colleagues_commit_rewritten_by_a_reword_below_it_is_a_rewrite` |
| `core/flows_push.rs` `flows_push_push_submodules_first_checks_the_level_below` (phase 3 of `PIANO_DOPO_REVIEW_2026-11-25.md`) | `push_submodules_first_checks_the_level_below` (`submodule_push.rs`) |
| `core/flows_sec.rs` `flows_sec_nested_repository_filter_runs_without_trust` | `a_nested_repository_runs_none_of_its_commands_until_trusted` |
| `core/flows_sec.rs` `flows_sec_delete_submodule_clone_stays_inside_git_modules` | `deleting_a_submodules_clone_never_deletes_outside_its_modules_folder` |
| `core/flows_sec.rs` `flows_sec_markdown_image_symlink_to_device_is_refused` (and its child `flows_sec_inner_read_image_symlink`) | `a_markdown_image_symlinked_to_a_device_is_refused` (`contained_reads.rs`) |
| `core/flows_submod.rs`: six of the eight | same names (`submodule_management.rs`) |
| `core/flows_submod.rs` `discarding_an_untracked_folder_with_a_repository_deeper_inside_says_what_stayed` | same name, `discard_nested_repositories.rs` (post-review plan, phase 4) |
| `core/flows_submod.rs` `a_submodule_hiding_untracked_files_hides_them_in_its_nested_submodules_too` | same name (`submodule_management.rs`, after-review plan, phase 5) |
| `e2e/flows_adv.rs`: the four that failed | same names |
| `e2e/flows_flowa.rs` `flowa_dismissing_…`, `flowa_a_commit_cancelled_…`, `flowa_a_commit_refused_while_another_repository_…`, `flowa_each_repository_keeps_its_note_above_the_graph` | `e2e_` instead of `flowa_` |
| `e2e/flows_flowa.rs` `flowa_a_drop_stopped_by_a_hook_is_still_said_after_another_repository` | covered by `e2e_the_hook_stop_survives_a_tab_switch` (same point, M4) |
| `e2e/flows_flowb.rs` `flowb_a_force_push_from_push_rejected_after_a_checkout_pushes_the_branch_it_names` | `e2e_a_force_push_or_pull_asked_for_a_branch_never_acts_on_one_checked_out_since` |
| `e2e/flows_flowb.rs` `flowb_a_forks_push_remote_is_the_one_named_and_replaced` | `e2e_a_forks_force_push_confirmation_names_the_fork_it_replaces` |
| `e2e/flows_flowc.rs` `e2e_flowc_discard_submodule_does_only_what_its_dialog_said` | `e2e_discard_submodule_does_only_what_its_dialog_said` |
| `e2e/flows_flowc.rs` `e2e_flowc_the_panel_above_a_moved_submodules_diff_has_working_buttons` | `e2e_the_panel_above_a_moved_submodules_diff_survives_a_file_view_left_on` |
| `e2e/flows_flowc.rs` `e2e_flowc_discard_hunk_of_a_moved_submodule_is_not_said_done` | `e2e_a_moved_submodules_diff_has_no_hunk_buttons` |
| `e2e/flows_flowc.rs` B19, B20, B21 (recorded by tests that passed) | `e2e_discard_all_unstaged_counts_no_submodule_as_a_file`, `e2e_discard_on_a_moved_submodule_with_work_inside_opens_its_discard`, `e2e_a_nested_repository_with_no_commit_is_offered_nothing_git_refuses` |
| `e2e/flows_flowd.rs`: the seven that failed (`fd_…`) | same names |
| `e2e/flows_flowe.rs` `flowe_alt_left_…` (2), `flowe_next_file_…`, `flowe_the_mouse_back_…`, `flowe_one_mouse_back_…` | `e2e_` instead of `flowe_` |
| `e2e/flows_flowe.rs` `flowe_an_image_symlinked_outside_the_repository_is_not_read`, `e2e/flows_markdown.rs` `flows_markdown_a_symlinked_image_out_of_the_repository_is_not_read` | `e2e_an_image_symlinked_out_of_the_repository_is_not_read` |
| `e2e/flows_flowe.rs` `flowe_the_eye_of_a_deleted_markdown_files_diff` | `e2e_the_eye_of_a_deleted_markdown_files_diff_shows_the_version_deleted` |
| `e2e/flows_gitsem.rs`, `e2e/flows_hooks.rs`, `e2e/flows_sec.rs` | `e2e_` and the name without its file's prefix |
| `e2e/flows_gitview.rs` `gitview_put_back_after_a_cancelled_autostash_checkout_is_as_it_was` | `e2e_put_back_after_a_cancelled_autostash_checkout_brings_the_users_changes_back` |
| `e2e/flows_gitview.rs` `gitview_finish_after_a_cancelled_autostash_checkout_brings_the_users_changes` | `e2e_finish_after_a_cancelled_autostash_checkout_brings_the_users_changes` |
| `e2e/flows_markdown.rs`: `one_mouse_back_click…`, `unclosed_html_links…`, `tags_past_the_cap…`, `an_svg_declaring_a_huge_height…`, `a_huge_alt_text…` | `e2e_one_mouse_back_click_goes_back_one_link`, `unclosed_html_links_do_not_make_reading_quadratic`, `html_tags_past_the_cap_do_not_style_the_rest_of_the_document` (`markdown_limits.rs`), `e2e_an_svg_declaring_a_huge_height_keeps_the_view_finite`, `e2e_a_huge_alt_text_is_cut_like_a_block` |
| `e2e/flows_markdown.rs` `flows_markdown_alt_left_after_a_link_goes_back_to_the_diff` | `e2e_alt_left_after_a_link_goes_back_to_the_working_trees_diff` |
| `e2e/flows_shell.rs` `flows_shell_hidden_tabs_menu_stays_open_when_the_bar_is_laid_out_again` | same name |
| `e2e/flows_shell.rs` `flows_shell_create_pull_request_window_closes_when_pull_requests_are_turned_off` | `e2e_create_pull_request_window_closes_when_pull_requests_are_turned_off` (`pull_request_window.rs`, fix plan after the review, phase 6) |

### Still failing, for points left open (in `docs/ROADMAP.md`)

None since the after-review plan (phases 3–6, 26/11/2026) copied the last four into the suite.

### Left here

The other tests passed on `78a153f`: they recorded behaviours that held (section 5 of the review,
"Tenuti, provati") and stay here as a record, not copied — the CRLF *Put Back* and patch cases of
`core/flows_gitview.rs`, the rest of `e2e/flows_flowa.rs` … `flows_flowe.rs` (notes and their buttons,
*Replace the Remote Branch* closed and reopened, *Integrate and Replace* with a conflict, the startup
animation skipped, the lanes scrolled sideways, every page of Settings at 800×600, …),
`e2e/flows_adv.rs` `adv_ctrl_z_under_the_drop_question_undoes_nothing`,
`e2e/flows_markdown.rs` `flows_markdown_an_svg_of_nested_use_is_bounded`, and the two other tests of
`e2e/flows_shell.rs`.
