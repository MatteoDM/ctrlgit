//! The three-way merge of `config.json` when it is saved (`settings.save`, decision Q4 of the
//! 0.34 plan): several CtrlGit instances share the file, and each writes only what it changed.
//!
//! The three sides are the settings as this instance last read or wrote them (the base), the
//! file as it is now (theirs, written by another instance since) and this instance's settings
//! (mine), each as the JSON object CtrlGit writes. For every setting:
//!
//! - one side changed it: that side's value;
//! - both changed it in different ways: mine, the instance saving, whose change is the latest;
//!   but one that removed it and one that changed it keep the change, so nothing is lost;
//! - the keys of the window ([`WINDOW_KEYS`]: the open tabs, the layout) are always mine: the
//!   window saved last, usually the one closed last, decides how CtrlGit opens again.
//!
//! The lists and the per-repository maps of [`merged_key`] are merged item by item, so two
//! instances that open, trust or hide different things keep both.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value};

/// The settings that describe the window rather than the user's preferences: always those of
/// the instance that saves (decision of 18/12/2026, phase 3).
pub(crate) const WINDOW_KEYS: &[&str] = &[
    "ctrlgit.openRepoTabs",
    "ctrlgit.lastOpenedRepo",
    "ctrlgit.sidebarWidth",
    "ctrlgit.inspectorWidth",
    "ctrlgit.inspector.commitMessageHeight",
    "ctrlgit.graph.graphWidth",
    "ctrlgit.graph.refsWidth",
    "ctrlgit.graph.authorWidth",
    "ctrlgit.graph.dateWidth",
    "ctrlgit.graph.shaWidth",
    "ctrlgit.showSidebar",
    "ctrlgit.showInspector",
    "ctrlgit.sidebar.openSections",
    "ctrlgit.conflicts.panesShare",
];

/// Lists merged item by item, each item compared as a whole.
const LISTS: &[&str] = &[
    "ctrlgit.recentRepos",
    "ctrlgit.security.trustedRepositories",
    "ctrlgit.repo.speedupNoteDismissed",
    "ctrlgit.graph.firstParent",
    "ctrlgit.worktrees.linkFolders",
    "ctrlgit.worktrees.copyFiles",
    "ctrlgit.forge.autolinks",
];

/// Whose the window's keys are in [`merge`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum WindowKeys {
    /// A save: the instance saving decides how the window opens again.
    Mine,
    /// *Retry* of a file that could not be read: merged as any other key, so the tabs and the
    /// layout in the file stay unless this instance changed them meanwhile.
    Merged,
}

/// `base`, `theirs` and `mine` merged as the module says. `ctrlgit.configVersion` is the larger
/// of theirs and mine, `ctrlgit.appVersion` mine (the version that writes).
pub(crate) fn merge(
    base: &Map<String, Value>,
    theirs: &Map<String, Value>,
    mine: &Map<String, Value>,
    window: WindowKeys,
) -> Map<String, Value> {
    let mut keys: Vec<&String> = mine
        .keys()
        .chain(theirs.keys())
        .chain(base.keys())
        .collect();
    keys.sort();
    keys.dedup();
    let mut merged = Map::new();
    for key in keys {
        let (b, t, m) = (base.get(key), theirs.get(key), mine.get(key));
        let value = match key.as_str() {
            "ctrlgit.appVersion" => m.or(t).cloned(),
            "ctrlgit.configVersion" => {
                let version = |v: Option<&Value>| v.and_then(Value::as_u64).unwrap_or(0);
                Some(Value::from(version(t).max(version(m))))
            }
            key if window == WindowKeys::Mine && WINDOW_KEYS.contains(&key) => m.cloned(),
            // Changed on one side only (most keys at most saves): that side's, as a whole.
            _ if t == b => m.cloned(),
            _ if m == b => t.cloned(),
            key => merged_key(key, b, t, m),
        };
        if let Some(value) = value {
            merged.insert(key.clone(), value);
        }
    }
    merged
}

