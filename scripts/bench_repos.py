#!/usr/bin/env python3
"""Builds the throwaway repositories the performance benchmarks run on (see the `performance`
skill), with `git fast-import`, in a few seconds:

  compare  <dir> [files] [lines]   two commits, every one of `files` files (default 5000)
                                   changed between them: the Compare tab with thousands of files
  history  <dir> [commits] [wide]  a long history (default 30000 commits) with 200 branches and
                                   tags, a last commit touching `wide` files (default 5000), the
                                   same files edited in the working tree, and a 100 000-line
                                   `huge.txt` with every third line changed

Run the benchmarks against them, in release mode:

  CTRLGIT_BENCH_REPO=<dir> cargo test --release -p ctrlgit-ui --lib bench_ -- --ignored --nocapture
"""
import os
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


if __name__ == "__main__":
    if len(sys.argv) < 3 or sys.argv[1] not in ("compare", "history"):
        sys.exit(__doc__)
    kind, target, *counts = sys.argv[1:]
    if os.path.exists(target):
        sys.exit(f"{target} already exists; pick a new directory")
    {"compare": compare, "history": history}[kind](target, *map(int, counts))
