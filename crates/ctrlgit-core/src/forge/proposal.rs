//! What a new pull request starts from before the user edits it: a title and a description
//! proposed from the commits `base..head` and the repository's description template, and whether
//! the head branch must be published first. Everything is read from the repository (in process
//! with gix when possible, with a few `git` commands otherwise), never from the network, and
//! never on the UI thread: a caller runs it on a thread of its own.
//!
//! - **One commit**: its subject is the title and its body the description, as GitHub's and VS
//!   Code's create pages propose.
//! - **Several commits**: the title is the head branch's name made readable (`fix-login_page` →
//!   `Fix login page`, as GitHub writes it), the description a list of their subjects, oldest
//!   first. Merge commits are left out, as GitLab's `%{all_commits}` and Bitbucket's list leave
//!   them.
//! - **A template** in the repository is the description instead, whatever the commits: GitHub,
//!   GitLab and Azure DevOps put it in the description box, and VS Code's extension uses it
//!   before the commit body. GitLab's variables (`%{source_branch}`, `%{all_commits}`, …) are
//!   filled in as GitLab fills them.

use crate::error::{AppError, AppResult};
use crate::forge::ForgeProvider;
use crate::git::exec::{git_exec_bytes, git_exec_stdin_bytes};
use crate::git::inproc;
use crate::git::inproc_state::{self, RangeCommit, TreeEntry};
use std::collections::{HashMap, HashSet};

/// How many commits of `base..head` are read at most: past it the branch is surely not what the
/// user means to propose (a wrong base), the title comes from the branch and no list is made.
pub const PROPOSAL_MAX_COMMITS: usize = 1000;
/// How many subjects the description lists at most; the rest is counted on one more line.
pub const LISTED_SUBJECTS: usize = 100;
/// A template longer than this is not read: GitHub refuses a description over 65 536
/// characters.
pub const TEMPLATE_MAX_BYTES: usize = 64 * 1024;

/// A description template found in the repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequestTemplate {
    /// Where it is in the tree: `.github/pull_request_template.md`.
    pub path: String,
    /// Its file name without the extension, to choose it by: `pull_request_template`, `bug`.
    pub name: String,
    pub text: String,
    /// The target branch it is for: Azure DevOps'
    /// `pull_request_template/branches/<base>.md`, which the window says it comes from.
    pub for_branch: Option<String>,
}

/// The title and description a new pull request starts with.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PullRequestProposal {
    pub title: String,
    pub body: String,
    /// The commits of `base..head` that are not merges; 0 when the head adds nothing to the base
    /// (a service refuses such a pull request, or makes an empty one).
    pub commits: usize,
    /// More than [`PROPOSAL_MAX_COMMITS`] commits: `commits` is that bound.
    pub more_commits: bool,
    /// The template the description comes from, if any.
    pub template: Option<String>,
    /// Every template the repository offers the service, the one used first: a window can offer
    /// the others (GitHub's `PULL_REQUEST_TEMPLATE/` folder, GitLab's merge request templates).
    pub templates: Vec<PullRequestTemplate>,
}

