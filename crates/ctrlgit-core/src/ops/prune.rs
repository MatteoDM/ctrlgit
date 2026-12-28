//! What a fetch may prune. *Auto-Prune* asks git to forget the remote branches a remote no longer
//! has (`--prune`), and git then deletes whatever the remote's `fetch` settings write and the
//! remote lacks: with `fetch.pruneTags`, or a remote that also fetches tags, notes or branches of
//! this repository, the tags, notes and branches never published, unsaid (PUSH-1 of the search for
//! lost work). `git fetch --all` alone keeps them. So CtrlGit asks for it only of a remote that
//! writes under `refs/remotes/` alone, and never for the tags. For the others it asks git which are gone
//! (`git remote prune --dry-run`) and forgets the remote branches among them before the fetch: one left
//! there also stops every fetch once the remote has a branch `a/b` where `a` was. A background fetch, which nobody asked for, deletes nothing that is only here even
//! where those settings say so (Matteo, 27/12/2026). No git process: the settings are read in
//! process, or by one `git config` with the in-process reads off.

use super::*;

/// Where a remote's fetch may delete what no remote has.
const REMOTE_BRANCHES: &str = "refs/remotes/";

/// What the settings say of a remote.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RemoteFetch {
    pub(crate) name: String,
    /// `remote.<name>.fetch`, every one.
    pub(crate) specs: Vec<String>,
    /// `remote.<name>.prune`, else `fetch.prune`.
    pub(crate) prunes: bool,
    /// `remote.<name>.pruneTags`, else `fetch.pruneTags`: it counts only where the fetch prunes.
    pub(crate) prunes_tags: bool,
}

impl RemoteFetch {
    /// Whether all it writes is under `refs/remotes/`. Not known of one whose name is not UTF-8.
    fn only_remote_branches(&self) -> bool {
        self.name_is_whole() && self.specs.iter().all(|spec| writes_remote_branches(spec))
    }

    /// Whether one of its refspecs writes `refs/remotes/<branch>`: a remote that also fetches `refs/*` would
    /// have git name the branches of every other remote as gone.
    fn writes_branch(&self, branch: &str) -> bool {
        self.specs
            .iter()
            .filter_map(|spec| into_remote_branches(spec))
            .any(|to| match to.split_once('*') {
                Some((start, end)) => {
                    branch.len() >= start.len() + end.len()
                        && branch.starts_with(start)
                        && branch.ends_with(end)
                }
                None => branch == to,
            })
    }

    /// Whether its name is the one git has: read in process, one that is not UTF-8 has `\u{FFFD}` in it.
    fn name_is_whole(&self) -> bool {
        !self.name.contains('\u{FFFD}')
    }
}

/// Whether the refspec `spec` writes nothing, or under `refs/remotes/`.
fn writes_remote_branches(spec: &str) -> bool {
    let spec = spec.trim();
    // Not a refspec: git would take it for an option.
    if spec.starts_with('-') {
        return false;
    }
    if spec.starts_with('^') {
        return true;
    }
    match spec.strip_prefix('+').unwrap_or(spec).split_once(':') {
        Some((_, to)) => to.is_empty() || to.starts_with(REMOTE_BRANCHES),
        None => !spec.starts_with("tag "),
    }
}

/// Where under `refs/remotes/` the refspec `spec` writes: `origin/*`.
fn into_remote_branches(spec: &str) -> Option<&str> {
    let spec = spec.trim();
    if spec.starts_with(['^', '-']) {
        return None;
    }
    spec.split_once(':')?.1.strip_prefix(REMOTE_BRANCHES)
}

/// What a fetch gets on its command line, and what goes before it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Pruning {
    /// The remotes whose stale remote branches are to be forgotten, and that the fetch does not prune:
    /// [`Pruning::before_the_fetch`].
    first: Vec<RemoteFetch>,
    /// `-c <key>=<value>`, before the command.
    pub(crate) settings: Vec<String>,
    /// `--prune` or `--no-prune`, after it.
    pub(crate) option: Option<&'static str>,
}