/// One setting merged; `None` when it is left out of the file.
fn merged_key(key: &str, b: Option<&Value>, t: Option<&Value>, m: Option<&Value>) -> Option<Value> {
    let a_list = LISTS.contains(&key) || key == "ctrlgit.repoGroups";
    if a_list && (m == b || t == b || !arrays(b, t, m)) {
        // Only one side changed it: that side's list as it is, its order too (the most
        // recent repository first). Not a list on a side (a newer version's shape): one value.
        return one(b, t, m);
    }
    if LISTS.contains(&key) {
        return Some(Value::Array(list(b, t, m, &|item| item.clone())));
    }
    match key {
        // A group is known by its name, as the app compares names (trimmed, case aside); its
        // repositories are merged one by one, and a repository found in two groups stays in
        // the one of the instance saving.
        "ctrlgit.repoGroups" => Some(repo_groups(b, t, m)),
        // What each repository hides, its AI instructions: per repository, and what a
        // repository hides item by item.
        "ctrlgit.graph.hiddenRefs" => object(b, t, m, &|_, b, t, m| hidden_refs(b, t, m)),
        "ctrlgit.ai.repositoryInstructions" => object(b, t, m, &|_, b, t, m| nested(b, t, m)),
        // The accounts field by field; the servers by their host.
        "ctrlgit.integrations" => object(b, t, m, &|field, b, t, m| match field {
            "custom_hosts" if arrays(b, t, m) && t != b && m != b => {
                Some(Value::Array(keyed_list(b, t, m, "host")))
            }
            _ => nested(b, t, m),
        }),
        // The assistant's settings one by one.
        "ctrlgit.ai" => object(b, t, m, &|_, b, t, m| one(b, t, m)),
        // Anything else, a custom theme too (a theme is one whole), as one value.
        _ => one(b, t, m),
    }
}

/// One value: the side that changed it; when both did, mine, unless mine removed it.
fn one(b: Option<&Value>, t: Option<&Value>, m: Option<&Value>) -> Option<Value> {
    if m == b {
        t.cloned()
    } else if t == b || m.is_some() {
        m.cloned()
    } else {
        // Removed here, changed there: the change stays.
        t.cloned()
    }
}

/// Whether each side is a list or missing: what [`list`] merges.
fn arrays(b: Option<&Value>, t: Option<&Value>, m: Option<&Value>) -> bool {
    [b, t, m].iter().all(|v| v.is_none_or(Value::is_array))
}

