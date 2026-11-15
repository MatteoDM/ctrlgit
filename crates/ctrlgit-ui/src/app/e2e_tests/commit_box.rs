//! The commit box's message: the commit template.

use super::*;

/// A repository whose `commit.template` is `.gitmessage`, with comment lines git drops, and a
/// `commit-msg` hook that refuses commits while `.git/block` exists.
fn template_repo(area: &Path) -> PathBuf {
    let repo = fixture_repo(area);
    fs::write(
        repo.join(".git/gitmessage"),
        "# Name the ticket first\nPROJ-: \n\nWhy:\n# git drops these lines\n",
    )
    .expect("write the template");
    git(&repo, &["config", "commit.template", ".git/gitmessage"]);
    let hook = repo.join(".git/hooks/commit-msg");
    fs::write(
        &hook,
        "#!/bin/sh\nif [ -f .git/block ]; then echo 'blocked by the hook' >&2; exit 1; fi\n",
    )
    .expect("write hook");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).expect("make executable");
    }
    repo
}

fn message(app: &CtrlGitApp) -> (String, String) {
    (
        app.inspector_state.commit_message.clone(),
        app.inspector_state.commit_description.clone(),
    )
}

fn holds_template(app: &CtrlGitApp) -> bool {
    message(app) == ("PROJ-:".to_string(), "Why:".to_string())
}

/// As `git commit` starts its editor from `commit.template`: the box starts from it (without
/// its comment lines), can't commit it unedited, starts from it again after each commit, and a
/// refused commit puts back what was typed, not the template.
#[test]
fn e2e_the_commit_box_starts_from_the_commit_template() {
    run_isolated!(
        "e2e_the_commit_box_starts_from_the_commit_template",
        |area| {
            let repo = template_repo(area);
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]);
            let mut d = Driver::open_trusted(&repo);
            d.click_label("Changes");
            d.run_until("the template in the box", holds_template);
            d.click_label("Stage all");
            d.run_until("the change to be staged", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| !r.working.staged.is_empty())
            });
            // Unedited, git refuses it ("you did not edit the message"): the button says so.
            assert!(
                d.has("Edit the template to commit"),
                "{:?}",
                d.visible_labels()
            );

            // Amend starts from the last commit's message, and gives the template back.
            d.click_label("Amend");
            d.run_until("the last commit's message", |app| {
                app.inspector_state.commit_message == "second"
            });
            d.click_label("Amend");
            d.settle();
            assert!(holds_template(&d.app), "{:?}", message(&d.app));

            // A refused commit puts back what was typed, not the template after it.
            fs::write(repo.join(".git/block"), "").expect("block commits");
            d.app.inspector_state.commit_message = "PROJ-7: fix the parser".into();
            d.settle();
            d.click_label("Commit changes to 1 file");
            d.run_until("the commit to be refused", |app| {
                app.local_jobs_pending == 0 && app.inspector_state.commit_error.is_some()
            });
            d.settle();
            assert_eq!(
                message(&d.app),
                ("PROJ-7: fix the parser".to_string(), "Why:".to_string())
            );
            assert_eq!(git_stdout(&repo, &["rev-parse", "HEAD"]), head);

            // Committed: as typed, and the next message starts from the template again.
            fs::remove_file(repo.join(".git/block")).expect("unblock commits");
            d.click_label("Commit changes to 1 file");
            d.run_until("the commit", |app| {
                app.local_jobs_pending == 0 && holds_template(app)
            });
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%B"]).trim(),
                "PROJ-7: fix the parser\n\nWhy:"
            );
        }
    );
}

/// The template is set up in Settings (git's key, Apply to the repository), a missing file is
/// refused before it is written, and one git can't read is said in the commit box.
#[test]
fn e2e_the_commit_template_is_set_up_in_settings() {
    run_isolated!("e2e_the_commit_template_is_set_up_in_settings", |area| {
        let repo = fixture_repo(area);
        fs::write(repo.join(".git/gitmessage"), "feat: \n").expect("write the template");
        git(&repo, &["config", "commit.template", "nowhere.txt"]);
        let mut d = Driver::open_trusted(&repo);
        open_working_changes(&mut d.app);
        d.run_until("the template's note", |app| {
            app.repo_state.as_ref().is_some_and(|repo| {
                repo.identity
                    .commit_template
                    .as_ref()
                    .is_some_and(|template| template.message.is_err())
            })
        });
        d.settle();
        assert!(
            d.has_text_starting_with("Commit template (commit.template):"),
            "{:?}",
            d.visible_labels()
        );
        d.click_label("Commit Template Settings…");
        d.settle();
        d.app.settings_state.search_query = "template".into();
        d.settle();
        assert!(d.has("Commit Template"), "{:?}", d.visible_labels());
        assert_eq!(d.app.settings_state.commit_template_input, "nowhere.txt");

        d.app.settings_state.commit_template_input = "missing.txt".into();
        d.click_label("Apply Template to Current Repository");
        d.run_until("the refusal", |app| app.local_jobs_pending == 0);
        d.settle();
        assert_eq!(
            git_stdout(&repo, &["config", "--local", "commit.template"]).trim(),
            "nowhere.txt",
            "nothing written for a file that isn't there"
        );

        d.app.settings_state.commit_template_input = ".git/gitmessage".into();
        d.click_label("Apply Template to Current Repository");
        d.run_until("the template read again", |app| {
            app.repo_state.as_ref().is_some_and(|repo| {
                repo.identity
                    .commit_template
                    .as_ref()
                    .is_some_and(|template| template.message.as_deref() == Ok("feat:"))
            })
        });
        d.settle();
        assert_eq!(d.app.inspector_state.commit_message, "feat:");
    });
}
