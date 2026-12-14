//! Who really gets a diff: stand-ins for every assistant's CLI, in place of the real ones, record
//! how they were started. A real CLI must never run here, as it would send the text out.
#![cfg(unix)]
#![allow(non_snake_case)] // Tests named after their card (R11.1).

mod common;

use ctrlgit_core::ai::{self, AiConfig, AiPromptStyle, AiProvider};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const CLIS: [&str; 5] = ["agy", "claude", "codex", "copilot", "gemini"];
const IN_THE_DIFF: &str = "a-line-only-the-staged-diff-has";
const CHILD: &str = "CTRLGIT_AI_RECIPIENT_CHILD";

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TestArea(PathBuf);

impl TestArea {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let nonce = format!("{nanos}_{}", NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed));
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_ai_recipient_{}_{nonce}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).expect("create temporary area");
        Self(root)
    }
}

impl Drop for TestArea {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).expect("remove temporary area");
    }
}

fn git(root: &Path, args: &[&str]) {
    let output = common::git()
        .current_dir(root)
        .args(args)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn repository(root: &Path) {
    std::fs::create_dir_all(root).expect("create repository");
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["config", "user.name", "Test"]);
    git(root, &["config", "user.email", "test@example.invalid"]);
    git(root, &["config", "core.autocrlf", "false"]);
    std::fs::write(root.join("a.txt"), "first\n").expect("write");
    git(root, &["add", "a.txt"]);
    git(root, &["commit", "-q", "-m", "first"]);
    std::fs::write(root.join("a.txt"), format!("first\n{IN_THE_DIFF}\n")).expect("write");
    git(root, &["add", "a.txt"]);
}

/// A stand-in that writes down its arguments, folder and standard input. Codex fails. Asked for
/// its models, Antigravity and Codex list them as the real ones do.
fn stand_in(bin: &Path, name: &str) {
    let models = match name {
        "agy" => {
            "if [ \"$1\" = models ]; then pwd > \"$CTRLGIT_AI_LOG/agy-models.folder\"; printf 'Fetching available models...\\ngemini-4-neon-high       Gemini 4 Neon (High)\\nclaude-opus-5-5-low      Claude Opus 5.5 (Low)\\n'; exit 0; fi\n"
        }
        "codex" => {
            "if [ \"$1\" = debug ] && [ \"$2\" = models ]; then printf '{\"models\":[{\"slug\":\"gpt-6.3-astra\",\"display_name\":\"GPT-6.3-Astra\",\"visibility\":\"list\",\"priority\":1}]}'; exit 0; fi\n"
        }
        _ => "",
    };
    let answer = if name == "codex" {
        "echo 'not logged in' >&2\nexit 1".to_string()
    } else {
        format!("printf 'feat: from {name}\\n\\nThe reason.\\n'")
    };
    let path = bin.join(name);
    let script = format!(
        "#!/bin/sh\n{models}cat > \"$CTRLGIT_AI_LOG/{name}.stdin\"\nprintf '%s\\n' \"$@\" > \"$CTRLGIT_AI_LOG/{name}.args\"\npwd > \"$CTRLGIT_AI_LOG/{name}.folder\"\n{answer}\n"
    );
    std::fs::write(&path, script).expect("write the stand-in");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("make it run");
}

fn settings(provider: AiProvider) -> AiConfig {
    AiConfig {
        provider,
        model: String::new(),
        endpoint: provider.default_endpoint().to_string(),
        api_key: String::new(),
        prompt_style: AiPromptStyle::ConventionalCommits,
        max_tokens: 300,
        temperature: 0.2,
        conflict_model: String::new(),
        conflict_instructions: String::new(),
        ..AiConfig::default()
    }
}

fn started(log: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(log)
        .expect("read the log")
        .filter_map(|entry| {
            Some(
                entry
                    .ok()?
                    .path()
                    .file_stem()?
                    .to_string_lossy()
                    .into_owned(),
            )
        })
        .collect();
    names.sort();
    names.dedup();
    names
}

/// A commit message with nothing that may be a secret: prepared, then sent.
fn generate(
    repo: &str,
    config: &AiConfig,
    recipient: ai::AiRecipient,
) -> Result<(String, String), String> {
    let send = ai::prepare_ai_commit_message(repo, config, recipient)?;
    assert!(send.doubtful.is_empty(), "{:?}", send.doubtful);
    ai::send_ai_commit_message(config, &send)
}

