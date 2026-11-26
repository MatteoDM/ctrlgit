//! What the Windows pass of code review 2026-11-25 (section 13) checks in the window, headless:
//! W2, the images of a README that are links, to a share on another host and out of the
//! repository; W6, hooks written with CRLF line ends, in `.git/hooks` and as husky 9 lays them
//! out, which Git for Windows' shell runs.
#![cfg(windows)]

use super::hooks::{idle, open};
use super::markdown::{image_state, read_shown};
use super::*;

/// W2: the README's images are links as Git for Windows checks them out (`core.symlinks`,
/// Developer Mode): to `\\192.0.2.1\share\x.png` (TEST-NET-1, which never answers: opening it
/// would wait for the SMB client's timeout), to a file outside (absolute, relative, through a
/// folder link), and inside, also written with the repository's folder in capitals. Only the
/// ones inside are shown, and the preview settles at once.
#[test]
fn e2e_readme_images_linked_to_a_share_or_out_of_the_repository_are_not_read() {
    run_isolated!(
        "e2e_readme_images_linked_to_a_share_or_out_of_the_repository_are_not_read",
        |area| {
            use std::os::windows::fs::{symlink_dir, symlink_file};
            let outside = area.join("outside");
            fs::create_dir_all(&outside).unwrap();
            image::RgbImage::from_pixel(6, 3, image::Rgb([200, 10, 10]))
                .save(outside.join("private.png"))
                .unwrap();
            let repo = area.join("sym");
            fs::create_dir_all(repo.join("assets")).unwrap();
            fs::create_dir_all(repo.join("brand")).unwrap();
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            git(&repo, &["config", "core.symlinks", "true"]);
            image::RgbImage::from_pixel(4, 2, image::Rgb([40, 120, 220]))
                .save(repo.join("brand/logo.png"))
                .unwrap();
            let repo = canonical_path(&repo).unwrap();
            if let Err(error) =
                symlink_file(r"\\192.0.2.1\share\x.png", repo.join("assets/unc.png"))
            {
                eprintln!("skipped: symbolic links need Developer Mode here ({error})");
                return;
            }
            symlink_file(outside.join("private.png"), repo.join("assets/x.png")).unwrap();
            symlink_file(r"..\..\outside\private.png", repo.join("assets/y.png")).unwrap();
            symlink_dir(&outside, repo.join("assets/out")).unwrap();
            symlink_file(r"..\brand\logo.png", repo.join("assets/logo.png")).unwrap();
            let capitals = repo
                .join("brand")
                .join("logo.png")
                .to_string_lossy()
                .to_uppercase();
            symlink_file(&capitals, repo.join("assets/capitals.png")).unwrap();
            fs::write(
                repo.join("README.md"),
                "# Sym\n\n![unc](assets/unc.png)\n\n![absolute](assets/x.png)\n\n\
                 <img src=\"assets/y.png\" width=40>\n\n![folder](assets/out/private.png)\n\n\
                 ![inside](assets/logo.png)\n\n![capitals](assets/capitals.png)\n",
            )
            .unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "sym"]);
            fs::write(repo.join("notes.txt"), "draft\n").unwrap();
            let mut d = Driver::open(&repo);
            let start = std::time::Instant::now();
            d.app.open_markdown_preview("README.md".into(), None);
            read_shown(&mut d, "the README read");
            let urls = [
                "assets/unc.png",
                "assets/x.png",
                "assets/y.png",
                "assets/out/private.png",
                "assets/logo.png",
                "assets/capitals.png",
            ];
            d.run_until("the images settled", |app| {
                urls.iter()
                    .all(|u| matches!(image_state(app, "README.md", u), "ready" | "failed"))
            });
            let shown: Vec<_> = urls
                .iter()
                .map(|u| (*u, image_state(&d.app, "README.md", u)))
                .collect();
            assert_eq!(
                shown,
                [
                    ("assets/unc.png", "failed"),
                    ("assets/x.png", "failed"),
                    ("assets/y.png", "failed"),
                    ("assets/out/private.png", "failed"),
                    ("assets/logo.png", "ready"),
                    ("assets/capitals.png", "ready"),
                ],
                "only the links inside the repository are read"
            );
            assert!(
                start.elapsed() < Duration::from_secs(15),
                "{:?}: as long as a connection to the share",
                start.elapsed()
            );
        }
    );
}

