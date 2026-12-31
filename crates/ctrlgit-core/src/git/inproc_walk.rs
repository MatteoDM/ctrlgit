//! `git rev-list <tips> --not <hidden>` in process, walked the way git walks it (`limit_list` in
//! git's `revision.c`), so that the commits it gives are the ones git gives even when commit dates
//! are out of order.
//!
//! gix's own walk with hidden tips (`rev_walk(..).with_hidden(..)`, `compute_hidden_frontier` in
//! `gix-traverse` 0.64) paints both sides in date order and stops once every queued commit is
//! reachable from both. A commit dated before its descendants (a clock behind: a board without a
//! clock battery, a virtual machine resumed) can be painted from the visible side only, and kept
//! so, before the hidden side reaches it: the walk then gives a commit the remote has as one it
//! lacks (code review of 2026-11-25, M27: *Submodule Commits Not Pushed* for a commit already on
//! the remote, a wrong ↑ count).
//!
//! git takes commits newest first too, but when a commit becomes uninteresting it marks every
//! ancestor it has already read uninteresting as well (`mark_parents_uninteresting`), drops at
//! the end those marked after they were taken, and stops only once nothing interesting is
//! queued, nothing queued is newer than the last interesting commit, and [`SLOP`] more commits
//! were taken. This module does exactly that, read for read: same queue order (date, then the
//! order of insertion), same commits read, same stop. It also costs what git's walk costs: a walk
//! hidden by old tips stops before reaching them, where gix's paints down to the oldest.

use super::inproc::{InprocResult, err};
use gix::ObjectId;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

/// The date git sorts a commit by, of its committer's `seconds`: git reads one before 1970 as an
/// enormous number, so that commit comes before all the others, and of two the later one first.
pub(crate) fn sorted_as(seconds: i64) -> i64 {
    match seconds < 0 {
        true => i64::MAX + (seconds + 1),
        false => seconds,
    }
}

/// git's `SLOP`: how many commits the walk still takes once only uninteresting ones are queued.
const SLOP: u32 = 5;

const UNINTERESTING: u8 = 1;
/// Put in the queue once (git's `SEEN`).
const SEEN: u8 = 1 << 1;
/// Its parents processed (git's `ADDED`).
const ADDED: u8 = 1 << 2;
/// In the queue now.
const QUEUED: u8 = 1 << 3;
/// Reached from the left side of `A...B` (git's `SYMMETRIC_LEFT`).
const LEFT: u8 = 1 << 4;

#[derive(Default)]
struct Node {
    flags: u8,
    /// Its committer date and parents, once read (git's "parsed"): uninteresting is marked
    /// through the parents of the commits read only, as git does.
    parsed: Option<(i64, Vec<ObjectId>)>,
}

/// What [`rev_list`] found.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Walked {
    /// The commits, in the order `git rev-list` / `git log` (no other sorting option) lists
    /// them: newest first, by committer date.
    Commits(Vec<ObjectId>),
    /// More than the cap given were taken as interesting while walking: the caller asks git (or
    /// says nothing). Some of them may still have turned out to be hidden.
    MoreThan(usize),
}

/// The commits `tips` reach and none of `hidden` does, as `git rev-list <tips> --not <hidden>`
/// gives them, commit for commit and in its order. `cap` stops the walk once more than that
/// many commits were taken as interesting ([`Walked::MoreThan`]). Every id must be a commit's;
/// a missing commit is an error, as git dies on it. The caller checks that git's walk follows
/// the commits' own parents (no shallow clone, grafts or replace refs).
pub(crate) fn rev_list(
    repo: &gix::Repository,
    tips: &[ObjectId],
    hidden: &[ObjectId],
    cap: Option<usize>,
) -> InprocResult<Walked> {
    let start: Vec<(ObjectId, u8)> = tips
        .iter()
        .map(|id| (*id, 0))
        .chain(hidden.iter().map(|id| (*id, UNINTERESTING)))
        .collect();
    let cache = repo.commit_graph_if_enabled().ok().flatten();
    match Walk::new(repo, cache.as_ref()).run(&start, cap, &|| false)? {
        None => Ok(Walked::MoreThan(cap.unwrap_or_default())),
        Some(taken) => Ok(Walked::Commits(
            taken.into_iter().map(|(id, _)| id).collect(),
        )),
    }
}

