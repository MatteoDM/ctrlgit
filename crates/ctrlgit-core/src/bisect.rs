//! `git bisect`: start a search for the commit that introduced a bug, mark the commit git checked
//! out as good, bad or untestable, and read where the search stands for the bisect view.

use crate::error::{AppError, AppResult};
use crate::git::exec::git_exec;
use crate::git::parse::parse_bisect_refs;

/// The most commits the view lists; larger ranges are counted, not listed in full.
const LIST_LIMIT: usize = 2000;
/// Commits offered to pick the missing good (or bad) commit from.
const PICK_LIMIT: usize = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BisectVerdict {
    Good,
    Bad,
    /// The commit can't be tested (it doesn't build, for example).
    Skip,
}

impl BisectVerdict {
    fn command(self) -> &'static str {
        match self {
            BisectVerdict::Good => "good",
            BisectVerdict::Bad => "bad",
            BisectVerdict::Skip => "skip",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BisectCommit {
    pub hash: String,
    pub short: String,
    pub subject: String,
    pub author: String,
    /// Unix seconds.
    pub date: i64,
}

/// What is known about a commit listed in the bisect view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BisectMark {
    Good,
    Bad,
    Skipped,
    /// Still a candidate for the first bad commit.
    Untested,
    /// Offered while picking the missing good or bad commit.
    Pickable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BisectPhase {
    /// A bad commit is marked; a good one is needed before git can pick a commit to test.
    NeedGood,
    /// Good commits are marked; a bad one is needed.
    NeedBad,
    /// Git checked out a commit to test; `remaining` commits are still candidates.
    Testing { remaining: usize, steps: u32 },
    /// The first bad commit.
    Found { hash: String },
    /// Only skipped commits are left: the first bad commit is one of them or the bad one.
    OnlySkipped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BisectView {
    pub phase: BisectPhase,
    pub bad: Option<String>,
    pub good: Vec<String>,
    pub skipped: Vec<String>,
    /// The commit checked out (HEAD), the one to test.
    pub current: Option<BisectCommit>,
    /// Newest first: the candidates, then the good commits; while a good or bad commit is still
    /// missing, the commits to pick it from.
    pub rows: Vec<(BisectCommit, BisectMark)>,
    /// Candidates beyond those listed.
    pub more: usize,
}

/// Starts a bisect with `bad` (a commit, or HEAD) and, when known, a `good` one; with both, git
/// checks out the first commit to test. Refused while a merge, a rebase or another operation is
/// stopped, as every checkout is: git starts it all the same, and the operation is lost or goes on
/// where the bisect left `HEAD`.
pub fn bisect_start(root: &str, bad: &str, good: Option<&str>) -> AppResult<String> {
    for commit in std::iter::once(bad).chain(good) {
        crate::ops::not_an_option(commit, "revision")?;
    }
    crate::ops::refuse_checkout_during_operation(root)?;
    let mut args = vec!["bisect", "start", bad];
    if let Some(good) = good {
        args.push(good);
    }
    step(root, &args)
}

/// Why the bisect takes no answer and does not end while operation `kind`, begun during it, is
/// stopped, and the way out.
pub fn no_step_during(kind: &str) -> String {
    format!(
        "{} is in progress: Continue or Abort it first, then go on with the bisect",
        crate::ops::an_operation(kind)
    )
}

/// [`no_step_during`] of the operation stopped in `root` now, or `None` when the bisect goes on.
/// Each step is a checkout: git would forget a merge, and a rebase or a cherry-pick aborted after
/// it would move the branch just checked out to the commit under test. A few probes, no git.
pub fn step_off(root: &str) -> Option<String> {
    let kind = crate::ops::stopped_operation(root)?;
    let git_dir = crate::git::gitdir::resolve_git_dirs(std::path::Path::new(root))?.git_dir;
    (!goes_on_beside(&git_dir)).then(|| no_step_during(&kind))
}

/// Whether what is stopped in the Git directory `git_dir` does not keep the bisect in progress from
/// going on. Something started before the bisect, from a terminal: the end of the bisect goes back
/// to where it stands, and is the way to go on with it. Or files git left behind with nothing in
/// them, which *Continue* and *Abort* cannot end.
pub(crate) fn goes_on_beside(git_dir: &std::path::Path) -> bool {
    let has = |name: &str| git_dir.join(name).exists();
    let written = |name: &str| std::fs::metadata(git_dir.join(name)).ok()?.modified().ok();
    let Some(bisect) = written("BISECT_START") else {
        return false;
    };
    let markers = ["MERGE_HEAD", "CHERRY_PICK_HEAD", "REVERT_HEAD"];
    if markers.iter().any(|name| written(name) >= Some(bisect)) {
        return false;
    }
    // Each file timed here is written once, as the operation starts.
    let text = |name: &str| crate::git::gitdir::state_text(&git_dir.join(name)).ok();
    if has("rebase-merge") || has("rebase-apply/rebasing") {
        let of = text("rebase-merge/head-name").or_else(|| text("rebase-apply/head-name"));
        let Some(of) = of else {
            return true;
        };
        // Of a branch, *Abort* moves that branch alone. Of the commit checked out, it moves what
        // is checked out then: begun in the bisect, unless the bisect too started from a commit,
        // whatever the time of a bisect started again says.
        let from = text("BISECT_START").unwrap_or_default();
        let from = from.trim();
        let from_a_commit =
            matches!(from.len(), 40 | 64) && from.bytes().all(|b| b.is_ascii_hexdigit());
        let began = written("rebase-merge/onto").or_else(|| written("rebase-apply/onto"));
        return (of.starts_with("refs/heads/") || from_a_commit)
            && began.is_some_and(|began| began <= bisect);
    }
    if has("rebase-apply") {
        return written("rebase-apply/last").is_some_and(|began| began < bisect);
    }
    // A series of commits, between two of them: one stopped at a commit is forgotten by a step.
    if markers.iter().any(|name| has(name)) {
        return false;
    }
    let todo = std::fs::metadata(git_dir.join("sequencer/todo"));
    todo.is_ok_and(|todo| todo.len() == 0)
        || written("sequencer/head").is_some_and(|began| began < bisect)
}

fn refuse_during_operation(root: &str) -> AppResult<()> {
    match step_off(root) {
        Some(why) => Err(AppError::Refused(format!("{why}. Nothing was changed."))),
        None => Ok(()),
    }
}

/// A bisect command that checks out a commit to test: one git could not check out whole (a
/// file in use by another program) is an error naming the files, as testing it would test
/// something else.
///
/// A commit made during the bisect and left where it was is said after git's line: git's own checkout
/// there is quiet.
fn step(root: &str, args: &[&str]) -> AppResult<String> {
    let was = detached_since(root);
    let step = crate::ops::checkout_step(
        root,
        args,
        &[],
        || {
            let short = git_exec(root, &["rev-parse", "--short", "HEAD"]).unwrap_or_default();
            format!("Checked out {} to test", short.trim())
        },
        "commit's",
        None,
    )?;
    let left = step.left.or_else(|| {
        let (was_at, began) = was?;
        crate::ops::by_the_bisect(root, Some(&was_at), began)
    });
    Ok(crate::ops::and_left(
        &summary_line(&step.stdout),
        left.as_deref(),
    ))
}

/// The commit checked out with no branch during the bisect in progress in `root`, and when the bisect
/// began, in seconds. Two files read.
fn detached_since(root: &str) -> Option<(String, u64)> {
    let git_dir = crate::git::gitdir::resolve_git_dirs(std::path::Path::new(root))?.git_dir;
    let began = std::fs::metadata(git_dir.join("BISECT_START"))
        .and_then(|file| file.modified())
        .ok()?;
    let began = began.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    let head = crate::ops::detached_at(&git_dir).ok().flatten()?;
    Some((head, began))
}

/// Marks `hash` (or the commit checked out) as good, bad or skipped; git then checks out the next
/// commit to test. Returns git's one-line summary ("Bisecting: 3 revisions left...", "abc is the
/// first bad commit"). Refused while an operation begun during the bisect is stopped
/// ([`step_off`]).
pub fn bisect_mark(root: &str, verdict: BisectVerdict, hash: Option<&str>) -> AppResult<String> {
    refuse_during_operation(root)?;
    let mut args = vec!["bisect", verdict.command()];
    if let Some(hash) = hash {
        crate::ops::not_an_option(hash, "revision")?;
        args.push(hash);
    }
    step(root, &args)
}

/// Ends the bisect and checks out the branch it started from. Refused as [`bisect_mark`] is. Returns the
/// commits made during it that nothing names now, to say: git warns only of the one it was on, and a
/// *Good* left the others in silence.
///
/// `git bisect reset` checks the branch out first and ends the bisect after: when the checkout
/// fails, its `post-checkout` hook alone included, git returns before ending it. The bisect is
/// then still running, and said so as a failure, never as the checkout done.
pub fn bisect_reset(root: &str) -> AppResult<Option<String>> {
    refuse_during_operation(root)?;
    let began = detached_since(root).map(|(_, began)| began);
    let result = crate::ops::checkout_step(
        root,
        &["bisect", "reset"],
        &[],
        || {
            let branch = crate::git::gitdir::read_head_branch(std::path::Path::new(root));
            match branch {
                Some(branch) => format!("Ended the bisect and switched back to '{branch}'"),
                None => "Ended the bisect".to_string(),
            }
        },
        "branch's",
        None,
    );
    match result {
        Ok(step) => Ok(began
            .and_then(|began| crate::ops::by_the_bisect(root, None, began))
            .or(step.left)),
        Err(error) if still_bisecting(root) => Err(not_ended(error)),
        Err(error) => Err(error),
    }
}

/// Whether a bisect is in progress in `root`'s worktree (git's `BISECT_START`).
fn still_bisecting(root: &str) -> bool {
    crate::git::gitdir::resolve_git_dirs(std::path::Path::new(root))
        .is_some_and(|dirs| dirs.git_dir.join("BISECT_START").is_file())
}

/// A `git bisect reset` that stopped before ending the bisect: said as still running, with the
/// `post-checkout` hook's words when it was the hook that failed.
fn not_ended(error: crate::error::AppError) -> crate::error::AppError {
    let message = error.to_string();
    let message = message.strip_prefix("Git error: ").unwrap_or(&message);
    if message.contains(crate::ops::POST_CHECKOUT_FAILED) {
        let said = message
            .split_once(crate::ops::POST_CHECKOUT_HOOK_SAID)
            .map(|(_, said)| format!(" It said: {said}"))
            .unwrap_or_default();
        return crate::error::AppError::GitError(format!(
            "the bisect is still running: git checked the branch out again, but its post-checkout hook failed and git stopped before ending the bisect. Fix the hook, then finish the bisect again.{said}"
        ));
    }
    crate::error::AppError::GitError(format!("the bisect is still running: {message}"))
}

fn summary_line(out: &str) -> String {
    out.lines()
        // "is the first bad commit"; newer git quotes the term: "is the first 'bad' commit".
        .find(|line| line.contains(" is the first ") || line.starts_with("Bisecting"))
        .or_else(|| out.lines().find(|line| !line.trim().is_empty()))
        .unwrap_or_default()
        .trim()
        .to_string()
}

const LOG_FORMAT: &str = "--format=%H%x1f%h%x1f%s%x1f%an%x1f%at";

fn parse_commits(out: &str) -> Vec<BisectCommit> {
    out.lines()
        .filter_map(|line| {
            let mut parts = line.split('\u{1f}');
            Some(BisectCommit {
                hash: parts.next()?.to_string(),
                short: parts.next()?.to_string(),
                subject: parts.next()?.to_string(),
                author: parts.next()?.to_string(),
                date: parts.next()?.trim().parse().unwrap_or(0),
            })
        })
        .collect()
}

fn log(root: &str, args: &[&str]) -> AppResult<Vec<BisectCommit>> {
    let mut full = vec!["log", "--encoding=UTF-8", LOG_FORMAT];
    full.extend_from_slice(args);
    Ok(parse_commits(&git_exec(root, &full)?))
}

/// Where the bisect stands, or `None` when no bisect is in progress.
pub fn bisect_view(root: &str) -> AppResult<Option<BisectView>> {
    let refs = git_exec(
        root,
        &[
            "for-each-ref",
            "--format=%(refname) %(objectname)",
            "refs/bisect",
        ],
    )?;
    let (good, bad, skipped) = parse_bisect_refs(&refs);
    if bad.is_none() && good.is_empty() && skipped.is_empty() {
        return Ok(None);
    }
    let current = log(root, &["-1", "HEAD", "--"])?.into_iter().next();

    let (phase, rows, more) = match &bad {
        None => {
            let picks = log(root, &[&format!("--max-count={PICK_LIMIT}"), "HEAD", "--"])?;
            (
                BisectPhase::NeedBad,
                mark_all(picks, BisectMark::Pickable),
                0,
            )
        }
        Some(bad) if good.is_empty() => {
            let picks = log(root, &[&format!("--max-count={PICK_LIMIT}"), bad.as_str()])?;
            let rows = picks
                .into_iter()
                .map(|c| {
                    let mark = if &c.hash == bad {
                        BisectMark::Bad
                    } else {
                        BisectMark::Pickable
                    };
                    (c, mark)
                })
                .collect();
            (BisectPhase::NeedGood, rows, 0)
        }
        Some(bad) => {
            let mut args = vec![
                format!("--max-count={}", LIST_LIMIT + 1),
                bad.clone(),
                "--not".to_string(),
            ];
            args.extend(good.iter().cloned());
            let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
            let mut candidates = log(root, &arg_refs)?;
            let mut more = 0;
            if candidates.len() > LIST_LIMIT {
                candidates.truncate(LIST_LIMIT);
                let mut count_args = vec![
                    "rev-list".to_string(),
                    "--count".to_string(),
                    bad.clone(),
                    "--not".to_string(),
                ];
                count_args.extend(good.iter().cloned());
                let total: usize = git_exec(root, &count_args)?
                    .trim()
                    .parse()
                    .unwrap_or(LIST_LIMIT);
                more = total.saturating_sub(LIST_LIMIT);
            }
            let hashes: Vec<String> = candidates.iter().map(|c| c.hash.clone()).collect();
            let phase = bisect_phase(&hashes, more, bad, &skipped);
            let mut rows: Vec<(BisectCommit, BisectMark)> = candidates
                .into_iter()
                .map(|c| {
                    let mark = if &c.hash == bad {
                        BisectMark::Bad
                    } else if skipped.contains(&c.hash) {
                        BisectMark::Skipped
                    } else {
                        BisectMark::Untested
                    };
                    (c, mark)
                })
                .collect();
            let mut good_args = vec!["--no-walk"];
            good_args.extend(good.iter().map(String::as_str));
            rows.extend(mark_all(log(root, &good_args)?, BisectMark::Good));
            (phase, rows, more)
        }
    };

    Ok(Some(BisectView {
        phase,
        bad,
        good,
        skipped,
        current,
        rows,
        more,
    }))
}

fn mark_all(commits: Vec<BisectCommit>, mark: BisectMark) -> Vec<(BisectCommit, BisectMark)> {
    commits.into_iter().map(|c| (c, mark)).collect()
}

/// The phase from the candidates (`bad` and the commits it has that no good one has, plus
/// `more` not listed) and the skipped commits.
pub fn bisect_phase(
    candidates: &[String],
    more: usize,
    bad: &str,
    skipped: &[String],
) -> BisectPhase {
    let untested = candidates
        .iter()
        .filter(|hash| hash.as_str() != bad && !skipped.contains(hash))
        .count()
        + more;
    if untested > 0 {
        return BisectPhase::Testing {
            remaining: untested,
            steps: steps_for(untested),
        };
    }
    if candidates.iter().any(|hash| skipped.contains(hash)) {
        BisectPhase::OnlySkipped
    } else {
        BisectPhase::Found {
            hash: bad.to_string(),
        }
    }
}

/// About how many more answers it takes to narrow `remaining` candidates (plus the bad commit)
/// down to one, as git estimates it: each answer halves them.
pub fn steps_for(remaining: usize) -> u32 {
    (usize::BITS - (remaining + 1).leading_zeros() - 1).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hashes(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_phase_follows_what_is_left_to_test() {
        let candidates = hashes(&["bad", "c3", "c2", "c1"]);
        assert_eq!(
            bisect_phase(&candidates, 0, "bad", &[]),
            BisectPhase::Testing {
                remaining: 3,
                steps: 2
            }
        );
        assert_eq!(
            bisect_phase(&hashes(&["bad"]), 0, "bad", &[]),
            BisectPhase::Found { hash: "bad".into() }
        );
        assert_eq!(
            bisect_phase(&hashes(&["bad", "c1"]), 0, "bad", &hashes(&["c1"])),
            BisectPhase::OnlySkipped
        );
        assert_eq!(
            bisect_phase(&hashes(&["bad"]), 10, "bad", &[]),
            BisectPhase::Testing {
                remaining: 10,
                steps: 3
            },
            "unlisted candidates count"
        );
    }

    #[test]
    fn each_answer_halves_the_candidates() {
        assert_eq!(steps_for(1), 1);
        assert_eq!(steps_for(2), 1);
        assert_eq!(steps_for(3), 2);
        assert_eq!(steps_for(7), 3);
        assert_eq!(
            steps_for(18),
            4,
            "git: 9 left after this one, roughly 3 steps"
        );
        assert_eq!(steps_for(1000), 9);
    }

    #[test]
    fn git_summaries_keep_the_line_that_matters() {
        let out =
            "Bisecting: 3 revisions left to test after this (roughly 2 steps)\n[abc] subject\n";
        assert_eq!(
            summary_line(out),
            "Bisecting: 3 revisions left to test after this (roughly 2 steps)"
        );
        let found = "abc123 is the first bad commit\ncommit abc123\nAuthor: x\n";
        assert_eq!(summary_line(found), "abc123 is the first bad commit");
        let quoted = "abc123 is the first 'bad' commit\ncommit abc123\n";
        assert_eq!(summary_line(quoted), "abc123 is the first 'bad' commit");
    }
}
