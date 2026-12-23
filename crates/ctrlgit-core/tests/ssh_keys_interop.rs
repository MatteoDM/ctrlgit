//! The keys CtrlGit makes are keys OpenSSH takes: `ssh-keygen -y` reads the public half back with
//! the right passphrase only, and accepts the private file's permissions (the system's OpenSSH on
//! Windows refuses a key other users can read). Every `ssh-keygen` found is tried: the one on
//! PATH, Git for Windows' and the system's on Windows. With none, the test says so and passes.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::git::exec::find_system_git;
use ctrlgit_core::ssh::keys::{
    generate_ed25519, passphrase_opens, public_path_for, read_public_key,
};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn ssh_keygens() -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    if let Ok(path) = which_ssh_keygen() {
        found.push(path);
    }
    #[cfg(windows)]
    {
        // Git for Windows: <root>\cmd\git.exe or <root>\mingw64\bin\git.exe → <root>\usr\bin.
        if let Ok(git) = find_system_git() {
            for root in git.ancestors().skip(1).take(3) {
                let keygen = root.join("usr").join("bin").join("ssh-keygen.exe");
                if keygen.is_file() {
                    found.push(keygen);
                    break;
                }
            }
        }
        let system = PathBuf::from(r"C:\Windows\System32\OpenSSH\ssh-keygen.exe");
        if system.is_file() {
            found.push(system);
        }
    }
    #[cfg(not(windows))]
    let _ = find_system_git;
    found.sort();
    found.dedup();
    found
}

fn which_ssh_keygen() -> Result<PathBuf, ()> {
    let path = std::env::var_os("PATH").ok_or(())?;
    for dir in std::env::split_paths(&path) {
        for name in ["ssh-keygen", "ssh-keygen.exe"] {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }
    Err(())
}

/// What `ssh-keygen -y` prints for `key` with `passphrase`, or why it refused.
fn public_half(keygen: &Path, key: &Path, passphrase: &str) -> Result<String, String> {
    let mut child = Command::new(keygen)
        .args(["-y", "-P", passphrase, "-f"])
        .arg(key)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("start ssh-keygen");
    // Refused the passphrase given, the system's OpenSSH on Windows (9.5p2) waits for another
    // one, whatever its standard input, when its output is not a terminal: the test never
    // ended. Still waiting after a while, it is a refusal only when it said so first.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while child.try_wait().expect("wait for ssh-keygen").is_none() {
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            let output = child.wait_with_output().expect("read ssh-keygen");
            let said = String::from_utf8_lossy(&output.stderr).trim().to_string();
            assert!(
                said.contains("incorrect passphrase"),
                "{} still running after 10 s: {said:?}",
                keygen.display()
            );
            return Err(said);
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let output = child.wait_with_output().expect("read ssh-keygen");
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

#[test]
fn ssh_keygen_reads_a_generated_key_with_its_passphrase_only() {
    let keygens = ssh_keygens();
    if keygens.is_empty() {
        eprintln!("no ssh-keygen found: skipped");
        return;
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "ctrlgit_ssh_keys_interop_{}_{nanos}",
        std::process::id()
    ));
    let encrypted = dir.join("with_passphrase");
    let plain = dir.join("without_passphrase");
    let made = generate_ed25519(&encrypted, "ctrlgit@example.invalid", "s3cret pass").unwrap();
    let made_plain = generate_ed25519(&plain, "", "").unwrap();
    let public_line = std::fs::read_to_string(public_path_for(&encrypted)).unwrap();
    // The type and key, without the comment, which `ssh-keygen -y` may print differently.
    let key_of = |line: &str| {
        line.split_whitespace()
            .take(2)
            .collect::<Vec<_>>()
            .join(" ")
    };

    for keygen in &keygens {
        eprintln!("trying {}", keygen.display());
        let read = public_half(keygen, &encrypted, "s3cret pass")
            .unwrap_or_else(|e| panic!("{}: {e}", keygen.display()));
        assert_eq!(
            key_of(&read),
            key_of(&made.public_line),
            "{}",
            keygen.display()
        );
        assert_eq!(key_of(&public_line), key_of(&read));
        let refused = public_half(keygen, &encrypted, "wrong");
        assert!(refused.is_err(), "{}: {refused:?}", keygen.display());
        let read =
            public_half(keygen, &plain, "").unwrap_or_else(|e| panic!("{}: {e}", keygen.display()));
        assert_eq!(key_of(&read), key_of(&made_plain.public_line));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A key made by CtrlGit 0.34.1 for this test (`ssh-key` 0.7.0-rc.12, 16 rounds of bcrypt); it
/// opens nothing.
const MADE_BY_0_34: &str = "\
-----BEGIN OPENSSH PRIVATE KEY-----\n\
b3BlbnNzaC1rZXktdjEAAAAACmFlczI1Ni1jdHIAAAAGYmNyeXB0AAAAGAAAABCzMLD/IV\n\
e1D0M3AGeimKdXAAAAEAAAAAEAAAAzAAAAC3NzaC1lZDI1NTE5AAAAINrI7Yqq+ShJd2Sd\n\
fSygw5zTWV/ElK0fkq/Y/Juyx5c6AAAAoHwdzO870rT2cKrbeelKXmV1tP2kHfOdSQcPQS\n\
JLvMQtLBlvs3j5wTTaKCMcYvC9EM6ZtHsPdEP/2w5nepyqT8QneW9J9jLjXhGSaVEWH+DX\n\
I0D2OtwMQdZyjpapdc58//oLGU7Z4sW376NWN/b5gBFg8sOsiSCX/dtGyGQNRTBNFjeeNi\n\
zZHIb27zY1mMIOvknc0VDrim7Re7XOHdlzBdU=\n\
-----END OPENSSH PRIVATE KEY-----\n";

/// Keys made before the default of 32 rounds (`ssh-key` 0.7.0) keep their 16 and still open, with
/// their passphrase only, and read as the same key; a new one has 32.
#[test]
fn ssh_generate_key__a_key_made_by_an_earlier_version_still_opens() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "ctrlgit_ssh_keys_earlier_{}_{nanos}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let key = dir.join("made_by_0_34");
    std::fs::write(&key, MADE_BY_0_34).unwrap();
    assert!(passphrase_opens(&key, "an old passphrase"));
    assert!(!passphrase_opens(&key, "another passphrase"));
    let rounds = |text: &str| match ssh_key::PrivateKey::from_openssh(text)
        .expect("a private key")
        .kdf()
    {
        ssh_key::Kdf::Bcrypt { rounds, .. } => *rounds,
        other => panic!("not encrypted with bcrypt: {other:?}"),
    };
    assert_eq!(rounds(MADE_BY_0_34), 16);
    let new = dir.join("new");
    generate_ed25519(&new, "", "a new passphrase").expect("a new key");
    assert_eq!(rounds(&std::fs::read_to_string(&new).unwrap()), 32);
    let read = read_public_key(&key).expect("its public half");
    assert_eq!(read.encrypted, Some(true));
    assert!(
        read.public_line.starts_with(
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINrI7Yqq+ShJd2SdfSygw5zTWV/ElK0fkq/Y/Juyx5c6"
        ),
        "{}",
        read.public_line
    );
    let _ = std::fs::remove_dir_all(&dir);
}