/// What one repository hides, both sides having changed it: its branches item by item, and
/// each switch with its list as one (`all_tags` with `tags`, `all_stashes` with `stashes`):
/// the list names what is hidden without the switch and what is shown again with it, so it is
/// taken from the side that flipped the switch, and merged item by item only when both mean
/// the same by it. `None` when nothing is hidden.
fn hidden_refs(b: Option<&Value>, t: Option<&Value>, m: Option<&Value>) -> Option<Value> {
    let objects = [b, t, m].iter().all(|v| v.is_none_or(Value::is_object));
    if t == b || m == b || t == m || !objects {
        return one(b, t, m);
    }
    let get = |v: Option<&Value>, field: &str| v.and_then(|v| v.get(field)).cloned();
    let lists = |b: Option<Value>, t: Option<Value>, m: Option<Value>| {
        if arrays(b.as_ref(), t.as_ref(), m.as_ref()) {
            let merged = list(b.as_ref(), t.as_ref(), m.as_ref(), &|item| item.clone());
            (!merged.is_empty()).then_some(Value::Array(merged))
        } else {
            one(b.as_ref(), t.as_ref(), m.as_ref())
        }
    };
    let mut merged = Map::new();
    let mut put = |field: &str, value: Option<Value>| {
        if let Some(value) = value {
            merged.insert(field.to_string(), value);
        }
    };
    put(
        "branches",
        lists(get(b, "branches"), get(t, "branches"), get(m, "branches")),
    );
    for (switch, items) in [("all_tags", "tags"), ("all_stashes", "stashes")] {
        let on = |v: Option<&Value>| v.and_then(|v| v.get(switch)) == Some(&Value::Bool(true));
        let (bo, to, mo) = (on(b), on(t), on(m));
        if to == mo {
            // The list means the same on both sides; from the base only if it meant it too.
            let base = (bo == to).then(|| get(b, items)).flatten();
            put(items, lists(base, get(t, items), get(m, items)));
            put(switch, to.then_some(Value::Bool(true)));
        } else {
            let flipped = if to != bo { t } else { m };
            put(items, get(flipped, items));
            put(switch, get(flipped, switch));
        }
    }
    let known = ["branches", "tags", "stashes", "all_tags", "all_stashes"];
    let mut rest: Vec<&String> = [b, t, m]
        .iter()
        .filter_map(|v| v.and_then(Value::as_object))
        .flat_map(|map| map.keys())
        .filter(|key| !known.contains(&key.as_str()))
        .collect();
    rest.sort();
    rest.dedup();
    for key in rest {
        let value = one(
            b.and_then(|v| v.get(key)),
            t.and_then(|v| v.get(key)),
            m.and_then(|v| v.get(key)),
        );
        if let Some(value) = value {
            merged.insert(key.clone(), value);
        }
    }
    (!merged.is_empty()).then_some(Value::Object(merged))
}

/// [`one`], but an object both sides changed is merged field by field, and the lists in it
/// item by item (what a repository hides: its branches, tags and stashes). An object or a list
/// missing on a side is an empty one there: CtrlGit leaves empty ones out of the file, so a
/// repository whose last hidden branch was shown again has no entry at all.
fn nested(b: Option<&Value>, t: Option<&Value>, m: Option<&Value>) -> Option<Value> {
    let shaped = |is: fn(&Value) -> bool| {
        [b, t, m].iter().all(|v| v.is_none_or(is)) && (t.is_some() || m.is_some())
    };
    if t == b || m == b || t == m || !shaped(Value::is_object) {
        return one(b, t, m);
    }
    object(b, t, m, &|_, b, t, m| {
        if arrays(b, t, m) && t != b && m != b && t != m {
            let merged = list(b, t, m, &|item| item.clone());
            (!merged.is_empty()).then_some(Value::Array(merged))
        } else {
            one(b, t, m)
        }
    })
}

/// Objects merged field by field with `field`; one removed on a side is merged as an empty one
/// there. `None` when the result is empty: CtrlGit does not write empty maps.
fn object(
    b: Option<&Value>,
    t: Option<&Value>,
    m: Option<&Value>,
    field: &dyn Fn(&str, Option<&Value>, Option<&Value>, Option<&Value>) -> Option<Value>,
) -> Option<Value> {
    let as_map = |v: Option<&Value>| match v {
        Some(Value::Object(map)) => Some(map.clone()),
        _ => None,
    };
    let (Some(bm), Some(tm), Some(mm)) = (
        as_map(b).or_else(|| b.is_none().then(Map::new)),
        as_map(t).or_else(|| t.is_none().then(Map::new)),
        as_map(m).or_else(|| m.is_none().then(Map::new)),
    ) else {
        // Not objects (a newer version's shape): one value.
        return one(b, t, m);
    };
    let mut keys: Vec<&String> = mm.keys().chain(tm.keys()).chain(bm.keys()).collect();
    keys.sort();
    keys.dedup();
    let mut merged = Map::new();
    for key in keys {
        if let Some(value) = field(key, bm.get(key), tm.get(key), mm.get(key)) {
            merged.insert(key.clone(), value);
        }
    }
    if merged.is_empty() {
        return None;
    }
    Some(Value::Object(merged))
}

fn items(v: Option<&Value>) -> Vec<Value> {
    match v {
        Some(Value::Array(items)) => items.clone(),
        _ => Vec::new(),
    }
}

