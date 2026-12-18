//! Two versions of a branch side by side (`git range-diff`), before and after a rebase or a
//! force push: which commits stayed the same, which changed and how, which came and which went.

use super::*;

/// What `git range-diff` says of a pair of commits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeDiffKind {
    /// `=`: the same change, maybe on another base.
    Same,
    /// `!`: the change or its message differs.
    Changed,
    /// `<`: only in the old version.
    Removed,
    /// `>`: only in the new version.
    Added,
}

/// A row of `git range-diff`: a commit of the old version and its counterpart in the new one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RangeDiffPair {
    pub kind: RangeDiffKind,
    /// Its place among the old version's commits (1-based) and its full id; `None` for a commit
    /// only in the new version.
    pub old: Option<(u32, String)>,
    /// The same in the new version; `None` for a commit only in the old one.
    pub new: Option<(u32, String)>,
    pub subject: String,
    /// For a changed pair, the difference between the two changes (a diff of the two
    /// patches, its message and metadata included), as git writes it under the row.
    pub interdiff: String,
}

/// The commits of `old` and of `new` compared: `git range-diff <base> <old> <new>` (the commits
/// each has since `base`), or `git range-diff <old>...<new>` (since where they part) without a
/// base. All are revisions; none may start with `-`.
pub fn range_diff(
    root: &str,
    base: Option<&str>,
    old: &str,
    new: &str,
) -> AppResult<Vec<RangeDiffPair>> {
    not_an_option(old, "revision")?;
    not_an_option(new, "revision")?;
    // A branch is the branch, not a tag of its name, which git takes first.
    let (old, new) = (&named_revision(root, old), &named_revision(root, new));
    let base = base.map(|base| named_revision(root, base));
    let base = base.as_deref();
    let symmetric;
    // Full ids with every git: Git 2.39 abbreviates the rows of `range-diff` to `core.abbrev`
    // whatever `--abbrev` says (2.42 follows `--abbrev`), and `no` is the whole id (64
    // characters with SHA-256).
    let mut args = vec!["-c", "core.abbrev=no", "range-diff", "--no-color"];
    match base {
        Some(base) => {
            not_an_option(base, "revision")?;
            args.extend([base, old, new]);
        }
        None => {
            symmetric = format!("{old}...{new}");
            args.push(&symmetric);
        }
    }
    let output = git_exec(root, &args)?;
    Ok(parse_range_diff(&output))
}

/// Reads `git -c core.abbrev=no range-diff --no-color` output: a row per pair, and under a changed one
/// its interdiff, indented by four spaces.
pub fn parse_range_diff(output: &str) -> Vec<RangeDiffPair> {
    let mut pairs: Vec<RangeDiffPair> = Vec::new();
    for line in output.lines() {
        if let Some(pair) = parse_row(line) {
            pairs.push(pair);
        } else if let Some(pair) = pairs.last_mut() {
            let text = line.strip_prefix("    ").unwrap_or(line);
            pair.interdiff.push_str(text);
            pair.interdiff.push('\n');
        }
    }
    pairs
}

/// `1:  <id> = 2:  <id> subject`, with `-:  -------` for a side that lacks the commit.
fn parse_row(line: &str) -> Option<RangeDiffPair> {
    if line.starts_with("    ") {
        return None;
    }
    let mut rest = line.trim_start();
    let side = |rest: &mut &str| -> Option<Option<(u32, String)>> {
        let (number, after) = rest.split_once(':')?;
        let after = after.trim_start();
        let (id, after) = after.split_once(' ')?;
        *rest = after.trim_start();
        if number == "-" {
            return id.chars().all(|c| c == '-').then_some(None);
        }
        let number: u32 = number.parse().ok()?;
        if id.len() < 4 || !id.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        Some(Some((number, id.to_string())))
    };
    let old = side(&mut rest)?;
    let (sign, after) = rest.split_once(' ')?;
    let kind = match sign {
        "=" => RangeDiffKind::Same,
        "!" => RangeDiffKind::Changed,
        "<" => RangeDiffKind::Removed,
        ">" => RangeDiffKind::Added,
        _ => return None,
    };
    rest = after.trim_start();
    let new = side(&mut rest)?;
    Some(RangeDiffPair {
        kind,
        old,
        new,
        subject: rest.to_string(),
        interdiff: String::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_and_interdiffs_are_read() {
        let a = "a".repeat(40);
        let b = "b".repeat(40);
        let c = "c".repeat(40);
        let d = "d".repeat(40);
        let output = format!(
            "-:  ------- > 1:  {a} main z\n\
             1:  {b} = 2:  {c} add b\n\
             2:  {d} ! 3:  {a} add y\n    @@ Metadata\n     Author: a <a@b>\n    -    add y\n    +    add y (reworded)\n\
             3:  {c} < -:  ------- dropped: with = and ! in it\n"
        );
        let pairs = parse_range_diff(&output);
        let kinds: Vec<RangeDiffKind> = pairs.iter().map(|p| p.kind).collect();
        assert_eq!(
            kinds,
            vec![
                RangeDiffKind::Added,
                RangeDiffKind::Same,
                RangeDiffKind::Changed,
                RangeDiffKind::Removed
            ]
        );
        assert_eq!(pairs[0].old, None);
        assert_eq!(pairs[0].new, Some((1, a.clone())));
        assert_eq!(pairs[1].old, Some((1, b)));
        assert_eq!(pairs[2].subject, "add y");
        assert_eq!(
            pairs[2].interdiff,
            "@@ Metadata\n Author: a <a@b>\n-    add y\n+    add y (reworded)\n"
        );
        assert_eq!(pairs[3].new, None);
        assert_eq!(pairs[3].subject, "dropped: with = and ! in it");
        assert!(pairs[1].interdiff.is_empty());
    }
}