/// What a pull request from `head` into `base` on `provider`'s service starts with. `base_rev`
/// and `head_rev` are what the repository calls them (`origin/main`, `refs/heads/feature`, a
/// commit id); `base_branch` and `head_branch` the branch names on the server, for the title
/// and the template variables.
pub fn propose_pull_request(
    root: &str,
    provider: ForgeProvider,
    base_rev: &str,
    head_rev: &str,
    base_branch: &str,
    head_branch: &str,
) -> AppResult<PullRequestProposal> {
    inproc::config_checked_once(|| {
        let base = crate::ops::resolve_commit(root, base_rev)?;
        let head = crate::ops::resolve_commit(root, head_rev)?;
        let commits = range_commits(root, &base, &head, PROPOSAL_MAX_COMMITS)?;
        let more_commits = commits.len() > PROPOSAL_MAX_COMMITS;
        let ordered = if more_commits {
            Vec::new()
        } else {
            oldest_first(commits, &head)
        };
        let own: Vec<&RangeCommit> = ordered.iter().filter(|c| c.parents.len() < 2).collect();
        let mut proposal = PullRequestProposal {
            commits: if more_commits {
                PROPOSAL_MAX_COMMITS
            } else {
                own.len()
            },
            more_commits,
            ..Default::default()
        };
        match own.as_slice() {
            [only] if !more_commits => {
                proposal.title = only.subject.trim().to_string();
                proposal.body = only.body.trim().to_string();
            }
            _ => {
                proposal.title = title_from_branch(head_branch);
                proposal.body = subject_list(&own);
            }
        }
        if proposal.title.is_empty() {
            proposal.title = title_from_branch(head_branch);
        }
        let places = match provider {
            // Bitbucket Cloud reads `.bitbucket/pull_request_template.md` from the source branch.
            ForgeProvider::Bitbucket => vec![head.as_str(), base.as_str()],
            ForgeProvider::None | ForgeProvider::BitbucketDataCenter => Vec::new(),
            // GitHub, GitLab and Azure DevOps read them from the default branch: the base.
            _ => vec![base.as_str()],
        };
        for commit in places {
            let (default, templates) = find_templates(root, provider, commit, base_branch)?;
            if templates.is_empty() {
                continue;
            }
            if let Some(default) = default {
                let template = &templates[default];
                proposal.template = Some(template.path.clone());
                proposal.body = if provider == ForgeProvider::GitLab {
                    gitlab_variables(&template.text, base_branch, head_branch, &own)
                } else {
                    template.text.clone()
                };
            }
            let mut templates = templates;
            if let Some(default) = default {
                let first = templates.remove(default);
                templates.insert(0, first);
            }
            proposal.templates = templates;
            break;
        }
        Ok(proposal)
    })
}