/// A list merged item by item, items known by `id`: mine in its order, without what theirs
/// removed, with what theirs added where theirs has it. Two items of one id both sides changed
/// are merged with [`nested`]. Linear in the lists' length: it runs at every save, on the
/// window's thread, with hundreds of repositories.
fn list(
    b: Option<&Value>,
    t: Option<&Value>,
    m: Option<&Value>,
    id: &dyn Fn(&Value) -> Value,
) -> Vec<Value> {
    let (base, theirs, mine) = (items(b), items(t), items(m));
    // `Value` has no hash: an item's id is known by its JSON text.
    let key_of = |item: &Value| id(item).to_string();
    let by_id = |list: &[Value]| -> HashMap<String, usize> {
        let mut at = HashMap::with_capacity(list.len());
        for (i, item) in list.iter().enumerate() {
            at.entry(key_of(item)).or_insert(i);
        }
        at
    };
    let (base_at, theirs_at) = (by_id(&base), by_id(&theirs));
    let mut merged: Vec<Value> = Vec::with_capacity(mine.len() + theirs.len());
    let mut seen: HashSet<String> = HashSet::with_capacity(mine.len() + theirs.len());
    for item in &mine {
        let key = key_of(item);
        if seen.contains(&key) {
            continue;
        }
        let bi = base_at.get(&key).map(|&i| &base[i]);
        let ti = theirs_at.get(&key).map(|&i| &theirs[i]);
        let kept = match (bi, ti) {
            // Removed there; still kept when changed here.
            (Some(bi), None) => (bi != item).then(|| item.clone()),
            (bi, Some(ti)) => nested(bi, Some(ti), Some(item)),
            (None, None) => Some(item.clone()),
        };
        if let Some(kept) = kept {
            merged.push(kept);
            seen.insert(key);
        }
    }
    let kept_here = seen.clone();
    let merged_keys = |key: &String| kept_here.contains(key);
    // What theirs added goes where theirs has it: after the closest item before it that mine
    // kept, in theirs' order (several added in a row stay in a row).
    let mut after: HashMap<Option<String>, Vec<Value>> = HashMap::new();
    let mut anchor: Option<String> = None;
    for item in &theirs {
        let key = key_of(item);
        if seen.contains(&key) {
            if merged_keys(&key) {
                anchor = Some(key);
            }
            continue;
        }
        let bi = base_at.get(&key).map(|&i| &base[i]);
        // Added there, or removed here though changed there.
        if bi != Some(item) {
            after.entry(anchor.clone()).or_default().push(item.clone());
            seen.insert(key);
        }
    }
    if after.is_empty() {
        return merged;
    }
    let mut out = Vec::with_capacity(merged.len() + after.values().map(Vec::len).sum::<usize>());
    out.extend(after.remove(&None).unwrap_or_default());
    for item in merged {
        let key = Some(key_of(&item));
        out.push(item);
        if let Some(items) = after.remove(&key) {
            out.extend(items);
        }
    }
    out
}

/// [`list`] of objects known by their `field`.
fn keyed_list(b: Option<&Value>, t: Option<&Value>, m: Option<&Value>, field: &str) -> Vec<Value> {
    list(b, t, m, &|item| {
        item.get(field).cloned().unwrap_or(Value::Null)
    })
}

