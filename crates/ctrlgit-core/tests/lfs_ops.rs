//! Git LFS with the real `git-lfs`: what Settings → Git LFS reads and Pull, against a `file://` remote (its
//! standalone transfer, no server); Prune, against a small server of the tests that says which objects it has.
//! Skipped where git-lfs is not installed.

#![allow(non_snake_case)]

mod common;

use ctrlgit_core::lfs_pointer_oid;
use ctrlgit_core::ops::{get_lfs_state, is_lfs_installed, lfs_locks, lfs_prune, lfs_pull};
use ctrlgit_core::types::{DiffSource, FileChange};
use ctrlgit_core::{read_diff_images_raw_bytes, read_file_image_raw_bytes};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Area(PathBuf);

impl Drop for Area {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn git_env(repo: &Path, args: &[&str], env: &[(&str, String)]) {
    let status = common::git()
        .args(args)
        .current_dir(repo)
        .envs(env.iter().map(|(k, v)| (*k, v.as_str())))
        .status()
        .expect("run git");
    assert!(status.success(), "git {args:?} failed");
}

fn git(repo: &Path, args: &[&str]) {
    git_env(repo, args, &[]);
}

fn area() -> Area {
    let dir = std::env::temp_dir().join(format!(
        "ctrlgit_lfs_{}_{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).expect("create area");
    Area(dir)
}

/// A clone of a bare `origin.git` with `a.bin` in LFS, changed by commits made `days_ago`.
fn lfs_repo(area: &Area, days_ago: &[u64]) -> PathBuf {
    let origin = area.0.join("origin.git");
    let work = area.0.join("work");
    std::fs::create_dir_all(&origin).unwrap();
    std::fs::create_dir_all(&work).unwrap();
    git(&origin, &["init", "-q", "--bare", "-b", "main"]);
    git(&work, &["init", "-q", "-b", "main"]);
    git(&work, &["config", "user.name", "CtrlGit Test"]);
    git(&work, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(&work, &["config", "core.autocrlf", "false"]);
    git(&work, &["lfs", "install", "--local"]);
    git(
        &work,
        &["remote", "add", "origin", &origin.to_string_lossy()],
    );
    git(&work, &["lfs", "track", "*.bin"]);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    for (i, days) in days_ago.iter().enumerate() {
        std::fs::write(work.join("a.bin"), format!("version {i}\n")).unwrap();
        git(&work, &["add", "-A"]);
        let date = format!("{} +0000", now - days * 86_400);
        let env = [
            ("GIT_AUTHOR_DATE", date.clone()),
            ("GIT_COMMITTER_DATE", date),
        ];
        git_env(&work, &["commit", "-qm", &format!("version {i}")], &env);
    }
    git(&work, &["push", "-q", "origin", "main"]);
    work
}

fn local_objects(work: &Path) -> usize {
    fn count(dir: &Path) -> usize {
        std::fs::read_dir(dir).map_or(0, |entries| {
            entries
                .flatten()
                .map(|e| {
                    if e.path().is_dir() {
                        count(&e.path())
                    } else {
                        1
                    }
                })
                .sum()
        })
    }
    count(&work.join(".git").join("lfs").join("objects"))
}

/// The objects of the LFS cache of `work`, by their ids.
fn oids(work: &Path) -> Vec<String> {
    let mut folders = vec![work.join(".git").join("lfs").join("objects")];
    let mut found = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            if entry.path().is_dir() {
                folders.push(entry.path());
            } else {
                found.push(entry.file_name().to_string_lossy().into_owned());
            }
        }
    }
    found.sort();
    found
}

/// A Git LFS server that says which objects it has (`POST …/objects/batch`), and nothing else.
struct Server {
    address: String,
    asked: std::sync::Arc<AtomicU64>,
}

impl Server {
    /// One with the objects `has`; with `None`, one that wants a password for everything.
    fn start(has: Option<Vec<String>>) -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("listen");
        let address = format!("http://{}/lfs", listener.local_addr().expect("an address"));
        let asked = std::sync::Arc::new(AtomicU64::new(0));
        let (count, here) = (asked.clone(), address.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (has, count, here) = (has.clone(), count.clone(), here.clone());
                std::thread::spawn(move || answer(stream, has.as_deref(), &count, &here));
            }
        });
        Self { address, asked }
    }

    fn serves(&self, work: &Path) {
        git(work, &["config", "lfs.url", &self.address]);
    }

    fn asked(&self) -> u64 {
        self.asked.load(Ordering::Relaxed)
    }
}

