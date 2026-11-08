//! Patches: hunks and selected lines staged, unstaged or discarded; patches and archives exported
//! and applied.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectedPatchMode {
    Stage,
    Unstage,
    Discard,
}

pub fn stage_hunk(root: &str, patch: &str) -> AppResult<()> {
    git_exec_stdin(root, &["apply", "--cached", "--recount", "-"], patch)?;
    Ok(())
}

pub fn unstage_hunk(root: &str, patch: &str) -> AppResult<()> {
    git_exec_stdin(
        root,
        &["apply", "--cached", "--reverse", "--recount", "-"],
        patch,
    )?;
    Ok(())
}

pub fn discard_hunk(root: &str, patch: &str) -> AppResult<()> {
    git_exec_stdin(root, &["apply", "--reverse", "--recount", "-"], patch)?;
    Ok(())
}

pub fn stage_selected_patch(root: &str, patch: &str) -> AppResult<()> {
    git_exec_stdin(root, &["apply", "--cached", "--recount", "-"], patch)?;
    Ok(())
}

pub fn unstage_selected_patch(root: &str, patch: &str) -> AppResult<()> {
    git_exec_stdin(
        root,
        &["apply", "--cached", "--reverse", "--recount", "-"],
        patch,
    )?;
    Ok(())
}

pub fn discard_selected_patch(root: &str, patch: &str) -> AppResult<()> {
    git_exec_stdin(root, &["apply", "--reverse", "--recount", "-"], patch)?;
    Ok(())
}

fn parse_hunk_header_starts(header: &str) -> (usize, usize) {
    let mut old_start = 1;
    let mut new_start = 1;
    if let Some(minus_pos) = header.find('-') {
        let after_minus = &header[minus_pos + 1..];
        let num_str: String = after_minus
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if let Ok(n) = num_str.parse::<usize>() {
            old_start = n;
        }
    }
    if let Some(plus_pos) = header.find('+') {
        let after_plus = &header[plus_pos + 1..];
        let num_str: String = after_plus
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if let Ok(n) = num_str.parse::<usize>() {
            new_start = n;
        }
    }
    (old_start, new_start)
}

/// The lines of a hunk with the index the diff view gives them: "\ No newline at end of file"
/// lines take the index of the line after them, as the view leaves them out.
fn numbered_hunk_lines(lines: &[String]) -> impl Iterator<Item = (usize, &String)> {
    let mut next = 0usize;
    lines.iter().map(move |line| {
        let index = next;
        if !line.starts_with('\\') {
            next += 1;
        }
        (index, line)
    })
}

