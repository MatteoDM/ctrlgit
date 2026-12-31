//! The names beside the commits (branches, tags, stashes, worktrees), as git and the view asked for
//! say them (`graph.ref-labels`): not from CtrlGit's own rules.

use super::truth::{Asked, Truth};
use super::*;

/// (commit, name): `refs/heads/x`, with a star on the branch checked out; `stash`; a worktree's
/// folder.
type Label = (String, String);

/// What the Branch / Tag column has to say of a commit.
#[derive(Default)]
pub(super) struct Chips {
    /// The names the chip can say: the branch checked out or the detached `HEAD` alone, else those
    /// of the first kind there is.
    pub(super) first: Vec<String>,
    pub(super) how_many: usize,
}

pub(super) struct Names {
    labels: Vec<Label>,
    pub(super) chips: HashMap<String, Chips>,
}

fn canonical(folder: &str) -> Option<PathBuf> {
    ctrlgit_core::git::discover::canonical_path(Path::new(folder)).ok()
}

fn worktree(folder: &str) -> String {
    format!("worktree {folder}")
}

impl Names {
    pub(super) fn of(truth: &Truth, asked: &Asked, root: &Path) -> Self {
        let solo = asked.solo.as_ref().filter(|_| asked.from.is_none());
        let hides = asked.hides();
        let alone = |name: &str| solo.is_none() || truth.with_the_solo(asked).contains(&name);
        let current = truth.branch.as_deref();
        let short = |name: &str| name.splitn(3, '/').nth(2).unwrap_or_default().to_string();

        let mut labels: Vec<Label> = Vec::new();
        // By commit, a list for each kind, in the order of the chips.
        let mut kinds: HashMap<String, [Vec<String>; 5]> = HashMap::new();
        if current.is_none()
            && let Some(head) = &truth.head
        {
            kinds.entry(head.clone()).or_default()[0].push("HEAD".into());
        }
        for known in &truth.refs {
            let (name, of) = (short(&known.name), &known.commit);
            let is_current = current == Some(known.name.as_str());
            let (shown, kind) = if known.name.starts_with("refs/heads/") {
                let hidden = hides && asked.hidden_branches.contains(&name) && !is_current;
                (!hidden && alone(&known.name), 1)
            } else if known.name.starts_with("refs/remotes/") {
                let hidden = hides && asked.hidden_branches.contains(&name);
                let listed = !known.name.ends_with("/HEAD");
                (listed && !hidden && alone(&known.name), 2)
            } else {
                let hidden = hides && asked.hide_tags != asked.hidden_tags.contains(&name);
                (!hidden, 3)
            };
            if !shown {
                continue;
            }
            let star = if is_current { "*" } else { "" };
            labels.push((of.clone(), format!("{}{star}", known.name)));
            // On its branch's commit the upstream is a cloud in that branch's chip.
            let folded = kind == 2
                && truth.refs.iter().any(|branch| {
                    branch.upstream == known.name
                        && branch.commit == *of
                        && alone(&branch.name)
                        && !(hides
                            && asked.hidden_branches.contains(&short(&branch.name))
                            && current != Some(branch.name.as_str()))
                });
            if !folded {
                let chips = kinds.entry(of.clone()).or_default();
                chips[if is_current { 0 } else { kind }].push(name);
            }
        }
        for (stash, _) in &truth.stashes {
            if truth.drawn_stashes.contains(stash) {
                labels.push((stash.clone(), "stash".into()));
            }
        }
        for tree in &truth.worktrees {
            if solo.is_some() && !tree.branch.as_deref().is_some_and(alone) {
                continue;
            }
            labels.push((tree.commit.clone(), worktree(&tree.folder)));
            if canonical(&tree.folder).as_deref() != Some(root) {
                let folder = Path::new(&tree.folder).file_name().unwrap_or_default();
                let branch = tree.branch.as_deref().map(short);
                let name = branch.unwrap_or_else(|| folder.to_string_lossy().to_string());
                let name = format!("wt: {name}");
                kinds.entry(tree.commit.clone()).or_default()[4].push(name);
            }
        }
        labels.sort();
        let chips = kinds.into_iter().map(|(commit, kinds)| {
            let how_many = kinds.iter().map(Vec::len).sum();
            let first = kinds.into_iter().find(|names| !names.is_empty());
            let first = first.unwrap_or_default();
            (commit, Chips { first, how_many })
        });
        Self {
            chips: chips.collect(),
            labels,
        }
    }

    /// What is written beside `commit`: its first name, whole or shortened, and how many more.
    pub(super) fn are_said(&self, commit: &str, beside: &[&str]) -> Result<(), String> {
        let none = Chips::default();
        let chips = self.chips.get(commit).unwrap_or(&none);
        let more = (chips.how_many > 1).then(|| format!("+{}", chips.how_many - 1));
        let is_first = |text: &str| {
            let start = text.trim_end_matches('…');
            chips
                .first
                .iter()
                .any(|name| match text.len() == start.len() {
                    true => name == text,
                    false => name.starts_with(start),
                })
        };
        let said = match (beside, &more) {
            ([], None) => chips.how_many == 0,
            ([name], None) => is_first(name),
            ([name, count], Some(more)) => is_first(name) && count == more,
            _ => false,
        };
        match said {
            true => Ok(()),
            false => Err(format!(
                "{beside:?} is painted, for {:?} and {more:?}",
                chips.first
            )),
        }
    }

    /// The names the graph keeps for its rows are these.
    pub(super) fn are_drawn(&self, state: &crate::graph::GraphCanvasState) -> Result<(), String> {
        let mut drawn: Vec<Label> = Vec::new();
        for (commit, branches) in &state.branches_by_hash {
            drawn.extend(branches.iter().map(|branch| {
                let star = if branch.current { "*" } else { "" };
                (commit.clone(), format!("refs/heads/{}{star}", branch.name))
            }));
        }
        for (kind, refs) in [
            ("refs/remotes/", &state.remote_branches_by_hash),
            ("refs/tags/", &state.tags_by_hash),
        ] {
            for (commit, refs) in refs {
                let names = refs.iter().map(|known| format!("{kind}{}", known.name));
                drawn.extend(names.map(|name| (commit.clone(), name)));
            }
        }
        for (commit, stashes) in &state.stashes_by_hash {
            let names = stashes.iter().map(|_| (commit.clone(), "stash".into()));
            drawn.extend(names);
        }
        for (commit, trees) in &state.worktrees_by_hash {
            let names = trees.iter().map(|tree| worktree(&tree.path));
            drawn.extend(names.map(|name| (commit.clone(), name)));
        }
        drawn.sort();
        if self.labels == drawn {
            return Ok(());
        }
        let astray = |a: &[Label], b: &[Label]| -> Vec<Label> {
            let others = a.iter().filter(|label| !b.contains(label));
            others.cloned().collect()
        };
        let (lost, extra) = (astray(&self.labels, &drawn), astray(&drawn, &self.labels));
        Err(format!(
            "the names: git alone has {:?}, the graph alone {:?}",
            lost.first(),
            extra.first()
        ))
    }
}
