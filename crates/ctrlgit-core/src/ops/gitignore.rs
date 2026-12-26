//! Adding paths to `.gitignore`.

use super::*;

/// Options for ignoring a file in `.gitignore`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitignoreOptions {
    /// Exact file anchored to repository root, e.g. `"/src/main.rs"`.
    pub file_pattern: String,
    /// Wildcard for all files with the same extension, e.g. `"*.rs"`.
    pub ext_pattern: Option<String>,
    /// Immediate folder containing the file, e.g. `"/src/"`.
    pub dir_pattern: Option<String>,
    /// Top-level folder if nested in multiple subdirectories, e.g. `"/target/"`.
    pub top_dir_pattern: Option<String>,
}

/// `text` as `.gitignore` reads it literally: `[`, `]`, `*`, `?`, `\`, `!` and `#` escaped, and
/// so are spaces at the end, which git would drop. `/` is left as the separator it is.
pub fn gitignore_escape(text: &str) -> String {
    let kept = text.trim_end_matches(' ');
    let mut out = String::with_capacity(text.len() + 4);
    for ch in kept.chars() {
        if matches!(ch, '[' | ']' | '*' | '?' | '\\' | '!' | '#') {
            out.push('\\');
        }
        out.push(ch);
    }
    for _ in kept.len()..text.len() {
        out.push_str("\\ ");
    }
    out
}

/// The `.gitignore` pattern for exactly the file (or, with `dir`, the folder) at `path` from
/// the repository's root: `/pages/\[id\].tsx`, never a pattern that matches other names too.
pub fn gitignore_path_pattern(path: &str, dir: bool) -> String {
    let clean = path.trim_matches('/');
    format!("/{}{}", gitignore_escape(clean), if dir { "/" } else { "" })
}

impl GitignoreOptions {
    pub fn for_path(path: &str) -> Self {
        let clean = path.trim_start_matches('/');
        let file_pattern = gitignore_path_pattern(clean, false);

        let file_name = clean.rsplit('/').next().unwrap_or(clean);
        let ext_pattern = if let Some(dot_idx) = file_name.rfind('.') {
            if dot_idx > 0 && dot_idx < file_name.len() - 1 {
                Some(format!("*.{}", gitignore_escape(&file_name[dot_idx + 1..])))
            } else {
                None
            }
        } else {
            None
        };

        let (dir_pattern, top_dir_pattern) = if let Some(last_slash) = clean.rfind('/') {
            let immediate = gitignore_path_pattern(&clean[..last_slash], true);
            let top = if let Some(first_slash) = clean.find('/') {
                if first_slash < last_slash {
                    Some(gitignore_path_pattern(&clean[..first_slash], true))
                } else {
                    None
                }
            } else {
                None
            };
            (Some(immediate), top)
        } else {
            (None, None)
        };

        Self {
            file_pattern,
            ext_pattern,
            dir_pattern,
            top_dir_pattern,
        }
    }
}

/// Appends multiple patterns to `.gitignore` at `root`, skipping any already present.
/// Creates `.gitignore` if it does not exist, and preserves CRLF if already used.
pub fn add_patterns_to_gitignore(root: &str, patterns: &[String]) -> AppResult<()> {
    let gitignore_path = std::path::Path::new(root).join(".gitignore");
    let mut content = if gitignore_path.exists() {
        std::fs::read_to_string(&gitignore_path)?
    } else {
        String::new()
    };

    let eol = if content.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut modified = false;

    for pattern in patterns {
        // Spaces at the end go, but not one escaped with `\` (a name that ends with a space).
        let pattern = pattern.trim_start();
        let mut trimmed = pattern.trim_end();
        if trimmed.ends_with('\\') && trimmed.len() < pattern.len() {
            trimmed = &pattern[..trimmed.len() + 1];
        }
        if trimmed.is_empty() {
            continue;
        }
        if content.lines().any(|line| line.trim() == trimmed) {
            continue;
        }
        if !content.is_empty() && !content.ends_with('\n') {
            content.push_str(eol);
        }
        content.push_str(trimmed);
        content.push_str(eol);
        modified = true;
    }

    if modified || !gitignore_path.exists() {
        crate::whole_files::write(root, &gitignore_path, content.as_bytes())?;
    }
    Ok(())
}

/// Appends a single pattern to `.gitignore` at `root`, skipping it if already present.
pub fn add_to_gitignore(root: &str, pattern: &str) -> AppResult<()> {
    add_patterns_to_gitignore(root, &[pattern.to_string()])
}
