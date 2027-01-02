//! Tags, their signatures, and tags on remotes.

use super::*;

pub fn create_tag(
    root: &str,
    name: &str,
    at: &str,
    message: Option<&str>,
    sign: bool,
) -> AppResult<()> {
    not_an_option(name, "tag name")?;
    not_an_option(at, "revision")?;
    super::letter_case::refuse_taken_in_another_case(root, "refs/tags/", name, None)?;
    // `git tag t b` takes a tag `b` before the branch `b` the menu meant.
    let at = &named_revision(root, at);
    let mut args = vec!["tag"];
    if sign {
        args.push("-s");
    }
    if let Some(msg) = message {
        if !sign {
            args.push("-a");
        }
        args.push("-m");
        args.push(msg);
    } else if sign {
        args.push("-m");
        args.push("");
    }
    args.push(name);
    args.push(at);
    git_exec(root, &args)?;
    Ok(())
}

/// Reads detailed information for a local tag, including annotation and cryptographic signature.
pub fn read_tag_detail(root: &str, tag_name: &str) -> AppResult<TagDetail> {
    not_an_option(tag_name, "tag name")?;
    let format = "%(refname:short)%00%(objecttype)%00%(objectname)%00%(*objectname)%00%(taggername)%00%(taggeremail)%00%(taggerdate:iso)%00%(contents:subject)%00%(contents:body)%00%(contents:signature)%00%(*objecttype)";
    let ref_spec = format!("refs/tags/{tag_name}");
    let output = git_exec(
        root,
        &["for-each-ref", &format!("--format={format}"), &ref_spec],
    )?;
    let line = output.trim();
    if line.is_empty() {
        return Err(AppError::GitError(format!("Tag '{tag_name}' not found")));
    }
    let parts: Vec<&str> = line.split('\0').collect();
    if parts.len() < 11 {
        return Err(AppError::GitError(format!(
            "Unexpected tag format for '{tag_name}'"
        )));
    }

    let name = parts[0].to_string();
    let obj_type = parts[1];
    let obj_hash = parts[2].to_string();
    let mut peeled = parts[3].to_string();
    // Before Git 2.44 `%(*objectname)` peels a tag once: a tag of a tag gave the inner tag (the
    // targeted review of 0.32, minor 24). Its type says so with every git, and only then one
    // process more peels it to the end, so there is no branch by version.
    if parts[10].trim_end() == "tag" {
        peeled = git_exec(
            root,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("{ref_spec}^{{}}"),
            ],
        )?
        .trim()
        .to_string();
    }
    let tagger_name = if parts[4].is_empty() {
        None
    } else {
        Some(parts[4].to_string())
    };
    let tagger_email = if parts[5].is_empty() {
        None
    } else {
        Some(parts[5].trim_matches(|c| c == '<' || c == '>').to_string())
    };
    let tagger_date = if parts[6].is_empty() {
        None
    } else {
        Some(parts[6].to_string())
    };
    let subject = parts[7];
    let body = parts[8];
    let signature_block = parts[9].trim();

    let is_annotated = obj_type == "tag";
    let is_signed = !signature_block.is_empty();
    let target_commit = if !peeled.is_empty() {
        peeled
    } else {
        obj_hash.clone()
    };

    let on_a_commit = parts[10].trim_end() == "commit" || obj_type == "commit";
    let no_commit = match on_a_commit {
        true => None,
        false => crate::repo::no_commit(root, &target_commit)?,
    };

    let message = if is_annotated {
        let mut full_msg = String::new();
        if !subject.is_empty() {
            full_msg.push_str(subject);
        }
        if !body.is_empty() {
            if !full_msg.is_empty() {
                full_msg.push_str(
                    "

",
                );
            }
            full_msg.push_str(body);
        }
        if full_msg.is_empty() {
            None
        } else {
            Some(full_msg)
        }
    } else {
        None
    };

    let (signature_status, signature_signer, signature_key) = if is_signed {
        match crate::git::exec::git_exec_with_stderr(root, &["verify-tag", "-v", tag_name]) {
            Ok((stdout, stderr)) => {
                let combined = format!("{stderr}\n{stdout}");
                let (signer, key) = parse_verify_tag_output(&combined);
                (SignatureStatus::Good, signer, key)
            }
            Err(AppError::GitError(err_msg)) => {
                let err_lower = err_msg.to_lowercase();
                let (signer, key) = parse_verify_tag_output(&err_msg);
                let status =
                    if err_lower.contains("untrusted") || err_lower.contains("unknown validity") {
                        SignatureStatus::GoodUntrusted
                    } else if err_lower.contains("expired") {
                        SignatureStatus::Expired
                    } else if err_lower.contains("revoked") {
                        SignatureStatus::RevokedKey
                    } else if err_lower.contains("bad signature") {
                        SignatureStatus::Bad
                    } else {
                        SignatureStatus::Error
                    };
                (status, signer, key)
            }
            Err(_) => (SignatureStatus::Error, None, None),
        }
    } else {
        (SignatureStatus::None, None, None)
    };

    Ok(TagDetail {
        name,
        hash: obj_hash,
        target_commit,
        no_commit,
        is_annotated,
        is_signed,
        tagger_name,
        tagger_email,
        tagger_date,
        message,
        signature_status,
        signature_signer,
        signature_key,
    })
}

