//! The commands a stopped operation has still to run (`ops::commands_ahead`, decision D33): *Continue*
//! and *Skip* of a rebase begun in a terminal say them and run nothing until the user allows them, once
//! for the whole rebase; a plan made in CtrlGit goes on without a question.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::AppError;
use ctrlgit_core::interactive_rebase::{
    PlanStep, RebaseAction, RebaseOutcome, RebaseTarget, run_interactive_rebase,
};
use ctrlgit_core::ops::{self, CommandsAhead};
use std::path::{Path, PathBuf};

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn git_with(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> (bool, String) {
    let output = common::git()
        .current_dir(dir)
        .env("GIT_EDITOR", "true")
        .envs(env.iter().copied())
        .args(args)
        .output()
        .expect("run git");
    let said = [&output.stdout[..], &output.stderr[..]].concat();
    (
        output.status.success(),
        String::from_utf8_lossy(&said).trim().to_string(),
    )
}

fn git(dir: &Path, args: &[&str]) -> String {
    let (done, said) = git_with(dir, args, &[]);
    assert!(done, "git {args:?}: {said}");
    said
}

impl Repo {
    /// `main` with the commits *one*, *two* and *three*, a file each.
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("ctrlgit_ahead_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        git(&dir, &["init", "-q", "-b", "main"]);
        for (key, value) in [("user.name", "T"), ("user.email", "t@example.invalid")] {
            git(&dir, &["config", key, value]);
        }
        let repo = Repo(dir);
        for name in ["one", "two", "three"] {
            repo.commit(name, name);
        }
        repo
    }

    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }

    fn commit(&self, file: &str, text: &str) {
        std::fs::write(self.0.join(file), text).unwrap();
        git(&self.0, &["add", "--", file]);
        git(&self.0, &["commit", "-qm", file]);
    }

    fn id(&self, name: &str) -> String {
        git(&self.0, &["rev-parse", name])
    }

    /// `git rebase -i <onto>` in a terminal, with this list.
    fn rebase_in_a_terminal(&self, onto: &str, list: &str) {
        let file = self.0.join(".git/the-list");
        std::fs::write(&file, list).unwrap();
        let editor = format!("cp '{}'", file.to_str().unwrap().replace('\\', "/"));
        git_with(
            &self.0,
            &["rebase", "-i", onto],
            &[("GIT_SEQUENCE_EDITOR", &editor)],
        );
        assert!(self.stopped(), "the rebase stopped");
    }

    fn stopped(&self) -> bool {
        self.0.join(".git/rebase-merge").exists()
    }

    /// What the commands of the tests, [`writes`], wrote.
    fn ran(&self) -> String {
        std::fs::read_to_string(self.0.join(".git/ran")).unwrap_or_default()
    }

    fn go_on(&self) -> Result<(), AppError> {
        ops::continue_operation(self.root(), "rebase", None)
    }

    fn plan(&self, steps: &[(&str, RebaseAction, Option<&str>)]) -> Vec<PlanStep> {
        steps
            .iter()
            .map(|(commit, action, exec)| PlanStep {
                hash: self.id(commit),
                action: *action,
                message: (*action == RebaseAction::Reword).then(|| format!("{commit}, reworded")),
                exec: exec.map(str::to_string),
            })
            .collect()
    }

    fn start(&self, steps: &[(&str, RebaseAction, Option<&str>)]) -> RebaseOutcome {
        let target = RebaseTarget::Branch {
            base: Some(self.id("HEAD~2")),
        };
        run_interactive_rebase(self.root(), &target, &self.plan(steps)).expect("it starts")
    }
}

/// A command that writes `word` down.
fn writes(word: &str) -> String {
    format!("echo {word} >> .git/ran")
}

fn asked<T: std::fmt::Debug>(answer: Result<T, AppError>) -> CommandsAhead {
    match answer {
        Err(AppError::RunsCommands(ahead)) => *ahead,
        other => panic!("nothing was asked: {other:?}"),
    }
}

fn shown(ahead: &CommandsAhead) -> Vec<(&str, &str)> {
    (ahead.commands.iter())
        .map(|command| (command.source.as_str(), command.command.as_str()))
        .collect()
}