/// A branch name as a title, as GitHub proposes one for a branch of several commits: `-` and
/// `_` become spaces, and the first letter a capital (`fix-login_page` → `Fix login page`).
pub fn title_from_branch(branch: &str) -> String {
    let words = branch.trim().replace(['-', '_'], " ");
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// `- subject` for each commit, at most [`LISTED_SUBJECTS`], then how many more.
fn subject_list(commits: &[&RangeCommit]) -> String {
    let mut lines: Vec<String> = commits
        .iter()
        .take(LISTED_SUBJECTS)
        .map(|c| format!("- {}", c.subject.trim()))
        .collect();
    if commits.len() > LISTED_SUBJECTS {
        lines.push(format!(
            "- … and {} more commits",
            commits.len() - LISTED_SUBJECTS
        ));
    }
    lines.join("\n")
}

/// A commit's whole message: its subject, a blank line and its body.
fn full_message(commit: &RangeCommit) -> String {
    let body = commit.body.trim();
    if body.is_empty() {
        commit.subject.trim().to_string()
    } else {
        format!("{}\n\n{body}", commit.subject.trim())
    }
}

/// GitLab's variables in a merge request template, as GitLab fills them: `%{source_branch}`,
/// `%{target_branch}`, `%{first_commit}` (the first commit's message), `%{first_multiline_commit}`
/// (the first whose message has a body, else the title of the merge request) and
/// `%{all_commits}` (every commit's message, merge commits left out). Others stay as written.
fn gitlab_variables(text: &str, base: &str, head: &str, commits: &[&RangeCommit]) -> String {
    let first = commits.first().map(|c| full_message(c)).unwrap_or_default();
    let multiline = commits
        .iter()
        .find(|c| !c.body.trim().is_empty())
        .map(|c| full_message(c))
        .unwrap_or_else(|| match commits {
            [only] => only.subject.trim().to_string(),
            _ => title_from_branch(head),
        });
    let all = commits
        .iter()
        .take(LISTED_SUBJECTS)
        .map(|c| full_message(c))
        .collect::<Vec<_>>()
        .join("\n\n");
    text.replace("%{source_branch}", head)
        .replace("%{target_branch}", base)
        .replace("%{first_multiline_commit}", &multiline)
        .replace("%{first_commit}", &first)
        .replace("%{all_commits}", &all)
}

/// The commits in an order made from their parents alone, so it is the same whichever read
/// gave them: each after its parents, a merge's first parent's side before the others.
fn oldest_first(commits: Vec<RangeCommit>, head: &str) -> Vec<RangeCommit> {
    let mut by_id: HashMap<String, RangeCommit> =
        commits.into_iter().map(|c| (c.id.clone(), c)).collect();
    let mut out = Vec::with_capacity(by_id.len());
    let mut done = HashSet::new();
    // (commit, whether its parents were already pushed)
    let mut stack = vec![(head.to_string(), false)];
    while let Some((id, expanded)) = stack.pop() {
        if done.contains(&id) || !by_id.contains_key(&id) {
            continue;
        }
        if expanded {
            done.insert(id.clone());
            if let Some(commit) = by_id.remove(&id) {
                out.push(commit);
            }
            continue;
        }
        stack.push((id.clone(), true));
        let parents = by_id[&id].parents.clone();
        // The first parent is popped first: its side comes first.
        for parent in parents.into_iter().rev() {
            if !done.contains(&parent) {
                stack.push((parent, false));
            }
        }
    }
    out
}

/// `git log <head> --not <base>` (full ids), at most `max + 1` commits: in process when
/// possible.
fn range_commits(root: &str, base: &str, head: &str, max: usize) -> AppResult<Vec<RangeCommit>> {
    if inproc::enabled() {
        match inproc_state::range_commits(root, base, head, max) {
            Ok(commits) => return Ok(commits),
            Err(e) => log::debug!("in-process log {base}..{head} fell back to git: {e}"),
        }
    }
    range_commits_with_git(root, base, head, max)
}

/// [`range_commits`] with `git log`.
pub fn range_commits_with_git(
    root: &str,
    base: &str,
    head: &str,
    max: usize,
) -> AppResult<Vec<RangeCommit>> {
    let max_count = format!("--max-count={}", max + 1);
    let not_base = format!("^{base}");
    let out = git_exec_bytes(
        root,
        &[
            "log",
            "-z",
            "--encoding=UTF-8",
            &max_count,
            "--format=%H%x1f%P%x1f%s%x1f%b",
            head,
            &not_base,
        ],
    )?;
    let out = String::from_utf8_lossy(&out);
    Ok(out
        .split('\0')
        .filter_map(|record| {
            let mut fields = record.splitn(4, '\x1f');
            let id = fields.next()?.trim().to_string();
            if id.is_empty() {
                return None;
            }
            let parents = fields
                .next()
                .unwrap_or_default()
                .split_whitespace()
                .map(str::to_string)
                .collect();
            Some(RangeCommit {
                id,
                parents,
                subject: fields.next().unwrap_or_default().to_string(),
                body: fields.next().unwrap_or_default().to_string(),
            })
        })
        .collect())
}

/// The entries directly in each of `dirs` (`""` for the root) of `commit`'s tree: in process
/// when possible.
fn tree_entries(root: &str, commit: &str, dirs: &[&str]) -> AppResult<Vec<TreeEntry>> {
    if inproc::enabled() {
        match inproc_state::tree_entries(root, commit, dirs) {
            Ok(entries) => return Ok(entries),
            Err(e) => log::debug!("in-process ls-tree of {commit} fell back to git: {e}"),
        }
    }
    tree_entries_with_git(root, commit, dirs)
}

/// [`tree_entries`] with `git ls-tree`: one command for the root, one for the other folders.
pub fn tree_entries_with_git(root: &str, commit: &str, dirs: &[&str]) -> AppResult<Vec<TreeEntry>> {
    let mut out = Vec::new();
    let mut parse = |listing: Vec<u8>| {
        for record in String::from_utf8_lossy(&listing).split('\0') {
            let Some((meta, path)) = record.split_once('\t') else {
                continue;
            };
            let mut meta = meta.split(' ');
            if let (Some(mode), Some(kind), Some(id)) = (meta.next(), meta.next(), meta.next()) {
                out.push(TreeEntry {
                    path: path.to_string(),
                    mode: mode.to_string(),
                    kind: kind.to_string(),
                    id: id.to_string(),
                });
            }
        }
    };
    if dirs.iter().any(|d| d.trim_matches('/').is_empty()) {
        parse(git_exec_bytes(
            root,
            &["ls-tree", "-z", "--full-tree", commit],
        )?);
    }
    let folders: Vec<String> = dirs
        .iter()
        .map(|d| d.trim_matches('/'))
        .filter(|d| !d.is_empty())
        .map(|d| format!("{d}/"))
        .collect();
    if !folders.is_empty() {
        let mut args = vec!["ls-tree", "-z", "--full-tree", commit, "--"];
        args.extend(folders.iter().map(String::as_str));
        parse(git_exec_bytes(root, &args)?);
    }
    out.sort();
    out.dedup();
    Ok(out)
}

/// The texts of the blobs `ids` (UTF-8, lossily): in process when possible, else one
/// `git cat-file --batch`.
fn blob_texts(root: &str, ids: &[&str]) -> AppResult<Vec<String>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    if inproc::enabled() {
        match inproc::blob_texts(root, ids) {
            Ok(texts) => return Ok(texts),
            Err(e) => log::debug!("in-process cat-file fell back to git: {e}"),
        }
    }
    let mut input = ids.join("\n");
    input.push('\n');
    let output = git_exec_stdin_bytes(root, &["cat-file", "--batch"], &input)?;
    let mut texts = Vec::with_capacity(ids.len());
    let mut rest = output.as_slice();
    for id in ids {
        let bad = || AppError::GitError(format!("Could not read blob {id}"));
        let line_end = rest.iter().position(|b| *b == b'\n').ok_or_else(bad)?;
        let header = std::str::from_utf8(&rest[..line_end]).map_err(|_| bad())?;
        let size: usize = header
            .split(' ')
            .nth(2)
            .and_then(|s| s.parse().ok())
            .ok_or_else(bad)?;
        let body = rest
            .get(line_end + 1..line_end + 1 + size)
            .ok_or_else(bad)?;
        texts.push(String::from_utf8_lossy(body).into_owned());
        rest = rest.get(line_end + 1 + size + 1..).unwrap_or_default();
    }
    Ok(texts)
}

