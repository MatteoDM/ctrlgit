//! Review 2026-11-18, M38 (reported by Matteo after the review): *Show History of Selected
//! Lines* in the diff of a file's History. Fails on purpose until phase 7 fixes it; to run it,
//! put it back in `crates/ctrlgit-ui/src/app/e2e_tests/` with a `mod` line and its `cfg`.

use super::*;

/// *Show History of Selected Lines* in the menu of the diff a file's History shows: the history of
/// those lines, as from any other diff. Today the entry is offered and its click does nothing.
#[test]
fn e2e_the_history_of_lines_selected_in_a_file_history_s_diff() {
    run_isolated!(
        "e2e_the_history_of_lines_selected_in_a_file_history_s_diff",
        |area| {
            use crate::inspector::code_view::{TextPos, TextSelection};
            let repo = fixture_repo(area);
            fs::write(repo.join("a.txt"), "one\nTWO\nthree\n").expect("write a.txt");
            git(&repo, &["add", "a.txt"]);
            git(&repo, &["commit", "-qm", "change two"]);
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            let mut d = Driver::open(&repo);
            open_diff_in_commit(&mut d, &head, "a.txt");
            d.run_until("the diff's text", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|t| t.contains("+TWO"))
            });
            d.click_label("File History");
            d.run_until("the history and its first diff", |app| {
                app.file_history.as_ref().is_some_and(|h| {
                    matches!(&h.entries, Some(Ok(_)))
                        && h.diff
                            .as_ref()
                            .is_some_and(|(_, d)| d.as_deref().is_ok_and(|d| d.contains("+TWO")))
                })
            });
            d.settle();
            // Line 2 of the commit's file, in the History's own diff.
            d.app
                .file_history
                .as_mut()
                .unwrap()
                .diff_selection
                .view
                .selection = Some(TextSelection {
                side: 0,
                anchor: TextPos::new(1, 0),
                caret: TextPos::new(2, 3),
            });
            d.settle();
            d.context_click_label("TWO");
            assert!(
                d.has("Show History of Selected Lines"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Show History of Selected Lines");
            for _ in 0..20 {
                d.settle();
            }
            let lines = d.app.file_history.as_ref().and_then(|h| h.lines);
            assert_eq!(
                lines,
                Some((2, 2)),
                "the entry did nothing; status: {}",
                status_text(&d.app)
            );
        }
    );
}