#[test]
fn operation_continue_operation__commands_of_a_terminals_rebase_are_asked_about_once() {
    let repo = Repo::new("once");
    let (a, b) = (writes("a"), writes("b"));
    let list = format!("break\nexec {a}\nbreak\nx {b}\nexec {a}\nbreak\n");
    repo.rebase_in_a_terminal("HEAD", &list);
    let before = std::fs::read(repo.0.join(".git/rebase-merge/git-rebase-todo")).unwrap();
    let ahead = asked(repo.go_on());
    assert_eq!(
        shown(&ahead),
        [("exec, 2 times", a.as_str()), ("exec", b.as_str())]
    );
    let said = ahead.to_string();
    assert!(said.starts_with("Nothing was continued: "), "{said}");
    assert_eq!(repo.ran(), "");
    let after = std::fs::read(repo.0.join(".git/rebase-merge/git-rebase-todo")).unwrap();
    assert_eq!(before, after, "nothing moved");

    // Not allowed, it is asked again; allowed, no more, at every stop.
    assert_eq!(asked(repo.go_on()), ahead);
    ops::let_commands_run(repo.root(), &ahead).expect("allowed");
    repo.go_on().expect("continued");
    assert_eq!(repo.ran(), "a\n");
    repo.go_on().expect("continued");
    assert_eq!(repo.ran(), "a\nb\na\n");
    repo.go_on().expect("finished");
    assert!(!repo.stopped());

    // Another rebase is another question.
    repo.rebase_in_a_terminal("HEAD", &format!("break\nexec {a}\n"));
    asked(repo.go_on());
    git(&repo.0, &["rebase", "--abort"]);
}

#[test]
fn operation_continue_without_hooks__commands_are_asked_about_too() {
    let repo = Repo::new("no_hooks");
    repo.rebase_in_a_terminal("HEAD", &format!("break\nexec {}\n", writes("a")));
    let went_on = ops::continue_operation_without_hooks(repo.root(), "rebase", None);
    asked(went_on);
    assert_eq!(repo.ran(), "");
}

#[test]
fn operation_skip__commands_of_a_terminals_rebase_are_asked_about() {
    let repo = Repo::new("skip");
    let base = repo.id("HEAD");
    git(&repo.0, &["checkout", "-q", "-b", "side", "HEAD~1"]);
    repo.commit("three", "another");
    let side = repo.id("HEAD");
    let list = format!("pick {side}\nexec {}\n", writes("a"));
    repo.rebase_in_a_terminal(&base, &list);
    std::fs::write(repo.0.join("three"), "half resolved").unwrap();
    let ahead = asked(ops::skip_operation(repo.root(), "rebase"));
    assert!(ahead.to_string().starts_with("Nothing was skipped: "));
    assert_eq!(repo.ran(), "");
    let kept = std::fs::read_to_string(repo.0.join("three")).unwrap();
    assert_eq!(kept, "half resolved", "nothing was thrown away");
    ops::let_commands_run(repo.root(), &ahead).expect("allowed");
    ops::skip_operation(repo.root(), "rebase").expect("skipped");
    assert_eq!(repo.ran(), "a\n");
    assert_eq!(repo.id("HEAD"), base);
}

#[test]
fn operation_continue_operation__a_list_changed_since_the_question_is_asked_about_again() {
    let repo = Repo::new("changed");
    let list = |word: &str| format!("exec {}\n", writes(word));
    repo.rebase_in_a_terminal("HEAD", &format!("break\n{}", list("a")));
    let ahead = asked(repo.go_on());
    let todo = repo.0.join(".git/rebase-merge/git-rebase-todo");
    std::fs::write(&todo, list("a") + &list("b")).unwrap();
    let now = asked(ops::let_commands_run(repo.root(), &ahead));
    assert_eq!(shown(&now).len(), 2);
    asked(repo.go_on());
    ops::let_commands_run(repo.root(), &now).expect("allowed");
    // One more line after the answer.
    std::fs::write(&todo, list("a") + &list("b") + &list("c")).unwrap();
    asked(repo.go_on());
    assert_eq!(repo.ran(), "");
    std::fs::write(&todo, list("a") + &list("b")).unwrap();
    repo.go_on().expect("continued");
    assert_eq!(repo.ran(), "a\nb\n");
}

#[test]
fn operation_continue_operation__a_plan_made_in_ctrlgit_goes_on_without_a_question() {
    let repo = Repo::new("plan");
    // Pasted with a space that is no ASCII one.
    let (a, b) = (writes("a"), format!("\u{a0}{}", writes("b")));
    let outcome = repo.start(&[
        ("HEAD~1", RebaseAction::Edit, Some(&a)),
        ("HEAD", RebaseAction::Reword, Some(&b)),
    ]);
    assert!(matches!(outcome, RebaseOutcome::StoppedToEdit(_)));
    repo.go_on().expect("finished");
    assert_eq!(repo.ran(), "a\nb\n");
    assert_eq!(
        git(&repo.0, &["log", "-1", "--format=%s"]),
        "HEAD, reworded"
    );
    // Nothing is kept of it.
    repo.rebase_in_a_terminal("HEAD", &format!("break\nexec {a}\n"));
    asked(repo.go_on());
}