/// A blob that is a regular file (not a link or a submodule).
fn is_file(entry: &TreeEntry) -> bool {
    entry.kind == "blob" && (entry.mode == "100644" || entry.mode == "100755")
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn has_extension(path: &str, extensions: &[&str]) -> bool {
    let name = file_name(path).to_ascii_lowercase();
    extensions.iter().any(|ext| name.ends_with(ext))
}

/// The templates of `provider` in the tree of `commit`, and which of them is the default (the
/// one a new pull request starts with), as each service looks for them:
/// - GitHub: `pull_request_template.md` in `.github/`, the root, then `docs/` (any case); the
///   files of a `PULL_REQUEST_TEMPLATE/` folder in those places are the others.
/// - GitLab: the `.md` files of `.gitlab/merge_request_templates/`; `Default.md` (any case) is
///   the default.
/// - Azure DevOps: a `pull_request_template/branches/<base>.md` (or `.txt`) for the target
///   branch first, then `pull_request_template.md` (or `.txt`), in `.azuredevops/`, `.vsts/`,
///   `docs/`, then the root (any case); the other files of the `pull_request_template/` folders
///   are the others. With a template for the target branch, the default it replaces is offered
///   right after it.
/// - Bitbucket Cloud: `.bitbucket/pull_request_template.md`.
fn find_templates(
    root: &str,
    provider: ForgeProvider,
    commit: &str,
    base_branch: &str,
) -> AppResult<(Option<usize>, Vec<PullRequestTemplate>)> {
    let places: &[&str] = match provider {
        ForgeProvider::GitHub => &[".github", "", "docs"],
        ForgeProvider::GitLab => &[".gitlab/merge_request_templates"],
        ForgeProvider::AzureDevOps => &[".azuredevops", ".vsts", "docs", ""],
        ForgeProvider::Bitbucket => &[".bitbucket"],
        _ => return Ok((None, Vec::new())),
    };
    let listed = tree_entries(root, commit, places)?;
    let in_place = |place: &str, entry: &TreeEntry| -> bool {
        match entry.path.rsplit_once('/') {
            Some((dir, _)) => dir == place,
            None => place.is_empty(),
        }
    };
    // The default's candidates, in the order the service looks for them.
    let mut defaults: Vec<String> = Vec::new();
    let mut others: Vec<String> = Vec::new();
    let mut folders: Vec<String> = Vec::new();
    for place in places {
        let here: Vec<&TreeEntry> = listed.iter().filter(|e| in_place(place, e)).collect();
        match provider {
            ForgeProvider::GitHub | ForgeProvider::AzureDevOps | ForgeProvider::Bitbucket => {
                let names: &[&str] = match provider {
                    ForgeProvider::AzureDevOps => {
                        &["pull_request_template.md", "pull_request_template.txt"]
                    }
                    _ => &["pull_request_template.md"],
                };
                for name in names {
                    defaults.extend(
                        here.iter()
                            .filter(|e| is_file(e) && file_name(&e.path).eq_ignore_ascii_case(name))
                            .map(|e| e.path.clone()),
                    );
                }
                if provider != ForgeProvider::Bitbucket {
                    folders.extend(
                        here.iter()
                            .filter(|e| {
                                e.kind == "tree"
                                    && file_name(&e.path)
                                        .eq_ignore_ascii_case("pull_request_template")
                            })
                            .map(|e| e.path.clone()),
                    );
                }
            }
            ForgeProvider::GitLab => {
                for entry in here
                    .iter()
                    .filter(|e| is_file(e) && has_extension(&e.path, &[".md"]))
                {
                    if file_name(&entry.path).eq_ignore_ascii_case("default.md") {
                        defaults.push(entry.path.clone());
                    } else {
                        others.push(entry.path.clone());
                    }
                }
            }
            _ => {}
        }
    }
    // How many of the default's candidates are offered: the default, and with a template for the
    // target branch the default it takes the place of.
    let mut offered = 1;
    let mut branch_path: Option<String> = None;
    if !folders.is_empty() {
        let mut dirs: Vec<String> = folders.clone();
        if provider == ForgeProvider::AzureDevOps {
            dirs.extend(folders.iter().map(|f| format!("{f}/branches")));
        }
        let dir_refs: Vec<&str> = dirs.iter().map(String::as_str).collect();
        let inside = tree_entries(root, commit, &dir_refs)?;
        let extensions: &[&str] = match provider {
            ForgeProvider::AzureDevOps => &[".md", ".txt"],
            _ => &[".md"],
        };
        let mut branch_template = Vec::new();
        for entry in inside
            .iter()
            .filter(|e| is_file(e) && has_extension(&e.path, extensions))
        {
            let dir = entry.path.rsplit_once('/').map_or("", |(d, _)| d);
            if provider == ForgeProvider::AzureDevOps && dir.ends_with("/branches") {
                let name = file_name(&entry.path);
                let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
                if !base_branch.is_empty() && stem.eq_ignore_ascii_case(base_branch) {
                    branch_template.push(entry.path.clone());
                }
            } else if folders.iter().any(|f| f == dir) {
                others.push(entry.path.clone());
            }
        }
        // Azure DevOps: a template for the target branch comes before the default one, which
        // stays among the templates offered, right after it.
        if let Some(first) = branch_template.into_iter().next() {
            branch_path = Some(first.clone());
            defaults.insert(0, first);
            offered = 2;
        }
    }
    defaults.truncate(offered);
    let default_path = defaults.first().cloned();
    let mut paths: Vec<String> = defaults;
    others.sort();
    for path in others {
        if !paths.contains(&path) {
            paths.push(path);
        }
    }
    let entries = template_entries(root, commit, &paths, &listed)?;
    let ids: Vec<&str> = entries.iter().map(|(_, id)| id.as_str()).collect();
    let texts = blob_texts(root, &ids)?;
    let mut templates = Vec::new();
    let mut default = None;
    for ((path, _), text) in entries.into_iter().zip(texts) {
        if text.len() > TEMPLATE_MAX_BYTES {
            continue;
        }
        if Some(&path) == default_path.as_ref() {
            default = Some(templates.len());
        }
        let name = file_name(&path);
        let name = name
            .rsplit_once('.')
            .map_or(name, |(stem, _)| stem)
            .to_string();
        let for_branch = (Some(&path) == branch_path.as_ref()).then(|| base_branch.to_string());
        templates.push(PullRequestTemplate {
            path,
            name,
            text: text.trim_end().to_string(),
            for_branch,
        });
    }
    Ok((default, templates))
}

/// The blob id of each of `paths`, from `listed` or, for a file inside a template folder, from
/// a listing of its folder.
fn template_entries(
    root: &str,
    commit: &str,
    paths: &[String],
    listed: &[TreeEntry],
) -> AppResult<Vec<(String, String)>> {
    let mut ids: HashMap<String, String> = listed
        .iter()
        .map(|e| (e.path.clone(), e.id.clone()))
        .collect();
    let missing: Vec<&str> = paths
        .iter()
        .filter(|p| !ids.contains_key(*p))
        .filter_map(|p| p.rsplit_once('/').map(|(dir, _)| dir))
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    if !missing.is_empty() {
        for entry in tree_entries(root, commit, &missing)? {
            ids.insert(entry.path, entry.id);
        }
    }
    Ok(paths
        .iter()
        .filter_map(|p| ids.get(p).map(|id| (p.clone(), id.clone())))
        .collect())
}

/// Whether the head branch of a pull request must be pushed before the service can see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublishState {
    /// No upstream: *Publish and Create* pushes it with `-u`.
    NotPublished,
    /// Its upstream's branch is gone from the remote (deleted on the server, then pruned): a
    /// push publishes it again.
    UpstreamGone,
    /// Commits the server lacks; with `behind` > 0 the server has commits it lacks too, and a
    /// push is refused until they are pulled.
    Ahead { ahead: u32, behind: u32 },
    /// The server has every commit of it (`behind`: and more).
    Published { behind: u32 },
}

