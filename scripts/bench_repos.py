#!/usr/bin/env python3
"""Builds the throwaway repositories the performance benchmarks run on (see the `performance`
skill), with `git fast-import`, in a few seconds:

  compare  <dir> [files] [lines]   two commits, every one of `files` files (default 5000)
                                   changed between them: the Compare tab with thousands of files
  history  <dir> [commits] [wide]  a long history (default 30000 commits) with 200 branches and
                                   tags, a last commit touching `wide` files (default 5000), the
                                   same files edited in the working tree, and a 100 000-line
                                   `huge.txt` with every third line changed
  conflicts <dir> [files] [hunks]  a history of 30 000 commits and a merge stopped at conflicts
                                   in `files` files (default 300), the first of them,
                                   `large/conflict_00000.txt`, a 20 000-line file with `hunks`
                                   conflicts (default 500): the conflicts panel and the editor
  conflicts-code <dir> [files] [hunks]
                                   the same with `large/conflict_00000.rs`, a file of Rust the
                                   editor colours, to measure the merge output in colour
  merges   <dir> [merges] [side]   a history of `merges` merges (default 6000), each bringing in a
                                   branch of `side` commits (default 4): 30 000 commits, of which
                                   the first-parent history (`--first-parent`) shows 6 000
  sparse   <dir> [files] [kept] [sparse_index]
                                   a sparse checkout in cone mode: `files` files (default 100000)
                                   in 50 top folders, `kept` of them checked out (default 2), 40
                                   files of the cone edited and 2 untracked; `sparse_index` 1
                                   writes the index sparse: the refresh's status
  files    <dir> [files] [commits]  `files` tracked files (default 100000) all checked out, in 50
                                   folders of 20 subfolders, over `commits` commits (default
                                   1000), 20 of them edited and 2 untracked: the repository the
                                   thresholds of criterion 3 of the 1.0 are set on, for the
                                   Performance Report (Help menu)
  rebase-onto <dir> [applied] [new]
                                   a project of 5 000 files with 300 commits on `main`, and
                                   `feature` from `main~50` with `applied` + `new` commits
                                   (defaults 1500 and 50); `landed` is the first `applied` of them
                                   rebased onto `main` with `git rebase` (other hashes, same
                                   patches), and `landed-<n>` the first n of those for n in 700,
                                   780, 790, 800, 900, 1000 and 1200 up to `applied`. `feature` is
                                   checked out: *Interactive Rebase Current Branch onto* `landed`
                                   lists the `new` commits, `applied` of them already in
                                   `landed` (criterion 3 of the 1.0: the command line on Windows)
  submodules <dir> [count] [hidden] [changed]
                                   a parent with `count` submodules (default 600) under one long
                                   folder, each cloned as `git submodule` clones it (its Git
                                   folder in `.git/modules`) and one commit ahead of the one the
                                   parent records; `hidden` 1 (the default) gives them `ignore =
                                   all`, 0 leaves them listed as changed; and `changed` untracked
                                   files (default 0): opening it and its refresh (QA16)

Run the benchmarks against them in release mode, one filter at a time (`bench_graph`, `bench_workflows`, …):

  CTRLGIT_BENCH_REPO=<dir> cargo test --release -p ctrlgit-ui --lib bench_graph -- --ignored --nocapture

Never the filter `bench_` alone: it runs them all at once against the same folder, and some
build their own repository there, deleting what it holds (`bench_conflict_sides`), or reset it (`bench_conflicts`).
"""
import os
import shutil
import subprocess
import sys


def init(repo):
    os.makedirs(repo, exist_ok=True)
    subprocess.run(["git", "init", "-q", "-b", "main", repo], check=True)
    for key, value in [("user.name", "Bench"), ("user.email", "bench@example.invalid"),
                       ("core.autocrlf", "false")]:
        subprocess.run(["git", "-C", repo, "config", key, value], check=True)
    return subprocess.Popen(["git", "-C", repo, "fast-import", "--quiet"], stdin=subprocess.PIPE)


def blob(write, path, data):
    write(f"M 100644 inline {path}\ndata {len(data)}\n".encode())
    write(data)
    write(b"\n")


