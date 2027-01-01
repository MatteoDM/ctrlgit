use crate::types::*;
use std::collections::{HashMap, HashSet};

pub const FIELD_SEP: char = '\x1f';
pub const LOG_FORMAT: &str = "%H%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%s%x1f%b";
pub const DETAIL_FORMAT: &str =
    "%H%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%cn%x1f%ce%x1f%ct%x1f%G?%x1f%GS%x1f%GK%x1f%B";
pub const STASH_FORMAT: &str = "%H%x1f%gd%x1f%gs%x1f%at%x1f%P";
pub const REF_FORMAT: &str = "%(refname)%1f%(objectname)%1f%(*objectname)%1f%(upstream)%1f%(upstream:remotename)%1f%(upstream:remoteref)%1f%(upstream:track)%1f%(HEAD)%1f%(objecttype)%1f%(*objecttype)";

/// Parses output from `git log -z --format=LOG_FORMAT` into `Vec<Commit>`.
pub fn parse_log(output: &str) -> Vec<Commit> {
    output
        .split('\0')
        .filter(|rec| !rec.trim().is_empty())
        .filter_map(|rec| {
            let parts: Vec<&str> = rec.split(FIELD_SEP).collect();
            if parts.len() < 5 {
                return None;
            }
            let hash = parts[0].to_string();
            let parents = if parts[1].is_empty() {
                Vec::new()
            } else {
                parts[1].split(' ').map(|s| s.to_string()).collect()
            };
            let author = parts[2].to_string();
            let email = parts[3].to_string();
            let date = parts[4].parse::<i64>().unwrap_or(0);
            let subject = parts.get(5).copied().unwrap_or("").to_string();
            let description = description_preview(parts.get(6).copied().unwrap_or(""));

            Some(Commit {
                hash,
                parents,
                author,
                email,
                date,
                subject,
                description,
            })
        })
        .collect()
}

/// How much of a description a row keeps: the graph holds one per commit in memory, and more
/// than this doesn't fit a line.
const DESCRIPTION_PREVIEW_BYTES: usize = 200;

/// The description of a commit (`%b`) as one line for a list, cut to a bounded length. The
/// `Signed-off-by:`-like trailers say nothing about the change, so a description of only those
/// gives nothing to show.
pub fn description_preview(description: &str) -> String {
    let is_by_trailer = |line: &str| {
        line.split_once(':')
            .is_some_and(|(key, _)| !key.contains(' ') && key.to_ascii_lowercase().ends_with("-by"))
    };
    on_one_line(description.lines().filter(|line| !is_by_trailer(line)))
}

/// A line of a message for a list: its spaces joined, cut to the length of a preview.
pub(crate) fn bounded_line(line: &str) -> String {
    on_one_line(std::iter::once(line))
}

fn on_one_line<'a>(lines: impl Iterator<Item = &'a str>) -> String {
    let mut preview = String::new();
    for word in lines.flat_map(str::split_whitespace) {
        if !preview.is_empty() {
            preview.push(' ');
        }
        preview.push_str(word);
        if preview.len() >= DESCRIPTION_PREVIEW_BYTES {
            let end = (0..=DESCRIPTION_PREVIEW_BYTES)
                .rev()
                .find(|&end| preview.is_char_boundary(end))
                .unwrap_or(0);
            preview.truncate(end);
            return preview;
        }
    }
    preview
}

/// Parses detailed commit output using `DETAIL_FORMAT`.
pub fn parse_commit_detail(output: &str, files: Vec<FileChange>) -> Option<CommitDetail> {
    let parts: Vec<&str> = output.split(FIELD_SEP).collect();
    if parts.len() < 9 {
        return None;
    }
    let hash = parts[0].to_string();
    let parents = if parts[1].is_empty() {
        Vec::new()
    } else {
        parts[1].split(' ').map(|s| s.to_string()).collect()
    };
    let author = parts[2].to_string();
    let email = parts[3].to_string();
    let date = parts[4].parse::<i64>().unwrap_or(0);
    let committer = parts[5].to_string();
    let committer_email = parts[6].to_string();
    let commit_date = parts[7].parse::<i64>().unwrap_or(0);
    let (signature_status, signer, key, body_parts) = if parts.len() >= 12 {
        let flag = parts[8].chars().next().unwrap_or('N');
        let status = SignatureStatus::from_flag(flag);
        let signer = if parts[9].trim().is_empty() {
            None
        } else {
            Some(parts[9].trim().to_string())
        };
        let key = if parts[10].trim().is_empty() {
            None
        } else {
            Some(parts[10].trim().to_string())
        };
        (status, signer, key, &parts[11..])
    } else {
        (SignatureStatus::None, None, None, &parts[8..])
    };

    // `git show -z` ends the record with a NUL; it is not part of the message.
    let body = body_parts
        .join(&FIELD_SEP.to_string())
        .trim_end_matches('\0')
        .trim()
        .to_string();
    let subject = body.lines().next().unwrap_or("").to_string();

    Some(CommitDetail {
        hash,
        parents,
        author,
        email,
        date,
        subject,
        committer,
        committer_email,
        commit_date,
        body,
        files,
        untracked: None,
        signature_status,
        signer,
        key,
    })
}

/// Parses `git status --porcelain=v1 -z` into a `WorkingState`.
pub fn parse_status(output: &str) -> WorkingState {
    let tokens: Vec<&str> = output.split('\0').collect();
    let mut staged = Vec::new();
    let mut unstaged = Vec::new();
    let mut conflicts = Vec::new();

    let conflict_codes: HashSet<&str> = ["DD", "AU", "UD", "UA", "DU", "AA", "UU"]
        .into_iter()
        .collect();

    let mut i = 0;
    while i < tokens.len() {
        let entry = tokens[i];
        if entry.len() < 3 {
            i += 1;
            continue;
        }

        let index_char = entry.chars().next().unwrap_or(' ');
        let worktree_char = entry.chars().nth(1).unwrap_or(' ');
        // git writes two ASCII status letters and a space; anything else is not a status line.
        let Some(path) = entry.get(3..).map(str::to_string) else {
            i += 1;
            continue;
        };

        // A rename or copy is followed by its old path, in either column: git pairs an
        // intent-to-add file with a deleted one in the working tree (` R new\0old`).
        let mut old_path = None;
        let renamed = |c: char| c == 'R' || c == 'C';
        if (renamed(index_char) || renamed(worktree_char)) && i + 1 < tokens.len() {
            i += 1;
            old_path = Some(tokens[i].to_string());
        }

        let code = format!("{}{}", index_char, worktree_char);

        if index_char == '?' {
            unstaged.push(FileChange {
                status: "?".to_string(),
                path,
                old_path: None,
            });
        } else if conflict_codes.contains(code.as_str()) {
            conflicts.push(FileChange {
                status: "C".to_string(),
                path,
                old_path: None,
            });
        } else {
            // The old path belongs to the column that renamed.
            let (staged_old, unstaged_old) = if renamed(index_char) {
                (old_path, None)
            } else {
                (None, old_path)
            };
            if index_char != ' ' {
                staged.push(FileChange {
                    status: index_char.to_string(),
                    path: path.clone(),
                    old_path: staged_old,
                });
            }
            if worktree_char != ' ' {
                unstaged.push(FileChange {
                    status: worktree_char.to_string(),
                    path,
                    old_path: unstaged_old,
                });
            }
        }

        i += 1;
    }

    WorkingState {
        staged,
        unstaged,
        conflicts,
        assume_unchanged: Vec::new(),
        skip_worktree: Vec::new(),
        git_view_out_of_date: false,
        work_inside_submodules: Vec::new(),
        hidden_submodules: Vec::new(),
        nested_repositories: Vec::new(),
        nested_without_commit: Vec::new(),
        nested_where_files_were: Vec::new(),
        index_stamp: None,
    }
}

#[derive(Debug, Clone, Default)]
pub struct ParsedRefs {
    pub branches: Vec<Branch>,
    pub remote_branches: Vec<NamedRef>,
    pub tags: Vec<NamedRef>,
    /// The remote references no list shows ([`RepoState::unlisted_tips`]).
    pub unlisted: Vec<NamedRef>,
    /// [`RepoState::refs_on_no_commit`].
    pub on_no_commit: Vec<RefOnNoCommit>,
}