/// Where the dates of a history go backwards: a commit dated before a parent (a clock behind, or a
/// parent of a clock ahead) leaves the seconds between the two here, joined with those of the
/// others they touch.
#[derive(Debug, Clone, Default)]
pub(crate) struct Skews(BTreeMap<i64, i64>);

impl Skews {
    /// Of a history whose dates are not known.
    pub fn everywhere() -> Self {
        Self(BTreeMap::from([(i64::MIN, i64::MAX)]))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// A commit of the date `child` has a parent of the date `parent`.
    pub fn note(&mut self, child: i64, parent: i64) {
        if parent <= child {
            return;
        }
        let (mut low, mut high) = (child, parent);
        while let Some((&from, &to)) = self.0.range(..=high).next_back()
            && to >= low
        {
            self.0.remove(&from);
            (low, high) = (low.min(from), high.max(to));
        }
        self.0.insert(low, high);
    }

    /// The oldest date there can be on the way to a commit of `date` from one dated after it.
    pub fn on_the_way_to(&self, date: i64) -> i64 {
        match self.0.range(..date).next_back() {
            Some((&from, &to)) if to >= date => from,
            _ => date,
        }
    }
}

/// What [`rev_list_skewed`] found, in the order of the walk.
#[derive(Debug, Default)]
pub(crate) struct Between {
    pub commits: Vec<ObjectId>,
    /// The commits both sides have are walked in the same order from either, and each found is
    /// dated after its parents.
    pub in_order: bool,
}

/// [`rev_list`] that a clock behind can't fool. git stops looking for what `hidden` reach once the
/// commits left are older than those taken: where six or more commits of the history are dated
/// before their parents, it gives commits as not hidden that are. `skews` says where that is in the
/// history of `hidden`: the walk goes on past them, there only.
pub(crate) fn rev_list_skewed(
    repo: &gix::Repository,
    tips: &[ObjectId],
    hidden: &[ObjectId],
    skews: &Skews,
    stopped: &dyn Fn() -> bool,
) -> InprocResult<Between> {
    let start: Vec<(ObjectId, u8)> = tips
        .iter()
        .map(|id| (*id, 0))
        .chain(hidden.iter().map(|id| (*id, UNINTERESTING)))
        .collect();
    let mut walk = Walk::new(repo, None);
    walk.skews = Some(skews);
    let taken = walk.run(&start, None, stopped)?.unwrap_or_default();
    let before_a_parent = |id: &ObjectId| {
        let own = walk.date(id);
        (walk.parents(id).iter()).any(|parent| walk.date(parent) > own)
    };
    Ok(Between {
        in_order: !taken.iter().any(|(id, _)| before_a_parent(id))
            && !walk.hidden_come_later(tips, hidden),
        commits: taken.into_iter().map(|(id, _)| id).collect(),
    })
}

/// How many commits `ours` has that `theirs` hasn't, and the other way round, as git counts
/// them for `%(upstream:track)` (`stat_branch_pair`: `git rev-list --left-right ours...theirs`,
/// the walk hidden by their merge bases). Two walks `ours --not theirs` and `theirs --not ours`
/// can differ from it when dates are out of order (counter-review of 2026-11-25).
pub(crate) fn ahead_behind(
    repo: &gix::Repository,
    ours: ObjectId,
    theirs: ObjectId,
) -> InprocResult<(usize, usize)> {
    if ours == theirs {
        return Ok((0, 0));
    }
    let cache = repo.commit_graph_if_enabled().ok().flatten();
    let bases = repo
        .merge_bases_many_with_graph(ours, &[theirs], &mut repo.revision_graph(cache.as_ref()))
        .map_err(err)?;
    // `handle_dotdot`: the merge bases first, then the left side, then the right one.
    let start: Vec<(ObjectId, u8)> = bases
        .iter()
        .map(|id| (id.detach(), UNINTERESTING))
        .chain([(ours, LEFT), (theirs, 0)])
        .collect();
    let taken = Walk::new(repo, cache.as_ref())
        .run(&start, None, &|| false)?
        .ok_or("a walk without a cap stopped")?;
    let left = taken.iter().filter(|(_, flags)| flags & LEFT != 0).count();
    Ok((left, taken.len() - left))
}

struct Walk<'repo, 'cache> {
    graph: gix::revwalk::Graph<'repo, 'cache, ()>,
    nodes: gix::hashtable::HashMap<ObjectId, Node>,
    /// git's date-ordered list: the newest first, and among equal dates the one put in first
    /// (`commit_list_insert_by_date` inserts after the commits of the same date).
    queue: BinaryHeap<(i64, Reverse<u64>, ObjectId)>,
    inserted: u64,
    /// How many queued commits are not uninteresting (git's `everybody_uninteresting`).
    interesting_queued: usize,
    /// Where the walk looks for hidden commits further than git's ([`rev_list_skewed`]).
    skews: Option<&'cache Skews>,
    /// With `skews`, the commits taken as interesting, those found to be hidden afterwards too.
    taken_first: Vec<ObjectId>,
}

impl<'repo, 'cache> Walk<'repo, 'cache> {
    fn new(repo: &'repo gix::Repository, cache: Option<&'cache gix::commitgraph::Graph>) -> Self {
        // As gix's own walks: the commit-graph when git would use it, never with replace refs.
        Walk {
            graph: repo.revision_graph(cache),
            nodes: gix::hashtable::HashMap::default(),
            queue: BinaryHeap::new(),
            inserted: 0,
            interesting_queued: 0,
            skews: None,
            taken_first: Vec::new(),
        }
    }