/// Writes `text` with CRLF line ends, as an editor on Windows (or `core.autocrlf`) does.
fn write_crlf(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text.replace('\n', "\r\n")).unwrap();
}

/// husky 9's `_/h`, which every stub in `.husky/_` sources: it runs the user's script in
/// `.husky` with `sh -e`.
const HUSKY_RUNNER: &str = r#"#!/usr/bin/env sh
[ "$HUSKY" = "2" ] && set -x
n=$(basename "$0")
s=$(dirname "$(dirname "$0")")/$n

[ ! -f "$s" ] && exit 0

i="${XDG_CONFIG_HOME:-$HOME/.config}/husky/init.sh"
[ -f "$i" ] && . "$i"

[ "${HUSKY-}" = "0" ] && exit 0

export PATH="node_modules/.bin:$PATH"
sh -e "$s" "$@"
c=$?

[ $c != 0 ] && echo "husky - $n script failed (code $c)"
[ $c = 127 ] && echo "husky - command not found in PATH=$PATH"
exit $c
"#;

/// `topic` (one commit on `main~1`) and `release` (another), `topic` checked out, and a
/// `pre-rebase` that refuses every rebase, written with CRLF: in `.git/hooks`, or with `husky`
/// as husky 9 lays it out (`core.hooksPath=.husky/_`, the script in `.husky`).
fn rebase_refused_by_a_crlf_hook(area: &Path, husky: bool) -> (PathBuf, String) {
    let repo = fixture_repo(area);
    git(&repo, &["checkout", "-q", "--", "dir/b.txt"]);
    git(&repo, &["checkout", "-q", "-b", "release", "HEAD~1"]);
    fs::write(repo.join("r.txt"), "r\n").unwrap();
    git(&repo, &["add", "r.txt"]);
    git(&repo, &["commit", "-qm", "release work"]);
    git(&repo, &["checkout", "-q", "-b", "topic", "main~1"]);
    fs::write(repo.join("t.txt"), "t\n").unwrap();
    git(&repo, &["add", "t.txt"]);
    git(&repo, &["commit", "-qm", "topic work"]);
    let body = "echo 'never rebase a published branch' >&2\nexit 1\n";
    if husky {
        git(&repo, &["config", "core.hooksPath", ".husky/_"]);
        write_crlf(&repo.join(".husky/_/h"), HUSKY_RUNNER);
        for name in ["pre-commit", "commit-msg", "pre-rebase", "pre-push"] {
            write_crlf(
                &repo.join(".husky/_").join(name),
                "#!/usr/bin/env sh\n. \"$(dirname \"$0\")/h\"\n",
            );
        }
        fs::write(repo.join(".husky/_/.gitignore"), "*\n").unwrap();
        write_crlf(&repo.join(".husky/pre-rebase"), body);
        git(&repo, &["add", ".husky"]);
        git(&repo, &["commit", "-qm", "husky"]);
    } else {
        write_crlf(
            &repo.join(".git/hooks/pre-rebase"),
            &format!("#!/bin/sh\n{body}"),
        );
    }
    fs::write(repo.join("notes.txt"), "notes\n").unwrap();
    let release = git_stdout(&repo, &["rev-parse", "release"])
        .trim()
        .to_string();
    (repo, release)
}