/// Parses `git for-each-ref --format=REF_FORMAT` output.
pub fn parse_refs(output: &str) -> ParsedRefs {
    let mut branches = Vec::new();
    let mut remote_branches = Vec::new();
    let mut tags = Vec::new();
    let mut unlisted = Vec::new();
    let mut on_no_commit = Vec::new();

    for line in output.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split(FIELD_SEP).collect();
        if parts.is_empty() {
            continue;
        }

        let refname = parts[0];
        let hash = parts.get(1).copied().unwrap_or("").to_string();
        let peeled = parts.get(2).copied().unwrap_or("");
        let upstream = parts.get(3).copied().unwrap_or("");
        let remote = parts.get(4).copied().unwrap_or("");
        let remote_ref = parts.get(5).copied().unwrap_or("");
        let track = parts.get(6).copied().unwrap_or("");
        let head = parts.get(7).copied().unwrap_or("");
        // Through the tags between, as the id.
        let kind = parts.get(if peeled.is_empty() { 8 } else { 9 });
        let names = match kind.copied() {
            Some("tree") => Some(NoCommit::Folder),
            Some("blob") => Some(NoCommit::File),
            _ => None,
        };
        on_no_commit.extend(names.map(|names| RefOnNoCommit {
            name: refname.to_string(),
            names,
        }));

        if let Some(branch_name) = refname.strip_prefix("refs/heads/") {
            let mut upstream_info = None;
            if !upstream.is_empty() {
                let ahead = extract_number(track, "ahead");
                let behind = extract_number(track, "behind");
                let gone = track.contains("gone");

                let upstream_name = upstream
                    .trim_start_matches("refs/remotes/")
                    .trim_start_matches("refs/heads/")
                    .to_string();
                let clean_branch = remote_ref.trim_start_matches("refs/heads/").to_string();

                upstream_info = Some(Upstream {
                    name: upstream_name,
                    remote: remote.to_string(),
                    branch: clean_branch,
                    ahead,
                    behind,
                    gone,
                });
            }

            branches.push(Branch {
                name: branch_name.to_string(),
                hash,
                current: head == "*",
                upstream: upstream_info,
            });
        } else if let Some(remote_name) = refname.strip_prefix("refs/remotes/") {
            if !remote_name.ends_with("/HEAD") {
                remote_branches.push(NamedRef {
                    name: remote_name.to_string(),
                    hash,
                });
            } else {
                unlisted.push(NamedRef {
                    name: remote_name.to_string(),
                    hash,
                });
            }
        } else if let Some(tag_name) = refname.strip_prefix("refs/tags/") {
            let tag_hash = if !peeled.is_empty() {
                peeled.to_string()
            } else {
                hash
            };
            tags.push(NamedRef {
                name: tag_name.to_string(),
                hash: tag_hash,
            });
        }
    }

    ParsedRefs {
        branches,
        remote_branches,
        tags,
        unlisted,
        on_no_commit,
    }
}

pub fn parse_branches(output: &str) -> Vec<Branch> {
    parse_refs(output).branches
}

pub fn parse_tags(output: &str) -> Vec<NamedRef> {
    parse_refs(output).tags
}

/// Parses `git stash list -z --format=STASH_FORMAT` output.
pub fn parse_stashes(output: &str) -> Vec<Stash> {
    output
        .split('\0')
        .filter(|s| !s.trim().is_empty())
        .filter_map(|rec| {
            let parts: Vec<&str> = rec.split(FIELD_SEP).collect();
            if parts.len() < 4 {
                return None;
            }
            let mut parents = parts
                .get(4)
                .map(|p| p.split_whitespace().map(str::to_string).collect::<Vec<_>>())
                .unwrap_or_default()
                .into_iter();
            let parent_hash = parents.next();
            Some(Stash {
                hash: parts[0].to_string(),
                r#ref: parts[1].to_string(),
                message: parts[2].to_string(),
                date: parts[3].parse::<i64>().unwrap_or(0),
                parent_hash,
                snapshot_parents: parents.collect(),
            })
        })
        .collect()
}

/// Parses `git remote` output into a list of remote names.
pub fn parse_remotes(output: &str) -> Vec<String> {
    output
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Parses  output into detailed remote entries with fetch and push URLs.
pub fn parse_remotes_v(output: &str) -> Vec<RemoteDetail> {
    let mut names = Vec::new();
    let mut map: HashMap<String, (Option<String>, Option<String>)> = HashMap::new();

    for line in output.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 3 {
            let name = parts[0].to_string();
            let url = parts[1].to_string();
            let kind = parts[2];
            if !map.contains_key(&name) {
                names.push(name.clone());
            }
            let entry = map.entry(name).or_insert((None, None));
            if kind.contains("fetch") {
                entry.0 = Some(url);
            } else if kind.contains("push") {
                entry.1 = Some(url);
            }
        }
    }

    names
        .into_iter()
        .map(|name| {
            let (fetch_url, push_url) = map.remove(&name).unwrap_or((None, None));
            RemoteDetail {
                name,
                fetch_url,
                push_url,
            }
        })
        .collect()
}

/// Parses `git worktree list --porcelain`, with `-z` (each line ends with a NUL, a record with
/// one more) or without it (git before 2.36: lines and records end with line breaks). A value
/// is read as git writes it, never trimmed: a folder named with spaces at its ends keeps them.
pub fn parse_worktrees(output: &str, current_root: &str) -> Vec<Worktree> {
    let mut worktrees = Vec::new();
    let nul = output.contains('\0');
    // A line break of the old format may come as CRLF through a pipe on Windows.
    let output: std::borrow::Cow<str> = if !nul && output.contains("\r\n") {
        output.replace("\r\n", "\n").into()
    } else {
        output.into()
    };
    let (record_end, line_end) = if nul { ("\0\0", '\0') } else { ("\n\n", '\n') };
    let blocks = output
        .split(record_end)
        .filter(|block| block.split(line_end).any(|line| !line.is_empty()));

    for (index, block) in blocks.enumerate() {
        let mut fields = HashMap::new();
        for line in block.split(line_end) {
            if line.is_empty() {
                continue;
            }
            match line.split_once(' ') {
                Some((label, value)) => fields.insert(label, value),
                None => fields.insert(line, ""),
            };
        }

        let path = match fields.get("worktree") {
            Some(&p) if !p.is_empty() => p.to_string(),
            _ => continue,
        };

        if fields.contains_key("bare") {
            continue;
        }

        let hash = fields.get("HEAD").copied().unwrap_or("").to_string();
        let branch = fields
            .get("branch")
            .map(|b| b.trim_start_matches("refs/heads/").to_string());
        let prunable = fields.contains_key("prunable");
        let locked = if fields.contains_key("locked") {
            let reason = fields.get("locked").copied().unwrap_or("").to_string();
            Some(reason)
        } else {
            None
        };

        let current = path.replace('\\', "/").to_lowercase()
            == current_root.replace('\\', "/").to_lowercase();

        worktrees.push(Worktree {
            path,
            hash,
            branch,
            current,
            main: index == 0,
            prunable,
            changes: None,
            locked,
            operation: None,
            held_branches: Vec::new(),
        });
    }

    worktrees
}

/// The first letter of a `--name-status` code (`R100` → `R`), whatever the code holds.
fn first_letter(code: &str) -> String {
    code.chars().next().map(String::from).unwrap_or_default()
}

/// Parses `--name-status` diff output (supporting both newline and null separated formats).
pub fn parse_diff_stat(output: &str) -> Vec<FileChange> {
    let mut results = Vec::new();
    if output.contains('\0') {
        let tokens: Vec<&str> = output.split('\0').filter(|s| !s.is_empty()).collect();
        let mut i = 0;
        while i < tokens.len() {
            let status_code = tokens[i];
            i += 1;
            if status_code.starts_with('R') || status_code.starts_with('C') {
                if i + 1 < tokens.len() {
                    let old_path = tokens[i].to_string();
                    let new_path = tokens[i + 1].to_string();
                    i += 2;
                    results.push(FileChange {
                        status: first_letter(status_code),
                        path: new_path,
                        old_path: Some(old_path),
                    });
                }
            } else if i < tokens.len() {
                let path = tokens[i].to_string();
                i += 1;
                results.push(FileChange {
                    status: status_code.chars().next().unwrap_or('M').to_string(),
                    path,
                    old_path: None,
                });
            }
        }
    } else {
        for line in output.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.is_empty() || parts[0].trim().is_empty() {
                continue;
            }
            let status = parts[0].trim();
            if (status.starts_with('R') || status.starts_with('C')) && parts.len() >= 3 {
                results.push(FileChange {
                    status: first_letter(status),
                    path: parts[2].trim().to_string(),
                    old_path: Some(parts[1].trim().to_string()),
                });
            } else if parts.len() >= 2 {
                results.push(FileChange {
                    status: first_letter(status),
                    path: parts[1].trim().to_string(),
                    old_path: None,
                });
            }
        }
    }
    results
}