/// The repository groups: [`list`] by name (trimmed, case aside, as the app tells groups
/// apart), each group's repositories item by item; a repository then in two groups stays in
/// mine's, or in the first.
fn repo_groups(b: Option<&Value>, t: Option<&Value>, m: Option<&Value>) -> Value {
    let name = |group: &Value| match group.get("name") {
        Some(Value::String(name)) => Value::String(name.trim().to_lowercase()),
        other => other.cloned().unwrap_or(Value::Null),
    };
    let mut groups = list(b, t, m, &name);
    let repos_of = |group: &Value| -> Vec<String> {
        match group.get("repos") {
            Some(Value::Array(repos)) => repos.iter().map(Value::to_string).collect(),
            _ => Vec::new(),
        }
    };
    // Where each repository is, in mine's groups and in the merge.
    let mut mine_of: HashMap<String, Value> = HashMap::new();
    for group in items(m) {
        for repo in repos_of(&group) {
            mine_of.entry(repo).or_insert_with(|| name(&group));
        }
    }
    let mut homes: HashMap<String, Vec<Value>> = HashMap::new();
    for group in &groups {
        for repo in repos_of(group) {
            homes.entry(repo).or_default().push(name(group));
        }
    }
    let keep: HashMap<String, Value> = homes
        .into_iter()
        .filter(|(_, homes)| homes.len() > 1)
        .map(|(repo, homes)| {
            let kept = mine_of
                .get(&repo)
                .filter(|name| homes.contains(name))
                .cloned()
                .unwrap_or_else(|| homes[0].clone());
            (repo, kept)
        })
        .collect();
    if !keep.is_empty() {
        for group in &mut groups {
            let here = name(group);
            if let Some(Value::Array(repos)) = group.get_mut("repos") {
                repos.retain(|repo| keep.get(&repo.to_string()).is_none_or(|kept| *kept == here));
            }
        }
    }
    Value::Array(groups)
}

#[cfg(test)]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
mod tests {
    use super::*;
    use serde_json::json;

    fn map(v: Value) -> Map<String, Value> {
        match v {
            Value::Object(map) => map,
            _ => panic!("an object"),
        }
    }

    #[test]
    fn settings_save__a_setting_changed_on_one_side_keeps_that_sides_value() {
        let base = map(json!({"ctrlgit.ui.theme": "dark", "ctrlgit.diff.style": "unified"}));
        let theirs = map(json!({"ctrlgit.ui.theme": "light", "ctrlgit.diff.style": "unified"}));
        let mine = map(json!({"ctrlgit.ui.theme": "dark", "ctrlgit.diff.style": "side-by-side"}));
        let merged = merge(&base, &theirs, &mine, WindowKeys::Mine);
        assert_eq!(merged["ctrlgit.ui.theme"], "light");
        assert_eq!(merged["ctrlgit.diff.style"], "side-by-side");
    }

    #[test]
    fn settings_save__lists_keep_what_each_side_added_and_drop_what_each_removed() {
        let base = map(json!({"ctrlgit.recentRepos": ["/a", "/b", "/c"]}));
        let theirs = map(json!({"ctrlgit.recentRepos": ["/t", "/a", "/c"]}));
        let mine = map(json!({"ctrlgit.recentRepos": ["/m", "/a", "/b"]}));
        let merged = merge(&base, &theirs, &mine, WindowKeys::Mine);
        assert_eq!(merged["ctrlgit.recentRepos"], json!(["/t", "/m", "/a"]));
    }

    #[test]
    fn settings_save__the_window_keys_are_those_of_the_instance_saving() {
        let base = map(json!({"ctrlgit.openRepoTabs": ["/a"], "ctrlgit.sidebarWidth": 250.0}));
        let theirs = map(json!({"ctrlgit.openRepoTabs": ["/b"], "ctrlgit.sidebarWidth": 300.0}));
        let mine = base.clone();
        let merged = merge(&base, &theirs, &mine, WindowKeys::Mine);
        assert_eq!(merged["ctrlgit.openRepoTabs"], json!(["/a"]));
        assert_eq!(merged["ctrlgit.sidebarWidth"], json!(250.0));
    }

