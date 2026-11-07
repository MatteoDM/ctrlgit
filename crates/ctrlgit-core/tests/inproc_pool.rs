//! The in-process reader keeps a repository open (handles with their caches) until the app lets
//! go of it, and opens it again when it is read after that.

use std::path::{Path, PathBuf};
use std::process::Command;

fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(args)
        .status()
        .expect("run git");
    assert!(status.success(), "git {args:?}");
}

fn repo(base: &Path, name: &str) -> PathBuf {
    let dir = base.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    std::fs::write(dir.join("f.txt"), format!("{name}\n")).unwrap();
    git(&dir, &["add", "f.txt"]);
    git(&dir, &["commit", "-q", "-m", name]);
    dunce(&dir)
}

fn dunce(dir: &Path) -> PathBuf {
    let canonical = dir.canonicalize().unwrap();
    // Windows: the verbatim prefix git and the app don't use.
    PathBuf::from(canonical.to_string_lossy().trim_start_matches(r"\\?\"))
}

#[test]
fn a_repository_let_go_of_leaves_the_pool_and_is_read_again() {
    let base = std::env::temp_dir().join(format!("ctrlgit_inproc_pool_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let roots: Vec<String> = ["one", "two", "three"]
        .iter()
        .map(|name| repo(&base, name).to_string_lossy().into_owned())
        .collect();
    for root in &roots {
        ctrlgit_core::git::inproc::set_enabled(true);
        let detail = ctrlgit_core::repo::get_commit_detail(root, "HEAD").expect("read in process");
        assert!(detail.is_some());
    }
    let pooled = ctrlgit_core::git::inproc::pooled_repositories();
    for root in &roots {
        assert!(
            pooled.contains(&PathBuf::from(root)),
            "{root} in {pooled:?}"
        );
    }

    ctrlgit_core::git::inproc::forget_repository(&roots[0]);
    ctrlgit_core::git::inproc::forget_repository(&roots[1]);
    let pooled = ctrlgit_core::git::inproc::pooled_repositories();
    assert!(!pooled.contains(&PathBuf::from(&roots[0])));
    assert!(!pooled.contains(&PathBuf::from(&roots[1])));
    assert!(pooled.contains(&PathBuf::from(&roots[2])));

    // Read again after: opened again, same answer.
    let detail = ctrlgit_core::repo::get_commit_detail(&roots[0], "HEAD")
        .unwrap()
        .unwrap();
    assert_eq!(detail.subject, "one");
    assert!(ctrlgit_core::git::inproc::pooled_repositories().contains(&PathBuf::from(&roots[0])));
    let _ = std::fs::remove_dir_all(&base);
}