/// Parses `git blame --incremental` or `--porcelain`.
pub fn parse_blame(output: &str) -> Vec<BlameLine> {
    let mut lines = Vec::new();
    let mut commits: HashMap<String, (String, i64, String, bool)> = HashMap::new();
    let mut current_hash = String::new();

    for line in output.lines() {
        // A line of the file: it can look like anything, also like the line of a commit.
        if line.starts_with('\t') {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.is_empty() {
            continue;
        }

        // Check for commit hash line: 40/64 hex chars followed by line numbers
        if parts[0].len() >= 40 && parts.len() >= 4 && parts[1].parse::<usize>().is_ok() {
            current_hash = parts[0].to_string();
            let _orig_line = parts[1].parse::<usize>().unwrap_or(0);
            let final_line = parts[2].parse::<usize>().unwrap_or(1);
            let num_lines = parts[3].parse::<usize>().unwrap_or(1);

            let is_committed = !current_hash.chars().all(|c| c == '0');
            commits
                .entry(current_hash.clone())
                .or_insert_with(|| (String::new(), 0, String::new(), is_committed));

            // Expand lines vector if needed
            while lines.len() < final_line - 1 + num_lines {
                lines.push(BlameLine {
                    hash: String::new(),
                    author: String::new(),
                    date: 0,
                    summary: String::new(),
                    committed: false,
                    previous: None,
                });
            }

            for idx in (final_line - 1)..(final_line - 1 + num_lines) {
                if idx < lines.len() {
                    lines[idx].hash = current_hash.clone();
                    lines[idx].committed = is_committed;
                }
            }
        } else if !current_hash.is_empty()
            && let Some(entry) = commits.get_mut(&current_hash)
        {
            if let Some(author) = line.strip_prefix("author ") {
                entry.0 = author.trim().to_string();
            } else if let Some(time_str) = line.strip_prefix("author-time ") {
                entry.1 = time_str.trim().parse::<i64>().unwrap_or(0);
            } else if let Some(summary) = line.strip_prefix("summary ") {
                entry.2 = summary.trim().to_string();
            }
        }
    }

    // Fill in author, date, and summary for all lines
    for item in &mut lines {
        if let Some(meta) = commits.get(&item.hash) {
            item.author = meta.0.clone();
            item.date = meta.1;
            item.summary = meta.2.clone();
            item.committed = meta.3;
        }
    }

    lines
}

/// Parses the unified diff of a single file into `FileHunks`.
pub fn parse_hunks(output: &str) -> FileHunks {
    let mut lines: Vec<&str> = output.lines().collect();
    if lines.last().map(|l| l.is_empty()).unwrap_or(false) {
        lines.pop();
    }

    let first_hunk = lines.iter().position(|l| l.starts_with("@@"));
    let (header_lines, hunk_lines) = match first_hunk {
        Some(idx) => (&lines[..idx], &lines[idx..]),
        None => (lines.as_slice(), [].as_slice()),
    };

    let prelude = if !header_lines.is_empty() {
        format!("{}\n", header_lines.join("\n"))
    } else {
        String::new()
    };

    let binary = header_lines
        .iter()
        .any(|l| l.starts_with("Binary files") || l.starts_with("GIT binary patch"));

    let mut hunks = Vec::new();
    let mut current_hunk: Option<Hunk> = None;

    for line in hunk_lines {
        if line.starts_with("@@") {
            if let Some(hunk) = current_hunk.take() {
                hunks.push(hunk);
            }
            current_hunk = Some(Hunk {
                header: line.to_string(),
                lines: Vec::new(),
            });
        } else if let Some(ref mut hunk) = current_hunk {
            hunk.lines.push(line.to_string());
        }
    }
    if let Some(hunk) = current_hunk {
        hunks.push(hunk);
    }

    FileHunks {
        prelude,
        hunks,
        binary,
    }
}

/// Parses multiple file patches from `git diff` output.
pub fn parse_patch(files: &[FileChange], output: &str, limit: usize) -> Option<Vec<FilePatch>> {
    let parts: Vec<&str> = output
        .split("diff --git ")
        .filter(|p| !p.trim().is_empty())
        .collect();

    let mut patches = Vec::new();
    let mut sent = 0;

    for (i, file) in files.iter().enumerate() {
        if i >= parts.len() {
            break;
        }
        let diff_part = format!("diff --git {}", parts[i]);
        let file_hunks = parse_hunks(&diff_part);

        let mut added = 0;
        let mut removed = 0;
        let mut total_lines = file_hunks.hunks.len();

        for hunk in &file_hunks.hunks {
            total_lines += hunk.lines.len();
            for l in &hunk.lines {
                if l.starts_with('+') {
                    added += 1;
                } else if l.starts_with('-') {
                    removed += 1;
                }
            }
        }

        let fits = sent + total_lines <= limit;
        if fits {
            sent += total_lines;
        }

        patches.push(FilePatch {
            file: file.clone(),
            added,
            removed,
            binary: file_hunks.binary,
            hunks: if fits { Some(file_hunks.hunks) } else { None },
        });
    }

    Some(patches)
}

/// Parses `git config --get-regexp` of [`IDENTITY_CONFIG_PATTERN`] into `Identity`: who
/// commits, and how the commits are signed.
pub fn parse_identity(output: &str) -> Identity {
    let mut identity = Identity::default();
    let (mut comment_string, mut comment_char) = (None, None);
    for line in output.lines() {
        if let Some(rest) = line.strip_prefix("user.name ") {
            identity.name = rest.trim().to_string();
        } else if let Some(rest) = line.strip_prefix("user.email ") {
            identity.email = rest.trim().to_string();
        } else if let Some(rest) = line.strip_prefix("user.signingkey ") {
            identity.signing_key = rest.trim().to_string();
        } else if let Some(rest) = line.strip_prefix("gpg.format ") {
            identity.signing_format = rest.trim().to_lowercase();
        } else if line == "commit.gpgsign" {
            // A key with no value is true, as git reads it.
            identity.sign_commits = true;
        } else if let Some(rest) = line.strip_prefix("commit.gpgsign ") {
            identity.sign_commits = config_value_is_true(rest.trim());
        } else if let Some(rest) = line.strip_prefix("commit.template ") {
            identity.commit_template_path = rest.trim().to_string();
        } else if let Some(rest) = line.strip_prefix("core.commentstring ") {
            comment_string = Some(rest.to_string());
        } else if let Some(rest) = line.strip_prefix("core.commentchar ") {
            comment_char = Some(rest.to_string());
        } else if let Some(rest) = line.strip_prefix("core.hookspath ") {
            identity.hooks_path = rest.trim().to_string();
        }
    }
    // `core.commentString` wins over `core.commentChar`, as `ops::comment_string` reads them.
    identity.comment_string = comment_string.or(comment_char).unwrap_or_default();
    identity
}

/// The keys `git config --get-regexp` reads for [`parse_identity`]: who commits, how the
/// commits are signed, the template their message starts from, and where the hooks that run
/// around a commit are (`core.hooksPath`); and where the other names of the authors are
/// (`git::mailmap`).
pub const IDENTITY_CONFIG_PATTERN: &str = "^(user\\.(name|email|signingkey)|gpg\\.format|commit\\.(gpgsign|template)|core\\.(comment(char|string)|hookspath)|mailmap\\.(blob|file))$";

/// A boolean of git's configuration as git reads it: `true`, `yes`, `on` or a number other
/// than 0; anything else (`false`, `no`, `off`, `0`, empty) is false.
pub fn config_value_is_true(value: &str) -> bool {
    let value = value.to_ascii_lowercase();
    match value.as_str() {
        "true" | "yes" | "on" => true,
        _ => value.parse::<i64>().is_ok_and(|number| number != 0),
    }
}

/// Parses `git for-each-ref refs/bisect` into (good, bad, skipped).
pub fn parse_bisect_refs(output: &str) -> (Vec<String>, Option<String>, Vec<String>) {
    let mut good = Vec::new();
    let mut bad = None;
    let mut skipped = Vec::new();

    for line in output.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 2 {
            continue;
        }
        let refname = parts[0];
        let hash = parts[1].to_string();

        if refname == "refs/bisect/bad" {
            bad = Some(hash);
        } else if refname.starts_with("refs/bisect/good-") {
            good.push(hash);
        } else if refname.starts_with("refs/bisect/skip-") {
            skipped.push(hash);
        }
    }

    (good, bad, skipped)
}

fn extract_number(text: &str, keyword: &str) -> i32 {
    let pattern = format!("{} ", keyword);
    if let Some(idx) = text.find(&pattern) {
        let rest = &text[idx + pattern.len()..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        digits.parse::<i32>().unwrap_or(0)
    } else {
        0
    }
}

/// Whether a `status.showUntrackedFiles` value hides the untracked files: `no`, or a false
/// boolean (git 2.46 takes booleans there). `normal` and `all` list them; CtrlGit always lists
/// them file by file.
pub fn hides_untracked_files(value: Option<&str>) -> bool {
    value.is_some_and(|value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "no" | "false" | "off" | "0"
        )
    })
}

/// [`STATUS_ARGS`] with the untracked files hidden, for `status.showUntrackedFiles=no`.
pub const STATUS_ARGS_NO_UNTRACKED: &[&str] = &[
    "status",
    "--porcelain=v1",
    "-z",
    "--untracked-files=no",
    "--ignore-submodules=dirty",
];

/// Arguments of the `git status` call that feeds the working-tree view.
pub const STATUS_ARGS: &[&str] = &[
    "status",
    "--porcelain=v1",
    "-z",
    "--untracked-files=all",
    "--ignore-submodules=dirty",
];

/// Lists the submodules declared in `.gitmodules` with their sync state.
pub fn detect_submodules(root: &str) -> Vec<Submodule> {
    if !std::path::Path::new(root).join(".gitmodules").exists() {
        return Vec::new();
    }
    let status = crate::git::exec::git_exec(
        root,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=no",
            "--ignore-submodules=dirty",
        ],
    )
    .unwrap_or_default();
    detect_submodules_with_status(root, &parse_status(&status))
}