    /// The commits taken, with their flags, or `None` past `cap`.
    fn run(
        &mut self,
        given: &[(ObjectId, u8)],
        cap: Option<usize>,
        stopped: &dyn Fn() -> bool,
    ) -> InprocResult<Option<Vec<(ObjectId, u8)>>> {
        // `setup_revisions`: the flags of every revision given, a hidden one uninteresting even
        // when also given as a tip.
        for (id, flags) in given {
            self.node(*id).flags |= flags;
        }
        // `prepare_revision_walk`: each one read in the order given, the parents of an
        // uninteresting one marked, then the list sorted by date (a stable sort: the order given
        // among equal dates).
        let mut start = Vec::new();
        for id in given.iter().map(|(id, _)| id) {
            let date = self.parse(*id)?;
            if self.node(*id).flags & UNINTERESTING != 0 {
                self.mark_parents_uninteresting(*id);
            }
            let node = self.node(*id);
            if node.flags & SEEN == 0 {
                node.flags |= SEEN;
                start.push((date, *id));
            }
        }
        for (date, id) in start {
            self.enqueue(date, id);
        }

        // `limit_list`.
        let mut slop = SLOP;
        let mut date = i64::MAX;
        let mut taken = Vec::new();
        while let Some((commit_date, _, id)) = self.queue.pop() {
            if stopped() {
                return Err("stopped".into());
            }
            let node = self.node(id);
            node.flags &= !QUEUED;
            if node.flags & UNINTERESTING == 0 {
                self.interesting_queued -= 1;
            }
            self.process_parents(id)?;
            if self.node(id).flags & UNINTERESTING != 0 {
                self.mark_parents_uninteresting(id);
                slop = self.still_interesting(date, slop);
                if slop > 0 {
                    continue;
                }
                break;
            }
            date = match self.skews {
                Some(skews) => date.min(skews.on_the_way_to(commit_date)),
                None => commit_date,
            };
            taken.push(id);
            if self.skews.is_some() {
                self.taken_first.push(id);
            }
            if let Some(cap) = cap
                && taken.len() > cap
            {
                return Ok(None);
            }
        }
        // What was taken and marked uninteresting afterwards is not shown (`get_commit_action`).
        Ok(Some(
            taken
                .into_iter()
                .filter_map(|id| {
                    let flags = self.nodes.get(&id).map_or(0, |node| node.flags);
                    (flags & UNINTERESTING == 0).then_some((id, flags))
                })
                .collect(),
        ))
    }