fn clear(log: &Path) {
    std::fs::remove_dir_all(log).expect("clear the log");
    std::fs::create_dir(log).expect("make the log");
}

fn in_the_child() {
    let log = PathBuf::from(std::env::var_os("CTRLGIT_AI_LOG").expect("a log folder"));
    let root = PathBuf::from(std::env::var_os("CTRLGIT_AI_REPO").expect("a repository"));
    let repo = root.to_str().expect("a path");

    // The diff reaches one program, on its standard input, away from the repository.
    let config = settings(AiProvider::Claude);
    let recipient = ai::ai_recipient(&config).expect("the CLI of the provider");
    assert_eq!(
        recipient.describe(&config),
        "Claude Code CLI (Anthropic), its own default model"
    );
    let message = generate(repo, &config, recipient).expect("a message");
    assert_eq!(
        message,
        ("feat: from claude".to_string(), "The reason.".to_string())
    );
    assert_eq!(started(&log), ["claude"]);
    let stdin = std::fs::read_to_string(log.join("claude.stdin")).expect("what it read");
    assert!(
        stdin.contains(IN_THE_DIFF) && stdin.contains("Conventional Commits"),
        "{stdin}"
    );
    let args = std::fs::read_to_string(log.join("claude.args")).expect("its arguments");
    assert!(!args.contains(IN_THE_DIFF), "{args}");
    assert!(args.contains("--tools\n\n"), "{args}");
    assert!(!args.contains("--model"), "the CLI's own model: {args}");
    let folder = PathBuf::from(
        std::fs::read_to_string(log.join("claude.folder"))
            .expect("its folder")
            .trim(),
    );
    assert!(
        !folder.starts_with(&root) && !folder.exists(),
        "{folder:?} is the run's own, and goes away"
    );

    // A failure stays a failure: nobody else gets the diff.
    clear(&log);
    let config = settings(AiProvider::OpenAi);
    let recipient = ai::ai_recipient(&config).expect("the first CLI of the provider");
    let error = generate(repo, &config, recipient).expect_err("Codex fails");
    assert!(
        error.contains("Codex CLI (OpenAI)")
            && error.contains("not logged in")
            && error.contains("nothing was sent to anyone else"),
        "{error}"
    );
    assert_eq!(
        started(&log),
        ["codex"],
        "not Copilot, Antigravity or Claude"
    );

    // Antigravity gets the diff on its standard input, or as an argument on Windows, in an empty
    // folder, refused the tools that have a permission.
    clear(&log);
    let config = settings(AiProvider::Antigravity);
    let recipient = ai::ai_recipient(&config).expect("its CLI");
    let message = generate(repo, &config, recipient).expect("a message");
    assert_eq!(message.0, "feat: from agy");
    assert_eq!(started(&log), ["agy"]);
    let args = std::fs::read_to_string(log.join("agy.args")).expect("its arguments");
    assert!(
        !args.contains("--model") && args.contains("read_file(*)"),
        "{args}"
    );
    let input = std::fs::read_to_string(log.join("agy.stdin")).expect("its input");
    assert_eq!(args.contains(IN_THE_DIFF), cfg!(windows), "{args}");
    assert_eq!(input.contains(IN_THE_DIFF), !cfg!(windows), "{input}");
    let folder = std::fs::read_to_string(log.join("agy.folder")).expect("its folder");
    assert_ne!(
        Path::new(folder.trim()),
        root.as_path(),
        "away from the repository"
    );

    // Gemini without a key is the Gemini CLI, not another program that can reach Gemini.
    clear(&log);
    let config = settings(AiProvider::Gemini);
    let recipient = ai::ai_recipient(&config).expect("the CLI of the provider");
    assert!(generate(repo, &config, recipient).is_ok());
    assert_eq!(started(&log), ["gemini"]);

    // A key goes to the endpoint, whatever is installed.
    clear(&log);
    let mut config = settings(AiProvider::OpenAi);
    config.api_key = "key".into();
    config.endpoint = "http://127.0.0.1:9/v1".into();
    let refusal = ai::ai_recipient(&config).expect_err("no model for the API");
    assert!(
        refusal.contains("No model is chosen for OpenAI"),
        "{refusal}"
    );
    config.model = "gpt-test".into();
    let recipient = ai::ai_recipient(&config).expect("the endpoint");
    assert_eq!(
        recipient.describe(&config),
        "OpenAI (gpt-test) at 127.0.0.1:9"
    );
    assert!(
        generate(repo, &config, recipient).is_err(),
        "nothing listens there"
    );
    assert!(started(&log).is_empty());

    // What looks like a secret reaches nobody, and the message does not repeat it.
    clear(&log);
    let token = format!("{}{}", "ghp_", "a1".repeat(18));
    std::fs::write(root.join("a.txt"), format!("first\n{token}\n")).expect("write");
    git(&root, &["add", "a.txt"]);
    let claude = settings(AiProvider::Claude);
    let recipient = ai::ai_recipient(&claude).expect("the CLI");
    let error = generate(repo, &claude, recipient).expect_err("refused");
    assert!(
        error.contains("nothing was sent") && !error.contains(&token),
        "{error}"
    );
    assert!(started(&log).is_empty(), "nobody was started");
    std::fs::write(root.join("a.txt"), "first\n").expect("write");
    std::fs::write(root.join(".env"), "PORT=1\n").expect("write");
    git(&root, &["add", "a.txt", ".env"]);
    let error = generate(repo, &claude, recipient).expect_err("refused");
    assert!(
        error.contains("'.env'") && error.contains("nothing was sent"),
        "{error}"
    );
    assert!(started(&log).is_empty(), "nobody was started");

    // What only may be a secret waits for the user, named by its file; once agreed to, exactly
    // the prepared text goes.
    git(&root, &["rm", "-q", "--cached", ".env"]);
    std::fs::remove_file(root.join(".env")).expect("remove");
    std::fs::write(root.join("settings.py"), "api_key = \"abcdefgh12345\"\n").expect("write");
    git(&root, &["add", "settings.py"]);
    let send = ai::prepare_ai_commit_message(repo, &claude, recipient).expect("prepared");
    assert_eq!(send.doubtful, ["settings.py"]);
    assert!(
        started(&log).is_empty(),
        "nobody was started before the user agreed"
    );
    assert!(
        send.text().contains("abcdefgh12345"),
        "the user sees what goes"
    );
    let message = ai::send_ai_commit_message(&claude, &send).expect("a message");
    assert_eq!(message.0, "feat: from claude");
    assert_eq!(started(&log), ["claude"]);
    let stdin = std::fs::read_to_string(log.join("claude.stdin")).expect("what it read");
    assert!(stdin.contains(&send.text()), "{stdin}");
    git(&root, &["rm", "-q", "--cached", "settings.py"]);
    std::fs::remove_file(root.join("settings.py")).expect("remove");

    // The test of the settings takes the same route and says so.
    clear(&log);
    let answer = ai::test_ai_connection(&settings(AiProvider::Claude)).expect("an answer");
    assert_eq!(
        answer,
        "Connected to Claude Code CLI (Anthropic), its own default model. It replied: \"feat: from claude\""
    );
    assert_eq!(started(&log), ["claude"]);
    clear(&log);
    let error = ai::test_ai_connection(&settings(AiProvider::OpenAi)).expect_err("Codex fails");
    assert!(error.contains("Codex CLI (OpenAI)"), "{error}");
    assert_eq!(started(&log), ["codex"]);
    let error = ai::test_ai_connection(&config).expect_err("nothing listens there");
    assert!(
        error.starts_with("OpenAI (gpt-test) at 127.0.0.1:9: "),
        "{error}"
    );
}