/// Same as [`detect_submodules`], reusing a `git status` result the caller already has, and
/// looking inside every checked-out submodule for uncommitted work.
pub fn detect_submodules_with_status(root: &str, working: &WorkingState) -> Vec<Submodule> {
    read_submodules(root, working, true, None)
}

/// What of a submodule's own working tree is looked at, after `submodule.<name>.ignore`
/// (`all` and `dirty`: nothing, `untracked`: the tracked files, else everything, as
/// `git status` does).
/// Ordered from looking at less to looking at more: a nested submodule is looked at no more
/// than the one holding it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SubmoduleLook {
    Nothing,
    Tracked,
    All,
}

impl SubmoduleLook {
    pub fn from_ignore(ignore: Option<&str>) -> Self {
        match ignore
            .map(|value| value.trim().to_ascii_lowercase())
            .as_deref()
        {
            Some("all") | Some("dirty") => SubmoduleLook::Nothing,
            Some("untracked") => SubmoduleLook::Tracked,
            _ => SubmoduleLook::All,
        }
    }
}

/// The status of a checked-out submodule's own working tree, as [`crate::repo::working_status`]
/// reads the parent's (in process when it can), or `None` when it is not checked out or can't
/// be read. Nothing is read for [`SubmoduleLook::Nothing`].
pub fn submodule_worktree_status(root: &str, path: &str, look: SubmoduleLook) -> Option<String> {
    if look == SubmoduleLook::Nothing {
        return None;
    }
    let sub_root = std::path::Path::new(root).join(path);
    if !sub_root.join(".git").exists() {
        return None;
    }
    crate::repo::working_status(&sub_root.to_string_lossy())
        .inspect_err(|e| log::debug!("status of submodule {path} failed: {e}"))
        .ok()
        .and_then(|status| with_nested_work(&sub_root, status, look, false, 1))
}

/// The statuses of several checked-out submodules, a few at a time, read in process only (the
/// refresh tick's: never a git process per submodule every few seconds). One that can't be read
/// in process is left out.
pub fn submodule_worktree_statuses(
    root: &str,
    looks: &[(String, SubmoduleLook)],
) -> HashMap<String, String> {
    crate::worker_pool::map(looks, |(path, look)| {
        if *look == SubmoduleLook::Nothing {
            return None;
        }
        let sub_root = std::path::Path::new(root).join(path);
        // A panic of the reader, in the submodule or one nested in it, leaves out that submodule
        // alone.
        std::panic::catch_unwind(|| {
            let status = crate::git::inproc::status_porcelain(&sub_root.to_string_lossy())
                .inspect_err(|e| log::debug!("in-process status of submodule {path}: {e}"))
                .ok()?;
            // A nested submodule that can't be read in process leaves the whole one out: the
            // refresh keeps what it found before.
            with_nested_work(&sub_root, status, *look, true, 1)
        })
        .unwrap_or_else(|_| {
            log::warn!("the reader of submodule {path} panicked");
            None
        })
        .map(|status| (path.clone(), status))
    })
    .into_iter()
    .flatten()
    .collect()
}

/// How deep submodules nested in submodules are looked into for uncommitted work (here, by a
/// discard and by a deletion alike).
pub(crate) const NESTED_SUBMODULE_DEPTH: usize = 8;

/// A submodule's status, `status` (read with `--ignore-submodules=dirty`), with the work inside
/// the submodules nested in it added as `git status` reports it there: ` M <path>` for one with
/// changed files and `?? <path>/` for one with untracked files ("modified content" and
/// "untracked content" one level up), and a nested one at another commit left out when its
/// `ignore` is `all`. Each nested submodule is looked at as its own `submodule.<name>.ignore`
/// says, and never more than the one holding it (`look`). Lines only counted
/// ([`submodule_dirt`]), never acted on. `in_process_only` reads nothing with a git process (the
/// refresh tick's) and gives `None` when a nested submodule can't be read so, for the caller to
/// keep what it found before; otherwise what can't be read is left out. Costs one probe of
/// `.gitmodules` for a submodule without nested ones.
fn with_nested_work(
    sub_root: &std::path::Path,
    status: String,
    look: SubmoduleLook,
    in_process_only: bool,
    depth: usize,
) -> Option<String> {
    if depth > NESTED_SUBMODULE_DEPTH || !sub_root.join(".gitmodules").exists() {
        return Some(status);
    }
    let root = sub_root.to_string_lossy();
    let nested = match declared_submodules(&root, in_process_only) {
        Some(nested) => nested,
        None if in_process_only => return None,
        None => return Some(status),
    };
    let listed: HashSet<String> = {
        let working = parse_status(&status);
        working
            .staged
            .into_iter()
            .chain(working.unstaged)
            .chain(working.conflicts)
            .map(|file| file.path)
            .collect()
    };
    // The submodule's own `status.showUntrackedFiles=no` hides the untracked content of the ones
    // nested in it from its `git status`, so from the parent's too (git then reads them with
    // `ignore_untracked_in_submodules`). Read only for a submodule with nested ones.
    let look = if look > SubmoduleLook::Tracked && untracked_hidden_in(&root, in_process_only)? {
        SubmoduleLook::Tracked
    } else {
        look
    };
    let mut status = status;
    for (path, ignore) in nested {
        if listed.contains(&path) {
            // At another commit: `ignore = all` (exactly, as git compares it) hides that too,
            // not a commit staged for it or a conflict.
            if ignore.as_deref() == Some("all") {
                status = without_worktree_change(&status, &path);
            }
            continue;
        }
        let look = look.min(SubmoduleLook::from_ignore(ignore.as_deref()));
        let nested_root = sub_root.join(&path);
        if look == SubmoduleLook::Nothing || !nested_root.join(".git").exists() {
            continue;
        }
        let nested_root_str = nested_root.to_string_lossy();
        let read = if in_process_only {
            crate::git::inproc::status_porcelain(&nested_root_str).ok()
        } else {
            crate::repo::working_status(&nested_root_str).ok()
        };
        let Some(nested_status) = read else {
            log::debug!("status of nested submodule {path} could not be read");
            if in_process_only {
                return None;
            }
            continue;
        };
        let nested_status = with_nested_work(
            &nested_root,
            nested_status,
            look,
            in_process_only,
            depth + 1,
        )?;
        let (changed, untracked) = count_submodule_changes(&nested_status, look);
        if changed > 0 {
            status.push_str(&format!(" M {path}\0"));
        }
        if untracked.unwrap_or(0) > 0 {
            status.push_str(&format!("?? {path}/\0"));
        }
    }
    Some(status)
}

/// Whether the repository at `root` hides its untracked files from its status
/// (`status.showUntrackedFiles`, [`crate::repo::untracked_files_hidden`]); with
/// `in_process_only`, `None` when that can't be read without a git process.
fn untracked_hidden_in(root: &str, in_process_only: bool) -> Option<bool> {
    if !in_process_only {
        return Some(crate::repo::untracked_files_hidden(root));
    }
    crate::git::inproc::config_string(root, "status.showUntrackedFiles")
        .ok()
        .map(|value| hides_untracked_files(value.as_deref()))
}

/// `status` (`git status --porcelain=v1 -z`) without the working-tree column of `path`'s
/// entry: `XY` becomes `X ` (gone when nothing is staged); a conflict stays as it is.
fn without_worktree_change(status: &str, path: &str) -> String {
    const CONFLICTS: [&str; 7] = ["DD", "AU", "UD", "UA", "DU", "AA", "UU"];
    let mut out = String::with_capacity(status.len());
    let mut tokens = status.split('\0').peekable();
    while let Some(entry) = tokens.next() {
        if entry.is_empty() {
            continue;
        }
        let code = entry.get(..2).unwrap_or("");
        let renamed = code.contains(['R', 'C']);
        let old = if renamed { tokens.next() } else { None };
        let mut entry = entry.to_string();
        if entry.get(3..) == Some(path) && !CONFLICTS.contains(&code) {
            if code.starts_with(' ') {
                continue;
            }
            entry.replace_range(1..2, " ");
        }
        out.push_str(&entry);
        out.push('\0');
        if let Some(old) = old {
            out.push_str(old);
            out.push('\0');
        }
    }
    out
}

