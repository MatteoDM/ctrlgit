//! What the graph has to show, worked out here from what git says and nothing of CtrlGit's: the
//! commits of the view asked for in the order of `git log`, children put before their parents.

use super::histories::{FOLDER, WORD, git, places};
use crate::app::CtrlGitApp;
use ctrlgit_core::types::{Filter, Row, Scope};
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

/// The view asked for: as the proof asked it ([`super::Proof::asked`]), and as the app has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Asked {
    pub(super) from: Option<String>,
    pub(super) solo: Option<String>,
    pub(super) hidden_branches: HashSet<String>,
    pub(super) hidden_tags: HashSet<String>,
    pub(super) hidden_stashes: HashSet<String>,
    pub(super) hide_tags: bool,
    pub(super) hide_stashes: bool,
    pub(super) first_parent: bool,
    pub(super) path: Option<String>,
    pub(super) search: bool,
    /// The rows were read with refs hidden that are gone since, so that nothing is hidden now: the
    /// same commits, those of one second in the order that starts from the refs shown.
    pub(super) hid: bool,
}

impl Asked {
    pub(super) fn of(app: &CtrlGitApp) -> Self {
        let search = match app.history_filter() {
            Some(Filter::Message { query, .. }) => {
                assert_eq!(query, WORD, "the search is the proof's");
                true
            }
            _ => false,
        };
        Self {
            from: app.graph_place.from.clone(),
            solo: app.solo_ref.clone(),
            hidden_branches: app.muted_branches.clone(),
            hidden_tags: app.muted_tags.clone(),
            hidden_stashes: app.muted_stashes.clone(),
            hide_tags: app.hide_tags,
            hide_stashes: app.hide_stashes,
            first_parent: app.first_parent_history(),
            path: app.graph_path_filter.clone(),
            search,
            hid: matches!(
                app.repo_state.as_ref().and_then(|repo| repo.scope.as_ref()),
                Some(Scope::Muted { .. })
            ),
        }
    }

    /// Every commit, of every branch.
    pub(super) fn everything() -> Self {
        Self {
            from: None,
            solo: None,
            hidden_branches: HashSet::new(),
            hidden_tags: HashSet::new(),
            hidden_stashes: HashSet::new(),
            hide_tags: false,
            hide_stashes: false,
            first_parent: false,
            path: None,
            search: false,
            hid: false,
        }
    }

    pub(super) fn hides(&self) -> bool {
        self.from.is_none()
            && self.solo.is_none()
            && (self.hide_tags
                || self.hide_stashes
                || !self.hidden_branches.is_empty()
                || !self.hidden_tags.is_empty()
                || !self.hidden_stashes.is_empty())
    }

    /// Whether it can show nothing of a repository with commits.
    pub(super) fn leaves_out(&self) -> bool {
        self.from.is_some() || self.solo.is_some() || self.path.is_some() || self.search
    }