#[test]
fn a_diff_reaches_one_recipient_on_its_standard_input_and_nobody_after_a_failure() {
    const NAME: &str =
        "a_diff_reaches_one_recipient_on_its_standard_input_and_nobody_after_a_failure";
    if std::env::var(CHILD).as_deref() == Ok(NAME) {
        in_the_child();
        return;
    }
    run_in_a_child(NAME);
}

/// A model typed in the settings reaches each CLI as it is, with its own option, and the CLIs
/// that list their models are asked with the command that does, away from any repository.
fn a_model_in_the_child() {
    let log = PathBuf::from(std::env::var_os("CTRLGIT_AI_LOG").expect("a log folder"));
    let root = PathBuf::from(std::env::var_os("CTRLGIT_AI_REPO").expect("a repository"));
    let repo = root.to_str().expect("a path");
    let typed = "Gemini-4 Neon (High):x";
    for (provider, cli, option) in [
        (AiProvider::Antigravity, "agy", "--model"),
        (AiProvider::Claude, "claude", "--model"),
        (AiProvider::Gemini, "gemini", "-m"),
        (AiProvider::Copilot, "copilot", "--model"),
        (AiProvider::OpenAi, "codex", "-m"),
    ] {
        clear(&log);
        let mut config = settings(provider);
        config.model = typed.into();
        let recipient = ai::ai_recipient(&config).expect("the CLI");
        assert_eq!(
            recipient.describe(&config),
            format!(
                "{}, model {typed}",
                recipient
                    .describe(&settings(provider))
                    .split(',')
                    .next()
                    .unwrap()
            )
        );
        let _ = generate(repo, &config, recipient);
        assert_eq!(started(&log), [cli]);
        let args = std::fs::read_to_string(log.join(format!("{cli}.args"))).expect("its arguments");
        assert!(
            args.contains(&format!("\n{option}\n{typed}\n")),
            "{cli}: {args}"
        );
    }

    clear(&log);
    let models = ai::list_ai_models(&settings(AiProvider::Antigravity)).expect("agy models");
    let ids: Vec<&str> = models.iter().map(|model| model.id.as_str()).collect();
    assert_eq!(ids, ["gemini-4-neon-high", "claude-opus-5-5-low"]);
    assert_eq!(models[1].label, "Claude Opus 5.5 (Low)");
    let folder = std::fs::read_to_string(log.join("agy-models.folder")).expect("its folder");
    assert!(
        !Path::new(folder.trim()).starts_with(&root) && !Path::new(folder.trim()).exists(),
        "a folder of its own, gone after: {folder}"
    );
    let models = ai::list_ai_models(&settings(AiProvider::OpenAi)).expect("codex debug models");
    assert_eq!(models[0].id, "gpt-6.3-astra");
    let error = ai::list_ai_models(&settings(AiProvider::Claude)).expect_err("no such command");
    assert!(
        error.starts_with("Claude Code CLI (Anthropic) has no command that lists its models"),
        "{error}"
    );
    assert!(
        started(&log).iter().all(|name| name.ends_with("models")),
        "{:?}",
        started(&log)
    );
}