impl Pruning {
    /// For a fetch the user asked for, of every remote of the repository at `root`, or of `only` one;
    /// `auto` is the Auto-Prune setting.
    pub(crate) fn of(root: &str, auto: bool, only: Option<&str>) -> Self {
        if !auto {
            return Self::default();
        }
        let Some(remotes) = remotes(root, &[], only) else {
            return Self::default();
        };
        // The one named is not there: git may take another, which this knows nothing of.
        if only.is_some() && remotes.is_empty() {
            return Self::default();
        }
        let asked = Self::decided(&remotes, auto, false);
        // git goes into the submodules by itself in a repository the user trusts, and takes these
        // along: each has remotes of its own.
        if (asked.option.is_some() || !asked.settings.is_empty())
            && crate::trust_nested::is_free(Path::new(root))
            && !submodules_keep_what_is_theirs(root, 0)
        {
            // Nor is it asked for here: the remotes git does not prune by itself are looked at first.
            let mut first = remotes;
            first.retain(|remote| !remote.prunes);
            return Self {
                first: wanted(&first, auto, false),
                ..Self::default()
            };
        }
        asked
    }

    /// For the periodic fetch, of every remote and in no submodule.
    pub(crate) fn in_background(root: &str, auto: bool) -> Self {
        match remotes(root, &[], None) {
            Some(remotes) => Self::decided(&remotes, auto, true),
            None => Self {
                option: Some("--no-prune"),
                ..Self::default()
            },
        }
    }

    /// For the fetch CtrlGit runs in a submodule; `before`: what names its Git directory to git.
    pub(super) fn in_submodule(sub: &str, before: &[&str], auto: bool) -> Self {
        match auto.then(|| remotes(sub, before, None)).flatten() {
            Some(remotes) => Self::decided(&remotes, auto, false),
            None => Self::default(),
        }
    }

    fn decided(remotes: &[RemoteFetch], auto: bool, unasked: bool) -> Self {
        // Pruned because CtrlGit asks, or (`unasked`) in what the settings already prune.
        let ours = |remote: &RemoteFetch| {
            remote.only_remote_branches()
                && ((auto && !remote.prunes) || (unasked && (auto || remote.prunes)))
        };
        // Kept from what the settings prune.
        let never =
            |remote: &RemoteFetch| unasked && remote.prunes && !remote.only_remote_branches();
        // A `-c` ends its key at the first `=`.
        let named = |remote: &RemoteFetch| !remote.name.contains('=') && remote.name_is_whole();
        let tags_too = |remote: &RemoteFetch| ours(remote) && remote.prunes_tags;
        if remotes
            .iter()
            .any(|remote| !named(remote) && (never(remote) || (unasked && tags_too(remote))))
        {
            return Self {
                first: wanted(remotes, auto, unasked),
                settings: Vec::new(),
                option: Some("--no-prune"),
            };
        }
        let all = auto
            && remotes.iter().all(|remote| {
                (ours(remote) || (remote.prunes && !never(remote)))
                    && (named(remote) || !tags_too(remote))
            });
        let mut settings = Vec::new();
        let mut set = |remote: &RemoteFetch, key: &str, value: bool| {
            settings.push("-c".to_string());
            settings.push(format!("remote.{}.{key}={value}", remote.name));
        };
        for remote in remotes.iter().filter(|remote| named(remote)) {
            if never(remote) {
                set(remote, "prune", false);
            } else if ours(remote) {
                if !all && !remote.prunes {
                    set(remote, "prune", true);
                }
                if remote.prunes_tags {
                    set(remote, "pruneTags", false);
                }
            }
        }
        // Those the fetch prunes: by what it is given here, or by the settings.
        let pruned = |name: &str| {
            all || remotes.iter().any(|remote| {
                remote.name == name
                    && !never(remote)
                    && (remote.prunes || (ours(remote) && named(remote)))
            })
        };
        let mut first = wanted(remotes, auto, unasked);
        first.retain(|remote| !pruned(&remote.name));
        Self {
            first,
            settings,
            option: all.then_some("--prune"),
        }
    }

    /// For the fetch of one branch, which prunes nothing of any remote: git goes by the branch named.
    pub(super) fn of_one_branch(self) -> Self {
        Self {
            first: Vec::new(),
            ..self
        }
    }

    /// For a fetch of the remote `name` alone, among those of the repository: the others are not asked.
    pub(super) fn of_remote(mut self, name: impl FnOnce() -> String) -> Self {
        if !self.first.is_empty() {
            let name = name();
            self.first.retain(|remote| remote.name == name);
        }
        self
    }