/// Whether `path`, from a `.gitmodules`, names a folder inside its repository: relative, without
/// `.` or `..` parts or a drive. One that leaves it (`../..`, an absolute path, from a
/// third-party submodule's `.gitmodules`) would have CtrlGit read, and discard in, another
/// repository; git itself only acts on the gitlinks of the index.
pub(crate) fn is_path_inside(path: &str) -> bool {
    !path.is_empty()
        && !std::path::Path::new(path).is_absolute()
        && !path.contains(':')
        && path
            .split(['/', '\\'])
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

/// The submodules of the repository at `root` (a submodule, for the ones nested in it), `(path,
/// ignore)`: declared in its `.gitmodules`, inside it ([`is_path_inside`]) and gitlinks of its
/// index, as git takes them, with `submodule.<name>.ignore` from its own configuration winning.
/// `None` when they can't be read (without a git process, for `in_process_only`).
pub(crate) fn declared_submodules(
    root: &str,
    in_process_only: bool,
) -> Option<Vec<(String, Option<String>)>> {
    let in_process = crate::git::inproc::enabled();
    let output = gitmodules_listing(root, in_process_only)?;
    let mut declared = parse_gitmodules_output(&output);
    declared.retain(|_, d| is_path_inside(&d.path));
    if declared.is_empty() {
        return Some(Vec::new());
    }
    let paths: Vec<&str> = declared.values().map(|d| d.path.as_str()).collect();
    let gitlinks = match in_process
        .then(|| crate::git::inproc_state::index_gitlinks(root, &paths).ok())
        .flatten()
    {
        Some(gitlinks) => gitlinks,
        None if in_process_only => return None,
        None => {
            let pathspecs: Vec<String> = paths
                .iter()
                .map(|path| format!(":(literal){path}"))
                .collect();
            // In as few commands as fit on a command line: past Windows' limit, with hundreds
            // of submodules, none was found and the push went on unchecked.
            let mut gitlinks = HashSet::new();
            for batch in crate::git::exec::command_line_runs(&pathspecs) {
                let mut args = vec!["ls-files", "-s", "-z", "--"];
                args.extend(batch.iter().map(String::as_str));
                gitlinks.extend(
                    crate::git::exec::git_exec(root, &args)
                        .ok()?
                        .split('\0')
                        .filter_map(|entry| {
                            let (meta, path) = entry.split_once('\t')?;
                            meta.starts_with("160000 ").then(|| path.to_string())
                        }),
                );
            }
            gitlinks
        }
    };
    declared.retain(|_, d| gitlinks.contains(&d.path));
    let names: Vec<&str> = declared.keys().map(String::as_str).collect();
    // Its own configuration: its `diff.ignoreSubmodules` too, as git reads it there.
    let config = submodule_config(root, &names, in_process_only, false)?;
    apply_submodule_config(&mut declared, config.overrides, config.default_ignore);
    let mut paths: Vec<(String, Option<String>)> =
        declared.into_values().map(|d| (d.path, d.ignore)).collect();
    paths.sort();
    Some(paths)
}

/// A submodule as `.gitmodules` declares it.
#[derive(Default)]
struct Declared {
    path: String,
    url: String,
    branch: Option<String>,
    ignore: Option<String>,
    /// `ignore` is the repository's `diff.ignoreSubmodules`.
    ignore_is_default: bool,
}

/// `submodule.<name>.ignore` of the configuration over `.gitmodules`, then `default` for the
/// submodules with neither, as git takes them.
fn apply_submodule_config(
    declared: &mut HashMap<String, Declared>,
    overrides: HashMap<String, String>,
    default: Option<String>,
) {
    for (name, value) in overrides {
        if let Some(entry) = declared.get_mut(&name) {
            entry.ignore = Some(value);
        }
    }
    if let Some(default) = default {
        for entry in declared.values_mut().filter(|entry| entry.ignore.is_none()) {
            entry.ignore = Some(default.clone());
            entry.ignore_is_default = true;
        }
    }
}

/// `git config -z --file .gitmodules --get-regexp ^submodule\.`: every `submodule.*` entry of
/// the working tree's `.gitmodules`, in process when it can
/// ([`crate::git::inproc_state::gitmodules_output`]), else with git; `None` when it can't be
/// read (without a git process, for `in_process_only`). `-z`: a key and its value split by a
/// newline, so a name with a space (`git submodule add <url> "Third Party/x"`) stays whole.
pub(crate) fn gitmodules_listing(root: &str, in_process_only: bool) -> Option<String> {
    if in_process_only {
        return gitmodules_in_process(root);
    }
    gitmodules_read(root).ok()
}

fn gitmodules_in_process(root: &str) -> Option<String> {
    crate::git::inproc::enabled()
        .then(|| {
            crate::git::inproc_state::gitmodules_output(root)
                .inspect_err(|e| log::debug!("in-process .gitmodules read fell back to git: {e}"))
                .ok()
        })
        .flatten()
}

/// The `submodule.*` entries of `.gitmodules`, or what git says of a file it can't read (the marks of
/// a conflict in it); a file with none of them is an answer.
fn gitmodules_read(root: &str) -> crate::error::AppResult<String> {
    if let Some(listing) = gitmodules_in_process(root) {
        return Ok(listing);
    }
    let args = [
        "config",
        "-z",
        "--file",
        ".gitmodules",
        "--get-regexp",
        "^submodule\\.",
    ];
    crate::git::exec::git_exec(root, &args).or_else(crate::unread::none_found)
}

/// The `(key, value)` entries of a `git config -z --get-regexp` listing; a key set without a
/// value (git prints it alone) is left out.
pub(crate) fn config_z_entries(output: &str) -> impl Iterator<Item = (&str, &str)> {
    output
        .split('\0')
        .filter_map(|entry| entry.split_once('\n'))
}

/// The submodules the working tree's `.gitmodules` at `root` declares inside it, `(name, path)`,
/// sorted by path; empty when it can't be read. Whether each has a gitlink is not looked at.
pub(crate) fn declared_names_and_paths(root: &str) -> Vec<(String, String)> {
    names_and_paths(&gitmodules_listing(root, false).unwrap_or_default())
}

/// The paths of [`declared_names_and_paths`], never with a git process (for the window's thread):
/// empty when `.gitmodules` can't be read in process.
pub(crate) fn declared_paths_in_process(root: &str) -> Vec<String> {
    names_and_paths(&gitmodules_listing(root, true).unwrap_or_default())
        .into_iter()
        .map(|(_, path)| path)
        .collect()
}

/// The submodules the `.gitmodules` of the commit `reference` (a full name, `refs/heads/<b>`)
/// declares inside it ([`is_path_inside`]), `(name, path)`, as git reads them for a push
/// (`submodule_from_path` at that commit); empty when that commit has no `.gitmodules` or it
/// can't be read. In process when it can, else `git config -z --blob <reference>:.gitmodules`
/// (which fails, read as none, when that commit has no `.gitmodules`). An empty `reference` is
/// the index.
pub(crate) fn declared_names_and_paths_at(root: &str, reference: &str) -> Vec<(String, String)> {
    let in_process = crate::git::inproc::enabled()
        .then(|| {
            crate::git::inproc_state::gitmodules_at(root, reference)
                .inspect_err(|e| {
                    log::debug!("in-process .gitmodules of {reference} fell back to git: {e}")
                })
                .ok()
        })
        .flatten();
    let listing = match in_process {
        Some(listing) => listing.unwrap_or_default(),
        None => {
            let blob = format!("{reference}:.gitmodules");
            crate::git::exec::git_exec(
                root,
                &[
                    "config",
                    "-z",
                    "--blob",
                    &blob,
                    "--get-regexp",
                    "^submodule\\.",
                ],
            )
            .unwrap_or_default()
        }
    };
    names_and_paths(&listing)
}

/// The submodules a listing of `.gitmodules` declares ([`gitmodules_listing`]), `(name, path)`,
/// sorted by path.
pub(crate) fn names_and_paths(listing: &str) -> Vec<(String, String)> {
    let mut declared: Vec<(String, String)> = parse_gitmodules_output(listing)
        .into_iter()
        .map(|(name, declared)| (name, declared.path))
        .collect();
    declared.sort_by(|a, b| (&a.1, &a.0).cmp(&(&b.1, &b.0)));
    declared
}

/// [`gitmodules_listing`] by submodule name; the ones without a path are left out.
fn parse_gitmodules_output(output: &str) -> HashMap<String, Declared> {
    let mut declared: HashMap<String, Declared> = HashMap::new();
    for (key, val) in config_z_entries(output) {
        // The name is everything between `submodule.` and the last dot: dots and spaces of
        // its own included.
        let Some((name, prop)) = key
            .strip_prefix("submodule.")
            .and_then(|rest| rest.rsplit_once('.'))
        else {
            continue;
        };
        let entry = declared.entry(name.to_string()).or_default();
        match prop {
            // Declared twice, git keeps the first.
            "path" if entry.path.is_empty() => entry.path = val.to_string(),
            "url" => entry.url = val.to_string(),
            "branch" => entry.branch = Some(val.to_string()),
            "ignore" => entry.ignore = Some(val.to_string()),
            _ => {}
        }
    }
    declared.retain(|_, d| is_path_inside(&d.path));
    declared
}

/// What a repository's configuration says of its submodules' status, as `git status` reads it:
/// `submodule.<name>.ignore` set there (by name: it wins over `.gitmodules`),
/// `diff.ignoreSubmodules` (the `ignore` of a submodule without one of its own) and whether
/// `status.showUntrackedFiles` hides the untracked files, which git then doesn't count inside
/// submodules either. With `with_urls`, also what `git submodule sync` compares
/// ([`crate::git::submodule_url`]): each `submodule.<name>.url` and the remotes, whose default
/// one a relative URL is taken against (read by the `git config` anyway). In process when it
/// can, else one `git config` (`None` then for `in_process_only`).
pub(crate) struct SubmoduleConfig {
    pub overrides: HashMap<String, String>,
    pub default_ignore: Option<String>,
    pub hides_untracked: bool,
    /// `submodule.<name>.url` by name.
    pub urls: HashMap<String, String>,
    /// `submodule.<name>.active` by name, and every `submodule.active`: whether git syncs it.
    pub active: HashMap<String, String>,
    pub active_specs: Vec<String>,
    pub remotes: crate::git::submodule_url::RemoteSetup,
}

pub(crate) fn submodule_config(
    root: &str,
    names: &[&str],
    in_process_only: bool,
    with_urls: bool,
) -> Option<SubmoduleConfig> {
    let in_process = crate::git::inproc::enabled()
        .then(|| {
            let read = |key: &str| crate::git::inproc::config_string(root, key).ok();
            // Every `submodule.<name>.<what>` in one read.
            let by_name = |what: &str| -> Option<HashMap<String, String>> {
                let keys: Vec<String> = names
                    .iter()
                    .map(|name| format!("submodule.{name}.{what}"))
                    .collect();
                let values = crate::git::inproc::config_strings_of(root, &keys).ok()?;
                Some(
                    names
                        .iter()
                        .zip(values)
                        .filter_map(|(name, value)| Some((name.to_string(), value?)))
                        .collect(),
                )
            };
            let (urls, active, active_specs, remotes) = if with_urls {
                (
                    by_name("url")?,
                    by_name("active")?,
                    crate::git::inproc::config_strings(root, "submodule.active").ok()?,
                    crate::git::inproc::remote_setup(root).ok()?,
                )
            } else {
                Default::default()
            };
            Some(SubmoduleConfig {
                overrides: by_name("ignore")?,
                default_ignore: read("diff.ignoreSubmodules")?,
                hides_untracked: hides_untracked_files(
                    read("status.showUntrackedFiles")?.as_deref(),
                ),
                urls,
                active,
                active_specs,
                remotes,
            })
        })
        .flatten();
    if in_process.is_some() || in_process_only {
        return in_process;
    }
    // `-z`: a key and its value split by a newline, so a name with a space stays whole.
    let pattern = if with_urls {
        "^(submodule\\..*\\.(ignore|url|active)|submodule\\.active|remote\\..*\\.url|branch\\..*\\.remote|diff\\.ignoresubmodules|status\\.showuntrackedfiles)$"
    } else {
        "^(submodule\\..*\\.ignore|diff\\.ignoresubmodules|status\\.showuntrackedfiles)$"
    };
    let out = crate::git::exec::git_exec(root, &["config", "-z", "--get-regexp", pattern])
        .unwrap_or_default();
    let mut config = SubmoduleConfig {
        overrides: HashMap::new(),
        default_ignore: None,
        hides_untracked: false,
        urls: HashMap::new(),
        active: HashMap::new(),
        active_specs: Vec::new(),
        remotes: Default::default(),
    };
    let mut untracked = None;
    let head_branch = with_urls
        .then(|| crate::git::gitdir::read_head_branch(std::path::Path::new(root)))
        .flatten();
    let mut branch_remotes: HashMap<String, String> = HashMap::new();
    let by_name = |key: &str, what: &str| -> Option<String> {
        key.strip_prefix("submodule.")?
            .strip_suffix(what)
            .map(str::to_string)
    };
    // The last value of a key wins, as git reads it.
    for entry in out.split('\0').filter(|entry| !entry.is_empty()) {
        let (key, value) = entry.split_once('\n').unwrap_or((entry, ""));
        let value = value.to_string();
        if key.eq_ignore_ascii_case("diff.ignoresubmodules") {
            config.default_ignore = Some(value);
        } else if key.eq_ignore_ascii_case("status.showuntrackedfiles") {
            untracked = Some(value);
        } else if key == "submodule.active" {
            config.active_specs.push(value);
        } else if let Some(name) = by_name(key, ".ignore") {
            config.overrides.insert(name, value);
        } else if let Some(name) = by_name(key, ".url") {
            config.urls.insert(name, value);
        } else if let Some(name) = by_name(key, ".active") {
            config.active.insert(name, value);
        } else if let Some(name) = key
            .strip_prefix("remote.")
            .and_then(|rest| rest.strip_suffix(".url"))
        {
            match config.remotes.remotes.iter_mut().find(|(n, _)| n == name) {
                Some((_, url)) => *url = Some(value),
                None => config.remotes.remotes.push((name.to_string(), Some(value))),
            }
        } else if let Some(name) = key
            .strip_prefix("branch.")
            .and_then(|rest| rest.strip_suffix(".remote"))
        {
            branch_remotes.insert(name.to_string(), value);
        }
    }
    config.remotes.branch_remote = head_branch.and_then(|branch| branch_remotes.remove(&branch));
    config.hides_untracked = hides_untracked_files(untracked.as_deref());
    Some(config)
}

/// The parent's `diff.ignoreSubmodules` ([`submodule_config`]).
pub(crate) fn default_submodule_ignore(root: &str) -> Option<String> {
    submodule_config(root, &[], false, false).and_then(|config| config.default_ignore)
}

/// The changed tracked files (each counted once, staged or not) and the untracked files of a
/// submodule's status, the untracked ones left out for [`SubmoduleLook::Tracked`].
fn count_submodule_changes(status: &str, look: SubmoduleLook) -> (i32, Option<i32>) {
    let working = parse_status(status);
    let mut tracked: HashSet<&str> = HashSet::new();
    let mut untracked = 0;
    for file in working
        .staged
        .iter()
        .chain(&working.unstaged)
        .chain(&working.conflicts)
    {
        if file.status == "?" {
            untracked += 1;
        } else {
            tracked.insert(file.path.as_str());
        }
    }
    let untracked = (look == SubmoduleLook::All).then_some(untracked);
    (tracked.len() as i32, untracked)
}

/// The `(tracked changes, untracked files)` a submodule's status gives, `None` without one: what
/// [`Submodule::changes`] and [`Submodule::untracked`] hold.
pub fn submodule_dirt(status: Option<&str>, look: SubmoduleLook) -> Option<(i32, Option<i32>)> {
    status.map(|status| count_submodule_changes(status, look))
}

/// The submodules of `.gitmodules` with their state.
///
/// A submodule whose checked-out commit matches the parent's gitlink does not appear in
/// `git status --ignore-submodules=dirty`, so only submodules listed there (moved, staged or
/// conflicted) are asked for their HEAD and how far it is from the recorded commit. With
/// `look_inside`, the working tree of each checked-out submodule is read too (as
/// `submodule.<name>.ignore` allows), in process when possible; `known` gives the statuses a
/// caller already read, by path.
pub fn read_submodules(
    root: &str,
    working: &WorkingState,
    look_inside: bool,
    known: Option<&HashMap<String, String>>,
) -> Vec<Submodule> {
    match read_submodules_and_unlisted(root, working, look_inside, known) {
        Ok((submodules, _)) => submodules,
        Err(error) => {
            log::warn!("the submodules of {root} not read: {error}");
            Vec::new()
        }
    }
}

/// [`read_submodules`], and the paths `.gitmodules` declares that it leaves out for having no
/// gitlink, sorted: a refresh watches their rows in the list of changes, so that a gitlink
/// staged there again (`git add` in a terminal) brings the submodule back on the next tick.
/// From the same read of `.gitmodules`.
pub(crate) fn read_submodules_and_unlisted(
    root: &str,
    working: &WorkingState,
    look_inside: bool,
    known: Option<&HashMap<String, String>>,
) -> crate::error::AppResult<(Vec<Submodule>, Vec<String>)> {
    use std::path::Path;
    if !Path::new(root).join(".gitmodules").exists() {
        return Ok((Vec::new(), Vec::new()));
    }

    // Every full refresh reads these: in process when possible, a `git` process costs a
    // second on some Windows machines.
    let in_process = crate::git::inproc::enabled();
    let config_out = gitmodules_read(root)?;

    let mut declared = parse_gitmodules_output(&config_out);
    if declared.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    // What `git status` looks at: `submodule.<name>.ignore`, else `diff.ignoreSubmodules`, and
    // no untracked files when the parent hides them.
    // Read whether or not the working trees are looked at: `ignore = all` also hides a
    // submodule at another commit from the list, as git does.
    let mut most = SubmoduleLook::All;
    let names: Vec<&str> = declared.keys().map(String::as_str).collect();
    let mut configured_urls: HashMap<String, String> = HashMap::new();
    let mut active: HashMap<String, String> = HashMap::new();
    let mut active_specs = Vec::new();
    let mut parent_remotes = crate::git::submodule_url::RemoteSetup::default();
    if let Some(config) = submodule_config(root, &names, false, true) {
        apply_submodule_config(&mut declared, config.overrides, config.default_ignore);
        if config.hides_untracked {
            most = SubmoduleLook::Tracked;
        }
        configured_urls = config.urls;
        active = config.active;
        active_specs = config.active_specs;
        parent_remotes = config.remotes;
    }
    // A relative URL with no remote to take it against is taken against the parent's folder.
    let root_dirs = if parent_remotes.default_remote().1.is_none()
        && declared
            .values()
            .any(|d| crate::git::submodule_url::is_relative_url(&d.url))
    {
        crate::git::submodule_url::root_spellings(root)
    } else {
        Vec::new()
    };
    let (parent_remotes, root_dirs) = (&parent_remotes, &root_dirs);

    // Every gitlink recorded in the parent's HEAD, in as few `ls-tree` as fit on a command line
    // when it can't be read in process. `gitlinks_read` is false when one of those failed (no
    // `HEAD` yet, among others): what has no gitlink can't be told then.
    let paths: Vec<&str> = declared.values().map(|d| d.path.as_str()).collect();
    let mut gitlinks_read = true;
    let recorded_by_path = in_process
        .then(|| {
            crate::git::inproc_state::gitlinks(root, &paths)
                .inspect_err(|e| log::debug!("in-process gitlink read fell back to git: {e}"))
                .ok()
        })
        .flatten()
        .unwrap_or_else(|| {
            let pathspecs: Vec<String> = paths
                .iter()
                .map(|path| format!(":(literal){path}"))
                .collect();
            let mut recorded = HashMap::new();
            for batch in crate::git::exec::command_line_runs(&pathspecs) {
                let mut args = vec!["ls-tree", "-z", "HEAD", "--"];
                args.extend(batch.iter().map(String::as_str));
                match crate::git::exec::git_exec(root, &args) {
                    Ok(output) => recorded.extend(parse_gitlink_hashes(&output)),
                    Err(_) => gitlinks_read = false,
                }
            }
            recorded
        });

    // A rename's old path too: its gitlink left the index there (`git mv` with `.gitmodules`
    // not changed).
    let staged_paths: HashSet<&str> = working
        .staged
        .iter()
        .flat_map(|file| std::iter::once(file.path.as_str()).chain(file.old_path.as_deref()))
        .collect();
    let changed_paths: HashSet<&str> = working
        .staged
        .iter()
        .chain(&working.unstaged)
        .map(|file| file.path.as_str())
        .collect();
    let conflicted_paths: HashSet<&str> = working
        .conflicts
        .iter()
        .map(|file| file.path.as_str())
        .collect();
    // The gitlinks staged in the parent's index, in one `ls-files` for all of them (more when
    // hundreds are staged: `ls-files` has no `--stdin`, and a Windows command line holds 32,767
    // characters): only when one is staged.
    let staged_links: HashMap<String, String> = {
        let staged: Vec<String> = paths
            .iter()
            .filter(|path| staged_paths.contains(**path))
            .map(|path| format!(":(literal){path}"))
            .collect();
        let mut links = HashMap::new();
        for batch in crate::git::exec::command_line_runs(&staged) {
            let mut args = vec!["ls-files", "-s", "-z", "--"];
            args.extend(batch.iter().map(String::as_str));
            match crate::git::exec::git_exec(root, &args) {
                Ok(output) => links.extend(parse_staged_gitlinks(&output)),
                Err(_) => gitlinks_read = false,
            }
        }
        links
    };
    // As git takes it, an entry of `.gitmodules` is a submodule only with a gitlink in the index:
    // a section left there after the gitlink left it (`git rm --cached`, committed or not) is
    // not listed by `git submodule status`, and `git submodule update -- <path>` fails on it
    // ("did not match any file(s) known to git"). Kept: a gitlink of the index
    // (one in `HEAD` with nothing staged at its path, one staged: a submodule added and not
    // committed yet, a new commit), one in conflict. A path staged with no gitlink in the index
    // (a deletion staged, `D sub`) leaves, though `HEAD` still has it (code review 2026-12-01b,
    // M1). When a read of the gitlinks failed, every entry stays, as before.
    let mut unlisted: Vec<String> = Vec::new();
    if gitlinks_read {
        declared.retain(|_, d| {
            let kept = (recorded_by_path.contains_key(&d.path)
                && !staged_paths.contains(d.path.as_str()))
                || staged_links.contains_key(&d.path)
                || conflicted_paths.contains(d.path.as_str());
            if !kept {
                unlisted.push(d.path.clone());
            }
            kept
        });
        unlisted.sort();
        unlisted.dedup();
    }

    let declared: Vec<(String, Declared)> = declared.into_iter().collect();
    let mut result: Vec<Submodule> = crate::worker_pool::map(&declared, |(name, d)| {
        let Declared {
            path,
            url,
            branch,
            ignore,
            ignore_is_default,
        } = d;
        let recorded = recorded_by_path.get(path).cloned();
        let staged = staged_links
            .get(path)
            .filter(|staged| Some(*staged) != recorded.as_ref())
            .cloned();
        let conflicted = conflicted_paths.contains(path.as_str());
        let changed = changed_paths.contains(path.as_str());
        let look = if look_inside {
            SubmoduleLook::from_ignore(ignore.as_deref()).min(most)
        } else {
            SubmoduleLook::Nothing
        };
        // Only an active submodule is synced by git: an inactive one is not compared.
        let configured_url = configured_urls.get(name).filter(|_| {
            crate::git::submodule_url::is_active(
                active.get(name).map(String::as_str),
                &active_specs,
                path,
            ) == Some(true)
        });
        let sub_root = Path::new(root).join(path);
        let initialized = sub_root.join(".git").exists();
        let checked_out_branch = initialized
            .then(|| crate::git::gitdir::read_head_branch(&sub_root))
            .flatten();

        let position = if !initialized {
            SubmodulePosition::default()
        } else if !changed && !conflicted {
            // Checked out at the recorded commit: nothing to read.
            SubmodulePosition {
                head: recorded.clone(),
                ahead_behind: Some((0, 0)),
                recorded_missing: false,
            }
        } else {
            let base = recorded.as_deref().or(staged.as_deref());
            submodule_position(root, path, &sub_root, base)
        };

        let (changes, untracked) = if initialized && look != SubmoduleLook::Nothing {
            let status = match known.and_then(|known| known.get(path)) {
                Some(status) => Some(status.clone()),
                None => submodule_worktree_status(root, path, look),
            };
            match submodule_dirt(status.as_deref(), look) {
                Some((changes, untracked)) => (Some(changes), untracked),
                None => (None, None),
            }
        } else {
            (None, None)
        };

        // The submodule's own remotes, from its configuration file, in process only: a git
        // process per submodule on every refresh is too dear. Without them only the parent's
        // URL is compared.
        let own_remotes = (initialized && configured_url.is_some())
            .then(|| {
                crate::git::inproc_state::submodule_remote_setup(
                    &sub_root,
                    checked_out_branch.as_deref(),
                )
                .inspect_err(|e| log::debug!("remotes of submodule {path}: {e}"))
                .ok()
            })
            .flatten();
        let url_drift = crate::git::submodule_url::url_drift(
            url,
            path,
            configured_url.map(String::as_str),
            parent_remotes,
            root_dirs,
            own_remotes.as_ref(),
        );

        Submodule {
            path: path.clone(),
            parent: String::new(),
            name: name.clone(),
            url: url.clone(),
            branch: branch.clone(),
            recorded,
            staged,
            head: position.head,
            head_branch: checked_out_branch.or_else(|| branch.clone()),
            ahead: position.ahead_behind.map(|(ahead, _)| ahead),
            behind: position.ahead_behind.map(|(_, behind)| behind),
            changes,
            untracked,
            initialized,
            recorded_missing: position.recorded_missing,
            ignore: ignore.clone(),
            ignore_is_default: *ignore_is_default,
            conflicted,
            operation: initialized
                .then(|| crate::git::gitdir::detect_operation(&sub_root))
                .flatten(),
            url_drift,
        }
    });

    result.sort_by(|a, b| a.path.cmp(&b.path));
    Ok((result, unlisted))
}

/// Where a submodule is checked out, and how far from the commit its parent records.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SubmodulePosition {
    /// Its `HEAD`; `None` before its first commit.
    pub head: Option<String>,
    /// How many commits `head` has that the recorded one hasn't, and the other way round;
    /// `None` when they were not counted.
    pub ahead_behind: Option<(i32, i32)>,
    /// The recorded commit is not there (not fetched yet).
    pub recorded_missing: bool,
}

