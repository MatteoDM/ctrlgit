//! SSH key pairs made and read inside CtrlGit, with the `ssh-key` crate: no `ssh-keygen`
//! process, and so no passphrase on a command line any user of the machine can read.
//!
//! - [`generate_ed25519`] writes a new ed25519 pair in OpenSSH's format, the private half
//!   encrypted with the passphrase (bcrypt-pbkdf, aes256-ctr, as `ssh-keygen` does), readable by
//!   its owner only (`0600`; on Windows an access list with the user alone, which the system's
//!   ssh also requires). It never replaces a file.
//! - [`read_public_key`] and [`check_pair`] read the public half and its fingerprint, from a
//!   `.pub` file or from the private key itself, whose public half OpenSSH keeps unencrypted: no
//!   passphrase is asked.

use std::io::Write;
use std::path::{Path, PathBuf};

use ssh_key::{Algorithm, HashAlg, LineEnding, PrivateKey, PublicKey};

/// What CtrlGit shows of a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyInfo {
    /// `ssh-ed25519`, `ssh-rsa`, `ecdsa-sha2-nistp256`, ...
    pub algorithm: String,
    /// `SHA256:…`, as `ssh-keygen -l` prints it.
    pub fingerprint: String,
    pub comment: String,
    /// The public key as one `authorized_keys` line: what a service is given.
    pub public_line: String,
    /// Whether the private key needs a passphrase; `None` when only the public key was read.
    pub encrypted: Option<bool>,
}

fn info_of(public: &PublicKey, encrypted: Option<bool>) -> Result<KeyInfo, String> {
    Ok(KeyInfo {
        algorithm: public.algorithm().as_str().to_string(),
        fingerprint: public.fingerprint(HashAlg::Sha256).to_string(),
        comment: public.comment().as_str_lossy().to_string(),
        public_line: public
            .to_openssh()
            .map_err(|e| format!("The public key could not be written: {e}"))?,
        encrypted,
    })
}

/// The `.pub` file next to `private_key`, as `ssh-keygen` names it.
pub fn public_path_for(private_key: &Path) -> PathBuf {
    let mut name = private_key.as_os_str().to_os_string();
    name.push(".pub");
    PathBuf::from(name)
}

/// The public key of `path`: a `.pub` file (one `authorized_keys` line) or an OpenSSH private
/// key, encrypted or not.
pub fn read_public_key(path: &Path) -> Result<KeyInfo, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("'{}' could not be read: {e}", path.display()))?;
    if text.contains("PRIVATE KEY") || text.starts_with("PuTTY-User-Key-File") {
        return private_key_public_half(path, &text);
    }
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
        .unwrap_or_default();
    let public = PublicKey::from_openssh(line)
        .map_err(|e| format!("'{}' is not an SSH public key ({e})", path.display()))?;
    info_of(&public, None)
}

fn private_key_public_half(path: &Path, text: &str) -> Result<KeyInfo, String> {
    if text.starts_with("PuTTY-User-Key-File") {
        return Err(format!(
            "'{}' is a PuTTY key: export it in OpenSSH format with PuTTYgen (Conversions → Export OpenSSH key) to use it with git.",
            path.display()
        ));
    }
    if !text.contains("BEGIN OPENSSH PRIVATE KEY") {
        // `BEGIN RSA PRIVATE KEY` and the like: OpenSSH reads them, but their public half is
        // inside the encryption, so it can't be read without the passphrase.
        return Err(format!(
            "'{}' is a private key in an older format (PEM): its public key can't be read without the passphrase. Choose its .pub file.",
            path.display()
        ));
    }
    let private = PrivateKey::from_openssh(text).map_err(|e| {
        format!(
            "'{}' could not be read as a private key ({e})",
            path.display()
        )
    })?;
    info_of(private.public_key(), Some(private.is_encrypted()))
}

/// Whether `private_key` and `public_key` are the two halves of one pair: the public key the
/// private file carries (unencrypted even when the key is) against the `.pub` file. No
/// passphrase is asked. Returns what is known of the pair.
pub fn check_pair(private_key: &Path, public_key: &Path) -> Result<KeyInfo, String> {
    let text = std::fs::read_to_string(private_key)
        .map_err(|e| format!("'{}' could not be read: {e}", private_key.display()))?;
    let private = private_key_public_half(private_key, &text)?;
    let public = read_public_key(public_key)?;
    if private.fingerprint != public.fingerprint {
        return Err(format!(
            "The keys are not a pair: the private key is {} {}, the public key {} {}.",
            private.algorithm, private.fingerprint, public.algorithm, public.fingerprint
        ));
    }
    Ok(KeyInfo {
        comment: if public.comment.is_empty() {
            private.comment
        } else {
            public.comment
        },
        ..private
    })
}