#[test]
fn operation_continue_operation__a_line_added_to_a_plan_made_in_ctrlgit_is_asked_about() {
    let repo = Repo::new("added");
    let a = writes("a");
    repo.start(&[
        ("HEAD~1", RebaseAction::Edit, Some(&a)),
        ("HEAD", RebaseAction::Pick, None),
    ]);
    let todo = repo.0.join(".git/rebase-merge/git-rebase-todo");
    let list = std::fs::read_to_string(&todo).unwrap();
    std::fs::write(&todo, format!("{list}exec {}\n", writes("b"))).unwrap();
    assert_eq!(shown(&asked(repo.go_on())).len(), 2);
    assert_eq!(repo.ran(), "");
}

#[test]
fn commit_reword__a_rebase_with_rewords_alone_never_asks() {
    for abbreviated in ["false", "true"] {
        let repo = Repo::new(&format!("reword's_{abbreviated}"));
        git(
            &repo.0,
            &["config", "rebase.abbreviateCommands", abbreviated],
        );
        repo.start(&[
            ("HEAD~1", RebaseAction::Edit, None),
            ("HEAD", RebaseAction::Reword, None),
        ]);
        // The list as git writes it again.
        let editor = [("GIT_SEQUENCE_EDITOR", "true")];
        let (edited, said) = git_with(&repo.0, &["rebase", "--edit-todo"], &editor);
        assert!(edited, "{said}");
        repo.go_on().expect("finished");
        assert_eq!(
            git(&repo.0, &["log", "-1", "--format=%s"]),
            "HEAD, reworded"
        );
    }
}

#[test]
fn operation_continue_operation__a_strategy_that_runs_a_command_is_asked_about() {
    let repo = Repo::new("strategy");
    let three = repo.id("HEAD");
    git(&repo.0, &["checkout", "-q", "-b", "side", "HEAD~1"]);
    repo.commit("three", "another");
    repo.commit("four", "four");
    let run = |args: &[&str]| git_with(&repo.0, args, &[]);
    assert!(!run(&["rebase", &three]).0, "stopped on a conflict");
    let strategy = repo.0.join(".git/rebase-merge/strategy");
    std::fs::write(repo.0.join("three"), "both").unwrap();
    git(&repo.0, &["add", "three"]);

    // One of git's own, or a program of the user's: nothing is asked.
    for name in ["ort", "resolve", "of-mine"] {
        std::fs::write(&strategy, format!("{name}\n")).unwrap();
        std::fs::write(repo.0.join("one"), "changed").unwrap();
        let answer = repo.go_on();
        assert!(!matches!(answer, Err(AppError::RunsCommands(_))), "{name}");
        assert!(repo.stopped(), "{name}: refused for the changed file");
        std::fs::write(repo.0.join("one"), "one").unwrap();
    }
    let alias =
        |name: &str, value: &str| git(&repo.0, &["config", &format!("alias.{name}"), value]);
    alias("other", "log -1");
    alias("merge-of-mine", "mine");
    alias("mine", "!git merge-theirs");
    let ahead = asked(repo.go_on());
    alias("mine", "!git merge-ours");
    asked(ops::let_commands_run(repo.root(), &ahead));
    let ahead = asked(repo.go_on());
    assert_eq!(
        shown(&ahead),
        [
            ("merge strategy", "git merge-of-mine"),
            ("alias.merge-of-mine", "mine"),
            ("alias.mine", "!git merge-ours"),
        ]
    );
    ops::let_commands_run(repo.root(), &ahead).expect("allowed");
    let answer = repo.go_on();
    assert!(!matches!(answer, Err(AppError::RunsCommands(_))));
}