/// A path in a `---`/`+++` line as git writes it: between double quotes, with C escapes, when
/// it has a tab, a newline, another control character, a double quote or a backslash; as it is
/// otherwise. Unquoted, `git apply` reads a name only up to a tab, so `a\tb.txt` became `a`.
pub(super) fn patch_path(prefix: &str, path: &str) -> String {
    if !path
        .chars()
        .any(|c| c.is_control() || c == '"' || c == '\\')
    {
        return format!("{prefix}{path}");
    }
    let mut quoted = format!("\"{prefix}");
    for c in path.chars() {
        match c {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\t' => quoted.push_str("\\t"),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            c if c.is_control() => {
                let mut bytes = [0; 4];
                for byte in c.encode_utf8(&mut bytes).bytes() {
                    quoted.push_str(&format!("\\{byte:03o}"));
                }
            }
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

pub fn build_selected_patch(
    diff_text: &str,
    file_path: &str,
    selected_lines: &std::collections::HashSet<(usize, usize)>,
    mode: SelectedPatchMode,
) -> Option<String> {
    if selected_lines.is_empty() {
        return None;
    }

    let mut is_new_file = false;
    let mut is_deleted_file = false;

    let mut hunks_data: Vec<(String, usize, usize, Vec<String>)> = Vec::new();
    let mut current_header = String::new();
    let mut current_old_start = 0usize;
    let mut current_new_start = 0usize;
    let mut current_lines = Vec::new();
    let mut in_hunk = false;

    // Split on `\n` only: a `\r` ending a line of a CRLF file is part of its text, and has
    // to reach the patch as it is for git to find the line.
    for line in diff_text.split_terminator('\n') {
        // The header (`diff --git`, `index`, `---`, `+++`) is what comes before the first
        // `@@`; inside a hunk, `--- x` is a removed line `-- x`, as the diff view reads it.
        if line.starts_with("diff ") {
            if in_hunk {
                hunks_data.push((
                    std::mem::take(&mut current_header),
                    current_old_start,
                    current_new_start,
                    std::mem::take(&mut current_lines),
                ));
            }
            in_hunk = false;
            continue;
        }
        if !in_hunk && !line.starts_with("@@") {
            is_new_file |= line.starts_with("--- /dev/null");
            is_deleted_file |= line.starts_with("+++ /dev/null");
            continue;
        }

        if line.starts_with("@@") {
            if in_hunk {
                hunks_data.push((
                    current_header,
                    current_old_start,
                    current_new_start,
                    current_lines,
                ));
                current_lines = Vec::new();
            }
            in_hunk = true;
            current_header = line.to_string();
            let (old_s, new_s) = parse_hunk_header_starts(line);
            current_old_start = old_s;
            current_new_start = new_s;
        } else if in_hunk {
            current_lines.push(line.to_string());
        }
    }
    if in_hunk {
        hunks_data.push((
            current_header,
            current_old_start,
            current_new_start,
            current_lines,
        ));
    }

    // A patch that creates or deletes the file holds no context. When some lines of a new
    // file stay (unstaging or discarding part of it) or some of a deleted one go (staging
    // part of the deletion), the file remains on both sides: the patch changes it instead.
    let all_selected = |kind: char| {
        hunks_data
            .iter()
            .enumerate()
            .all(|(hunk_idx, (_, _, _, lines))| {
                numbered_hunk_lines(lines).all(|(line_idx, line)| {
                    !line.starts_with(kind) || selected_lines.contains(&(hunk_idx, line_idx))
                })
            })
    };
    let new_file_kept = is_new_file && mode != SelectedPatchMode::Stage && !all_selected('+');
    if new_file_kept {
        is_new_file = false;
    }
    if is_deleted_file && mode == SelectedPatchMode::Stage && !all_selected('-') {
        is_deleted_file = false;
    }

    let mut patch_hunks = Vec::new();
    let mut cumulative_delta: isize = 0;

    for (hunk_idx, (_header, orig_old_start, _orig_new_start, lines)) in
        hunks_data.into_iter().enumerate()
    {
        let mut out_lines: Vec<String> = Vec::new();
        let mut has_changes = false;

        // Each line with the "\ No newline at end of file" line after it, numbered as the
        // diff view numbers them: "\" lines don't count.
        let mut entries: Vec<(usize, &str, Option<&str>)> = Vec::new();
        for (line_idx, line) in numbered_hunk_lines(&lines) {
            match entries.last_mut() {
                Some(last) if line.starts_with('\\') => last.2 = Some(line),
                _ if line.starts_with('\\') => {}
                _ => entries.push((line_idx, line, None)),
            }
        }
        let emit = |out: &mut Vec<String>,
                    prefix: char,
                    (_, line, no_eol): (usize, &str, Option<&str>)| {
            out.push(format!("{prefix}{}", line.get(1..).unwrap_or_default()));
            out.extend(no_eol.map(str::to_string));
        };

        // A run of removed lines and the added lines after it pair up row by row, as the
        // side-by-side view shows them: the k-th removed line with the k-th added one. The
        // patch keeps that order, so what is staged or kept of a row lands where the row is,
        // not after the rest of the run.
        let mut at = 0;
        while at < entries.len() {
            let kind = |i: usize| entries.get(i).and_then(|e| e.1.chars().next());
            if !matches!(kind(at), Some('-' | '+')) {
                let (_, line, no_eol) = entries[at];
                out_lines.push(if line.starts_with(' ') {
                    line.to_string()
                } else {
                    format!(" {line}")
                });
                out_lines.extend(no_eol.map(str::to_string));
                at += 1;
                continue;
            }
            let dels = at;
            while kind(at) == Some('-') {
                at += 1;
            }
            let adds = at;
            while kind(at) == Some('+') {
                at += 1;
            }
            let (del_count, add_count) = (adds - dels, at - adds);
            for k in 0..del_count.max(add_count) {
                let old = (k < del_count).then(|| entries[dels + k]);
                let new = (k < add_count).then(|| entries[adds + k]);
                let is_sel =
                    |e: &(usize, &str, Option<&str>)| selected_lines.contains(&(hunk_idx, e.0));
                if let Some(old) = old {
                    if is_sel(&old) {
                        emit(&mut out_lines, '-', old);
                        has_changes = true;
                    } else if mode == SelectedPatchMode::Stage {
                        // Not staged: it stays in the index.
                        emit(&mut out_lines, ' ', old);
                    }
                }
                if let Some(new) = new {
                    if is_sel(&new) {
                        emit(&mut out_lines, '+', new);
                        has_changes = true;
                    } else if mode != SelectedPatchMode::Stage {
                        // Not unstaged or discarded: it stays in the file.
                        emit(&mut out_lines, ' ', new);
                    }
                }
            }
        }

        if !has_changes {
            continue;
        }

        let old_count = out_lines
            .iter()
            .filter(|l| l.starts_with(' ') || l.starts_with('-'))
            .count();
        let new_count = out_lines
            .iter()
            .filter(|l| l.starts_with(' ') || l.starts_with('+'))
            .count();

        let hunk_old_start = if new_file_kept && old_count > 0 {
            // The lines of a new file that stay start at its first line.
            orig_old_start.max(1)
        } else {
            orig_old_start
        };
        let hunk_new_start = (hunk_old_start as isize + cumulative_delta).max(1) as usize;
        cumulative_delta += new_count as isize - old_count as isize;

        let hunk_header = if hunk_old_start == 0 {
            format!("@@ -0,0 +{},{} @@", hunk_new_start, new_count)
        } else if is_deleted_file {
            format!("@@ -{},{} +0,0 @@", hunk_old_start, old_count)
        } else {
            format!(
                "@@ -{},{} +{},{} @@",
                hunk_old_start, old_count, hunk_new_start, new_count
            )
        };

        let mut hunk_body = String::new();
        hunk_body.push_str(&hunk_header);
        hunk_body.push('\n');
        for l in out_lines {
            hunk_body.push_str(&l);
            hunk_body.push('\n');
        }
        patch_hunks.push(hunk_body);
    }

    if patch_hunks.is_empty() {
        return None;
    }

    let (old_name, new_name) = (patch_path("a/", file_path), patch_path("b/", file_path));
    let mut full_patch = String::new();
    if is_new_file {
        full_patch.push_str(&format!("--- /dev/null\n+++ {new_name}\n"));
    } else if is_deleted_file {
        full_patch.push_str(&format!("--- {old_name}\n+++ /dev/null\n"));
    } else {
        full_patch.push_str(&format!("--- {old_name}\n+++ {new_name}\n"));
    }

    for h in patch_hunks {
        full_patch.push_str(&h);
    }

    Some(full_patch)
}

/// Builds a unified diff patch for an entire hunk by index (`hunk_index`, 0-based),
/// keeping the file header and recounting offsets for git apply.
pub fn build_hunk_patch(
    diff_text: &str,
    file_path: &str,
    hunk_index: usize,
    mode: SelectedPatchMode,
) -> Option<String> {
    let mut selected_lines = std::collections::HashSet::new();
    let mut current_hunk = 0usize;
    let mut in_hunk = false;
    let mut line_in_hunk = 0usize;

    for line in diff_text.split_terminator('\n') {
        if line.starts_with("diff ") {
            if in_hunk {
                current_hunk += 1;
            }
            in_hunk = false;
            continue;
        }
        if line.starts_with("@@") {
            if in_hunk {
                current_hunk += 1;
            }
            in_hunk = true;
            line_in_hunk = 0;
            continue;
        }
        if in_hunk {
            if current_hunk == hunk_index && !line.starts_with('\\') {
                selected_lines.insert((hunk_index, line_in_hunk));
            }
            if !line.starts_with('\\') {
                line_in_hunk += 1;
            }
        }
    }

    if selected_lines.is_empty() {
        return None;
    }

    build_selected_patch(diff_text, file_path, &selected_lines, mode)
}

/// Exports a commit as a formatted patch file (`git format-patch -1 <rev>`).
/// If `output_path` is a directory, writes into that directory; if it is a file path, writes to that file.
pub fn export_commit_patch(root: &str, rev: &str, output_path: &Path) -> AppResult<PathBuf> {
    not_an_option(rev, "revision")?;
    let rev = rev.trim();
    if rev.is_empty() {
        return Err(AppError::General(
            "Commit revision cannot be empty".to_string(),
        ));
    }
    if output_path.is_dir() {
        let out_str = git_exec(
            root,
            &[
                "format-patch",
                "-1",
                rev,
                "-o",
                &output_path.to_string_lossy(),
            ],
        )?;
        let written = out_str
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                output_path.join(format!("{}.patch", rev.chars().take(8).collect::<String>()))
            });
        Ok(written)
    } else {
        if let Some(parent) = output_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let patch_bytes = git_exec_bytes(root, &["format-patch", "-1", rev, "--stdout"])?;
        std::fs::write(output_path, patch_bytes)?;
        Ok(output_path.to_path_buf())
    }
}