def finish(importer, repo):
    importer.stdin.close()
    if importer.wait() != 0:
        sys.exit("git fast-import failed")
    subprocess.run(["git", "-C", repo, "reset", "-q", "--hard", "main"], check=True)
    subprocess.run(["git", "-C", repo, "repack", "-adq"], check=True)


def compare(repo, files=5000, lines=300):
    importer = init(repo)
    write = importer.stdin.write
    for generation in range(2):
        write(f"commit refs/heads/main\ncommitter Bench <bench@example.invalid> "
              f"{1700000000 + generation} +0000\ndata 7\ncommit{generation}\n".encode())
        for i in range(files):
            text = []
            for line in range(lines):
                if generation and (line % 23 == i % 23 or line % 41 == 0):
                    text.append(f"\tchanged line {line} of file {i} " + "x" * (line % 50))
                else:
                    text.append(f"\tline {line} of file {i}: value({line}) " + "y" * (line % 30))
            path = f"src/mod{i // 100:03d}/sub{(i // 10) % 10}/file_{i:05d}.rs"
            blob(write, path, ("\n".join(text) + "\n").encode())
    finish(importer, repo)


def history(repo, commits=30000, wide=5000):
    importer = init(repo)
    write = importer.stdin.write
    for c in range(commits):
        message = f"Commit number {c}: change something in module {c % 97}\n".encode()
        write(f"commit refs/heads/main\nmark :{c + 1}\ncommitter Bench <bench@example.invalid> "
              f"{1600000000 + c * 60} +0000\ndata {len(message)}\n".encode())
        write(message)
        blob(write, f"src/m{c % 97}/f{c % 1013}.txt", f"content {c}\n".encode() * 20)
        if c and c % 150 == 0:
            write(f"reset refs/heads/feature/b{c}\nfrom :{c + 1}\n\n".encode())
            write(f"reset refs/tags/v{c}\nfrom :{c + 1}\n\n".encode())
    write(f"commit refs/heads/main\ncommitter Bench <bench@example.invalid> "
          f"{1600000000 + commits * 60} +0000\ndata 5\nwide\n".encode())
    for i in range(wide):
        blob(write, f"wide/d{i // 100:03d}/w{i:05d}.txt", f"wide file {i}\n".encode() * 30)
    huge = "".join(f"\tline {i} original text here {i * 7}\n" for i in range(100000))
    blob(write, "huge.txt", huge.encode())
    finish(importer, repo)
    for i in range(wide):
        with open(os.path.join(repo, "wide", f"d{i // 100:03d}", f"w{i:05d}.txt"), "a") as f:
            f.write("uncommitted edit\n")
    with open(os.path.join(repo, "huge.txt"), "w", newline="\n") as f:
        f.write("".join(f"\tline {i} CHANGED text {i}\n" if i % 3 == 0
                        else f"\tline {i} original text here {i * 7}\n" for i in range(100000)))


def merges(repo, merges=6000, side=4):
    """`merges` merges on `main`, each of a branch of `side` commits made from the merge before:
    what a pull-request workflow leaves, and what the graph's first-parent history is for."""
    importer = init(repo)
    write = importer.stdin.write
    mark = 0
    date = 1600000000

    def commit(ref, parents, message, path):
        nonlocal mark, date
        mark += 1
        date += 60
        data = f"{message}\n".encode()
        write(f"commit {ref}\nmark :{mark}\ncommitter Bench <bench@example.invalid> {date} +0000\n"
              f"data {len(data)}\n".encode())
        write(data)
        if parents:
            write(f"from :{parents[0]}\n".encode())
        for parent in parents[1:]:
            write(f"merge :{parent}\n".encode())
        blob(write, path, f"{message}\n".encode() * 20)
        return mark

    main = commit("refs/heads/main", [], "root", "README.md")
    for m in range(merges):
        tip = main
        for s in range(side):
            tip = commit(f"refs/heads/topic/{m % 50}", [tip], f"Topic {m} change {s}",
                         f"src/m{m % 97}/t{s}.txt")
        main = commit("refs/heads/main", [main, tip], f"Merge topic {m}", f"merged/{m % 211}.txt")
        if m % 150 == 0:
            write(f"reset refs/tags/v{m}\nfrom :{main}\n\n".encode())
    finish(importer, repo)


