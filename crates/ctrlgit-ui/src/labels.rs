//! One action, one name (interface review 0.33, B1 and B2; rules R10.12 and R10.13): the names of
//! the actions menus, buttons and the palette offer most, written once. A menu entry, a button or
//! a palette title for one of these actions takes its name from here; the table is in
//! `docs/spec/glossary.md` (*Action names*).
//!
//! The names follow three rules (R10.13), checked by the tests of this module and of
//! `tests/action_names.rs`:
//! - Title Case: every word capitalized but the short ones (`a`, `as`, `to`, `in`, `with`, …);
//! - "…" (one character, U+2026) when a dialog or a confirmation follows before anything runs,
//!   never on a submenu, never "...";
//! - red (`buttons::danger_item`) for what deletes or discards and asks first; the warning's color
//!   (`buttons::warning_item`) for a force push, which rewrites the remote and asks first.
//!
//! `tests/action_names.rs` reads the sources and fails on a name this table replaced.

// ── Checkout ─────────────────────────────────────────────────────────────────────────────────

/// A local branch that is not the current one, from its own menu.
pub const CHECK_OUT_BRANCH: &str = "Check Out Branch";
/// A tag, from its own menu: git leaves `HEAD` on its commit.
pub const CHECK_OUT_TAG: &str = "Check Out Tag (Detached HEAD)";
/// A commit, from its row or the Reflog Explorer.
pub const CHECK_OUT_COMMIT: &str = "Check Out Commit (Detached HEAD)";
/// The button that makes a branch and checks it out.
pub const CREATE_AND_CHECK_OUT: &str = "Create & Check Out";
/// The button of a pull request in the list of a hosting service.
pub const CHECK_OUT: &str = "Check Out";
/// The palette's title (with a picker of the branches).
pub const PALETTE_CHECK_OUT_BRANCH: &str = "Git: Check Out Branch…";

/// A branch named in a menu that lists several (the commit's).
pub fn check_out(name: &str) -> String {
    format!("Check Out '{name}'")
}

/// A tag named in a menu that lists several (the commit's).
pub fn check_out_tag(name: &str) -> String {
    format!("Check Out Tag '{name}' (Detached HEAD)")
}

/// A remote branch with no local branch yet: a local one is made, tracking it.
pub fn check_out_as(remote: &str, local: &str) -> String {
    format!("Check Out '{remote}' as '{local}'")
}

// ── Force push ───────────────────────────────────────────────────────────────────────────────

/// The current branch: menus, the action bar's menu, the dialog of a rejected push.
pub const FORCE_PUSH: &str = "Force Push…";
/// The title of the dialogs that ask before a force push.
pub const FORCE_PUSH_TITLE: &str = "Force Push";
/// The button of those dialogs that pushes with `--force-with-lease`.
pub const FORCE_PUSH_WITH_LEASE: &str = "Force Push with Lease";
/// The button that pushes with `--force`.
pub const FORCE_PUSH_FORCE: &str = "Force Push (--force)";
/// The palette's title.
pub const PALETTE_FORCE_PUSH: &str = "Git: Force Push…";

/// A branch named in its own menu.
pub fn force_push_branch(branch: &str) -> String {
    format!("Force Push '{branch}'…")
}

/// A branch dropped on a remote branch.
pub fn force_push_to(branch: &str, target: &str) -> String {
    format!("Force Push '{branch}' to '{target}'…")
}

// ── Stash ────────────────────────────────────────────────────────────────────────────────────

/// Apply a stash and keep it in the list.
pub const APPLY_STASH: &str = "Apply Stash";
/// Apply a stash and remove it from the list.
pub const POP_STASH: &str = "Pop Stash";
/// Remove a stash, after asking.
pub const DROP_STASH: &str = "Drop Stash…";
/// The newest stash, kept in the list.
pub const APPLY_LATEST_STASH: &str = "Apply Latest Stash";
/// The newest stash, removed from the list.
pub const POP_LATEST_STASH: &str = "Pop Latest Stash";
/// The dialog with a message and the options.
pub const STASH_CHANGES: &str = "Stash Changes…";
/// Every change, untracked files included, with no question.
pub const QUICK_STASH: &str = "Quick Stash (Include Untracked)";
/// Only the staged changes (`--staged`).
pub const STASH_STAGED_ONLY: &str = "Stash Staged Changes Only";
/// A branch made from a stash.
pub const BRANCH_FROM_STASH: &str = "Branch from Stash…";
/// A stash written to a patch file.
pub const EXPORT_STASH_AS_PATCH: &str = "Export Stash as Patch…";
/// Every stash, after asking.
pub const CLEAR_ALL_STASHES: &str = "Clear All Stashes…";
/// What *Apply Stash* does, for its tooltip.
pub const APPLY_STASH_DOES: &str = "Apply the stash's changes and keep it in the list";
/// What *Pop Stash* does, for its tooltip.
pub const POP_STASH_DOES: &str = "Apply the stash's changes and remove it from the list";
/// What *Drop Stash…* does, for its tooltip.
pub const DROP_STASH_DOES: &str = "Remove the stash from the list, after asking";
/// The message of a quick stash.
pub const QUICK_STASH_MESSAGE: &str = "CtrlGit quick stash";
/// What *Quick Stash* does, for its tooltip.
pub const QUICK_STASH_DOES: &str =
    "Stash every change, untracked files included, with the message 'CtrlGit quick stash'";