    /// Whether a commit both sides have is come to from `hidden` alone later than its date says: every
    /// way to it goes by one dated before it. From `tips` too, it was in its place.
    fn hidden_come_later(&self, tips: &[ObjectId], hidden: &[ObjectId]) -> bool {
        let is_hidden = |id: &ObjectId| {
            (self.nodes.get(id)).is_some_and(|node| node.flags & UNINTERESTING != 0)
        };
        let mut both: Vec<(i64, ObjectId)> = (self.taken_first.iter())
            .flat_map(|id| self.parents(id))
            .chain(tips.iter().copied())
            .filter(is_hidden)
            .filter_map(|id| Some((self.date(&id)?, id)))
            .collect();
        both.sort_unstable();
        both.dedup();
        // When the walk of `hidden` comes to each: the oldest date on the best way there.
        let mut come = gix::hashtable::HashMap::<ObjectId, i64>::default();
        let start = hidden.iter().filter_map(|id| Some((self.date(id)?, *id)));
        let mut queue: BinaryHeap<(i64, ObjectId)> = start.collect();
        while let Some((when, id)) = queue.pop() {
            while let Some((date, last)) = both.last()
                && come.get(last).is_some_and(|come| come >= date)
            {
                both.pop();
            }
            // The newest of those left has no better way now.
            let Some((date, _)) = both.last() else {
                return false;
            };
            if when < *date {
                return true;
            }
            if come.contains_key(&id) {
                continue;
            }
            come.insert(id, when);
            for parent in self.parents(&id) {
                if let Some(date) = self.date(&parent) {
                    queue.push((when.min(date), parent));
                }
            }
        }
        (both.iter()).any(|(date, id)| come.get(id).is_none_or(|come| come < date))
    }

    /// The date of `id`, when it was read.
    fn date(&self, id: &ObjectId) -> Option<i64> {
        let node = self.nodes.get(id)?;
        node.parsed.as_ref().map(|(date, _)| *date)
    }

    fn node(&mut self, id: ObjectId) -> &mut Node {
        self.nodes.entry(id).or_default()
    }

    /// Reads `id` once (`repo_parse_commit`): its committer date.
    fn parse(&mut self, id: ObjectId) -> InprocResult<i64> {
        if let Some((date, _)) = &self.node(id).parsed {
            return Ok(*date);
        }
        let commit = self
            .graph
            .try_lookup(&id)
            .map_err(err)?
            .ok_or_else(|| format!("commit {id} is missing"))?
            .to_owned(|| ())
            .map_err(err)?;
        let date = sorted_as(commit.commit_time);
        self.node(id).parsed = Some((date, commit.parents.into_iter().collect()));
        Ok(date)
    }

    fn parents(&self, id: &ObjectId) -> Vec<ObjectId> {
        self.nodes
            .get(id)
            .and_then(|node| node.parsed.as_ref())
            .map(|(_, parents)| parents.clone())
            .unwrap_or_default()
    }

    fn enqueue(&mut self, date: i64, id: ObjectId) {
        let node = self.node(id);
        node.flags |= QUEUED;
        if node.flags & UNINTERESTING == 0 {
            self.interesting_queued += 1;
        }
        self.queue.push((date, Reverse(self.inserted), id));
        self.inserted += 1;
    }

    /// Sets uninteresting on `id`, keeping the count of interesting commits queued.
    fn set_uninteresting(&mut self, id: ObjectId) -> bool {
        let node = self.node(id);
        if node.flags & UNINTERESTING != 0 {
            return false;
        }
        node.flags |= UNINTERESTING;
        if node.flags & QUEUED != 0 {
            self.interesting_queued -= 1;
        }
        true
    }

    /// git's `mark_parents_uninteresting`: the parents of `id`, and through every commit already
    /// read, their ancestors.
    fn mark_parents_uninteresting(&mut self, id: ObjectId) {
        let mut pending = self.parents(&id);
        while let Some(parent) = pending.pop() {
            if self.set_uninteresting(parent) {
                pending.extend(self.parents(&parent));
            }
        }
    }