    /// The name the view is counted under.
    pub(super) fn name(&self) -> &'static str {
        match self {
            Self { search: true, .. } => "a search",
            Self { from: Some(_), .. } => "from a commit",
            Self { path: Some(_), .. } => "a folder",
            Self { solo: Some(_), .. } => "solo",
            Self {
                first_parent: true, ..
            } => "first parent",
            asked if asked.hides() => "hidden refs",
            _ => "whole",
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Commit {
    pub(super) row: Arc<Row>,
    committed: i64,
}

pub(super) struct Ref {
    pub(super) name: String,
    pub(super) commit: String,
    pub(super) upstream: String,
}

pub(super) struct Tree {
    pub(super) folder: String,
    pub(super) commit: String,
    pub(super) branch: Option<String>,
}

pub(super) struct Truth {
    /// The commits of the view, in the order of `git log`, less what is inside the stashes.
    pub(super) commits: Vec<Commit>,
    /// *Solo* with a search on: the stashes made on those commits, listed after them.
    after: Vec<Arc<Row>>,
    pub(super) head: Option<String>,
    /// The row of the changes is there.
    pub(super) changes: bool,
    /// Every stash, the newest first, and the commit it was made on.
    pub(super) stashes: Vec<(String, String)>,
    /// Those the graph draws as stashes.
    pub(super) drawn_stashes: HashSet<String>,
    /// `origin/HEAD` too, another name of a branch: the walk starts from it, no label says it.
    pub(super) refs: Vec<Ref>,
    /// The branch checked out, whole: `refs/heads/x`.
    pub(super) branch: Option<String>,
    pub(super) worktrees: Vec<Tree>,
    /// *Solo*: a stash of the branch shown is on a commit past the rows, and is dated after some
    /// of them.
    pub(super) stash_past_the_rows: bool,
}

/// A commit found, and the date it is listed by: its own, or the oldest of those the walk gave
/// before it.
pub(super) type Listed = (Arc<Row>, i64);

/// The ref shown alone, and those shown with it.
fn beside<'a>(refs: &'a [Ref], solo: &str) -> Vec<&'a Ref> {
    let Some(alone) = refs.iter().find(|known| known.name == solo) else {
        return Vec::new();
    };
    let with = refs.iter().filter(|known| {
        known.name != solo && (alone.upstream == known.name || known.upstream == solo)
    });
    std::iter::once(alone).chain(with).collect()
}

/// `git log` from `tips`, in git's order.
fn log(root: &Path, tips: &[String], asked: &Asked) -> Vec<Commit> {
    log_with(root, tips, asked, &[])
}

fn log_with(root: &Path, tips: &[String], asked: &Asked, more: &[&str]) -> Vec<Commit> {
    if tips.is_empty() {
        return Vec::new();
    }
    let mut args = vec![
        "log",
        "-z",
        "--encoding=UTF-8",
        "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%ct%x1f%s%x1f%b",
    ];
    // A search looks through every parent (`graph.filter-search`).
    if asked.first_parent && !asked.search {
        args.push("--first-parent");
    }
    let path = asked.path.as_deref().filter(|_| asked.from.is_none());
    // The parents among the commits of the folder; a search lists commits with their own.
    if path.is_some() && !asked.search {
        args.push("--parents");
    }
    args.extend(more);
    args.push("--stdin");
    if let Some(path) = path {
        args.extend(["--", path]);
    }
    let out = git(root, &args, None, Some(&(tips.join("\n") + "\n"))).expect("git log");
    out.split('\0')
        .filter(|record| !record.trim().is_empty())
        .map(|record| {
            let fields: Vec<&str> = record.split('\x1f').collect();
            let subject = fields[6].to_string();
            // git writes none of a commit dated before 1970, which it sorts before all the others.
            let committed = fields[5].parse().unwrap_or(i64::MAX);
            Commit {
                row: Arc::new(Row {
                    hash: fields[0].into(),
                    parents: fields[1].split_whitespace().map(String::from).collect(),
                    author: fields[2].into(),
                    email: fields[3].into(),
                    date: fields[4].parse().expect("the author's date"),
                    subject,
                    description: fields[7].split_whitespace().collect::<Vec<_>>().join(" "),
                    walked_at: Default::default(),
                }),
                committed,
            }
        })
        .collect()
}

/// `commits` with every commit below all of its children, and otherwise as they are: the first of
/// those whose children were all given goes next.
fn children_first(commits: &[Commit]) -> Vec<Commit> {
    let at = places(commits.iter().map(|commit| commit.row.hash.as_str()));
    let mut children = vec![0; commits.len()];
    let parents: Vec<Vec<usize>> = commits
        .iter()
        .map(|commit| {
            let parents = commit.row.parents.iter();
            parents
                .filter_map(|parent| at.get(parent.as_str()).copied())
                .collect()
        })
        .collect();
    parents
        .iter()
        .flatten()
        .for_each(|&parent| children[parent] += 1);
    let mut ready: std::collections::BTreeSet<usize> =
        (0..commits.len()).filter(|&at| children[at] == 0).collect();
    let mut given = Vec::with_capacity(commits.len());
    while let Some(next) = ready.pop_first() {
        given.push(commits[next].clone());
        for &parent in &parents[next] {
            children[parent] -= 1;
            if children[parent] == 0 {
                ready.insert(parent);
            }
        }
    }
    assert_eq!(given.len(), commits.len(), "no commit is its own ancestor");
    given
}