    #[test]
    fn settings_save__one_thing_changed_both_ways_keeps_the_savers_and_a_change_beats_a_removal() {
        let base = map(json!({"ctrlgit.ai.repositoryInstructions": {"/r": "x", "/s": "y"}}));
        let theirs =
            map(json!({"ctrlgit.ai.repositoryInstructions": {"/r": "theirs", "/s": "y2"}}));
        let mine = map(json!({"ctrlgit.ai.repositoryInstructions": {"/r": "mine"}}));
        let merged = merge(&base, &theirs, &mine, WindowKeys::Mine);
        assert_eq!(
            merged["ctrlgit.ai.repositoryInstructions"],
            json!({"/r": "mine", "/s": "y2"})
        );
    }

    #[test]
    fn settings_save__what_a_repository_hides_is_merged_item_by_item() {
        let base = map(json!({"ctrlgit.graph.hiddenRefs": {"/r": {"branches": ["a"]}}}));
        let theirs = map(json!({"ctrlgit.graph.hiddenRefs": {"/r": {"branches": ["a", "t"]}}}));
        let mine = map(json!({"ctrlgit.graph.hiddenRefs": {
            "/r": {"branches": ["a"], "tags": ["v1"]}, "/q": {"all_tags": true}
        }}));
        let merged = merge(&base, &theirs, &mine, WindowKeys::Mine);
        assert_eq!(
            merged["ctrlgit.graph.hiddenRefs"],
            json!({"/q": {"all_tags": true}, "/r": {"branches": ["a", "t"], "tags": ["v1"]}})
        );
    }

    #[test]
    fn settings_save__a_repository_moved_to_two_groups_stays_in_the_savers() {
        let base = map(json!({"ctrlgit.repoGroups": [
            {"name": "A", "repos": ["/r"]}, {"name": "B", "repos": []}, {"name": "C", "repos": []}
        ]}));
        let theirs = map(json!({"ctrlgit.repoGroups": [
            {"name": "A", "repos": []}, {"name": "B", "repos": ["/r", "/t"]}, {"name": "C", "repos": []}
        ]}));
        let mine = map(json!({"ctrlgit.repoGroups": [
            {"name": "A", "repos": []}, {"name": "B", "repos": []}, {"name": "C", "repos": ["/r"]},
            {"name": "D", "repos": ["/m"]}
        ]}));
        let merged = merge(&base, &theirs, &mine, WindowKeys::Mine);
        assert_eq!(
            merged["ctrlgit.repoGroups"],
            json!([
                {"name": "A", "repos": []}, {"name": "B", "repos": ["/t"]},
                {"name": "C", "repos": ["/r"]}, {"name": "D", "repos": ["/m"]}
            ])
        );
    }

    #[test]
    fn settings_save__a_custom_theme_is_one_whole() {
        let base = map(json!({"ctrlgit.ui.customTheme": {"bg": "#000", "fg": "#fff"}}));
        let theirs = map(json!({"ctrlgit.ui.customTheme": {"bg": "#111", "fg": "#fff"}}));
        let mine = map(json!({"ctrlgit.ui.customTheme": {"bg": "#000", "fg": "#eee"}}));
        let merged = merge(&base, &theirs, &mine, WindowKeys::Mine);
        assert_eq!(
            merged["ctrlgit.ui.customTheme"],
            json!({"bg": "#000", "fg": "#eee"})
        );
    }

    #[test]
    fn settings_save__servers_are_known_by_their_host() {
        let base =
            map(json!({"ctrlgit.integrations": {"custom_hosts": [], "pr_sidebar_limit": 30}}));
        let theirs = map(json!({"ctrlgit.integrations": {
            "custom_hosts": [{"host": "git.a", "username": "t"}], "pr_sidebar_limit": 30
        }}));
        let mine = map(json!({"ctrlgit.integrations": {
            "custom_hosts": [{"host": "git.b", "username": "m"}], "pr_sidebar_limit": 50
        }}));
        let merged = merge(&base, &theirs, &mine, WindowKeys::Mine);
        assert_eq!(
            merged["ctrlgit.integrations"],
            json!({
                "custom_hosts": [{"host": "git.a", "username": "t"}, {"host": "git.b", "username": "m"}],
                "pr_sidebar_limit": 50
            })
        );
    }