    /// git's `process_parents`, without history simplification (no path limits).
    fn process_parents(&mut self, id: ObjectId) -> InprocResult<()> {
        let node = self.node(id);
        if node.flags & ADDED != 0 {
            return Ok(());
        }
        node.flags |= ADDED;
        let uninteresting = node.flags & UNINTERESTING != 0;
        let left = node.flags & LEFT;
        for parent in self.parents(&id) {
            let date = self.parse(parent)?;
            if uninteresting {
                self.set_uninteresting(parent);
                self.mark_parents_uninteresting(parent);
            }
            let node = self.node(parent);
            if !uninteresting {
                node.flags |= left;
            }
            if node.flags & SEEN != 0 {
                continue;
            }
            node.flags |= SEEN;
            self.enqueue(date, parent);
        }
        Ok(())
    }

    /// git's `still_interesting`: [`SLOP`] again while something interesting is queued or the
    /// newest queued commit is not older than the last one taken, one less otherwise; 0 stops.
    fn still_interesting(&self, date: i64, slop: u32) -> u32 {
        let Some((newest, ..)) = self.queue.peek() else {
            return 0;
        };
        if date <= *newest || self.interesting_queued > 0 {
            return SLOP;
        }
        slop - 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};

    struct Area(PathBuf);

    impl Drop for Area {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn git(root: &Path, args: &[&str], input: Option<&str>) -> String {
        let empty = root.join("empty-gitconfig");
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&empty);
        let mut command = Command::new("git");
        command
            .current_dir(root.join("repo"))
            .args(args)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", &empty)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn().expect("start git");
        if let Some(input) = input {
            use std::io::Write;
            child
                .stdin
                .take()
                .expect("stdin")
                .write_all(input.as_bytes())
                .expect("write to git");
        }
        drop(child.stdin.take());
        let out = child.wait_with_output().expect("git");
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// A small linear congruential generator: the same histories on every machine.
    struct Lcg(u64);

    impl Lcg {
        fn below(&mut self, n: usize) -> usize {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((self.0 >> 33) as usize) % n
        }
    }

    /// `commits` commits, each on one or two earlier ones (a few roots), dated anywhere in a
    /// few days, many on the same second: parents dated after their children everywhere.
    fn random_history(area: &Path, seed: u64, commits: usize) -> Vec<String> {
        std::fs::create_dir_all(area.join("repo")).expect("create");
        git(area, &["init", "-q", "-b", "main"], None);
        let mut random = Lcg(seed);
        let mut stream = String::new();
        for i in 0..commits {
            let date = 1_700_000_000 + 3_600 * random.below(24);
            let message = format!("c{i}\n");
            stream.push_str(&format!(
                "commit refs/heads/c{i}\nmark :{}\ncommitter T <t@example.invalid> {date} +0000\ndata {}\n{message}",
                i + 1,
                message.len()
            ));
            if i > 0 && random.below(8) != 0 {
                stream.push_str(&format!("from :{}\n", random.below(i) + 1));
                if i > 1 && random.below(3) == 0 {
                    stream.push_str(&format!("merge :{}\n", random.below(i) + 1));
                }
            }
            stream.push('\n');
        }
        git(area, &["fast-import", "--quiet"], Some(&stream));
        // One process for every id (`c<i>` sorts as text, not by `i`).
        let mut ids = vec![String::new(); commits];
        for line in git(
            area,
            &[
                "for-each-ref",
                "--format=%(refname:short) %(objectname)",
                "refs/heads/",
            ],
            None,
        )
        .lines()
        {
            let (name, id) = line.split_once(' ').expect("name and id");
            let i: usize = name.trim_start_matches('c').parse().expect("c<i>");
            ids[i] = id.to_string();
        }
        ids
    }