/// The [`SubmodulePosition`] of the submodule `path` of `root` (checked out in `sub_root`) from
/// the commit `recorded`: in process when possible, so that a refresh starts no git however many
/// submodules moved (0.34 plan, phase 7), with two git commands otherwise.
fn submodule_position(
    root: &str,
    path: &str,
    sub_root: &std::path::Path,
    recorded: Option<&str>,
) -> SubmodulePosition {
    match crate::git::inproc_state::submodule_position(sub_root, recorded) {
        Ok(position) => return position,
        Err(e) => log::debug!("the position of submodule {path} fell back to git: {e}"),
    }
    // A submodule's folder may hold a repository git cannot use, with a bare repository's files
    // in it or above it: git refuses those there.
    let in_submodule = |args: &[&str]| {
        crate::git::exec::refusing_bare_repositories(|| crate::git::exec::git_exec(root, args))
    };
    let mut position = SubmodulePosition {
        head: in_submodule(&["-C", path, "rev-parse", "--verify", "--quiet", "HEAD"])
            .ok()
            .map(|head| head.trim().to_string())
            .filter(|head| !head.is_empty()),
        ..Default::default()
    };
    let (Some(recorded), Some(head)) = (recorded, &position.head) else {
        return position;
    };
    if recorded == head {
        position.ahead_behind = Some((0, 0));
        return position;
    }
    match in_submodule(&[
        "-C",
        path,
        "rev-list",
        "--left-right",
        "--count",
        &format!("{recorded}...{head}"),
        "--",
    ]) {
        Ok(counts) => {
            let mut counts = counts.split_whitespace().map(str::parse::<i32>);
            if let (Some(Ok(behind)), Some(Ok(ahead))) = (counts.next(), counts.next()) {
                position.ahead_behind = Some((ahead, behind));
            }
        }
        Err(_) => position.recorded_missing = true,
    }
    position
}