/// A cherry-pick made and ended while a plan waits does not make the plan ask.
#[test]
fn operation_continue_operation__a_cherry_pick_ended_inside_a_plan_keeps_what_was_typed() {
    let repo = Repo::new("inside");
    let base = repo.id("HEAD");
    git(&repo.0, &["branch", "side", "HEAD~2"]);
    git(&repo.0, &["checkout", "-q", "side"]);
    repo.commit("one", "another");
    let side = repo.id("HEAD");
    git(&repo.0, &["checkout", "-q", "main"]);
    assert_eq!(repo.id("HEAD"), base);
    repo.commit("one", "ours");
    repo.start(&[
        ("HEAD~1", RebaseAction::Pick, None),
        ("HEAD", RebaseAction::Edit, Some(&writes("a"))),
    ]);
    assert!(!git_with(&repo.0, &["cherry-pick", &side], &[]).0, "stops");
    ops::skip_operation(repo.root(), "cherry-pick").expect("skipped");
    repo.go_on().expect("finished");
    assert_eq!(repo.ran(), "a\n");
}

#[test]
fn operation_continue_operation__no_git_that_goes_on_passes_by_the_question() {
    let repo = Repo::new("any_way");
    repo.rebase_in_a_terminal("HEAD", &format!("break\nexec {}\n", writes("a")));
    asked(ctrlgit_core::git::exec::git_exec(
        repo.root(),
        &["rebase", "--continue"],
    ));
    assert_eq!(repo.ran(), "");
}

#[test]
fn operation_continue_operation__more_commands_than_a_question_shows_are_refused() {
    let repo = Repo::new("many");
    let list: String = (0..501).map(|n| format!("exec true {n}\n")).collect();
    repo.rebase_in_a_terminal("HEAD", &format!("break\n{list}"));
    match repo.go_on() {
        Err(AppError::Refused(why)) => assert!(why.contains("more commands"), "{why}"),
        other => panic!("{other:?}"),
    }
    assert!(repo.stopped());
}

#[test]
fn repo_trust__a_trusted_repository_is_not_asked_about_the_commands_of_a_rebase() {
    let repo = Repo::new("trusted");
    repo.rebase_in_a_terminal("HEAD", &format!("break\nexec {}\n", writes("a")));
    asked(repo.go_on());
    let key = ctrlgit_core::trust::trust_key(repo.root()).unwrap();
    ctrlgit_core::trust_nested::set_trusted(&[key]);
    let went_on = repo.go_on();
    ctrlgit_core::trust_nested::set_trusted(&[]);
    went_on.expect("finished");
    assert_eq!(repo.ran(), "a\n");
}