impl Truth {
    /// The refs a branch shown alone is shown with, itself first: the branch it follows, or those
    /// that follow it.
    pub(super) fn with_the_solo(&self, asked: &Asked) -> Vec<&str> {
        beside(&self.refs, asked.solo.as_deref().unwrap_or_default())
            .iter()
            .map(|known| known.name.as_str())
            .collect()
    }

    /// `asked` without the refs and the stashes that are gone: hidden or alone, they are forgotten.
    pub(super) fn of_what_is_there(&self, asked: &Asked) -> Asked {
        let there = |kinds: &[&str], name: &String| {
            let is = |kind: &&str| {
                self.refs
                    .iter()
                    .any(|known| known.name == format!("{kind}{name}"))
            };
            kinds.iter().any(is)
        };
        let kept = |names: &HashSet<String>, kinds: &[&str]| -> HashSet<String> {
            names
                .iter()
                .filter(|name| there(kinds, name))
                .cloned()
                .collect()
        };
        Asked {
            solo: asked.solo.clone().filter(|name| there(&[""], name)),
            hidden_branches: kept(&asked.hidden_branches, &["refs/heads/", "refs/remotes/"]),
            hidden_tags: kept(&asked.hidden_tags, &["refs/tags/"]),
            hidden_stashes: (asked.hidden_stashes.iter())
                .filter(|hash| self.stashes.iter().any(|(stash, _)| stash == *hash))
                .cloned()
                .collect(),
            hid: false,
            ..asked.clone()
        }
    }

    /// Whether the graph of `asked` has `commit`, on whatever page.
    pub(super) fn has(&self, commit: &str) -> bool {
        self.commits.iter().any(|known| known.row.hash == commit)
    }