/// Whether each of `hashes` is signed and how its signature verifies (`%G?`, checked by git
/// with gpg or ssh-keygen as configured): one `git log --no-walk` for all of them. Checking a
/// signature starts a process per signed commit, which is why the graph asks only for the rows
/// on screen instead of the whole history.
pub fn signature_statuses(
    root: &str,
    hashes: &[String],
) -> AppResult<Vec<(String, SignatureStatus)>> {
    // Unsigned commits are known in process: only the signed ones reach git.
    let signed: Vec<String>;
    let mut answers = Vec::new();
    let hashes = if crate::git::inproc::enabled()
        && let Ok(flags) = crate::git::inproc::signed_commits(root, hashes)
    {
        signed = hashes
            .iter()
            .zip(flags)
            .filter_map(|(hash, is_signed)| {
                if !is_signed {
                    answers.push((hash.clone(), SignatureStatus::None));
                }
                is_signed.then(|| hash.clone())
            })
            .collect();
        &signed[..]
    } else {
        hashes
    };
    if hashes.is_empty() {
        return Ok(answers);
    }
    let mut input = hashes.join("\n");
    input.push('\n');
    let out = git_exec_stdin(
        root,
        &["log", "--no-walk=unsorted", "--stdin", "--format=%H%x1f%G?"],
        &input,
    )?;
    answers.extend(out.lines().filter_map(|line| {
        let (hash, flag) = line.split_once('\x1f')?;
        Some((
            hash.trim().to_string(),
            SignatureStatus::from_flag(flag.chars().next().unwrap_or('N')),
        ))
    }));
    Ok(answers)
}

fn parse_verify_tag_output(output: &str) -> (Option<String>, Option<String>) {
    let mut signer = None;
    let mut key = None;
    for line in output.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix(r#"Good "git" signature for "#)
            && let Some((s, k)) = rest.split_once(" with ")
        {
            signer = Some(s.trim().to_string());
            if let Some((_, key_val)) = k.split_once(" key ") {
                key = Some(key_val.trim().to_string());
            }
        }
        if let Some(rest) = trimmed.strip_prefix("gpg: Good signature from ") {
            signer = Some(rest.trim_matches(|c| c == '"' || c == ' ').to_string());
        }
        if let Some(idx) = trimmed.find("using RSA key ") {
            key = Some(trimmed[idx + 14..].trim().to_string());
        } else if let Some(idx) = trimmed.find("using ED25519 key ") {
            key = Some(trimmed[idx + 18..].trim().to_string());
        }
    }
    (signer, key)
}

/// `word` as a shell reads it whole: in single quotes when it has a character that means
/// something there (`#12-fix` starts a comment, `fix(ui)` is a syntax error, `v1;rm` is two commands: git
/// takes them all, and a name comes from whoever made it).
pub fn shell_word(word: &str) -> String {
    let plain = |c: char| c.is_alphanumeric() || "/._-+@%=,:".contains(c);
    if word.chars().all(plain) {
        word.to_string()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

/// Deletes the tag `name` here and says what brings it back, with its message and its signature: the id git
/// prints is the tag's own.
pub fn delete_tag(root: &str, name: &str) -> AppResult<String> {
    not_an_option(name, "tag name")?;
    let out = git_exec(root, &["tag", "-d", name])?;
    Ok(match super::branch::was_at(&out) {
        Some(was) => format!(
            "Deleted tag '{name}' (git tag {} {was} brings it back)",
            shell_word(name)
        ),
        None => format!("Deleted tag '{name}'"),
    })
}

/// Pushes tag `name` to [`tag_remote`]; returns that remote.
pub fn push_tag(root: &str, name: &str) -> AppResult<String> {
    not_an_option(name, "tag name")?;
    let remote = tag_remote(root)?;
    git_exec(root, &["push", &remote, &format!("refs/tags/{name}")])?;
    if let Ok(commit) = git_exec(root, &["rev-parse", &format!("{name}^{{commit}}")]) {
        let _ = crate::remote_tags::remember_remote_tag(root, &remote, name, commit.trim());
    }
    Ok(remote)
}

/// Recreates a local tag from a remote, e.g. one that was deleted only locally.
pub fn fetch_remote_tag(root: &str, remote: &str, tag: &str) -> AppResult<NotEntered> {
    not_an_option(remote, "remote")?;
    not_an_option(tag, "tag name")?;
    let refspec = format!("refs/tags/{tag}:refs/tags/{tag}");
    let (fetched, left) = with_submodules(root, false, || {
        git_exec(root, &["fetch", "--no-write-fetch-head", remote, &refspec])
    });
    fetched.map(|_| left)
}

/// Deletes tag `tag_name` from `remote`, or from [`tag_remote`] when `remote` is empty.
pub fn delete_remote_tag(root: &str, remote: &str, tag_name: &str) -> AppResult<()> {
    not_an_option(remote, "remote")?;
    not_an_option(tag_name, "tag name")?;
    let remote = match remote.trim() {
        "" => tag_remote(root)?,
        remote => remote.to_string(),
    };
    let tag = tag_name.trim();
    if !tag.is_empty() {
        git_exec(
            root,
            &["push", &remote, "--delete", &format!("refs/tags/{tag}")],
        )?;
        let _ = crate::remote_tags::forget_remote_tag(root, &remote, tag);
    }
    Ok(())
}