/// CtrlGit closed and opened again: each step of the test in a process of its own.
#[test]
fn operation_continue_operation__a_plan_goes_on_without_a_question_after_a_restart() {
    const STEP: &str = "CTRLGIT_TEST_COMMANDS_AHEAD";
    let name = "operation_continue_operation__a_plan_goes_on_without_a_question_after_a_restart";
    if let Some(step) = std::env::var_os(STEP) {
        let (step, root) = step.to_str().unwrap().split_once(' ').unwrap();
        let repo = std::mem::ManuallyDrop::new(Repo(PathBuf::from(root)));
        ops::keep_commands_in(Some(repo.0.with_extension(ops::REBASE_COMMANDS_FILE)));
        match step {
            "start" => {
                repo.start(&[
                    ("HEAD~1", RebaseAction::Edit, Some(&writes("a"))),
                    ("HEAD", RebaseAction::Edit, Some(&writes("b"))),
                ]);
            }
            "ask" => ops::let_commands_run(repo.root(), &asked(repo.go_on())).expect("allowed"),
            _ => repo.go_on().expect("continued"),
        }
        return;
    }
    let repo = Repo::new("restart");
    let kept = repo.0.with_extension(ops::REBASE_COMMANDS_FILE);
    let run = |step: &str| {
        let done = std::process::Command::new(std::env::current_exe().unwrap())
            .args([name, "--exact", "--nocapture"])
            .env(STEP, format!("{step} {}", repo.root()))
            .output()
            .unwrap();
        assert!(
            done.status.success(),
            "{step}: {}",
            String::from_utf8_lossy(&done.stderr)
        );
    };
    run("start");
    let written = std::fs::read_to_string(&kept).unwrap();
    assert!(!written.contains("echo"), "no command in it: {written}");
    run("continue");
    assert_eq!(repo.ran(), "a\n");
    run("continue");
    assert_eq!(repo.ran(), "a\nb\n");
    assert!(!repo.stopped());
    let written = std::fs::read_to_string(&kept).unwrap();
    assert!(
        written.contains(r#""operations":[]"#),
        "forgotten: {written}"
    );

    // An answer is kept too, and a file that can't be read only asks again.
    let list = format!("break\nexec {}\nbreak\nexec {}\n", writes("c"), writes("c"));
    repo.rebase_in_a_terminal("HEAD", &list);
    run("ask");
    run("continue");
    assert_eq!(repo.ran(), "a\nb\nc\n");
    std::fs::write(&kept, "not JSON").unwrap();
    run("ask");
    run("continue");
    assert!(!repo.stopped());
    for extension in ["", ".lock"] {
        let mut file = kept.clone().into_os_string();
        file.push(extension);
        let _ = std::fs::remove_file(file);
    }
    let _ = std::fs::remove_file(kept.with_extension("json.lock"));
}

/// Whatever the settings say, the list git writes for a rebase has a step for each commit and no other.
#[test]
fn rebase_onto__the_list_has_one_step_for_each_commit() {
    let repo = Repo::new("one_line");
    git(&repo.0, &["checkout", "-q", "-b", "side", "HEAD~1"]);
    std::fs::write(repo.0.join("side"), "side").unwrap();
    git(&repo.0, &["add", "side"]);
    git(&repo.0, &["commit", "-q", "-m", "side"]);
    git(&repo.0, &["config", "rebase.instructionFormat", "%s%n%s"]);
    ops::rebase(repo.root(), "main", None).expect("rebased");
    assert!(!repo.stopped(), "it goes to its end");
    assert_eq!(repo.id("HEAD~1"), repo.id("main"));
}

/// Two patches, the first of which does not apply, begun with `git am <options>`.
fn stopped_patches(name: &str, options: &[&str]) -> Repo {
    let repo = Repo::new(name);
    git(&repo.0, &["checkout", "-q", "-b", "side", "HEAD~2"]);
    repo.commit("two", "another two");
    repo.commit("four", "four");
    let patches = repo.0.join(".git/patches");
    let to = patches.to_str().unwrap().to_string();
    git(&repo.0, &["format-patch", "-q", "HEAD~2", "-o", &to]);
    git(&repo.0, &["checkout", "-q", "main"]);
    let first = patches.join("0001-two.patch");
    let second = patches.join("0002-four.patch");
    let files = [first.to_str().unwrap(), second.to_str().unwrap()];
    let (done, said) = git_with(&repo.0, &[&["am"], options, &files].concat(), &[]);
    assert!(!done && repo.0.join(".git/rebase-apply").exists(), "{said}");
    repo
}

/// The options git keeps for the patches left are those it writes: with any other nothing goes on, and
/// *Abort* ends the patch.
#[test]
fn operation_skip__patches_go_on_with_the_options_git_writes_alone() {
    // Each of them, as git writes it.
    let every = [
        "-C1",
        "-p1",
        "--whitespace=nowarn",
        "--ignore-space-change",
        "--ignore-whitespace",
        "--exclude=it's here!",
        "--include=*",
        "--reject",
        "--no-reject",
    ];
    let repo = stopped_patches("own_options", &every);
    ops::skip_operation(repo.root(), "am").expect("skipped");
    assert!(repo.0.join("four").exists());
    // A path in another encoding.
    let repo = stopped_patches("other_encoding", &[]);
    let kept = repo.0.join(".git/rebase-apply/apply-opt");
    std::fs::write(kept, b"'--exclude=caf\xe9'").unwrap();
    ops::skip_operation(repo.root(), "am").expect("skipped");

    for (at, kept) in [
        "'--stat'",
        "'-C1' '--stat'",
        "'--whitespace' 'fix'",
        "-C1",
        "'-C1",
    ]
    .iter()
    .enumerate()
    {
        let repo = stopped_patches(&format!("options_{at}"), &[]);
        let start = repo.id("HEAD");
        let file = repo.0.join(".git/rebase-apply/apply-opt");
        std::fs::write(&file, kept).unwrap();
        for (how, said) in [
            ("skipped", ops::skip_operation(repo.root(), "am")),
            (
                "continued",
                ops::continue_operation(repo.root(), "am", None),
            ),
            (
                "continued",
                ops::continue_operation_without_hooks(repo.root(), "am", None),
            ),
        ] {
            let said = said.expect_err(kept).to_string();
            assert!(said.starts_with(&format!("Nothing was {how}: ")), "{said}");
            assert!(said.contains("Abort"), "{said}");
        }
        assert_eq!(std::fs::read_to_string(&file).unwrap(), *kept);
        ops::abort_operation(repo.root(), "am").expect("aborted");
        assert!(!file.exists());
        assert_eq!(repo.id("HEAD"), start);
    }
}

/// A list with a line in another encoding, as an old commit's subject may be, is changed with every other
/// byte of it as it was; and one that can't be read is never written back without its steps.
#[test]
fn operation_continue_operation__a_list_in_another_encoding_keeps_its_steps() {
    let repo = Repo::new("unread_Jos\u{e9}");
    let steps = [
        ("HEAD~1", RebaseAction::Reword, None),
        ("HEAD", RebaseAction::Pick, None),
    ];
    let hook = repo.0.join(".git/hooks/prepare-commit-msg");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    let script = "#!/bin/sh\n! grep -q reworded \"$1\"\n";
    #[cfg(unix)]
    common::write_executable(&hook, script);
    #[cfg(not(unix))]
    std::fs::write(&hook, script).unwrap();
    let target = RebaseTarget::Branch {
        base: Some(repo.id("HEAD~2")),
    };
    let _ = run_interactive_rebase(repo.root(), &target, &repo.plan(&steps));
    assert!(repo.stopped(), "at the reword the hook refused");
    let list = repo.0.join(".git/rebase-merge/git-rebase-todo");
    let mut text = std::fs::read(&list).unwrap();
    text.extend(b"# caf\xe9\n");
    std::fs::write(&list, &text).unwrap();
    let done = list.with_file_name("done");
    let was = std::fs::read(&done).unwrap();
    std::fs::write(&done, [&b"# caf\xe9\n"[..], &was].concat()).unwrap();
    std::fs::remove_file(&hook).unwrap();
    // One too large to be a list is refused, and stays.
    let aside = repo.0.join(".git/aside");
    for list in [&list, &list.with_file_name("done")] {
        std::fs::rename(list, &aside).unwrap();
        let large = std::fs::File::create(list).unwrap();
        large.set_len((16 << 20) + 1).unwrap();
        for said in [repo.go_on(), ops::skip_operation(repo.root(), "rebase")] {
            assert!(matches!(said, Err(AppError::Refused(_))), "{said:?}");
        }
        assert_eq!(std::fs::metadata(list).unwrap().len(), (16 << 20) + 1);
        std::fs::remove_file(list).unwrap();
        std::fs::rename(&aside, list).unwrap();
    }
    repo.go_on().expect("continued");
    assert!(!repo.stopped());
    let said = git(&repo.0, &["log", "-2", "--format=%s"]);
    assert_eq!(said, "three\nHEAD~1, reworded");
}

/// The options kept for a merge strategy that git starts as a program are shown with it; those of the
/// strategies git has in itself ask nothing.
#[test]
fn operation_continue_operation__the_options_of_a_strategy_that_is_a_program_are_asked_about() {
    for (strategy, asks) in [("ort", false), ("recursive", false), ("resolve", true)] {
        for kind in ["rebase", "cherry-pick"] {
            let repo = Repo::new(&format!("strategy_{strategy}_{kind}"));
            git(&repo.0, &["checkout", "-q", "-b", "side", "HEAD~2"]);
            repo.commit("two", "another two");
            repo.commit("four", "four");
            git(&repo.0, &["checkout", "-q", "main"]);
            let with = ["--strategy=ort", "-Xpatience"];
            let of: &[&str] = match kind {
                "rebase" => &["side"],
                _ => &["side~1", "side"],
            };
            let stops = [&[kind], &with[..], of].concat();
            let (done, said) = git_with(&repo.0, &stops, &[]);
            assert!(!done, "{said}");
            if kind == "rebase" {
                let kept = repo.0.join(".git/rebase-merge/strategy");
                std::fs::write(kept, format!("{strategy}\n")).unwrap();
            } else {
                let kept = repo.0.join(".git/sequencer/opts");
                let kept = kept.to_str().unwrap();
                git(
                    &repo.0,
                    &["config", "--file", kept, "options.strategy", strategy],
                );
            }
            std::fs::write(repo.0.join("two"), "both").unwrap();
            git(&repo.0, &["add", "two"]);
            let went_on = ops::continue_operation(repo.root(), kind, None);
            if asks {
                // The option is quoted by some versions of git, and kept without its dashes.
                let ahead = asked(went_on);
                let [("merge strategy", command)] = shown(&ahead)[..] else {
                    panic!("{ahead:?}");
                };
                assert!(command.starts_with("git merge-resolve "), "{command}");
                assert!(command.contains("patience"), "{command}");
                ops::abort_operation(repo.root(), kind).expect("aborted");
            } else {
                went_on.expect("continued");
            }
        }
    }
}