/// Whether `passphrase` opens the encrypted OpenSSH private key at `private_key`: decrypted in
/// process, as ssh would. `false` for a key without a passphrase, a key that can't be read, an
/// older PEM key or a type this build can't decrypt. Takes a moment (the key derivation): call it
/// off the UI thread.
pub fn passphrase_opens(private_key: &Path, passphrase: &str) -> bool {
    let Ok(text) = std::fs::read_to_string(private_key) else {
        return false;
    };
    PrivateKey::from_openssh(&text)
        .ok()
        .filter(PrivateKey::is_encrypted)
        .is_some_and(|key| key.decrypt(passphrase).is_ok())
}

/// Makes a new ed25519 pair at `private_key` and `<private_key>.pub`, with `comment` (often an
/// email) and the private half encrypted with `passphrase` (none when empty). Refuses when
/// either file exists. Takes a moment (the passphrase's key derivation): call it off the UI
/// thread.
pub fn generate_ed25519(
    private_key: &Path,
    comment: &str,
    passphrase: &str,
) -> Result<KeyInfo, String> {
    let public_key = public_path_for(private_key);
    for path in [private_key, public_key.as_path()] {
        if path.exists() {
            return Err(format!(
                "'{}' already exists: choose another name, CtrlGit never replaces a key.",
                path.display()
            ));
        }
    }
    let mut rng = ssh_key::rand_core::UnwrapErr(ssh_key::getrandom::SysRng);
    let mut key = PrivateKey::random(&mut rng, Algorithm::Ed25519)
        .map_err(|e| format!("The key could not be made: {e}"))?;
    key.set_comment(comment.trim());
    // Read before the encryption, which takes the comment inside the encrypted part.
    let info = info_of(key.public_key(), Some(!passphrase.is_empty()))?;
    if !passphrase.is_empty() {
        key = key
            .encrypt(&mut ssh_key::getrandom::SysRng, passphrase)
            .map_err(|e| format!("The key could not be encrypted: {e}"))?;
    }
    let private_text = key
        .to_openssh(LineEnding::LF)
        .map_err(|e| format!("The key could not be written: {e}"))?;

    if let Some(dir) = private_key
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
    {
        create_private_dir(dir)
            .map_err(|e| format!("'{}' could not be created: {e}", dir.display()))?;
    }
    let mut file = create_private_file(private_key)
        .map_err(|e| format!("'{}' could not be created: {e}", private_key.display()))?;
    let written = file
        .write_all(private_text.as_bytes())
        .and_then(|()| file.sync_all());
    drop(file);
    let written = written.and_then(|()| {
        let mut public = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&public_key)?;
        public.write_all(format!("{}\n", info.public_line).as_bytes())
    });
    if let Err(e) = written {
        // Half a pair is no use, and a key in a folder nobody knows of is a leak.
        let _ = std::fs::remove_file(private_key);
        let _ = std::fs::remove_file(&public_key);
        return Err(format!("The key could not be saved: {e}"));
    }
    Ok(info)
}

/// `dir` and its parents, a new `.ssh` readable by its owner only, as ssh wants it.
fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    if dir.is_dir() {
        return Ok(());
    }
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(dir)
}

/// A new file only its owner can read: `0600` on Unix; on Windows an access list with the user
/// alone (no inherited entries), set as the file is created, so it is never readable by others
/// even for a moment. Fails when the file exists.
fn create_private_file(path: &Path) -> std::io::Result<std::fs::File> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
    }
    #[cfg(windows)]
    {
        windows_acl::create_owner_only(path)
    }
}

#[cfg(windows)]
mod windows_acl {
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::FromRawHandle;
    use std::path::Path;