def sparse(repo, files=100000, kept=2, sparse_index=0):
    """A sparse checkout in cone mode: `files` files in 50 top folders, `kept` of them checked
    out (the others are `skip-worktree` entries in the index); some files of the cone edited and
    a few untracked ones; with `sparse_index` 1 the index is written sparse."""
    importer = init(repo)
    write = importer.stdin.write
    areas = 50
    write(b"commit refs/heads/main\ncommitter Bench <bench@example.invalid> 1700000000 +0000\n"
          b"data 7\nsparse\n")
    blob(write, "README.md", b"top level\n")
    for i in range(files):
        area = i % areas
        blob(write, f"area{area:02d}/sub{(i // areas) % 20:02d}/file_{i:06d}.txt",
             f"file {i} of area {area}\n".encode() * 5)
    importer.stdin.close()
    if importer.wait() != 0:
        sys.exit("git fast-import failed")
    # The sparse checkout before the first checkout, so the files left out are never written.
    git = lambda *args: subprocess.run(["git", "-C", repo, *args], check=True)
    git("config", "core.sparseCheckout", "true")
    git("config", "core.sparseCheckoutCone", "true")
    if sparse_index:
        git("config", "index.sparse", "true")
    cone = "".join(f"/area{a:02d}/\n" for a in range(kept))
    with open(os.path.join(repo, ".git", "info", "sparse-checkout"), "w", newline="\n") as f:
        f.write("/*\n!/*/\n" + cone)
    git("reset", "-q", "--hard", "main")
    git("sparse-checkout", "reapply")
    git("repack", "-adq")
    for a in range(kept):
        folder = os.path.join(repo, f"area{a:02d}", "sub00")
        for name in sorted(os.listdir(folder))[:20]:
            with open(os.path.join(folder, name), "a") as f:
                f.write("uncommitted edit\n")
        with open(os.path.join(folder, f"untracked_{a}.txt"), "w") as f:
            f.write("new\n")


def files(repo, files=100000, commits=1000):
    """`files` files checked out, the first commit adding them all and each later one editing a
    file; then 20 files edited and 2 untracked in the working tree."""
    importer = init(repo)
    write = importer.stdin.write
    path = lambda i: f"area{i % 50:02d}/sub{(i // 50) % 20:02d}/file_{i:06d}.txt"
    for c in range(commits):
        message = b"files\n" if c == 0 else f"edit {c}\n".encode()
        write(f"commit refs/heads/main\ncommitter Bench <bench@example.invalid> "
              f"{1700000000 + c * 60} +0000\ndata {len(message)}\n".encode() + message)
        if c == 0:
            blob(write, "README.md", b"top level\n")
            for i in range(files):
                blob(write, path(i), f"file {i}\n".encode() * 5)
        else:
            i = (c * 7919) % files
            blob(write, path(i), f"file {i}, edit {c}\n".encode() * 5)
    finish(importer, repo)
    for i in range(20):
        with open(os.path.join(repo, path(i * 4999 % files)), "a") as f:
            f.write("uncommitted edit\n")
    for i in range(2):
        with open(os.path.join(repo, f"area0{i}", f"untracked_{i}.txt"), "w") as f:
            f.write("new\n")