/// W6 (A7): the CRLF `pre-rebase` refuses rebasing `topic` onto `main`, and the note says so.
/// The retry is refused once another branch was checked out in a terminal, and rebases `topic`
/// once it is checked out again.
fn a_crlf_hook_is_retried_only_on_the_branch_it_refused(area: &Path, husky: bool) {
    let (repo, release) = rebase_refused_by_a_crlf_hook(area, husky);
    let mut d = open(&repo);
    d.settle();
    let rebase = |d: &mut Driver| {
        d.app.handle_branch_action(
            &d.ctx.clone(),
            BranchAction::RebaseCurrentOnto("main".into()),
        );
        d.run_until("the rebase to be refused", |app| {
            idle(app) && app.hook_notice.is_some()
        });
        d.settle();
    };
    rebase(&mut d);
    assert!(
        d.visible_labels()
            .iter()
            .any(|l| l.starts_with("The 'pre-rebase' hook") && l.contains("stopped the rebase")),
        "{:?}",
        d.visible_labels()
    );
    git(&repo, &["checkout", "-q", "release"]);
    d.click_label("Retry without pre-rebase");
    d.run_until("the retry", |app| {
        idle(app) && status_text(app).starts_with("Nothing was rebased")
    });
    assert_eq!(
        git_stdout(&repo, &["rev-parse", "release"]).trim(),
        release,
        "the retry rebased a branch never asked to rebase"
    );

    git(&repo, &["checkout", "-q", "topic"]);
    d.app.refresh_state();
    d.run_until("the refresh", idle);
    rebase(&mut d);
    d.click_label("Retry without pre-rebase");
    d.run_until("the retry", |app| idle(app) && app.hook_notice.is_none());
    git(&repo, &["merge-base", "--is-ancestor", "main", "topic"]);
}

#[test]
fn e2e_a_crlf_hook_is_retried_only_on_the_branch_it_refused() {
    run_isolated!(
        "e2e_a_crlf_hook_is_retried_only_on_the_branch_it_refused",
        |area| a_crlf_hook_is_retried_only_on_the_branch_it_refused(area, false)
    );
}

#[test]
fn e2e_a_crlf_husky_hook_is_retried_only_on_the_branch_it_refused() {
    run_isolated!(
        "e2e_a_crlf_husky_hook_is_retried_only_on_the_branch_it_refused",
        |area| a_crlf_hook_is_retried_only_on_the_branch_it_refused(area, true)
    );
}

/// W6 (M4): a drop stopped by a CRLF `prepare-commit-msg`; another repository's tab, and back:
/// the panel still says the hook stopped it, with *Continue without hooks*.
#[test]
fn e2e_a_crlf_hooks_stop_survives_a_tab_switch() {
    run_isolated!("e2e_a_crlf_hooks_stop_survives_a_tab_switch", |area| {
        let second = area.join("second");
        fs::create_dir_all(&second).unwrap();
        let other = fixture_repo(&second);
        let repo = super::rewrite::drop_fixture(area);
        git(&repo, &["checkout", "-q", "--", "dir/b.txt"]);
        fs::write(repo.join("notes.txt"), "notes\n").unwrap();
        write_crlf(
            &repo.join(".git/hooks/prepare-commit-msg"),
            "#!/bin/sh\ngit symbolic-ref -q HEAD >/dev/null || \
             { echo 'GEN: no branch name, no ticket' >&2; exit 1; }\n",
        );
        let mut d = open(&repo);
        d.settle();
        super::rewrite::select_rows(&mut d, &repo, &[("HEAD~1", "third")]);
        d.key(Key::Delete, Modifiers::NONE);
        d.run_until("the question", super::rewrite::drop_asked);
        d.settle_until_still();
        d.click_label("Drop Commit");
        d.run_until("the drop to stop", |app| {
            idle(app) && app.inspector_state.hook_stop.is_some()
        });
        d.settle();
        let said = |d: &Driver| {
            d.has("Drop Stopped by a Hook")
                && d.has("The 'prepare-commit-msg' hook stopped the drop")
        };
        assert!(said(&d), "{:?}", d.visible_labels());
        for (shown, back) in [(&other, false), (&repo, true)] {
            let root = shown.to_string_lossy().into_owned();
            d.app.open_repository(root.clone());
            d.run_until("the repository to be shown", |app| {
                app.repo_root == root && idle(app) && app.repo_state.is_some()
            });
            d.app.show_working_changes();
            d.settle();
            assert_eq!(said(&d), back, "{:?}", d.visible_labels());
        }
        assert!(d.has("Continue without hooks"), "{:?}", d.visible_labels());
    });
}