    use windows_sys::Win32::Foundation::{
        CloseHandle, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, LocalFree,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::{
        GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
        TokenUser,
    };
    use windows_sys::Win32::Storage::FileSystem::{CREATE_NEW, CreateFileW, FILE_ATTRIBUTE_NORMAL};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    /// The current user's SID as text (`S-1-5-21-…`).
    fn user_sid() -> std::io::Result<String> {
        // SAFETY: plain Win32 calls on handles and buffers owned here, each checked; the token
        // handle and the string are freed before returning.
        unsafe {
            let mut token: HANDLE = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return Err(std::io::Error::last_os_error());
            }
            let mut size = 0u32;
            GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut size);
            // u64s: TOKEN_USER holds pointers, which want their alignment.
            let mut buffer = vec![0u64; (size as usize).div_ceil(8).max(1)];
            let ok = GetTokenInformation(
                token,
                TokenUser,
                buffer.as_mut_ptr().cast(),
                size,
                &mut size,
            );
            let error = std::io::Error::last_os_error();
            CloseHandle(token);
            if ok == 0 {
                return Err(error);
            }
            let user = &*(buffer.as_ptr() as *const TOKEN_USER);
            let mut text: *mut u16 = std::ptr::null_mut();
            if ConvertSidToStringSidW(user.User.Sid, &mut text) == 0 {
                return Err(std::io::Error::last_os_error());
            }
            let len = (0..).take_while(|&i| *text.add(i) != 0).count();
            let sid = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
            LocalFree(text.cast());
            Ok(sid)
        }
    }

    fn wide(text: &std::ffi::OsStr) -> Vec<u16> {
        text.encode_wide().chain(std::iter::once(0)).collect()
    }

    /// Creates `path` (never an existing file) owned by the user, with an access list that
    /// gives the user full control and nobody else anything, inheriting nothing.
    pub(super) fn create_owner_only(path: &Path) -> std::io::Result<std::fs::File> {
        let sid = user_sid()?;
        // O: owner, D:P a protected (not inherited) list, A;;FA full access to the user.
        let sddl = wide(format!("O:{sid}D:P(A;;FA;;;{sid})").as_ref());
        let path = wide(path.as_os_str());
        // SAFETY: the descriptor is made and freed here; CreateFileW gets valid, terminated
        // strings and a SECURITY_ATTRIBUTES that outlives the call. The handle is owned by the
        // returned File.
        unsafe {
            let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                std::ptr::null_mut(),
            ) == 0
            {
                return Err(std::io::Error::last_os_error());
            }
            let attributes = SECURITY_ATTRIBUTES {
                nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: descriptor,
                bInheritHandle: 0,
            };
            let handle = CreateFileW(
                path.as_ptr(),
                GENERIC_WRITE,
                0,
                &attributes,
                CREATE_NEW,
                FILE_ATTRIBUTE_NORMAL,
                std::ptr::null_mut(),
            );
            let error = std::io::Error::last_os_error();
            LocalFree(descriptor);
            if handle == INVALID_HANDLE_VALUE {
                return Err(error);
            }
            Ok(std::fs::File::from_raw_handle(handle))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_generated_pair_reads_back_as_a_pair_without_its_passphrase() {
        let dir = tempfile_dir("pair");
        let private = dir.join("nested").join("ctrlgit_ed25519");
        let made = generate_ed25519(&private, "me@example.com", "correct horse").unwrap();
        assert_eq!(made.algorithm, "ssh-ed25519");
        assert!(
            made.fingerprint.starts_with("SHA256:"),
            "{}",
            made.fingerprint
        );
        assert_eq!(made.encrypted, Some(true));
        assert!(made.public_line.starts_with("ssh-ed25519 AAAA"));
        assert!(made.public_line.ends_with(" me@example.com"));

        let pair = check_pair(&private, &public_path_for(&private)).unwrap();
        assert_eq!(pair.fingerprint, made.fingerprint);
        assert_eq!(pair.comment, "me@example.com");
        assert_eq!(
            read_public_key(&private).unwrap().fingerprint,
            made.fingerprint
        );
        let text = std::fs::read_to_string(&private).unwrap();
        assert!(text.starts_with("-----BEGIN OPENSSH PRIVATE KEY-----\n"));
        assert!(!text.contains('\r'));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_key_is_never_replaced() {
        let dir = tempfile_dir("exists");
        let private = dir.join("id");
        std::fs::write(public_path_for(&private), "keep me").unwrap();
        let error = generate_ed25519(&private, "", "").unwrap_err();
        assert!(error.contains("already exists"), "{error}");
        assert!(!private.exists());
        assert_eq!(
            std::fs::read_to_string(public_path_for(&private)).unwrap(),
            "keep me"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn halves_of_two_pairs_are_not_a_pair() {
        let dir = tempfile_dir("mismatch");
        let one = dir.join("one");
        let two = dir.join("two");
        generate_ed25519(&one, "", "").unwrap();
        generate_ed25519(&two, "", "").unwrap();
        let error = check_pair(&one, &public_path_for(&two)).unwrap_err();
        assert!(error.contains("not a pair"), "{error}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn keys_ssh_cannot_read_as_they_are_are_explained() {
        let dir = tempfile_dir("formats");
        let ppk = dir.join("key.ppk");
        std::fs::write(&ppk, "PuTTY-User-Key-File-3: ssh-ed25519\n").unwrap();
        assert!(read_public_key(&ppk).unwrap_err().contains("PuTTYgen"));
        let pem = dir.join("id_rsa");
        std::fs::write(&pem, "-----BEGIN RSA PRIVATE KEY-----\nabc\n").unwrap();
        assert!(read_public_key(&pem).unwrap_err().contains(".pub"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn the_private_key_is_readable_by_its_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile_dir("mode");
        let private = dir.join("id");
        generate_ed25519(&private, "", "").unwrap();
        let mode = std::fs::metadata(&private).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let _ = std::fs::remove_dir_all(dir);
    }

    fn tempfile_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit-ssh-keys-{name}-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
}