#[test]
fn ai_provider__a_model_typed_reaches_each_cli_as_it_is_and_their_lists_come_from_them() {
    const NAME: &str =
        "ai_provider__a_model_typed_reaches_each_cli_as_it_is_and_their_lists_come_from_them";
    if std::env::var(CHILD).as_deref() == Ok(NAME) {
        a_model_in_the_child();
        return;
    }
    run_in_a_child(NAME);
}

/// Runs the test `name` again in a process of its own, with the stand-ins first on its PATH and
/// no key in its environment.
fn run_in_a_child(name: &str) {
    let area = TestArea::new();
    let (bin, log, repo) = (area.0.join("bin"), area.0.join("log"), area.0.join("repo"));
    std::fs::create_dir_all(&bin).expect("make bin");
    std::fs::create_dir_all(&log).expect("make the log");
    for name in CLIS {
        stand_in(&bin, name);
    }
    repository(&repo);
    let path = std::env::join_paths(std::iter::once(bin.clone()).chain(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    )))
    .expect("a PATH");
    let mut child = Command::new(std::env::current_exe().expect("test executable"));
    child
        .args(["--exact", name, "--nocapture"])
        .env(CHILD, name)
        .env("PATH", path)
        .env("HOME", &area.0)
        .env("CTRLGIT_AI_LOG", &log)
        .env("CTRLGIT_AI_REPO", &repo);
    for key in [
        "OPENAI_API_KEY",
        "ANTHROPIC_API_KEY",
        "GEMINI_API_KEY",
        "GOOGLE_API_KEY",
        "AI_API_KEY",
    ] {
        child.env_remove(key);
    }
    let output = child.output().expect("run the isolated test");
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("running 1 test"),
        "the child ran {name}"
    );
}