    #[test]
    fn settings_save__the_version_written_is_the_larger_and_the_app_version_the_savers() {
        let base = map(json!({"ctrlgit.configVersion": 4, "ctrlgit.appVersion": "0.33.0"}));
        let theirs = map(json!({"ctrlgit.configVersion": 9, "ctrlgit.appVersion": "0.40.0"}));
        let mine = map(json!({"ctrlgit.configVersion": 4, "ctrlgit.appVersion": "0.34.0"}));
        let merged = merge(&base, &theirs, &mine, WindowKeys::Mine);
        assert_eq!(merged["ctrlgit.configVersion"], 9);
        assert_eq!(merged["ctrlgit.appVersion"], "0.34.0");
    }

    #[test]
    fn settings_save__a_list_only_the_other_side_changed_keeps_its_order() {
        let base = map(json!({"ctrlgit.recentRepos": ["/a", "/b", "/x"]}));
        let theirs = map(json!({"ctrlgit.recentRepos": ["/x", "/a", "/b"]}));
        let mine = base.clone();
        let merged = merge(&base, &theirs, &mine, WindowKeys::Mine);
        assert_eq!(merged["ctrlgit.recentRepos"], json!(["/x", "/a", "/b"]));
        // Changed here only: mine as it is.
        let merged = merge(&base, &base, &theirs, WindowKeys::Mine);
        assert_eq!(merged["ctrlgit.recentRepos"], json!(["/x", "/a", "/b"]));
    }

    #[test]
    fn settings_save__what_a_repository_no_longer_hides_is_merged_item_by_item() {
        let base = map(json!({"ctrlgit.graph.hiddenRefs": {"/r": {"branches": ["a"]}}}));
        // Here `a` shown again (the entry gone), there `t` hidden.
        let theirs = map(json!({"ctrlgit.graph.hiddenRefs": {"/r": {"branches": ["a", "t"]}}}));
        let mine = map(json!({}));
        let merged = merge(&base, &theirs, &mine, WindowKeys::Mine);
        assert_eq!(
            merged["ctrlgit.graph.hiddenRefs"],
            json!({"/r": {"branches": ["t"]}})
        );
        // The other way round.
        let merged = merge(&base, &mine, &theirs, WindowKeys::Mine);
        assert_eq!(
            merged["ctrlgit.graph.hiddenRefs"],
            json!({"/r": {"branches": ["t"]}})
        );
        // Both shown again: left out.
        let merged = merge(&base, &mine, &mine, WindowKeys::Mine);
        assert!(
            !merged.contains_key("ctrlgit.graph.hiddenRefs"),
            "{merged:?}"
        );
    }

    #[test]
    fn settings_save__items_added_in_a_row_stay_in_a_row() {
        let base = map(json!({"ctrlgit.recentRepos": ["/a", "/b"]}));
        let theirs = map(json!({"ctrlgit.recentRepos": ["/a", "/x", "/y", "/b"]}));
        let mine = map(json!({"ctrlgit.recentRepos": ["/m", "/a", "/b"]}));
        let merged = merge(&base, &theirs, &mine, WindowKeys::Mine);
        assert_eq!(
            merged["ctrlgit.recentRepos"],
            json!(["/m", "/a", "/x", "/y", "/b"])
        );
    }

    #[test]
    fn settings_save__groups_named_alike_are_one() {
        let base = map(json!({"ctrlgit.repoGroups": []}));
        let theirs = map(json!({"ctrlgit.repoGroups": [{"name": "work", "repos": ["/t"]}]}));
        let mine = map(json!({"ctrlgit.repoGroups": [{"name": "Work ", "repos": ["/m"]}]}));
        let merged = merge(&base, &theirs, &mine, WindowKeys::Mine);
        assert_eq!(
            merged["ctrlgit.repoGroups"],
            json!([{"name": "Work ", "repos": ["/t", "/m"]}])
        );
    }