    /// Before the fetch this is for, in the repository at `root` (`before`: what names its Git directory to
    /// git): forgets the stale branches of the remotes the fetch does not prune, none for an ordinary one.
    /// One that can't be asked, or that needs an answer, keeps them, and the fetch says what is wrong; only a
    /// *Cancel* stops here. `every`: the fetch is of every remote, and git passes over some (`skipFetchAll`).
    pub(crate) fn before_the_fetch(
        &self,
        root: &str,
        before: &[&str],
        every: bool,
    ) -> AppResult<()> {
        if self.first.is_empty() {
            return Ok(());
        }
        let skipped = match every {
            true => crate::remote_tags::skipped_by_fetch_all(root),
            false => Default::default(),
        };
        for remote in (self.first.iter()).filter(|remote| !skipped.contains(&remote.name)) {
            if let Err(error) = forget_stale_branches(root, before, remote, false) {
                if crate::git::exec::is_cancelled(&error.to_string()) {
                    return Err(error);
                }
                log::debug!("the stale branches of '{}' stay: {error}", remote.name);
            }
        }
        Ok(())
    }

    /// `command`, with what this says added.
    pub(crate) fn given_to<'a>(&'a self, command: &[&'a str]) -> Vec<&'a str> {
        let mut args: Vec<&str> = self.settings.iter().map(String::as_str).collect();
        args.extend(command);
        args.extend(self.option);
        args
    }
}

/// Those of the `remotes` whose stale branches Auto-Prune (`auto`) forgets, or, for a fetch nobody asked
/// for (`unasked`), git's own settings: those that write remote branches, by a name git takes as it is.
fn wanted(remotes: &[RemoteFetch], auto: bool, unasked: bool) -> Vec<RemoteFetch> {
    remotes
        .iter()
        .filter(|remote| auto || (unasked && remote.prunes))
        .filter(|remote| remote.name_is_whole() && !remote.name.trim_start().starts_with('-'))
        .filter(|remote| {
            remote
                .specs
                .iter()
                .any(|spec| into_remote_branches(spec).is_some())
        })
        .cloned()
        .collect()
}

/// The remotes of the repository at `root`, or `only` one, as git's settings have them; `None` when
/// they cannot be read: nothing is pruned then.
fn remotes(root: &str, before: &[&str], only: Option<&str>) -> Option<Vec<RemoteFetch>> {
    let mut found = if before.is_empty() && crate::git::inproc::enabled() {
        match crate::git::inproc::remote_fetches(root) {
            Ok(remotes) => Some(remotes),
            Err(e) => {
                log::debug!("in-process remotes fell back to git: {e}");
                None
            }
        }
    } else {
        None
    };
    if found.is_none() {
        let pattern = r"^(core\.repositoryformatversion|fetch\.prune(tags)?|remote\..*\.(url|fetch|prune|prunetags))$";
        let args = [before, &["config", "-z", "--get-regexp", pattern]].concat();
        found = Some(read_listing(&git_exec(root, &args).ok()?));
    }
    found.map(|mut remotes| {
        if let Some(only) = only {
            remotes.retain(|remote| remote.name == only);
        }
        remotes
    })
}

/// The remotes of a `git config -z` listing.
fn read_listing(listing: &str) -> Vec<RemoteFetch> {
    let (mut prunes, mut tags) = (false, false);
    let mut remotes: Vec<(RemoteFetch, Option<bool>, Option<bool>)> = Vec::new();
    for entry in listing.split('\0').filter(|entry| !entry.is_empty()) {
        let (key, value) = entry.split_once('\n').unwrap_or((entry, "true"));
        match key {
            "fetch.prune" => prunes = is_true(value),
            "fetch.prunetags" => tags = is_true(value),
            _ => {
                let Some((name, field)) = key
                    .strip_prefix("remote.")
                    .and_then(|rest| rest.rsplit_once('.'))
                else {
                    continue;
                };
                let at = match remotes.iter().position(|(remote, ..)| remote.name == name) {
                    Some(at) => at,
                    None => {
                        let remote = RemoteFetch {
                            name: name.to_string(),
                            ..Default::default()
                        };
                        remotes.push((remote, None, None));
                        remotes.len() - 1
                    }
                };
                let remote = &mut remotes[at];
                match field {
                    "fetch" => remote.0.specs.push(value.to_string()),
                    "prune" => remote.1 = Some(is_true(value)),
                    "prunetags" => remote.2 = Some(is_true(value)),
                    _ => {}
                }
            }
        }
    }
    remotes
        .into_iter()
        .map(|(remote, own, own_tags)| RemoteFetch {
            prunes: own.unwrap_or(prunes),
            prunes_tags: own_tags.unwrap_or(tags),
            ..remote
        })
        .collect()
}

/// Whether a `--prune` git takes into the submodules of `root` deletes only remote branches there: a
/// look at the settings file of each one checked out, or cloned under `modules/`. One that says
/// anything else of what it fetches, or that takes settings from another file, does not count as such.
fn submodules_keep_what_is_theirs(root: &str, depth: usize) -> bool {
    if depth > crate::git::parse::NESTED_SUBMODULE_DEPTH {
        return false;
    }
    let top = Path::new(root);
    let clones = crate::git::gitdir::resolve_git_dirs(top).map(|dirs| dirs.git_dir.join("modules"));
    let gitlinks = super::submodule::index_gitlinks_with_ids(root);
    if gitlinks.is_empty() && !clones.as_ref().is_some_and(|clones| clones.is_dir()) {
        // None here, and no git to ask which are declared.
        return true;
    }
    let declared = super::submodule_push::declared_here(root);
    let names: std::collections::HashMap<&str, &str> = declared
        .iter()
        .map(|(name, path)| (path.as_str(), name.as_str()))
        .collect();
    let paths: std::collections::BTreeSet<&str> = gitlinks
        .iter()
        .map(|(path, _)| path.as_str())
        .chain(declared.values().map(String::as_str))
        .collect();
    paths.into_iter().all(|path| {
        let folder = top.join(path);
        if let Some(dirs) = crate::git::gitdir::resolve_git_dirs(&folder) {
            return prunes_only_remote_branches(&dirs.common_dir.join("config"))
                && submodules_keep_what_is_theirs(&folder.to_string_lossy(), depth + 1);
        }
        let name = names.get(path).copied().unwrap_or(path);
        let Some(config) = clones
            .as_ref()
            .map(|clones| clones.join(name).join("config"))
        else {
            return true;
        };
        !config.is_file() || prunes_only_remote_branches(&config)
    })
}

/// Whether the settings file `config` has nothing that makes a pruning fetch delete more than remote
/// branches.
fn prunes_only_remote_branches(config: &Path) -> bool {
    let Some(text) = crate::git::gitdir::read_small_text(config) else {
        return false;
    };
    text.lines().map(str::trim).all(|line| {
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("[include") || lower.starts_with("prunetags") {
            return false;
        }
        // `[remote "x"] fetch = …`, all on one line.
        let line = match line.split_once(']') {
            Some((section, rest)) if section.starts_with('[') => rest.trim(),
            _ => line,
        };
        if line.to_ascii_lowercase().starts_with("prunetags") {
            return false;
        }
        match line.split_once('=') {
            Some((key, spec)) if key.trim().eq_ignore_ascii_case("fetch") => {
                writes_remote_branches(spec.trim().trim_matches('"'))
            }
            _ => true,
        }
    })
}

/// Forgets the remote branches the remotes `names` no longer have, and nothing else, as *Prune* says:
/// `git remote prune`, or, for a remote that also fetches tags, notes or branches of this repository,
/// which that would delete, [`forget_stale_branches`]. The output is `git remote prune`'s.
pub(super) fn stale_branches(root: &str, names: &[&str]) -> AppResult<String> {
    let Some(remotes) = remotes(root, &[], None) else {
        return Err(AppError::Refused(
            "Nothing was pruned: the settings of this repository can't be read. Try again."
                .to_string(),
        ));
    };
    let (mut more, mut plain) = (Vec::new(), Vec::new());
    for name in names {
        match remotes.iter().find(|remote| remote.name == *name) {
            Some(remote) if !remote.only_remote_branches() => more.push(remote),
            _ => plain.push(*name),
        }
    }
    let mut out = String::new();
    if !plain.is_empty() {
        out = git_exec(root, &[&["remote", "prune"][..], &plain].concat())?;
    }
    for remote in more {
        for branch in forget_stale_branches(root, &[], remote, true)? {
            out += &format!(" * [pruned] {branch}\n");
        }
    }
    Ok(out)
}

/// Deletes the remote branches `remote` no longer has, moves none, and returns them (`origin/gone`): what
/// `git remote prune --dry-run` names, but for the tags, notes and branches of this repository its settings
/// write too, and the branches of another remote, which a mirror (`refs/*`) has it name. One git process,
/// that asks the remote; a second only with something to delete. `asks`: git may ask for a password.
fn forget_stale_branches(
    root: &str,
    before: &[&str],
    remote: &RemoteFetch,
    asks: bool,
) -> AppResult<Vec<String>> {
    if !remote
        .specs
        .iter()
        .any(|spec| into_remote_branches(spec).is_some())
    {
        return Ok(Vec::new());
    }
    let look = [before, &["remote", "prune", "--dry-run", &remote.name]].concat();
    let said = match asks {
        true => git_exec(root, &look)?,
        false => crate::git::exec::git_exec_without_prompts(root, &look)?,
    };
    // ` * [would prune] origin/gone`: one elsewhere has its name in full, `refs/tags/v1`.
    let gone: Vec<String> = said
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix("* [would prune] "))
        .filter(|name| !name.starts_with("refs/") && !name.contains('\u{FFFD}'))
        .filter(|name| remote.writes_branch(name))
        .map(str::to_string)
        .collect();
    if !gone.is_empty() {
        let deletions: String = (gone.iter())
            .map(|name| format!("delete {REMOTE_BRANCHES}{name}\n"))
            .collect();
        let delete = [before, &["update-ref", "--no-deref", "--stdin"]].concat();
        git_exec_stdin(root, &delete, &deletions)?;
    }
    Ok(gone)
}