    /// What git says of the repository at `root` now; `shown`, the rows of the graph, tell only how
    /// far a stash of a branch shown alone can have been reached.
    pub(super) fn read(root: &Path, asked: &Asked, shown: &[Arc<Row>], has_more: bool) -> Self {
        let say = |args: &[&str]| git(root, args, None, None).unwrap_or_default();
        let format = "--format=%(refname)%1f%(objectname)%1f%(*objectname)%1f%(upstream)";
        let refs = say(&[
            "for-each-ref",
            format,
            "refs/heads",
            "refs/remotes",
            "refs/tags",
        ]);
        let refs: Vec<Ref> = refs
            .lines()
            .map(|line| line.split('\x1f').collect::<Vec<_>>())
            .map(|fields| Ref {
                name: fields[0].into(),
                commit: if fields[2].is_empty() {
                    fields[1]
                } else {
                    fields[2]
                }
                .into(),
                upstream: fields[3].into(),
            })
            .collect();
        let head = Some(say(&["rev-parse", "-q", "--verify", "HEAD"])).filter(|id| !id.is_empty());
        let listed = say(&["stash", "list", "--format=%H %P"]);
        let listed: Vec<Vec<&str>> = listed
            .lines()
            .map(|line| line.split(' ').collect())
            .collect();
        let inside: HashSet<&str> = listed
            .iter()
            .flat_map(|stash| stash[2..].iter().copied())
            .collect();
        let stashes: Vec<(String, String)> = listed
            .iter()
            .map(|stash| (stash[0].into(), stash[1].into()))
            .collect();

        let of = |prefix: &str| {
            let refs = refs
                .iter()
                .filter(move |known| known.name.starts_with(prefix));
            refs.collect::<Vec<_>>()
        };
        let short = |name: &str| {
            let name = name.strip_prefix("refs/").expect("a reference");
            name.split_once('/').expect("its kind").1.to_string()
        };
        let hidden_stash = |hash: &String| {
            asked.hides() && asked.hide_stashes != asked.hidden_stashes.contains(hash)
        };
        let mut stash_past_the_rows = false;
        let mut listed_after: Vec<String> = Vec::new();
        let mut tips: Vec<String> = Vec::new();
        if let Some(from) = &asked.from {
            tips.push(from.clone());
        } else if let Some(solo) = &asked.solo {
            tips.extend(beside(&refs, solo).iter().map(|known| known.commit.clone()));
            // And the stashes made on its commits: under a folder, on those the folder leaves. Each
            // brings its own commits, with the stashes made on them.
            let rows = places(shown.iter().map(|row| row.hash.as_str()));
            loop {
                let without = log(root, &tips, asked);
                let history = places(without.iter().map(|commit| commit.row.hash.as_str()));
                let known = tips.len();
                for (stash, base) in &stashes {
                    let Some(&down) = history.get(base.as_str()) else {
                        continue;
                    };
                    let reached = !has_more
                        || rows.contains_key(stash.as_str())
                        || rows.contains_key(base.as_str());
                    if asked.search {
                        // Listed after the history, but where a branch has them.
                        if !history.contains_key(stash.as_str()) {
                            listed_after.push(stash.clone());
                        }
                    } else if !reached {
                        stash_past_the_rows |= down >= shown.len();
                    } else if !tips.contains(stash) {
                        tips.push(stash.clone());
                    }
                }
                if tips.len() == known {
                    break;
                }
            }
        } else if asked.hides() || asked.hid {
            // Those that can be hidden: `origin/HEAD` is not one of the list.
            let visible = |known: &&&Ref| {
                !known.name.ends_with("/HEAD")
                    && !asked.hidden_branches.contains(&short(&known.name))
            };
            let mut branches: Vec<String> = Vec::new();
            for kind in [of("refs/heads/"), of("refs/remotes/")] {
                branches.extend(
                    kind.iter()
                        .filter(visible)
                        .map(|known| known.commit.clone()),
                );
            }
            let tags = of("refs/tags/");
            let shown = tags
                .iter()
                .filter(|known| asked.hide_tags == asked.hidden_tags.contains(&short(&known.name)));
            let tags: Vec<String> = shown.map(|known| known.commit.clone()).collect();
            let head = head.clone().into_iter().collect();
            tips.extend([branches, tags, head].into_iter().flatten());
            let stashes = stashes.iter().map(|(stash, _)| stash);
            tips.extend(stashes.filter(|stash| !hidden_stash(stash)).cloned());
        } else {
            tips.extend(refs.iter().map(|known| known.commit.clone()));
            tips.extend(head.clone());
            tips.extend(stashes.iter().map(|(stash, _)| stash.clone()));
        }

        let all = log(root, &tips, asked);
        let less_the_inside = |commits: Vec<Commit>| -> Vec<Commit> {
            let shown = |commit: &Commit| !inside.contains(commit.row.hash.as_str());
            commits.into_iter().filter(shown).collect()
        };

        let status = say(&["status", "--porcelain", "-uall"]);
        let in_the_folder = |line: &str| line[3..].starts_with(&format!("{FOLDER}/"));
        let changes = match asked {
            Asked {
                from: Some(from), ..
            } => head.as_ref() == Some(from) && !status.is_empty(),
            Asked {
                path: Some(_),
                search: false,
                ..
            } => status.lines().any(in_the_folder),
            _ => !status.is_empty(),
        };
        let mut worktrees: Vec<Tree> = Vec::new();
        for line in say(&["worktree", "list", "--porcelain"]).lines() {
            if let Some(folder) = line.strip_prefix("worktree ") {
                worktrees.push(Tree {
                    folder: folder.to_string(),
                    commit: String::new(),
                    branch: None,
                });
            } else if let Some(last) = worktrees.last_mut() {
                if let Some(head) = line.strip_prefix("HEAD ") {
                    last.commit = head.to_string();
                } else if let Some(branch) = line.strip_prefix("branch ") {
                    last.branch = Some(branch.to_string());
                }
            }
        }
        let branch = say(&["symbolic-ref", "-q", "HEAD"]);
        let after = log_with(root, &listed_after, asked, &["--no-walk=unsorted"]);
        Self {
            commits: less_the_inside(all),
            after: after.into_iter().map(|commit| commit.row).collect(),
            head,
            changes,
            drawn_stashes: stashes
                .iter()
                .map(|(stash, _)| stash.clone())
                .filter(|stash| !hidden_stash(stash))
                .collect(),
            stashes,
            refs,
            branch: Some(branch).filter(|name| !name.is_empty()),
            worktrees,
            stash_past_the_rows,
        }
    }