/// Several stashes picked in STASHES.
pub fn drop_stashes(count: usize) -> String {
    format!("Drop {count} Stashes…")
}

// ── Reset ────────────────────────────────────────────────────────────────────────────────────

/// `git reset --soft`.
pub const SOFT_RESET: &str = "Soft Reset (Keep Changes Staged)";
/// `git reset --mixed`.
pub const MIXED_RESET: &str = "Mixed Reset (Keep Changes Unstaged)";
/// `git reset --hard`, after asking.
pub const HARD_RESET: &str = "Hard Reset (Discard Changes)…";
/// The title and the button of the question before a hard reset.
pub const HARD_RESET_TITLE: &str = "Hard Reset";

/// The submenu of a commit's row.
pub fn reset_to_here(branch: &str) -> String {
    format!("Reset '{branch}' to Here")
}

/// The submenu of an entry of the Reflog Explorer.
pub fn reset_to_this_entry(branch: &str) -> String {
    format!("Reset '{branch}' to This Entry")
}

// ── File manager ─────────────────────────────────────────────────────────────────────────────

/// Show a file, a folder or the repository in the system's file manager.
pub const REVEAL_IN_FILE_MANAGER: &str = "Reveal in File Manager";

/// Copy the address of a commit's page on its hosting service: the graph's menu, the commit's
/// card and the palette say it alike (interface review 0.33, E2).
pub const COPY_COMMIT_LINK: &str = "Copy Commit Link";

// ── Merge tool ───────────────────────────────────────────────────────────────────────────────

/// CtrlGit's own merge tool, in the inspector.
pub const OPEN_IN_MERGE_TOOL: &str = "Open in Merge Tool";
/// A conflict already resolved, opened again in the merge tool.
pub const REOPEN_IN_MERGE_TOOL: &str = "Reopen in Merge Tool";
/// The program of Settings → External Tools, when it has no name of its own.
pub const OPEN_IN_EXTERNAL_MERGE_TOOL: &str = "Open in External Merge Tool";

// ── LFS locks ────────────────────────────────────────────────────────────────────────────────

/// Lock a file on the LFS server.
pub const LOCK_LFS_FILE: &str = "Lock LFS File";
/// Release a lock held on the LFS server.
pub const UNLOCK_LFS_FILE: &str = "Unlock LFS File";
/// The window of the locks held on the LFS server.
pub const MANAGE_LFS_LOCKS: &str = "Manage LFS Locks…";
/// The palette's title.
pub const PALETTE_MANAGE_LFS_LOCKS: &str = "Git LFS: Manage Locks…";
/// The submenu of the files' menus.
pub const GIT_LFS_SUBMENU: &str = "Git LFS";

/// Several files picked in a list.
pub fn lock_lfs_files(count: usize) -> String {
    format!("Lock {count} LFS Files")
}

/// Several files picked in a list.
pub fn unlock_lfs_files(count: usize) -> String {
    format!("Unlock {count} LFS Files")
}

// ── Hide in the graph ────────────────────────────────────────────────────────────────────────

/// Hide a branch, a tag or a stash in the graph, or show it again (one word for one thing: the
/// palette alone keeps *mute* as a word to search by).
pub fn hide_in_graph(kind: &str, name: &str, hidden: bool) -> String {
    if hidden {
        format!("\u{E220} Show {kind} '{name}' in Graph")
    } else {
        format!("\u{E220} Hide {kind} '{name}' in Graph")
    }
}

/// Show only a branch's history in the graph (the solo view), named as *Hide Branch 'x' in
/// Graph* is (the targeted review of 0.33, minor 22).
pub fn solo_in_graph(name: &str) -> String {
    format!("\u{E47C} Solo Branch '{name}' in Graph")
}