#[cfg(test)]
mod tests {
    #![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

    use super::*;

    fn remote(name: &str, specs: &[&str], prunes: bool, prunes_tags: bool) -> RemoteFetch {
        RemoteFetch {
            name: name.into(),
            specs: specs.iter().map(|spec| spec.to_string()).collect(),
            prunes,
            prunes_tags,
        }
    }

    const BRANCHES: &str = "+refs/heads/*:refs/remotes/origin/*";
    const TAGS: &str = "+refs/tags/*:refs/tags/*";

    fn said(pruning: Pruning) -> String {
        pruning.given_to(&["fetch"]).join(" ")
    }

    #[test]
    fn sync_fetch__asks_to_prune_only_the_remote_branches() {
        let asked = |remotes: &[RemoteFetch]| said(Pruning::decided(remotes, true, false));
        assert_eq!(asked(&[]), "fetch --prune");
        assert_eq!(
            asked(&[remote("origin", &[BRANCHES], false, false)]),
            "fetch --prune"
        );
        assert_eq!(
            asked(&[remote("origin", &[BRANCHES], false, true)]),
            "-c remote.origin.pruneTags=false fetch --prune"
        );
        assert_eq!(
            asked(&[remote("origin", &[BRANCHES, TAGS], false, false)]),
            "fetch"
        );
        assert_eq!(
            asked(&[
                remote("origin", &[BRANCHES], false, false),
                remote("notes", &[BRANCHES, TAGS], false, false)
            ]),
            "-c remote.origin.prune=true fetch"
        );
        // git's own settings prune: nothing is taken from what they say.
        assert_eq!(
            asked(&[remote("origin", &[BRANCHES], true, true)]),
            "fetch --prune"
        );
    }