def rebase_onto(repo, applied=1500, new=50):
    """A long feature branch whose first `applied` commits landed on another branch by a rebase:
    `landed` (and `landed-<n>`) hold them with other hashes and the same patches, `feature` has
    `new` more. Each commit edits one or two files of the feature's folders, which `main` never
    touches after the branch point, so the rebase has no conflict."""
    importer = init(repo)
    write = importer.stdin.write
    shared = lambda i: f"src/module{i % 40:02d}/part_{i:04d}.rs"
    when = [1700000000]

    def commit(ref, message, parent=None):
        when[0] += 97
        message = message.encode() + b"\n"
        write(f"commit {ref}\ncommitter Bench <bench@example.invalid> {when[0]} +0000\n"
              f"data {len(message)}\n".encode() + message)
        if parent:
            write(f"from {parent}\n".encode())

    commit("refs/heads/main", "initial import")
    for i in range(5000):
        blob(write, shared(i), f"// part {i}\nfn part_{i}() {{}}\n".encode() * 4)
    for c in range(1, 300):
        commit("refs/heads/main", f"main: change {c}")
        i = (c * 37) % 5000
        blob(write, shared(i), f"// part {i}, change {c}\nfn part_{i}() {{}}\n".encode() * 4)
        if c == 249:
            write(b"reset refs/heads/feature\nfrom refs/heads/main\n\n")
    feature_file = lambda c: f"feature/area{c % 25:02d}/item_{c % 400:03d}.rs"
    for c in range(applied + new):
        commit("refs/heads/feature", f"feature: step {c}")
        blob(write, feature_file(c), f"// step {c}\nfn step_{c}() {{}}\n".encode() * 3)
        if c % 3 == 0:
            blob(write, f"feature/notes/step_{c:05d}.md", f"Step {c}.\n".encode())
    finish(importer, repo)
    subprocess.run(["git", "-C", repo, "reset", "-q", "--hard", "main"], check=True)
    run = lambda *args: subprocess.run(["git", "-C", repo, *args], check=True)
    run("branch", "-f", "landed", f"feature~{new}")
    # The same patches on top of main, as a teammate's `git rebase main` makes them.
    rebase = subprocess.run(["git", "-C", repo, "-c", "user.name=Teammate", "-c",
                             "user.email=teammate@example.invalid", "rebase", "-q", "main",
                             "landed"], capture_output=True)
    if rebase.returncode != 0:
        sys.exit(f"git rebase failed: {rebase.stderr.decode()}")
    for n in (700, 780, 790, 800, 900, 1000, 1200):
        if n < applied:
            run("branch", f"landed-{n}", f"landed~{applied - n}")
    run("checkout", "-q", "feature")
    run("gc", "-q")