    /// The first `count` rows of the graph.
    pub(super) fn rows(&self, count: usize) -> Vec<Arc<Row>> {
        rows_of(&self.commits, count)
    }

    /// The commits with the word looked for, in the order of the graph's walk.
    pub(super) fn found(&self) -> Vec<Listed> {
        let has = |text: &str| text.to_lowercase().contains(WORD);
        let mut oldest = i64::MAX;
        let dated = self.commits.iter().map(|commit| {
            oldest = oldest.min(commit.committed);
            (commit.row.clone(), oldest)
        });
        // Each in its place: of no date another commit has.
        let after = self
            .after
            .iter()
            .zip(0..)
            .map(|(row, at)| (row.clone(), i64::MIN + at));
        let dated = dated.collect::<Vec<_>>().into_iter().chain(after);
        dated
            .filter(|(row, _)| has(&row.subject) || has(&row.description))
            .collect()
    }

    /// Whether a commit past the first `count` has a parent among them: dated before it, it belongs
    /// above rows already shown.
    pub(super) fn a_child_is_past(&self, count: usize) -> bool {
        let (shown, rest) = self.commits.split_at(count.min(self.commits.len()));
        let shown = places(shown.iter().map(|commit| commit.row.hash.as_str()));
        rest.iter()
            .flat_map(|commit| &commit.row.parents)
            .any(|parent| shown.contains_key(parent.as_str()))
    }
}

fn rows_of(commits: &[Commit], count: usize) -> Vec<Arc<Row>> {
    let shown = children_first(&commits[..count.min(commits.len())]);
    shown.into_iter().map(|commit| commit.row).collect()
}

/// `found` as `shown` lists it, when that differs only by the order of commits listed by one
/// date: a list brought up to date leaves them where they were (`graph.filter-search`).
pub(super) fn of_the_same_dates(shown: &[Arc<Row>], found: &[Listed]) -> Option<Vec<Arc<Row>>> {
    let at = places(found.iter().map(|(row, _)| row.hash.as_str()));
    let mut taken = HashSet::new();
    let rows = shown.iter().zip(found).map(|(shown, (_, date))| {
        let (row, its) = &found[*at.get(shown.hash.as_str())?];
        (its == date && taken.insert(&row.hash)).then(|| row.clone())
    });
    rows.collect()
}

/// The first place where two lists of rows differ, and how.
pub(super) fn difference(shown: &[Arc<Row>], wanted: &[Arc<Row>]) -> Option<String> {
    let said = |rows: &[Arc<Row>], at: usize| match rows.get(at) {
        Some(row) => format!("{} {:?} of {:?}", &row.hash[..8], row.subject, row.parents),
        None => "no row".to_string(),
    };
    let same = |a: &Row, b: &Row| {
        a.hash == b.hash
            && a.parents == b.parents
            && (&a.author, &a.email, a.date) == (&b.author, &b.email, b.date)
            && (&a.subject, &a.description) == (&b.subject, &b.description)
    };
    let at = (0..shown.len().max(wanted.len()))
        .find(|&at| !matches!((shown.get(at), wanted.get(at)), (Some(a), Some(b)) if same(a, b)))?;
    Some(format!(
        "row {at} of {} is {}, and git gives {} ({} rows)",
        shown.len(),
        said(shown, at),
        said(wanted, at),
        wanted.len()
    ))
}