/// Parses `git ls-files -s -z` output into gitlink path -> staged commit (stage 0 only).
fn parse_staged_gitlinks(output: &str) -> HashMap<String, String> {
    output
        .split('\0')
        .filter_map(|entry| {
            let (metadata, path) = entry.split_once('\t')?;
            let mut fields = metadata.split_whitespace();
            if fields.next()? != "160000" {
                return None;
            }
            let hash = fields.next()?;
            (fields.next()? == "0").then(|| (path.to_string(), hash.to_string()))
        })
        .collect()
}

/// Parses `git ls-tree -z` output into gitlink path -> recorded commit.
fn parse_gitlink_hashes(output: &str) -> HashMap<String, String> {
    output
        .split('\0')
        .filter_map(|entry| {
            let (metadata, path) = entry.split_once('\t')?;
            let mut fields = metadata.split_whitespace();
            if fields.next()? != "160000" {
                return None;
            }
            Some((path.to_string(), fields.nth(1)?.to_string()))
        })
        .collect()
}

/// Parses `git reflog show --date=unix --format=%gd%x00%h%x00%H%x00%gs%x00%gn%x00` of `target`.
/// With `--date=unix` git names each entry by its time (`HEAD@{1730000000}`), which is where the
/// entry's own time comes from; its selector is given back by position (`HEAD@{3}`), as git
/// numbers them.
pub fn parse_reflog(stdout: &str, target: &str) -> Vec<crate::types::ReflogEntry> {
    let mut entries = Vec::new();
    for line in stdout.lines() {
        let parts: Vec<&str> = line.split('\0').collect();
        if parts.len() < 5 {
            continue;
        }
        let timestamp = parts[0]
            .trim()
            .rsplit_once("@{")
            .and_then(|(_, rest)| rest.strip_suffix('}'))
            .and_then(|ts| ts.parse::<i64>().ok())
            .unwrap_or(0);
        let raw_msg = parts[3].trim();
        let (action, message) = if let Some((act, msg)) = raw_msg.split_once(": ") {
            (act.trim().to_string(), msg.trim().to_string())
        } else if let Some((act, msg)) = raw_msg.split_once(':') {
            (act.trim().to_string(), msg.trim().to_string())
        } else {
            ("reflog".to_string(), raw_msg.to_string())
        };
        entries.push(crate::types::ReflogEntry {
            selector: format!("{target}@{{{}}}", entries.len()),
            short_hash: parts[1].trim().to_string(),
            full_hash: parts[2].trim().to_string(),
            action,
            message,
            timestamp,
            author_name: parts[4].trim().to_string(),
        });
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_description_preview_is_one_bounded_line_without_by_trailers() {
        let body = "Why it changed,\n  in two lines.\n\n- and a list\n\nSigned-off-by: A <a@b.c>\nCo-Authored-By: B <b@c.d>\n";
        assert_eq!(
            description_preview(body),
            "Why it changed, in two lines. - and a list"
        );
        assert_eq!(description_preview("Reviewed-by: A <a@b.c>\n"), "");
        assert_eq!(
            description_preview("Bug: the by-line: is kept\n"),
            "Bug: the by-line: is kept"
        );
        assert_eq!(description_preview(""), "");

        let long = "è ".repeat(500);
        let preview = description_preview(&long);
        assert!(
            preview.len() <= 200 && preview.len() > 190,
            "{}",
            preview.len()
        );
    }

    #[test]
    fn the_log_gives_the_description_of_each_commit() {
        let log = format!(
            "h1{FIELD_SEP}{FIELD_SEP}A{FIELD_SEP}a@b{FIELD_SEP}1{FIELD_SEP}Subject{FIELD_SEP}Why\nit changed\n\0h2{FIELD_SEP}{FIELD_SEP}A{FIELD_SEP}a@b{FIELD_SEP}1{FIELD_SEP}Only{FIELD_SEP}\n"
        );
        let commits = parse_log(&log);
        assert_eq!(commits[0].description, "Why it changed");
        assert_eq!(commits[1].description, "");
    }

    #[test]
    fn test_parse_remotes_v() {
        let sample = "origin	https://github.com/user/repo.git (fetch)
                      origin	git@github.com:user/repo.git (push)
                      upstream	https://github.com/upstream/repo.git (fetch)
                      upstream	https://github.com/upstream/repo.git (push)
";
        let remotes = parse_remotes_v(sample);
        assert_eq!(remotes.len(), 2);
        assert_eq!(remotes[0].name, "origin");
        assert_eq!(
            remotes[0].fetch_url.as_deref(),
            Some("https://github.com/user/repo.git")
        );
        assert_eq!(
            remotes[0].push_url.as_deref(),
            Some("git@github.com:user/repo.git")
        );
        assert_eq!(remotes[1].name, "upstream");
        assert_eq!(
            remotes[1].fetch_url.as_deref(),
            Some("https://github.com/upstream/repo.git")
        );
        assert_eq!(
            remotes[1].push_url.as_deref(),
            Some("https://github.com/upstream/repo.git")
        );
    }

    #[test]
    fn test_parse_commit_detail_with_signature() {
        let output = format!(
            "hash123{FIELD_SEP}p1{FIELD_SEP}Author{FIELD_SEP}auth@ex.com{FIELD_SEP}1700000000{FIELD_SEP}Comm{FIELD_SEP}comm@ex.com{FIELD_SEP}1700000010{FIELD_SEP}G{FIELD_SEP}Signer Name <signer@ex.com>{FIELD_SEP}KEY123456{FIELD_SEP}Commit subject\n\nFull body here"
        );
        let detail = parse_commit_detail(&output, Vec::new()).expect("parse detail");
        assert_eq!(detail.signature_status, SignatureStatus::Good);
        assert_eq!(
            detail.signer.as_deref(),
            Some("Signer Name <signer@ex.com>")
        );
        assert_eq!(detail.key.as_deref(), Some("KEY123456"));
        assert_eq!(detail.subject, "Commit subject");
    }

    #[test]
    fn a_rename_in_the_working_tree_keeps_its_old_path_out_of_the_list() {
        // `git add -N` of a moved file: git 2.56 pairs it with the deleted one in the working
        // tree. The old path was read as a status line of its own (CODE_REVIEW_2026-11, 4.8).
        let state = parse_status(" R b.txt\0a.txt\0?? new.txt\0");
        assert!(state.staged.is_empty(), "{:?}", state.staged);
        assert_eq!(state.unstaged.len(), 2, "{:?}", state.unstaged);
        assert_eq!(state.unstaged[0].status, "R");
        assert_eq!(state.unstaged[0].path, "b.txt");
        assert_eq!(state.unstaged[0].old_path.as_deref(), Some("a.txt"));
        assert_eq!(state.unstaged[1].path, "new.txt");
        // A staged rename keeps its old path on the staged side.
        let state = parse_status("RM c.txt\0d.txt\0");
        assert_eq!(state.staged[0].old_path.as_deref(), Some("d.txt"));
        assert_eq!(state.unstaged[0].old_path, None);
        assert_eq!(state.unstaged[0].path, "c.txt");
    }

    #[test]
    fn status_codes_that_are_not_ascii_are_not_cut_inside_a_character() {
        // Not what git writes; a wrapper or a broken git could.
        let working = parse_status("a日x\0?? ok.txt\0");
        assert!(
            working.unstaged.iter().any(|f| f.path == "ok.txt"),
            "{working:?}"
        );
        let changes = parse_diff_stat("éM\tpath\nR100\told\tnew\n");
        assert_eq!(changes[0].status, "é");
        assert_eq!(changes[1].status, "R");
        let changes = parse_diff_stat("éR\0old\0M\0b\0");
        assert_eq!(changes[0].status, "é");
    }
}