impl PublishState {
    /// Whether the pull request would miss commits, or the branch, without a push first.
    pub fn needs_push(&self) -> bool {
        !matches!(self, PublishState::Published { .. })
    }
}

/// Where a branch is published and whether it must be pushed first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchPublication {
    pub state: PublishState,
    /// The remote of its upstream, empty without one.
    pub remote: String,
    /// The branch's name on that remote (the head of the pull request), empty without an
    /// upstream: it may differ from the local name.
    pub remote_branch: String,
}

impl BranchPublication {
    /// What the refs of `branch` say, as the refresh reads them.
    pub fn of(branch: &crate::types::Branch) -> Self {
        let Some(upstream) = &branch.upstream else {
            return Self {
                state: PublishState::NotPublished,
                remote: String::new(),
                remote_branch: String::new(),
            };
        };
        let behind = upstream.behind.max(0) as u32;
        let state = if upstream.gone {
            PublishState::UpstreamGone
        } else if upstream.ahead > 0 {
            PublishState::Ahead {
                ahead: upstream.ahead as u32,
                behind,
            }
        } else {
            PublishState::Published { behind }
        };
        Self {
            state,
            remote: upstream.remote.clone(),
            remote_branch: upstream.branch.clone(),
        }
    }
}

/// Whether the local `branch` has an upstream and the server has its commits, read from the
/// refs (no network: as up to date as the last fetch). An error when there is no such branch.
pub fn branch_publication(root: &str, branch: &str) -> AppResult<BranchPublication> {
    let branches = crate::repo::local_branches(root)?;
    branches
        .iter()
        .find(|b| b.name == branch)
        .map(BranchPublication::of)
        .ok_or_else(|| AppError::General(format!("There is no local branch '{branch}'")))
}