    /// A name that is not UTF-8 is not the one git has: what it fetches is not known.
    #[test]
    fn sync_background_fetch__a_remote_whose_name_is_not_utf8_prunes_nothing() {
        let odd = |prunes| [remote("or\u{FFFD}gin", &[], prunes, false)];
        assert_eq!(said(Pruning::decided(&odd(false), true, true)), "fetch");
        assert_eq!(
            said(Pruning::decided(&odd(true), true, true)),
            "fetch --no-prune"
        );
    }

    /// The remotes asked first which branches are gone: none that the fetch prunes itself.
    #[test]
    fn sync_fetch__asks_first_only_of_a_remote_it_does_not_prune() {
        let first = |remotes: &[RemoteFetch], auto, unasked| {
            let first = Pruning::decided(remotes, auto, unasked).first;
            let names: Vec<_> = first.into_iter().map(|remote| remote.name).collect();
            names.join(" ")
        };
        let plain = remote("origin", &[BRANCHES], false, false);
        let tags_too = remote(
            "tags",
            &["+refs/heads/*:refs/remotes/tags/*", TAGS],
            false,
            false,
        );
        let by_settings = RemoteFetch {
            prunes: true,
            ..tags_too.clone()
        };
        for unasked in [false, true] {
            assert_eq!(first(std::slice::from_ref(&plain), true, unasked), "");
            let two = [plain.clone(), tags_too.clone()];
            assert_eq!(first(&two, true, unasked), "tags");
            assert_eq!(first(&two, false, unasked), "", "Auto-Prune is off");
        }
        let by_settings = std::slice::from_ref(&by_settings);
        assert_eq!(first(by_settings, true, false), "", "git prunes it");
        assert_eq!(first(by_settings, true, true), "tags");
        assert_eq!(
            first(by_settings, false, true),
            "tags",
            "as the settings say"
        );
        // A name `-c` cannot carry, beside one the fetch is not to prune.
        let equals = remote("a=b", &["+refs/heads/*:refs/remotes/a=b/*"], false, false);
        assert_eq!(first(&[equals, tags_too], true, false), "a=b tags");
        // No remote branch of its own, or a name that is not whole or reads as an option.
        for odd in [
            remote("mirror", &["+refs/*:refs/*"], false, false),
            remote("a\u{FFFD}", &[BRANCHES, TAGS], false, false),
            remote("-x", &[BRANCHES, TAGS], false, false),
        ] {
            assert_eq!(first(&[odd], true, false), "");
        }
    }