fn answer(stream: std::net::TcpStream, has: Option<&[String]>, asked: &AtomicU64, here: &str) {
    use std::io::{BufRead, Read, Write};
    let mut reader = std::io::BufReader::new(stream);
    loop {
        let mut request = String::new();
        if reader.read_line(&mut request).unwrap_or(0) == 0 {
            return;
        }
        let mut length = 0;
        loop {
            let mut header = String::new();
            if reader.read_line(&mut header).unwrap_or(0) == 0 {
                return;
            }
            let header = header.trim().to_ascii_lowercase();
            if header.is_empty() {
                break;
            }
            if let Some(value) = header.strip_prefix("content-length:") {
                length = value.trim().parse().expect("a length");
            }
        }
        let mut body = vec![0; length];
        if reader.read_exact(&mut body).is_err() {
            return;
        }
        let (status, body) = match has {
            None => (
                "401 Unauthorized",
                serde_json::json!({"message": "a password"}),
            ),
            Some(_) if !request.contains("/objects/batch") => {
                ("404 Not Found", serde_json::json!({"message": "not here"}))
            }
            Some(has) => {
                asked.fetch_add(1, Ordering::Relaxed);
                let wanted: serde_json::Value = serde_json::from_slice(&body).expect("JSON");
                let objects: Vec<serde_json::Value> = wanted["objects"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|object| {
                        let oid = object["oid"].as_str().unwrap_or_default();
                        let mut said = object.clone();
                        if has.iter().any(|one| one == oid) {
                            said["actions"] =
                                serde_json::json!({"download": {"href": format!("{here}/{oid}")}});
                        } else {
                            said["error"] = serde_json::json!({"code": 404, "message": "no"});
                        }
                        said
                    })
                    .collect();
                (
                    "200 OK",
                    serde_json::json!({"transfer": "basic", "objects": objects}),
                )
            }
        };
        let body = body.to_string();
        let sent = write!(
            reader.get_mut(),
            "HTTP/1.1 {status}\r\nContent-Type: application/vnd.git-lfs+json\r\n\
             WWW-Authenticate: Basic realm=\"tests\"\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        if sent.is_err() {
            return;
        }
    }
}

#[test]
fn the_lfs_state_counts_files_and_pull_downloads_the_missing_ones() {
    if !is_lfs_installed() {
        return;
    }
    let area = area();
    let work = lfs_repo(&area, &[2]);
    let root = work.to_string_lossy().into_owned();
    let state = get_lfs_state(&root);
    assert!(state.has_lfs_attributes);
    assert_eq!(state.tracked_patterns, ["*.bin"]);
    assert_eq!(state.filters_configured, Some(true));
    assert_eq!((state.files, state.files_not_downloaded), (1, 0));
    assert_eq!(
        lfs_locks(&root).expect("a file remote has no locks"),
        Vec::new()
    );

    // A clone that skipped the downloads has only the pointer, until Pull.
    let clone = area.0.join("clone");
    let origin = area.0.join("origin.git").to_string_lossy().into_owned();
    git_env(
        &area.0,
        &["clone", "-q", &origin, "clone"],
        &[("GIT_LFS_SKIP_SMUDGE", "1".to_string())],
    );
    git(&clone, &["lfs", "install", "--local"]);
    let clone_root = clone.to_string_lossy().into_owned();
    let state = get_lfs_state(&clone_root);
    assert_eq!((state.files, state.files_not_downloaded), (1, 1));
    assert!(
        std::fs::read_to_string(clone.join("a.bin"))
            .unwrap()
            .starts_with("version https://git-lfs")
    );

    lfs_pull(&clone_root).expect("git lfs pull");
    assert_eq!(get_lfs_state(&clone_root).files_not_downloaded, 0);
    assert_eq!(
        std::fs::read_to_string(clone.join("a.bin")).unwrap(),
        "version 0\n"
    );
}

