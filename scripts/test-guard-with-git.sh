#!/usr/bin/env bash
# Runs the tests of the working tree's guard and of git semantics with a chosen git (criterion 2
# of the 1.0: the guard foresees by itself what git throws away, so it must not depend on a git
# version nobody tried). See docs/DEVELOPMENT.md, "Testing with other git versions".
#
#   scripts/test-guard-with-git.sh                 the oldest tested git (2.39.5, RECOMMENDED_GIT,
#                                                  Debian 12's), Ubuntu 24.04's (2.43.7) and the
#                                                  newest one in the cache
#   scripts/test-guard-with-git.sh 2.56.1 ...      those versions of the cache
#   scripts/test-guard-with-git.sh /opt/git/bin    the git of that folder
#   scripts/test-guard-with-git.sh --build 2.57.0  download git 2.57.0 from kernel.org, check its
#                                                  checksum, build it into the cache; run nothing
#
# The cache is ~/.cache/ctrlgit-gits/<version>/bin (CTRLGIT_GITS to move it). Each run puts that
# folder first on PATH, where CtrlGit (`git::exec::find_git`, no executable set in Settings) and
# the tests' fixtures find git, and runs every test of ctrlgit-core (its unit tests and its
# integration tests, the benchmarks aside, which are ignored): the guard (discards, Hard Reset,
# the rebase that sets files aside, the generator of random repositories) and the git semantics
# rules live there; then the generator's ignored run (100 cases, 50 on macOS); with the oldest tested git also
# every test of ctrlgit-ui (its end-to-end tests drive the actions that run git, the stops of a
# rebase and the conflicts: the targeted review of 0.32, minor 27). Output in
# $CARGO_TARGET_DIR/git-versions/<version>.log (target/ by default). The counts add both runs: the
# generator's test is ignored in the first and passed (or failed) in the second.
# Linux and macOS; the Windows node runs the usual suite with its Git for Windows.
set -euo pipefail

cache="${CTRLGIT_GITS:-$HOME/.cache/ctrlgit-gits}"
oldest="2.39.5"
ubuntu="2.43.7"
cd "$(dirname "$0")/.."

if [[ "${1:-}" == "--build" ]]; then
    version="${2:?--build needs a version, such as 2.57.0}"
    src="$cache/src/$version"
    download="$cache/src/download-$version"
    mkdir -p "$download"
    (
        cd "$download"
        curl -fsSLO "https://www.kernel.org/pub/software/scm/git/git-$version.tar.xz"
        curl -fsSL https://www.kernel.org/pub/software/scm/git/sha256sums.asc |
            grep " git-$version.tar.xz\$" >sum
        if command -v sha256sum >/dev/null; then sha256sum -c sum; else shasum -a 256 -c sum; fi
    )
    rm -rf "$src"
    mkdir -p "$src"
    tar -xJf "$download/git-$version.tar.xz" -C "$src" --strip-components=1
    echo "Building git $version into $cache/$version (log: $cache/src/build-$version.log)"
    # C11: older gits do not build as C23, a recent compiler's default (`unreachable`).
    make -C "$src" -j"$(nproc 2>/dev/null || sysctl -n hw.ncpu)" prefix="$cache/$version" \
        CFLAGS="-O2 -std=gnu11" NO_GETTEXT=YesPlease NO_TCLTK=YesPlease all install \
        >"$cache/src/build-$version.log" 2>&1 ||
        { echo "The build failed: $cache/src/build-$version.log" >&2; exit 1; }
    "$cache/$version/bin/git" --version
    exit 0
fi

versions=("$@")
if [[ ${#versions[@]} -eq 0 ]]; then
    newest="$( (ls -1 "$cache" 2>/dev/null || true) | (grep -E '^[0-9]+\.[0-9]+\.[0-9]+$' || true) |
        sort -V | tail -n 1)"
    versions=("$oldest" "$ubuntu")
    [[ -n "$newest" && "$newest" != "$oldest" && "$newest" != "$ubuntu" ]] && versions+=("$newest")
fi

out="${CARGO_TARGET_DIR:-target}/git-versions"
mkdir -p "$out"
summary=()
status=0
for wanted in "${versions[@]}"; do
    if [[ -d "$wanted" ]]; then
        bin="$(cd "$wanted" && pwd)"
    else
        bin="$cache/$wanted/bin"
    fi
    if [[ ! -x "$bin/git" ]]; then
        echo "No git in $bin: build it with $0 --build $wanted" >&2
        exit 2
    fi
    # Nothing may send git elsewhere: its own folder first, and no exec path of another git.
    found="$(env -u GIT_EXEC_PATH PATH="$bin:$PATH" git --version)"
    name="${found#git version }"
    log="$out/$name.log"
    echo "== $found ($bin), log in $log"
    set +e
    env -u GIT_EXEC_PATH PATH="$bin:$PATH" \
        cargo test -p ctrlgit-core --lib --tests --locked --no-fail-fast >"$log" 2>&1
    code=$?
    # The generator of random repositories, out of the normal run: its 100 cases (50 on macOS) of the fixed
    # seed (docs/DEVELOPMENT.md, "Generated invariants").
    env -u GIT_EXEC_PATH PATH="$bin:$PATH" \
        cargo test -p ctrlgit-core --locked --test discard_invariants_generated -- --ignored \
        >>"$log" 2>&1 || code=$?
    if [[ "$name" == "$oldest" ]]; then
        env -u GIT_EXEC_PATH PATH="$bin:$PATH" \
            cargo test -p ctrlgit-ui --lib --tests --locked --no-fail-fast >>"$log" 2>&1 || code=$?
    fi
    set -e
    counts="$(grep -E '^test result:' "$log" |
        awk '{p += $4; f += $6; i += $8} END {printf "%d passed, %d failed, %d ignored", p, f, i}')"
    summary+=("git $name: $counts")
    echo "   $counts"
    if [[ $code -ne 0 ]]; then
        status=1
        grep -E '^test .* FAILED$' "$log" | sed 's/^/   /' || true
        grep -qE '^test result:' "$log" || tail -n 20 "$log"
    fi
done
echo
printf '%s\n' "${summary[@]}"
exit "$status"