    /// git reads a section and its first setting on one line too.
    #[test]
    fn sync_fetch__a_submodules_settings_on_one_line_are_read() {
        let file = std::env::temp_dir().join(format!("ctrlgit_one_line_{}", std::process::id()));
        for (line, keeps) in [
            ("[remote \"a\"] fetch = +refs/tags/*:refs/tags/*", false),
            ("[fetch] pruneTags = true", false),
            (
                "[remote \"a]b\"]\n\tfetch = +refs/heads/*:refs/remotes/a/*",
                true,
            ),
            (
                "[remote \"a\"] fetch = +refs/heads/*:refs/remotes/a/*",
                true,
            ),
        ] {
            std::fs::write(&file, format!("{line}\n")).unwrap();
            assert_eq!(prunes_only_remote_branches(&file), keeps, "{line}");
        }
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn sync_background_fetch__takes_nothing_only_here_whatever_the_settings_say() {
        let unasked = |remotes: &[RemoteFetch], auto| said(Pruning::decided(remotes, auto, true));
        assert_eq!(
            unasked(&[remote("origin", &[BRANCHES], true, true)], true),
            "-c remote.origin.pruneTags=false fetch --prune"
        );
        assert_eq!(
            unasked(&[remote("origin", &[BRANCHES, TAGS], true, false)], true),
            "-c remote.origin.prune=false fetch"
        );
        assert_eq!(
            unasked(&[remote("origin", &[BRANCHES], true, true)], false),
            "-c remote.origin.pruneTags=false fetch"
        );
        assert_eq!(
            unasked(&[remote("origin", &[BRANCHES], false, false)], false),
            "fetch"
        );
        // A name `-c` cannot carry.
        assert_eq!(
            unasked(&[remote("a=b", &[BRANCHES, TAGS], true, false)], true),
            "fetch --no-prune"
        );
    }

    #[test]
    fn a_refspec_that_writes_nothing_or_remote_branches() {
        for spec in [
            BRANCHES,
            "refs/heads/main",
            "^refs/heads/wip/*",
            "+refs/heads/x:",
        ] {
            assert!(writes_remote_branches(spec), "{spec}");
        }
        for spec in [
            TAGS,
            "+refs/*:refs/*",
            "main:topic",
            "tag v1",
            "+refs/notes/*:refs/notes/*",
        ] {
            assert!(!writes_remote_branches(spec), "{spec}");
        }
    }
}
