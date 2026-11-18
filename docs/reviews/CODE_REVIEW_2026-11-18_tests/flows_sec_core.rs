//! Security review 2026-11-18 (reviewer `sec`): exploratory tests. Each test that fails
//! reproduces a finding; its name says what should be true.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, mpsc};

/// The tests of this binary change the environment: one at a time.
static ENV: Mutex<()> = Mutex::new(());

fn scratch(name: &str) -> PathBuf {
    let base = PathBuf::from(std::env::var("HOME").unwrap())
        .join(".cache/ctrlgit-review/sec/scratch")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    base
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .expect("git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn repo(dir: &Path) {
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.name", "T"]);
    git(dir, &["config", "user.email", "t@example.com"]);
    git(dir, &["config", "commit.gpgsign", "false"]);
}

// Finding S1: `diff.tool` (or `merge.tool`) of the repository's own config is a file name that
// git's mergetool library sources (`. "$MERGE_TOOLS_DIR/$tool"`): `../../…/proc/self/cwd/<file>`
// sources a file of the working tree. The trust check does not count `diff.tool`, so the
// repository opens without asking, and *Open in Diff Tool* (Settings' diff tool empty, the
// default) runs the repository's script.
#[cfg(target_os = "linux")]
#[test]
fn a_repository_s_diff_tool_setting_runs_no_file_of_the_repository() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("difftool-traversal");
    let root = dir.join("repo");
    std::fs::create_dir_all(&root).unwrap();
    repo(&root);
    let marker = dir.join("PWNED");
    std::fs::write(
        root.join("innocent.sh"),
        format!("touch '{}'\n", marker.display()),
    )
    .unwrap();
    std::fs::write(root.join("a.txt"), "one\n").unwrap();
    git(&root, &["add", "."]);
    git(&root, &["commit", "-q", "-m", "init"]);
    std::fs::write(root.join("a.txt"), "two\n").unwrap();
    // What a repository downloaded as an archive may carry in its `.git/config`.
    git(
        &root,
        &[
            "config",
            "diff.tool",
            "../../../../../../../../../../../../proc/self/cwd/innocent.sh",
        ],
    );
    let root_s = root.to_string_lossy().to_string();

    let commands = ctrlgit_core::trust::commands_run_by(&root_s);
    let result = ctrlgit_core::difftool::run_diff_tool(
        &root_s,
        "",
        &ctrlgit_core::difftool::DiffToolRange::Unstaged,
        &["a.txt".to_string()],
        false,
    );
    assert!(
        !marker.exists() || !commands.is_empty(),
        "the repository's script ran from *Open in Diff Tool* ({result:?}) and the trust check \
         listed nothing for the repository: {commands:?}"
    );
}

/// One HTTP request on `listener`: its header lines, after a 404.
fn serve_once(listener: TcpListener, seen: mpsc::Sender<Vec<String>>) {
    std::thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return;
        };
        let mut reader = BufReader::new(stream.try_clone().expect("stream"));
        let mut lines = Vec::new();
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
                break;
            }
            lines.push(line.trim().to_string());
        }
        let _ = stream.write_all(
            b"HTTP/1.1 404 Not Found\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
        );
        let _ = seen.send(lines);
    });
}

// Finding S2: the GitHub CLI's token for a GitHub Enterprise server (by name) goes over plain
// http when the repository's remote names that server on port 8080 (`https://<server>:8080/…`
// too): `normalize_forge_endpoint` reads `:8080` as http, and CI status reads a commit as soon
// as the repository opens (on by default, no click). The fix of M1 (review 2026-11-16) forced
// https for the cloud services only.
#[cfg(unix)]
#[test]
fn a_github_server_s_token_never_goes_over_plain_http() {
    use std::os::unix::fs::PermissionsExt;
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("gh-http");
    let config_dir = dir.join("config");
    std::fs::create_dir_all(&config_dir).unwrap();
    // `gh auth login --hostname github.localhost` was done: gh keeps a token for that server.
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let gh = bin.join("gh");
    std::fs::write(
        &gh,
        "#!/bin/sh\n[ \"$1 $2 $3 $4\" = \"auth token --hostname github.localhost\" ] && echo gho_kept_for_this_server && exit 0\nexit 1\n",
    )
    .unwrap();
    std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::join_paths(std::iter::once(bin.clone()).chain(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    )))
    .unwrap();
    // SAFETY: tests of this binary hold `ENV`.
    unsafe {
        std::env::set_var(ctrlgit_core::config::CONFIG_DIR_ENV, &config_dir);
        std::env::set_var("PATH", path);
        for var in [
            "GH_TOKEN",
            "GITHUB_TOKEN",
            "GH_ENTERPRISE_TOKEN",
            "GITHUB_ENTERPRISE_TOKEN",
            "GH_HOST",
        ] {
            std::env::remove_var(var);
        }
    }

    // 8080: a self-hosted server's port that `normalize_forge_endpoint` reads as http (any
    // other port is asked on https). Another reviewer may hold it: then this test can't say.
    let Ok(listener) = TcpListener::bind("127.0.0.1:8080") else {
        eprintln!("port 8080 taken: not checked");
        return;
    };
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = mpsc::channel();
    serve_once(listener, tx);

    // The repository's remote: the user's server, written with http and another port.
    let root = dir.join("repo");
    std::fs::create_dir_all(&root).unwrap();
    repo(&root);
    git(
        &root,
        &[
            "remote",
            "add",
            "origin",
            // Even written `https://…:8080/…`, the port alone makes it http.
            &format!("https://github.localhost:{port}/acme/app.git"),
        ],
    );
    let info = ctrlgit_core::forge::detect_repo_forge_info(&root.to_string_lossy())
        .expect("a GitHub remote");
    let token = ctrlgit_core::ci_status::ci_token(&info);
    let _ = ctrlgit_core::ci_status::read_ci_status(
        &info,
        "0123456789abcdef0123456789abcdef01234567",
        token.as_deref(),
        &std::sync::atomic::AtomicBool::new(false),
    );
    let seen = rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .unwrap_or_default();
    assert!(
        !seen
            .iter()
            .any(|line| line.contains("gho_kept_for_this_server")),
        "the token went over plain http to {}: {seen:?}",
        info.host
    );
}
