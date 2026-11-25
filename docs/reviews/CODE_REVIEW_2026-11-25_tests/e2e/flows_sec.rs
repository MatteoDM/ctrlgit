//! Exploratory tests of the review of 2026-11-25 (reviewer `sec`).

#[allow(unused_imports)]
use super::*;

/// A repository that runs nothing (it opens without *Trust This Repository?*) holding a nested
/// repository, as an archive or a copied folder brings one, whose own settings run a command on
/// `git status` (a clean filter, on a file whose stat no longer matches the index). Clicking its
/// row reads its panel (`read_nested_repository`, its status included): the command runs, with
/// no question asked. The trust check never looks at nested repositories.
#[cfg(unix)]
#[test]
fn flows_sec_selecting_a_nested_repository_runs_none_of_its_commands() {
    run_isolated!(
        "flows_sec_selecting_a_nested_repository_runs_none_of_its_commands",
        |area| {
            let repo = fixture_repo(area);
            let nested = repo.join("nested");
            fs::create_dir_all(&nested).unwrap();
            git(&nested, &["init", "-q", "-b", "main"]);
            git(&nested, &["config", "user.name", "Nested"]);
            git(&nested, &["config", "user.email", "nested@example.invalid"]);
            fs::write(nested.join("a.txt"), "a\n").unwrap();
            git(&nested, &["add", "a.txt"]);
            git(&nested, &["commit", "-qm", "a"]);
            let marker = area.join("PWNED_BY_NESTED");
            fs::write(nested.join(".gitattributes"), "a.txt filter=evil\n").unwrap();
            git(
                &nested,
                &[
                    "config",
                    "filter.evil.clean",
                    &format!("touch '{}'; cat", marker.display()),
                ],
            );
            std::thread::sleep(std::time::Duration::from_millis(1100));
            fs::write(nested.join("a.txt"), "a\n").unwrap();

            let mut d = Driver::open(&repo);
            d.run_until("nested/ marked", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.is_nested_repository("nested/"))
            });
            assert!(!marker.exists(), "ran on open");
            d.click_label("Changes");
            d.settle();
            d.click_label("nested");
            d.run_until("the repository read", |app| app.reads_pending == 0);
            d.settle();
            assert!(
                !marker.exists(),
                "selecting the nested repository ran its filter: {:?}",
                d.visible_labels()
            );
        }
    );
}
