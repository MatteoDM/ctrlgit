//! Submodules.

use super::*;

/// After a checkout, moves the submodules the user initialised to the commits the new HEAD
/// records: `git submodule update` without `--init`, so a submodule left out on purpose (a large
/// optional one) is not cloned.
pub fn update_submodules_after_checkout(root: &str, recursive: bool) -> AppResult<()> {
    let mut args = vec!["submodule", "update"];
    if recursive {
        args.push("--recursive");
    }
    git_exec(root, &args)?;
    Ok(())
}

pub fn update_submodules(root: &str, paths: Option<&[String]>, recursive: bool) -> AppResult<()> {
    let mut args = vec!["submodule", "update", "--init"];
    if recursive {
        args.push("--recursive");
    }
    if let Some(p) = paths {
        for path in p {
            args.push(path.as_str());
        }
    }
    git_exec(root, &args)?;
    Ok(())
}

/// Adds a new submodule to the repository: `git submodule add [-b <branch>] -- <url> <path>`.
/// git refuses the `file` transport for submodules by default since 2.38.1 (CVE-2022-39253);
/// it is allowed here only when the URL the user typed is itself a local repository, never
/// for a remote one whose own content could point there.
pub fn add_submodule(root: &str, url: &str, path: &str, branch: Option<&str>) -> AppResult<()> {
    if let Some(value) = branch {
        not_an_option(value, "branch")?;
    }
    let url = url.trim();
    let is_local = url.starts_with("file://")
        || url.starts_with('/')
        || url.starts_with("./")
        || url.starts_with("../")
        || url.starts_with('~')
        || (url.len() > 2
            && url.as_bytes()[1] == b':'
            && matches!(url.as_bytes()[2], b'\\' | b'/'));
    let mut args = if is_local {
        vec!["-c", "protocol.file.allow=always", "submodule", "add"]
    } else {
        vec!["submodule", "add"]
    };
    let b_str;
    if let Some(b) = branch.filter(|b| !b.trim().is_empty()) {
        args.push("-b");
        b_str = b.trim();
        args.push(b_str);
    }
    args.push("--");
    args.push(url);
    args.push(path);
    git_exec(root, &args)?;
    Ok(())
}

/// Deinitializes a submodule: `git submodule deinit [-f] -- <path>`.
pub fn deinit_submodule(root: &str, path: &str, force: bool) -> AppResult<()> {
    let mut args = vec!["submodule", "deinit"];
    if force {
        args.push("-f");
    }
    args.push("--");
    args.push(path);
    git_exec(root, &args)?;
    Ok(())
}

/// Synchronizes submodules' remote URL configuration: `git submodule sync [--recursive] [-- <paths>]`.
pub fn sync_submodules(root: &str, paths: Option<&[String]>, recursive: bool) -> AppResult<()> {
    let mut args = vec!["submodule", "sync"];
    if recursive {
        args.push("--recursive");
    }
    if let Some(p) = paths {
        args.push("--");
        for path in p {
            args.push(path.as_str());
        }
    }
    git_exec(root, &args)?;
    Ok(())
}