/// Exports uncommitted working tree changes as a unified binary patch.
pub fn export_working_patch(
    root: &str,
    staged_only: bool,
    output_path: &Path,
) -> AppResult<PathBuf> {
    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let patch_bytes = if staged_only {
        git_exec_bytes(root, &["diff", "--cached", "--binary"])?
    } else {
        git_exec_bytes(root, &["diff", "HEAD", "--binary"])
            .or_else(|_| git_exec_bytes(root, &["diff", "--binary"]))?
    };
    std::fs::write(output_path, patch_bytes)?;
    Ok(output_path.to_path_buf())
}

/// Verifies whether a patch file applies cleanly without making changes (`git apply --check`).
/// git's exit status decides: warnings it prints (trailing whitespace) don't stop a patch.
pub fn check_patch(root: &str, patch_path: &Path) -> AppResult<()> {
    let patch_str = patch_path.to_string_lossy();
    git_exec(root, &["apply", "--check", &patch_str])?;
    Ok(())
}

/// What git said about a patch it applied: its output, or `done` when it said nothing.
fn patch_outcome(stdout: &str, stderr: &str, done: String) -> String {
    let said: Vec<&str> = [stdout.trim(), stderr.trim()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect();
    if said.is_empty() {
        done
    } else {
        said.join("\n")
    }
}

/// Applies a patch to the working copy or index (`git apply [--3way] [--index] <patch>`).
pub fn apply_patch(
    root: &str,
    patch_path: &Path,
    three_way: bool,
    index: bool,
) -> AppResult<String> {
    let mut args = vec!["apply".to_string()];
    if three_way {
        args.push("--3way".to_string());
    }
    if index {
        args.push("--index".to_string());
    }
    args.push(patch_path.to_string_lossy().to_string());
    // `--3way` reports "Applied patch to 'x' cleanly." on stderr: only the exit status fails.
    let (stdout, stderr) = crate::git::exec::git_exec_with_stderr(root, &args)?;
    Ok(patch_outcome(
        &stdout,
        &stderr,
        format!("Patch applied from {}", patch_path.display()),
    ))
}

/// Applies a mailbox/format-patch patch as a commit (`git am [--3way] <patch>`).
pub fn am_patch(root: &str, patch_path: &Path, three_way: bool) -> AppResult<String> {
    let mut args = vec!["am".to_string()];
    if three_way {
        args.push("--3way".to_string());
    }
    args.push(patch_path.to_string_lossy().to_string());
    let (stdout, stderr) = crate::git::exec::git_exec_with_stderr(root, &args)?;
    Ok(patch_outcome(
        &stdout,
        &stderr,
        format!("Patch committed from {}", patch_path.display()),
    ))
}

/// Exports a repository commit or tree-ish as a compressed archive (`git archive`).
/// Supports `.zip`, `.tar.gz`, `.tgz`, `.tar`.
pub fn export_archive(
    root: &str,
    tree_ish: &str,
    output_path: &Path,
    prefix: Option<&str>,
) -> AppResult<PathBuf> {
    let tree_ish = tree_ish.trim();
    if tree_ish.is_empty() {
        return Err(AppError::General(
            "Tree-ish revision cannot be empty".to_string(),
        ));
    }
    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let out_str = output_path.to_string_lossy();
    let fmt = if out_str.ends_with(".tar.gz") || out_str.ends_with(".tgz") {
        "tar.gz"
    } else if out_str.ends_with(".tar") {
        "tar"
    } else {
        "zip"
    };

    let mut args = vec![
        "archive".to_string(),
        format!("--format={fmt}"),
        format!("--output={out_str}"),
    ];
    if let Some(pfx) = prefix {
        let p = pfx.trim();
        if !p.is_empty() {
            let normalized = if p.ends_with("/") {
                p.to_string()
            } else {
                format!("{p}/")
            };
            args.push(format!("--prefix={normalized}"));
        }
    }
    args.push(tree_ish.to_string());

    git_exec(root, &args)?;
    Ok(output_path.to_path_buf())
}
