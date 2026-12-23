#!/usr/bin/env python3
"""Random histories that hurt a walk: dates before the parents', equal dates, octopus merges, several roots,
unrelated histories, tags inside other branches, first in fast-import. storie.py <empty dir> <seed> <commits> <graph>
graph: none | full | old (the file lacks the last third) | split (three layers)"""
import random, subprocess, sys, os
root, seed, total, graph = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), sys.argv[4]
rnd = random.Random(seed)
env = dict(os.environ, GIT_CONFIG_GLOBAL="/dev/null", GIT_CONFIG_NOSYSTEM="1")
def git(*a, inp=None):
    return subprocess.run(["git", "-C", root, *a], input=inp, check=True, env=env, stdout=subprocess.PIPE).stdout
os.makedirs(root)
subprocess.run(["git", "init", "-q", "-b", "b0", root], check=True, env=env)
dates, tips, clock = {}, [], 1_600_000_000
used = set()
def commit(n, parents, branch):
    global clock
    kind = rnd.random()
    clock += rnd.choice([0, 0, 1, 60, 3600])
    if kind < .12: date = clock - rnd.choice([1, 50, 5000, 400_000, 90_000_000])  # a clock behind
    elif kind < .3 and parents: date = dates[parents[0]]                            # the same second
    elif kind < .33: date = clock + 5_000_000                                      # a clock ahead
    else: date = clock
    dates[n] = date
    text = f"subject {n}\n\nbody of {n}, branch {branch}\n"  # a text of its own: one on the wrong row shows
    out = (f"commit refs/heads/{branch}\nmark :{n}\nauthor A{n % 7} <a{n % 11}@t> {date - n % 5} +0000\n"
           f"committer T <t@t> {date} +0000\ndata {len(text)}\n{text}")
    if parents: out += f"from :{parents[0]}\n" + "".join(f"merge :{p}\n" for p in parents[1:])
    elif branch in used: out = f"reset refs/heads/{branch}\n\n" + out
    used.add(branch)
    return out + "\n"
heads = {}
chunks = [[], [], []]
for n in range(1, total + 1):
    part = chunks[min(2, (n - 1) * 3 // total)]
    names = list(heads)
    p = rnd.random()
    if not names or p < .01: branch, parents = f"r{n}", []                          # another root
    elif p < .12: branch, parents = f"n{n}", [rnd.randint(1, n - 1)]                # a branch off anywhere
    else:
        branch = rnd.choice(names); parents = [heads[branch]]
        if p < .3 and len(names) > 1:
            k = rnd.choice([1, 1, 1, 2, 5])
            parents += [x for x in dict.fromkeys(heads[b] for b in rnd.sample(names, min(k, len(names)))) if x != parents[0]]
    part.append(commit(n, parents, branch)); heads[branch] = n
    if rnd.random() < .05: part.append(f"tag t{n}\nfrom :{rnd.randint(1, n)}\ntagger T <t@t> 1600000000 +0000\ndata 1\nt\n")
    if len(heads) > 12 and rnd.random() < .5: heads.pop(rnd.choice(list(heads)))    # its branch stays, unmerged
marks = os.path.join(root, ".git", "marks")
for i, part in enumerate(chunks):
    args = ["fast-import", "--quiet", "--force", f"--export-marks={marks}"]
    if i: args.append(f"--import-marks={marks}")
    git(*args, inp="".join(part).encode())
    if graph == "full" and i == 2 or graph == "old" and i == 1: git("commit-graph", "write", "--reachable", "--no-progress")
    if graph == "split": git("commit-graph", "write", "--reachable", "--no-progress", "--split=no-merge")
b = rnd.choice(git("for-each-ref", "--format=%(refname:short)", "refs/heads").decode().split())
git("symbolic-ref", "HEAD", f"refs/heads/{b}")
# Stashes on commits here and there, one with untracked files, as `git stash` makes them.
tree = git("rev-parse", "HEAD^{tree}").decode().strip()
ids = git("rev-list", "--all").decode().split()
def made(message, *parents):
    who = ["-c", "user.name=S", "-c", "user.email=s@t"]
    return git(*who, "commit-tree", tree, *[x for p in parents for x in ("-p", p)], "-m", message).decode().strip()
for k in range(3):
    base = rnd.choice(ids); index = made(f"index on {k}", base)
    extra = [made(f"untracked on {k}")] if k == 1 else []
    git("-c", "user.name=S", "-c", "user.email=s@t", "stash", "store", "-m", f"stash {k}", made(f"WIP {k}", base, index, *extra))