def conflicts(repo, files=300, hunks=500, commits=30000, lines=20000, code=False):
    importer = init(repo)
    write = importer.stdin.write
    for c in range(commits):
        message = f"Commit number {c}\n".encode()
        write(f"commit refs/heads/main\nmark :{c + 1}\ncommitter Bench <bench@example.invalid> "
              f"{1600000000 + c * 60} +0000\ndata {len(message)}\n".encode())
        write(message)
        blob(write, f"src/m{c % 97}/f{c % 1013}.txt", f"content {c}\n".encode() * 20)
    large = "large/conflict_00000.rs" if code else "large/conflict_00000.txt"
    path = lambda i: large if i == 0 else f"conflicts/d{i // 50:02d}/c{i:05d}.txt"
    size = lambda i: lines if i == 0 else 200

    def line(i, n, side):
        if code and i == 0:  # Rust the highlighter colours: keywords, numbers, strings, comments
            return f'    let {side}_{n}: u32 = compute({n}, "file {i}"); // line {n}\n'
        return f"{side} line {n} of file {i}\n"

    def version(i, side):
        step = max(1, size(i) // (hunks if i == 0 else 3))
        return "".join(line(i, n, side) if side and n % step == step // 2
                       else line(i, n, "common") for n in range(size(i)))

    def commit(ref, mark, parent, when, side):
        message = (side or "base").encode()
        write(f"commit {ref}\nmark :{mark}\ncommitter Bench <bench@example.invalid> {when} +0000\n"
              f"data {len(message)}\n".encode())
        write(message)
        write(f"\nfrom :{parent}\n".encode())
        for i in range(files):
            blob(write, path(i), version(i, side).encode())

    base, when = commits + 1, 1600000000 + commits * 60
    commit("refs/heads/main", base, commits, when, "")
    commit("refs/heads/incoming", base + 1, base, when + 60, "incoming")
    commit("refs/heads/main", base + 2, base, when + 120, "current")
    finish(importer, repo)
    merge = subprocess.run(["git", "-C", repo, "merge", "incoming"], capture_output=True)
    if merge.returncode == 0:
        sys.exit("the merge was expected to stop at conflicts")


def submodules(repo, count=600, hidden=1, changed=0):
    """`count` copies of one submodule, each checked out one commit after the recorded one, in a
    parent of 50 commits."""
    importer = init(repo)
    write = importer.stdin.write
    for c in range(50):
        write(f"commit refs/heads/main\ncommitter Bench <bench@example.invalid> "
              f"{1700000000 + c * 60} +0000\ndata 7\nparent\n\n".encode())
        blob(write, "readme.txt", f"parent {c}\n".encode())
    finish(importer, repo)

    library = os.path.join(repo, ".git", "bench-library")
    importer = init(library)
    write = importer.stdin.write
    for c in range(20):
        write(f"commit refs/heads/main\ncommitter Bench <bench@example.invalid> "
              f"{1700000000 + c * 60} +0000\ndata 8\nlibrary\n\n".encode())
        for i in range(10 if c == 0 else 1):
            blob(write, f"src/file_{i}.txt", f"file {i}, version {c}\n".encode())
    finish(importer, library)
    shutil.rmtree(os.path.join(library, ".git", "hooks"), ignore_errors=True)
    recorded = subprocess.run(["git", "-C", library, "rev-parse", "main~1"], check=True,
                              capture_output=True, text=True).stdout.strip()

    folder = "modules/this-is-a-deliberately-long-folder-name-to-push-the-command-line-past-its-limit"
    declared, configured, index = [], [], []
    for n in range(count):
        name = f"{folder}/sub-{n:03d}"
        tree, git_dir = os.path.join(repo, name), os.path.join(repo, ".git", "modules", name)
        shutil.copytree(os.path.join(library, "src"), os.path.join(tree, "src"))
        shutil.copytree(os.path.join(library, ".git"), git_dir)
        with open(os.path.join(tree, ".git"), "w", newline="\n") as f:
            f.write(f"gitdir: {os.path.relpath(git_dir, tree)}\n".replace(os.sep, "/"))
        with open(os.path.join(git_dir, "config"), "a", newline="\n") as f:
            worktree = os.path.relpath(tree, git_dir).replace(os.sep, "/")
            f.write(f"[core]\n\tworktree = {worktree}\n"
                    f"[remote \"origin\"]\n\turl = https://example.invalid/library.git\n"
                    f"\tfetch = +refs/heads/*:refs/remotes/origin/*\n"
                    f"[branch \"main\"]\n\tremote = origin\n\tmerge = refs/heads/main\n")
        ignore = "\tignore = all\n" if hidden else ""
        declared.append(f"[submodule \"{name}\"]\n\tpath = {name}\n"
                        f"\turl = https://example.invalid/library.git\n{ignore}")
        configured.append(f"[submodule \"{name}\"]\n\tactive = true\n"
                          f"\turl = https://example.invalid/library.git\n")
        index.append(f"160000 {recorded}\t{name}\n")
    with open(os.path.join(repo, ".gitmodules"), "w", newline="\n") as f:
        f.write("".join(declared))
    with open(os.path.join(repo, ".git", "config"), "a", newline="\n") as f:
        f.write("".join(configured))
    git = ["git", "-C", repo]
    subprocess.run([*git, "add", ".gitmodules"], check=True)
    subprocess.run([*git, "update-index", "--add", "--index-info"], input="".join(index).encode(),
                   check=True)
    subprocess.run([*git, "commit", "-qm", f"{count} submodules"], check=True)
    for n in range(changed):
        path = os.path.join(repo, "changed", f"{n % 100:02d}")
        os.makedirs(path, exist_ok=True)
        with open(os.path.join(path, f"f{n:06d}.txt"), "w") as f:
            f.write("x\n")


if __name__ == "__main__":
    kinds = {"compare": compare, "history": history, "conflicts": conflicts, "sparse": sparse,
             "merges": merges, "files": files, "submodules": submodules, "rebase-onto": rebase_onto,
             "conflicts-code": lambda repo, *counts: conflicts(repo, *counts, code=True)}
    if len(sys.argv) < 3 or sys.argv[1] not in kinds:
        sys.exit(__doc__)
    kind, target, *counts = sys.argv[1:]
    if os.path.exists(target):
        sys.exit(f"{target} already exists; pick a new directory")
    kinds[kind](target, *map(int, counts))