    fn compare(area: &Path, ids: &[String], seed: u64) -> usize {
        let repo = gix::open(area.join("repo")).expect("open");
        let mut random = Lcg(seed ^ 0x5eed);
        let mut differences = 0;
        for _ in 0..40 {
            let pick = |random: &mut Lcg, n: usize| -> Vec<String> {
                (0..n)
                    .map(|_| ids[random.below(ids.len())].clone())
                    .collect()
            };
            let tips_n = 1 + random.below(3);
            let tips = pick(&mut random, tips_n);
            let hidden_n = random.below(5);
            let hidden = pick(&mut random, hidden_n);
            // `^<commit>`, which every git reads on `--stdin` (a `--not` line, before 2.43, not).
            let mut input = tips.join("\n");
            input.push('\n');
            for commit in &hidden {
                input.push('^');
                input.push_str(commit);
                input.push('\n');
            }
            let by_git: Vec<String> = git(area, &["rev-list", "--stdin"], Some(&input))
                .lines()
                .map(str::to_string)
                .collect();
            let oid = |s: &String| ObjectId::from_hex(s.as_bytes()).expect("an id");
            let tips: Vec<ObjectId> = tips.iter().map(oid).collect();
            let hidden: Vec<ObjectId> = hidden.iter().map(oid).collect();
            let Walked::Commits(walked) = rev_list(&repo, &tips, &hidden, None).expect("walk")
            else {
                panic!("no cap given");
            };
            let walked: Vec<String> = walked.iter().map(ToString::to_string).collect();
            if walked != by_git {
                differences += 1;
                eprintln!("seed {seed}: {input:?}\n  git     {by_git:?}\n  walked  {walked:?}");
            }
            // `%(upstream:track)`'s count, between the first tip and the first other commit.
            let (ours, theirs) = (tips[0], oid(&ids[random.below(ids.len())]));
            let by_git = git(
                area,
                &[
                    "rev-list",
                    "--left-right",
                    "--count",
                    &format!("{ours}...{theirs}"),
                ],
                None,
            );
            let counted = ahead_behind(&repo, ours, theirs).expect("count");
            if by_git.split_whitespace().collect::<Vec<_>>()
                != [counted.0.to_string(), counted.1.to_string()]
            {
                differences += 1;
                eprintln!("seed {seed}: {ours}...{theirs}: git {by_git:?}, counted {counted:?}");
            }
        }
        differences
    }

    /// Every list, its order included, is git's, and so is every count of `%(upstream:track)`:
    /// on histories whose dates are out of order everywhere and often equal, with and without a
    /// commit-graph.
    #[test]
    fn the_commits_and_their_order_are_git_revlists_whatever_the_dates() {
        for seed in 1..=5u64 {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos();
            let area = Area(std::env::temp_dir().join(format!(
                "ctrlgit_inproc_walk_{}_{nanos}_{seed}",
                std::process::id()
            )));
            let ids = random_history(&area.0, seed, 40 + 10 * seed as usize);
            assert_eq!(compare(&area.0, &ids, seed), 0, "without a commit-graph");
            git(&area.0, &["commit-graph", "write", "--reachable"], None);
            assert_eq!(compare(&area.0, &ids, seed), 0, "with a commit-graph");
        }
    }

    #[test]
    fn a_cap_stops_the_walk_once_more_were_taken() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let area = Area(std::env::temp_dir().join(format!(
            "ctrlgit_inproc_walk_cap_{}_{nanos}",
            std::process::id()
        )));
        let ids = random_history(&area.0, 42, 30);
        let repo = gix::open(area.0.join("repo")).expect("open");
        let (tip, all) = ids
            .iter()
            .map(|id| {
                let tip = ObjectId::from_hex(id.as_bytes()).expect("id");
                let Walked::Commits(all) = rev_list(&repo, &[tip], &[], None).expect("walk") else {
                    panic!("no cap given");
                };
                (tip, all)
            })
            .max_by_key(|(_, all)| all.len())
            .expect("commits");
        assert!(all.len() > 3);
        assert_eq!(
            rev_list(&repo, &[tip], &[], Some(all.len())).expect("walk"),
            Walked::Commits(all.clone())
        );
        assert_eq!(
            rev_list(&repo, &[tip], &[], Some(2)).expect("walk"),
            Walked::MoreThan(2)
        );
    }
}
