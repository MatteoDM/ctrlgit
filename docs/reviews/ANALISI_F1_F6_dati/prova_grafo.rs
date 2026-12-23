// The proof of docs/reviews/ANALISI_F1_F6.md, section 3.6: appended to `app/e2e_tests/bench.rs` of a throwaway copy, run with
// `GRAPH_REPOS=<a folder of histories made by storie.py>`. Not built by the workspace; to be adapted to the suite.

/// PROTOTYPE, the same in the two trees: the graph drawn after random actions on random histories is the one read again
/// with git and laid out from nothing, and its lines join every commit to its parents.
#[test]
#[ignore = "needs GRAPH_REPOS"]
fn the_graph_drawn_is_the_one_made_from_nothing() {
    use crate::graph::full_layout::{FullLayout, has_wip};
    use crate::graph::lanes::GraphRowLayout;
    isolate_bench_config();
    ctrlgit_core::repo::set_history_lookahead(15);
    type RowOf = ctrlgit_core::types::Row;
    let steps: usize = std::env::var("GRAPH_STEPS").ok().and_then(|v| v.parse().ok()).unwrap_or(40);
    // Follows the lines drawn: independent of the code that lays them out.
    let lines_wrong = |repo: &ctrlgit_core::types::RepoState, layouts: &[GraphRowLayout]| -> Option<String> {
        if crate::graph::full_layout::search_results(repo) { return None; }
        let wip = usize::from(has_wip(repo));
        if layouts.len() != repo.rows.len() + wip { return Some(format!("{} layouts for {} rows", layouts.len(), repo.rows.len())); }
        let at: HashMap<&str, usize> = repo.rows.iter().enumerate().map(|(i, r)| (r.hash.as_str(), i)).collect();
        let mut has_child = vec![false; repo.rows.len()];
        for (i, row) in repo.rows.iter().enumerate() {
            let walked = if repo.first_parent { 1 } else { row.parents.len() };
            for parent in row.parents.iter().take(walked) {
                let Some(&p) = at.get(parent.as_str()) else { continue };
                if p <= i { return Some(format!("{} above its child", &parent[..8])); }
                has_child[p] = true;
                let here = &layouts[i + wip];
                let mut lanes: HashSet<usize> = here.bottom.iter().filter(|l| l.from == here.col).map(|l| l.to).collect();
                for j in i + 1..=p {
                    let row = &layouts[j + wip];
                    let middle: HashSet<usize> = row.top.iter().filter(|l| lanes.contains(&l.from)).map(|l| l.to).collect();
                    if j == p {
                        if !middle.contains(&row.col) { return Some(format!("no line from {} to its parent {}", &repo.rows[i].hash[..8], &parent[..8])); }
                    } else {
                        lanes = row.bottom.iter().filter(|l| middle.contains(&l.from) && l.from != row.col).map(|l| l.to).collect();
                    }
                }
            }
        }
        for (j, row) in repo.rows.iter().enumerate() {
            let arrives = layouts[j + wip].top.iter().any(|l| l.to == layouts[j + wip].col);
            if arrives && !has_child[j] && !(wip == 1 && repo.head.as_deref() == Some(row.hash.as_str())) {
                return Some(format!("a line into {}, which has no child", &row.hash[..8]));
            }
        }
        None
    };
    let (mut checks, mut wrong, mut edge, mut shorter, mut rows_seen, mut kinds) = (0, 0, 0, 0, 0usize, [0usize; 5]);
    let mut from_commit = 0;
    let mut folders: Vec<_> = fs::read_dir(std::env::var("GRAPH_REPOS").unwrap()).unwrap().map(|e| e.unwrap().path()).collect();
    folders.sort();
    for repo in folders {
        let mut seed = repo.file_name().unwrap().to_string_lossy().bytes().fold(0x9E37_79B9_7F4A_7C15u64, |a, b| (a ^ u64::from(b)).wrapping_mul(0x100_0000_01B3)) | 1;
        let mut next = move |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % n.max(1) as u64) as usize };
        let git = |args: &[&str], date: Option<i64>| -> Option<String> {
            let mut c = std::process::Command::new("git");
            c.arg("-C").arg(&repo).args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "gc.auto=0", "-c", "maintenance.auto=false"]).args(args);
            if let Some(date) = date { c.env("GIT_COMMITTER_DATE", format!("{date} +0000")).env("GIT_AUTHOR_DATE", format!("{date} +0000")); }
            let out = c.output().unwrap();
            out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
        };
        let config = CtrlGitConfig { initial_load_commits: 50, repository_refresh_interval_seconds: 3600, ..bench_config() };
        fs::write(repo.join("a.txt"), "first\n").unwrap();
        let mut d = Driver::open_with_config(&repo, config);
        let idle = |app: &CtrlGitApp| app.repo_state.is_some() && !app.is_refreshing && !app.pending_full_refresh && app.more_commits_epoch.is_none();
        d.run_until("the history", idle);
        for step in 0..steps {
            let action = next(22);
            let any = |next: &mut dyn FnMut(usize) -> usize| {
                let all = git(&["rev-list", "--all"], None).unwrap_or_default();
                let all: Vec<&str> = all.lines().collect();
                all[next(all.len())].to_string()
            };
            let date = 1_600_000_000 + next(40_000_000) as i64;
            let file = repo.join("a.txt");
            match action {
                0 | 1 => { git(&["commit", "-q", "--allow-empty", "-m", &format!("made {step}")], Some(date)); }
                2 | 3 => fs::write(&file, format!("{step}\n")).unwrap(),
                4 => { git(&["add", "-A"], None); }
                5 => { git(&["add", "-A"], None); git(&["commit", "-q", "-m", &format!("file {step}")], Some(date)); }
                6 => { let _ = fs::remove_file(&file); git(&["checkout", "-q", "--", "a.txt"], None); }
                7 => { let c = any(&mut next); git(&["branch", &format!("x{step}"), &c], None); }
                8 => {
                    let all = git(&["for-each-ref", "--format=%(refname:short)", "refs/heads"], None).unwrap_or_default();
                    let all: Vec<&str> = all.lines().collect();
                    git(&["branch", "-D", all[next(all.len())]], None);
                }
                9 => { git(&["reset", "-q", "--soft", "HEAD~1"], None); }
                10 => {
                    let other = any(&mut next);
                    if let (Some(tree), Some(head)) = (git(&["rev-parse", "HEAD^{tree}"], None), git(&["rev-parse", "HEAD"], None))
                        && let Some(made) = git(&["commit-tree", &tree, "-p", &head, "-p", &other, "-m", &format!("merge {step}")], Some(date)) {
                        git(&["update-ref", "HEAD", &made], None);
                    }
                }
                11 => { git(&["stash", "push", "-q", "-u"], Some(date)); }
                12 => { git(&["stash", "drop", "-q"], None); }
                13 => { git(&["commit", "-q", "--amend", "--allow-empty", "-m", &format!("amended {step}")], Some(date)); }
                14 => { let c = any(&mut next); git(&["tag", &format!("t{step}"), &c], None); }
                15 => {
                    let solo = if d.app.solo_ref.is_some() { None } else { d.app.repo_state.as_ref().and_then(|r| (!r.branches.is_empty()).then(|| format!("refs/heads/{}", r.branches[next(r.branches.len())].name))) };
                    d.app.set_solo(solo);
                }
                16 => { let on = d.app.first_parent_history(); d.app.set_first_parent_history(!on); }
                17 => { let on = d.app.graph_path_filter.is_some(); d.app.set_graph_path_filter((!on).then(|| "a.txt".into())); }
                18 => {
                    if d.app.solo_ref.is_some() { d.app.set_solo(None); }
                    if d.app.first_parent_history() { d.app.set_first_parent_history(false); }
                    if d.app.graph_path_filter.is_some() { d.app.set_graph_path_filter(None); }
                }
                _ => { let n = 1 + next(300); d.app.load_more_commits(n); }
            }
            if action < 15 { if next(2) == 0 { d.app.refresh_state() } else { d.app.refresh_incremental() } }
            // Often the next action comes before the read of this one has landed.
            if next(5) < 2 { for _ in 0..next(3) { d.step(Vec::new()); } continue; }
            d.run_until("the reads", idle);
            d.app.refresh_incremental();
            d.run_until("the last read", idle);
            d.step(Vec::new());
            d.run_until("still", idle);
            let app = &d.app;
            let shown = app.repo_state.as_ref().unwrap();
            let (filter, scope) = (app.history_filter(), app.solo_scope());
            ctrlgit_core::git::inproc::set_enabled(false);
            let read = |limit: usize| ctrlgit_core::repo::assemble_repo_state(&app.repo_root, limit, filter.as_ref(), scope.as_ref(), &app.config).expect("read with git");
            let (mut asked, mut fresh) = (app.commit_limit, read(app.commit_limit));
            if shown.rows.len() < fresh.rows.len() && shown.rows.len() < app.commit_limit {
                // A page and a refresh that crossed: fewer rows than asked for, as today.
                shorter += 1;
                asked = shown.rows.len();
                fresh = read(asked);
            }
            ctrlgit_core::git::inproc::set_enabled(true);
            let key = |r: &ctrlgit_core::types::Row| (r.hash.clone(), r.parents.clone(), r.author.to_string(), r.email.to_string(), r.date, r.subject.clone(), r.description.clone());
            checks += 1;
            rows_seen += shown.rows.len();
            kinds[if app.solo_ref.is_some() { 1 } else if shown.first_parent { 2 } else if filter.is_some() { 3 } else { 0 }] += 1;
            kinds[4] += usize::from(!shown.stashes.is_empty());
            let mut why = None;
            // A child dated before its parent, just past the rows shown: a whole read takes it in, a page not yet.
            let at_the_edge = fresh.rows.len() > asked && shown.has_more && shown.rows.len() >= asked && shown.rows.len() < fresh.rows.len();
            if at_the_edge && lines_wrong(shown, &app.graph_state.layouts.to_vec()).is_none() { edge += 1; }
            else if shown.rows.len() != fresh.rows.len() { why = Some(format!("{} rows shown, {} read with git", shown.rows.len(), fresh.rows.len())); }
            else if let Some(i) = (0..fresh.rows.len()).find(|&i| key(&shown.rows[i]) != key(&fresh.rows[i])) { why = Some(format!("row {i} is another")); }
            else if shown.head != fresh.head || shown.changes != fresh.changes { why = Some("HEAD or the changes".into()); }
            else if shown.rows.is_empty() {}
            else {
                let drawn = app.graph_state.layouts.to_vec();
                let from_nothing = FullLayout::of(&fresh).layouts.to_vec();
                if drawn != from_nothing { why = Some(format!("the lines differ from row {:?}", drawn.iter().zip(&from_nothing).position(|(a, b)| a != b))); }
                else if let Some(w) = lines_wrong(shown, &drawn) { why = Some(w); }
                else if app.graph_state.hash_to_idx.len() != shown.rows.len() || shown.rows.iter().enumerate().any(|(i, r)| app.graph_state.hash_to_idx.get(&r.hash) != Some(&i)) { why = Some("the index of the rows".into()); }
            }
            if let Some(why) = why {
                wrong += 1;
                if wrong <= 12 { eprintln!("WRONG {} step {step} action {action}: {why}", repo.file_name().unwrap().to_string_lossy()); }
                if wrong <= 12 {
                    let whole = |on: bool| {
                        ctrlgit_core::git::inproc::set_enabled(on);
                        let r = ctrlgit_core::repo::assemble_repo_state(&app.repo_root, app.commit_limit, filter.as_ref(), scope.as_ref(), &app.config).unwrap();
                        ctrlgit_core::git::inproc::set_enabled(true);
                        r.rows.iter().map(|r| r.hash.clone()).collect::<Vec<_>>()
                    };
                    let (ours, gits) = (whole(true), whole(false));
                    let seen: Vec<_> = shown.rows.iter().map(|r| r.hash.clone()).collect();
                    eprintln!("WRONG   whole read in process == with git: {}; shown == in process: {}; shown == git: {} ({} {} {})", ours == gits, seen == ours, seen == gits, seen.len(), ours.len(), gits.len());
                    if let Some(i) = (0..seen.len().min(gits.len())).find(|&i| seen[i] != gits[i]) {
                        let say = |v: &[String]| v[i.saturating_sub(1)..(i + 4).min(v.len())].iter().map(|h| git(&["log", "-1", "--format=%h %ct p:%p", h], None).unwrap_or_default()).collect::<Vec<_>>().join(" | ");
                        eprintln!("WRONG   shown: {}\nWRONG   git:   {}", say(&seen), say(&gits));
                    }
                    let set = |rows: &[_]| -> HashSet<String> { rows.iter().map(|r: &RowOf| r.hash.clone()).collect() };
                    let (a, b) = (set(&shown.rows), set(&fresh.rows));
                    let first = (0..fresh.rows.len().min(shown.rows.len())).find(|&i| key(&shown.rows[i]) != key(&fresh.rows[i])).unwrap_or(0);
                    let last = (0..fresh.rows.len().min(shown.rows.len())).rev().find(|&i| key(&shown.rows[i]) != key(&fresh.rows[i])).unwrap_or(0);
                    eprintln!("WRONG   shown {} fresh {} limit {} more {}; only shown {}, only fresh {}; rows {first} to {last} differ; lines of what is shown {:?}", shown.rows.len(), fresh.rows.len(), app.commit_limit, shown.has_more, a.difference(&b).count(), b.difference(&a).count(), lines_wrong(shown, &app.graph_state.layouts.to_vec()));
                }
            }
        }
        // The graph from an old commit down.
        for _ in 0..3 {
            let all = git(&["rev-list", "--all"], None).unwrap_or_default();
            let all: Vec<&str> = all.lines().collect();
            let id = all[next(all.len())].to_string();
            let config = CtrlGitConfig::default();
            let state = ctrlgit_core::repo::assemble_repo_state(&repo.to_string_lossy(), 100_000, None, Some(&ctrlgit_core::types::Scope::Refs { refs: vec![id.clone()] }), &config).unwrap();
            let expected: HashSet<String> = git(&["rev-list", &id], None).unwrap().lines().map(String::from).collect();
            let got: HashSet<String> = state.rows.iter().map(|r| r.hash.clone()).collect();
            // Solo adds the stashes made on these commits: theirs are not in `git log`.
            let extra: Vec<_> = got.difference(&expected).filter(|h| !state.stashes.iter().any(|s| s.hash == **h)).collect();
            from_commit += 1;
            // The snapshots inside a stash are never shown.
            let inside: HashSet<String> = state.stashes.iter().flat_map(|s| s.snapshot_parents.iter().cloned()).collect();
            let expected: HashSet<String> = expected.iter().filter(|h| !inside.contains(*h)).cloned().collect();
            let bad = lines_wrong(&state, &FullLayout::of(&state).layouts.to_vec());
            if !expected.is_subset(&got) || !extra.is_empty() || bad.is_some() { wrong += 1; eprintln!("WRONG from {id}: {bad:?}, {} missing, {} extra", expected.difference(&got).count(), extra.len()); }
        }
    }
    eprintln!("graphs compared {checks} (whole {}, solo {}, first parent {}, path {}; with stashes {}), {rows_seen} rows, wrong {wrong}, a late child just past the rows {edge}, fewer rows than the limit {shorter}; from a commit {from_commit}", kinds[0], kinds[1], kinds[2], kinds[3], kinds[4]);
    assert_eq!(wrong, 0);
}