/// Every name of this module, with what follows it: for the tests of the rules.
#[cfg(test)]
pub(crate) fn all() -> Vec<(String, Follows)> {
    use Follows::*;
    vec![
        (CHECK_OUT_BRANCH.into(), Runs),
        (COPY_COMMIT_LINK.into(), Runs),
        (CHECK_OUT_TAG.into(), Runs),
        (CHECK_OUT_COMMIT.into(), Runs),
        (CREATE_AND_CHECK_OUT.into(), Runs),
        (CHECK_OUT.into(), Runs),
        (PALETTE_CHECK_OUT_BRANCH.into(), Dialog),
        (check_out("main"), Runs),
        (check_out_tag("v1.0"), Runs),
        (check_out_as("origin/topic", "topic"), Runs),
        (FORCE_PUSH.into(), Dialog),
        (FORCE_PUSH_TITLE.into(), Runs),
        (FORCE_PUSH_WITH_LEASE.into(), Runs),
        (FORCE_PUSH_FORCE.into(), Runs),
        (PALETTE_FORCE_PUSH.into(), Dialog),
        (force_push_branch("main"), Dialog),
        (force_push_to("main", "origin/main"), Dialog),
        (APPLY_STASH.into(), Runs),
        (POP_STASH.into(), Runs),
        (DROP_STASH.into(), Dialog),
        (APPLY_LATEST_STASH.into(), Runs),
        (POP_LATEST_STASH.into(), Runs),
        (STASH_CHANGES.into(), Dialog),
        (QUICK_STASH.into(), Runs),
        (STASH_STAGED_ONLY.into(), Runs),
        (BRANCH_FROM_STASH.into(), Dialog),
        (EXPORT_STASH_AS_PATCH.into(), Dialog),
        (CLEAR_ALL_STASHES.into(), Dialog),
        (drop_stashes(2), Dialog),
        (SOFT_RESET.into(), Runs),
        (MIXED_RESET.into(), Runs),
        (HARD_RESET.into(), Dialog),
        (HARD_RESET_TITLE.into(), Runs),
        (reset_to_here("main"), Submenu),
        (reset_to_this_entry("main"), Submenu),
        (REVEAL_IN_FILE_MANAGER.into(), Runs),
        (OPEN_IN_MERGE_TOOL.into(), Runs),
        (REOPEN_IN_MERGE_TOOL.into(), Runs),
        (OPEN_IN_EXTERNAL_MERGE_TOOL.into(), Runs),
        (LOCK_LFS_FILE.into(), Runs),
        (UNLOCK_LFS_FILE.into(), Runs),
        (MANAGE_LFS_LOCKS.into(), Dialog),
        (PALETTE_MANAGE_LFS_LOCKS.into(), Dialog),
        (GIT_LFS_SUBMENU.into(), Submenu),
        (lock_lfs_files(2), Runs),
        (unlock_lfs_files(2), Runs),
        (hide_in_graph("Branch", "main", false), Runs),
        (hide_in_graph("Tag", "v1.0", true), Runs),
        (solo_in_graph("main"), Runs),
    ]
}

/// What a name leads to, for the rule of "…".
#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Follows {
    /// It runs at once, or it is a dialog's own title or button.
    Runs,
    /// A dialog, a picker or a confirmation opens first.
    Dialog,
    /// A submenu opens.
    Submenu,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The words Title Case leaves in lower case (articles, conjunctions, short prepositions).
    const SMALL: &[&str] = &[
        "a", "an", "the", "and", "or", "as", "at", "by", "for", "from", "in", "into", "of", "on",
        "onto", "to", "with",
    ];

    /// The words of a name that Title Case looks at, each with whether it begins a title (the
    /// first word, or the one after a `Git:` prefix): not a quoted name, a flag or a number.
    fn words(name: &str) -> Vec<(&str, bool)> {
        let mut out = Vec::new();
        let mut quoted = false;
        let mut begins = true;
        for word in name.split_whitespace() {
            if word.starts_with('\'') || word.starts_with("('") {
                quoted = true;
            }
            if !quoted {
                let bare = word.trim_matches(|c: char| !c.is_alphanumeric() && c != '-');
                if !bare.is_empty()
                    && !bare.starts_with("--")
                    && !bare.chars().next().is_some_and(|c| c.is_ascii_digit())
                {
                    out.push((bare, begins));
                }
            }
            begins = word.ends_with(':');
            if quoted && word.len() > 1 && word.trim_end_matches([')', '…', ',']).ends_with('\'')
            {
                quoted = false;
            }
        }
        out
    }

    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn app_menu_bar__the_names_of_actions_follow_title_case_and_the_ellipsis_rule() {
        let mut wrong = Vec::new();
        for (name, follows) in all() {
            for (word, first) in words(&name) {
                let lower = SMALL.contains(&word);
                let capital = word.chars().next().is_some_and(|c| c.is_uppercase());
                if !capital && (first || !lower) {
                    wrong.push(format!("{name:?}: '{word}' is not capitalized"));
                }
                if capital && !first && lower && word != "LFS" {
                    wrong.push(format!("{name:?}: '{word}' is a short word, in lower case"));
                }
            }
            if name.contains("...") {
                wrong.push(format!("{name:?}: three dots instead of '…'"));
            }
            match follows {
                Follows::Dialog if !name.ends_with('…') => {
                    wrong.push(format!("{name:?}: a dialog follows, so it ends with '…'"))
                }
                Follows::Runs | Follows::Submenu if name.contains('…') => {
                    wrong.push(format!("{name:?}: nothing asks first, so no '…'"))
                }
                _ => {}
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
}