    #[test]
    fn settings_read__a_retry_keeps_the_files_window_unless_changed_meanwhile() {
        let base = map(
            json!({"ctrlgit.openRepoTabs": [], "ctrlgit.sidebarWidth": 260.0, "ctrlgit.showInspector": true}),
        );
        let theirs = map(
            json!({"ctrlgit.openRepoTabs": ["/r"], "ctrlgit.sidebarWidth": 400.0, "ctrlgit.showInspector": true}),
        );
        let mine = map(
            json!({"ctrlgit.openRepoTabs": [], "ctrlgit.sidebarWidth": 260.0, "ctrlgit.showInspector": false}),
        );
        let merged = merge(&base, &theirs, &mine, WindowKeys::Merged);
        assert_eq!(merged["ctrlgit.openRepoTabs"], json!(["/r"]));
        assert_eq!(merged["ctrlgit.sidebarWidth"], json!(400.0));
        assert_eq!(merged["ctrlgit.showInspector"], json!(false));
    }

    #[test]
    fn settings_save__a_hidden_tags_switch_keeps_its_list() {
        let hidden = |entry: Value| map(json!({"ctrlgit.graph.hiddenRefs": {"/r": entry}}));
        // There every tag shown again (the entry gone), here `x` shown again among hidden
        // tags: theirs flipped the switch, so nothing is hidden.
        let base = hidden(json!({"all_tags": true}));
        let theirs = map(json!({}));
        let mine = hidden(json!({"all_tags": true, "tags": ["x"]}));
        let merged = merge(&base, &theirs, &mine, WindowKeys::Mine);
        assert!(
            !merged.contains_key("ctrlgit.graph.hiddenRefs"),
            "{merged:?}"
        );
        // There every tag hidden, here `y` hidden too: the switch with its empty list.
        let base = hidden(json!({"tags": ["x"]}));
        let theirs = hidden(json!({"all_tags": true}));
        let mine = hidden(json!({"tags": ["x", "y"]}));
        let merged = merge(&base, &theirs, &mine, WindowKeys::Mine);
        assert_eq!(
            merged["ctrlgit.graph.hiddenRefs"],
            json!({"/r": {"all_tags": true}})
        );
        // Both meaning the same: item by item, a list emptied on both left out.
        let base = hidden(json!({"branches": ["a", "b"], "stashes": ["s"]}));
        let theirs = hidden(json!({"branches": ["b"], "stashes": ["s", "t"]}));
        let mine = hidden(json!({"branches": ["a"], "stashes": ["s"]}));
        let merged = merge(&base, &theirs, &mine, WindowKeys::Mine);
        assert_eq!(
            merged["ctrlgit.graph.hiddenRefs"],
            json!({"/r": {"stashes": ["s", "t"]}})
        );
        let theirs = hidden(json!({"branches": ["b"]}));
        let mine = hidden(json!({"branches": ["a"]}));
        let base = hidden(json!({"branches": ["a", "b"]}));
        let merged = merge(&base, &theirs, &mine, WindowKeys::Mine);
        assert!(
            !merged.contains_key("ctrlgit.graph.hiddenRefs"),
            "{merged:?}"
        );
    }

    #[test]
    fn settings_save__a_newer_versions_list_of_another_shape_is_one_value() {
        let base = map(json!({"ctrlgit.recentRepos": []}));
        let theirs = map(json!({"ctrlgit.recentRepos": {"items": ["/n"]}}));
        let mine = map(json!({"ctrlgit.recentRepos": ["/x"]}));
        let merged = merge(&base, &theirs, &mine, WindowKeys::Mine);
        assert_eq!(
            merged["ctrlgit.recentRepos"],
            json!(["/x"]),
            "both changed: mine"
        );
        let merged = merge(&base, &theirs, &base, WindowKeys::Mine);
        assert_eq!(merged["ctrlgit.recentRepos"], json!({"items": ["/n"]}));
    }
}