#[test]
fn prune_keeps_the_objects_of_the_retention_period() {
    if !is_lfs_installed() {
        return;
    }
    let area = area();
    // Version 0 is only needed to show the change made 50 days ago, 10 days before the last one.
    let work = lfs_repo(&area, &[100, 50, 40]);
    let server = Server::start(Some(oids(&work)));
    server.serves(&work);
    let root = work.to_string_lossy().into_owned();
    assert_eq!(local_objects(&work), 3);

    // A commit's two versions are the files, from the LFS cache, not the pointers git stores.
    let head = String::from_utf8(
        common::git()
            .args(["rev-parse", "HEAD"])
            .current_dir(&work)
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    let source = DiffSource::Commit {
        hash: head.trim().to_string(),
        parent: None,
    };
    let file = FileChange {
        status: "M".into(),
        path: "a.bin".into(),
        old_path: None,
    };
    let (old, new) = read_diff_images_raw_bytes(&root, &source, &file);
    assert_eq!(
        (old.as_deref(), new.as_deref()),
        (Some(&b"version 1\n"[..]), Some(&b"version 2\n"[..]))
    );

    lfs_prune(&root, 30, false).expect("prune keeping 30 days");
    assert_eq!(
        local_objects(&work),
        3,
        "30 days reach the change made 50 days ago"
    );

    lfs_prune(&root, 5, false).expect("prune keeping 5 days");
    assert_eq!(local_objects(&work), 2, "5 days keep the last change only");
    assert_eq!(
        std::fs::read_to_string(work.join("a.bin")).unwrap(),
        "version 2\n"
    );
}

/// Needs no git-lfs: git stores the pointer as any text, and the file is put in the LFS cache.
#[test]
fn the_file_view_reads_an_image_in_lfs_from_its_cache() {
    let area = area();
    let root = area.0.to_string_lossy().into_owned();
    git(&area.0, &["init", "-q", "-b", "main"]);
    git(&area.0, &["config", "user.name", "CtrlGit Test"]);
    git(
        &area.0,
        &["config", "user.email", "ctrlgit@example.invalid"],
    );
    git(&area.0, &["config", "core.autocrlf", "false"]);
    let oid = "4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393";
    let pointer = format!("version https://git-lfs.github.com/spec/v1\noid sha256:{oid}\nsize 5\n");
    std::fs::write(area.0.join("pic.png"), &pointer).unwrap();
    git(&area.0, &["add", "pic.png"]);
    git(&area.0, &["commit", "-qm", "pic"]);
    assert_eq!(
        read_file_image_raw_bytes(&root, "pic.png").as_deref(),
        Some(pointer.as_bytes()),
        "not in the cache"
    );

    let cached = area
        .0
        .join(".git")
        .join("lfs")
        .join("objects")
        .join(&oid[0..2])
        .join(&oid[2..4]);
    std::fs::create_dir_all(&cached).unwrap();
    std::fs::write(cached.join(oid), "image").unwrap();
    assert_eq!(
        read_file_image_raw_bytes(&root, "pic.png").as_deref(),
        Some(&b"image"[..]),
        "the pointer on disk"
    );
    std::fs::remove_file(area.0.join("pic.png")).unwrap();
    assert_eq!(
        read_file_image_raw_bytes(&root, "pic.png").as_deref(),
        Some(&b"image"[..]),
        "the committed pointer"
    );
    assert_eq!(read_file_image_raw_bytes(&root, "gone.png"), None);
}

#[test]
fn an_lfs_pointer_is_recognised() {
    let oid = "4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393";
    let pointer =
        format!("version https://git-lfs.github.com/spec/v1\noid sha256:{oid}\nsize 12345\n");
    assert_eq!(lfs_pointer_oid(pointer.as_bytes()), Some(oid));
    assert_eq!(
        lfs_pointer_oid(b"version https://git-lfs.github.com/spec/v1\noid sha256:short\nsize 1\n"),
        None
    );
    assert_eq!(lfs_pointer_oid(b"just a file"), None);
}

/// LFS-1: git LFS does not know what git's own autostash holds, so a prune deletes for good the only
/// copy of the LFS files changed before a pull that stopped. Refused before git-lfs runs, so this
/// needs none: from the worktree that stopped, and from any other of the repository.
#[test]
fn lfs_prune__waits_for_a_stopped_pull() {
    let area = area();
    let work = area.0.join("work");
    std::fs::create_dir_all(&work).unwrap();
    git(&work, &["init", "-q", "-b", "main"]);
    git(&work, &["config", "user.name", "CtrlGit Test"]);
    git(&work, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(&work, &["commit", "-q", "--allow-empty", "-m", "base"]);
    git(&work, &["worktree", "add", "-q", "../linked"]);
    let linked = area.0.join("linked");
    let refused = |root: &Path| {
        let error = lfs_prune(&root.to_string_lossy(), 30, false);
        match error {
            Err(ctrlgit_core::AppError::Refused(why)) => {
                assert!(why.starts_with("Nothing was pruned: "), "{why}");
                why.contains("set aside")
            }
            _ => false,
        }
    };
    assert!(!refused(&work), "nothing is set aside");

    // As a pull stopped on a conflict, or stopped by an error, leaves them.
    git(&work, &["update-ref", "MERGE_AUTOSTASH", "HEAD"]);
    assert!(refused(&work));
    assert!(refused(&linked), "the objects are of every worktree");
    git(&work, &["update-ref", "-d", "MERGE_AUTOSTASH"]);
    assert!(!refused(&work));

    // A rebase, in the linked worktree.
    let rebase = work.join(".git/worktrees/linked/rebase-merge");
    std::fs::create_dir_all(&rebase).unwrap();
    std::fs::write(rebase.join("autostash"), "0\n").unwrap();
    assert!(refused(&work));
}

/// BIGREPO-4 and LFS-4: what only the reflog or a detached worktree has, and the server never got, stays;
/// what the server has goes, from there too. Without an answer, or with a password asked, everything stays.
#[test]
fn lfs_prune__keeps_what_the_server_does_not_have() {
    if !is_lfs_installed() {
        return;
    }
    let area = area();
    let work = lfs_repo(&area, &[100, 50, 40]);
    let root = work.to_string_lossy().into_owned();
    let pushed = oids(&work);
    // A commit undone, and one of a worktree on no branch: neither was pushed.
    let old = [
        ("GIT_AUTHOR_DATE", "1600000000 +0000".to_string()),
        ("GIT_COMMITTER_DATE", "1600000000 +0000".to_string()),
    ];
    std::fs::write(work.join("a.bin"), "undone\n").unwrap();
    git_env(&work, &["commit", "-qam", "undone"], &old);
    git(&work, &["reset", "-q", "--hard", "HEAD~1"]);
    let linked = area.0.join("linked");
    let folder = linked.to_string_lossy().into_owned();
    git(&work, &["worktree", "add", "-q", "--detach", &folder]);
    std::fs::write(linked.join("a.bin"), "detached, step one\n").unwrap();
    git_env(&linked, &["commit", "-qam", "one"], &old);
    std::fs::write(linked.join("a.bin"), "detached, step two\n").unwrap();
    git_env(&linked, &["commit", "-qam", "two"], &old);
    let all = oids(&work);
    assert_eq!((pushed.len(), all.len()), (3, 6));

    // Nobody there; then a server that wants a password, which the prune after a fetch does not ask for.
    git(&work, &["config", "lfs.url", "http://127.0.0.1:9/lfs"]);
    let _ = lfs_prune(&root, 1, false);
    assert_eq!(oids(&work), all, "no answer");
    Server::start(None).serves(&work);
    let _ = lfs_prune(&root, 1, true);
    assert_eq!(oids(&work), all, "a password");

    let server = Server::start(Some(pushed.clone()));
    server.serves(&work);
    let said = lfs_prune(&root, 1, true).expect("pruned");
    assert!(server.asked() > 0, "{said}");
    let left = oids(&work);
    assert!(
        all.iter()
            .filter(|oid| !pushed.contains(oid))
            .all(|oid| left.contains(oid)),
        "{said}"
    );
    assert!(left.len() < all.len(), "what the server has goes: {said}");
}

/// A remote on disk: git-lfs takes every object for there without looking, and deletes it. Refused; so with
/// a transfer agent of one's own.
#[test]
fn lfs_prune__is_refused_where_no_server_answers() {
    if !is_lfs_installed() {
        return;
    }
    let area = area();
    let work = lfs_repo(&area, &[100, 50, 40]);
    let root = work.to_string_lossy().into_owned();
    let refused = |why: &str| {
        let error = lfs_prune(&root, 1, false).expect_err(why).to_string();
        assert!(error.starts_with("Nothing was pruned: "), "{error}");
        assert!(error.contains(why), "{error}");
        assert_eq!(local_objects(&work), 3);
    };
    refused("'origin' is a folder, not a server");
    git(&work, &["config", "lfs.url", "http://127.0.0.1:9/lfs"]);
    git(&work, &["config", "lfs.standalonetransferagent", "mine"]);
    refused("through 'mine'");
    git(&work, &["config", "--unset", "lfs.standalonetransferagent"]);
    git(&work, &["config", "--unset", "lfs.url"]);
    git(&work, &["remote", "rename", "origin", "other"]);
    refused("no Git LFS server is known for 'origin'");

    // The remote git-lfs asks is the last value; an agent of another address is not asked.
    git(
        &work,
        &["remote", "add", "origin", "https://example.invalid/r.git"],
    );
    git(&work, &["config", "lfs.pruneremotetocheck", "origin"]);
    git(
        &work,
        &["config", "--add", "lfs.pruneremotetocheck", "other"],
    );
    refused("'other' is a folder, not a server");
    git(&work, &["config", "--unset-all", "lfs.pruneremotetocheck"]);
    git(&work, &["config", "lfs.url", "http://127.0.0.1:9/lfs"]);
    let elsewhere = "lfs.https://elsewhere.invalid/.standalonetransferagent";
    git(&work, &["config", elsewhere, "mine"]);
    if let Err(error) = lfs_prune(&root, 1, true) {
        assert!(!error.to_string().contains("'mine'"), "{error}");
    }
    assert_eq!(local_objects(&work), 3, "nobody answers");
    // One of this address, whatever its path: git-lfs has rules of its own for which it takes.
    let here = "lfs.http://127.0.0.1:9/r.standalonetransferagent";
    git(&work, &["config", here, "ours"]);
    refused("through 'ours'");
}

/// LFS-6: a push without hooks uploads the LFS files first also when only a folder's `.gitattributes`
/// names them.
#[test]
fn hooks_retry_without_hooks__knows_the_lfs_patterns_of_a_folder() {
    let area = area();
    let work = area.0.join("work");
    std::fs::create_dir_all(work.join("art")).unwrap();
    git(&work, &["init", "-q", "-b", "main"]);
    let hook = work.join(".git").join("hooks").join("pre-push");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    std::fs::write(&hook, "#!/bin/sh\nexec lefthook run pre-push\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let needs = || {
        let root = work.to_string_lossy().into_owned();
        ctrlgit_core::hooks::push_needs_lfs_upload(&root, &ctrlgit_core::hooks::active_hooks(&root))
    };
    std::fs::write(work.join("art").join(".gitattributes"), "*.txt text\n").unwrap();
    git(&work, &["add", "-A"]);
    assert!(!needs());
    std::fs::write(
        work.join("art").join(".gitattributes"),
        "*.psd filter=lfs diff=lfs merge=lfs -text\n",
    )
    .unwrap();
    git(&work, &["add", "-A"]);
    assert!(needs());
}

/// RESTOREFILE-10: Track keeps the lines of a `.gitattributes` the sparse checkout left out.
#[test]
fn lfs_track__keeps_the_lines_of_a_gitattributes_the_sparse_checkout_left_out() {
    if !is_lfs_installed() {
        return;
    }
    let area = area();
    let work = lfs_repo(&area, &[2]);
    git(&work, &["config", "core.sparseCheckout", "true"]);
    git(&work, &["config", "core.sparseCheckoutCone", "false"]);
    let patterns = work.join(".git").join("info").join("sparse-checkout");
    std::fs::write(patterns, "/a.bin\n").unwrap();
    git(&work, &["read-tree", "-mu", "HEAD"]);
    let attributes = work.join(".gitattributes");
    assert!(!attributes.exists(), "left out");
    ctrlgit_core::ops::lfs_track(&work.to_string_lossy(), "*.psd").expect("tracked");
    let text = std::fs::read_to_string(&attributes).unwrap();
    assert!(text.contains("*.bin") && text.contains("*.psd"), "{text}");
}
