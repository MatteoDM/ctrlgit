#!/usr/bin/env bash
# Drives the Windows node (SSH host `win`, see the `windows-node` skill) from the Linux node: syncs
# the working tree into the Windows clone without GitHub, and runs tests, lints, builds and
# packages in it.
#
#   scripts/win.sh sync                 snapshot the working tree and make the Windows clone match it
#   scripts/win.sh test [filter|args]   sync, then the full suite (cargo test --workspace --locked
#                                       --no-fail-fast [filter]); args starting with - go to cargo
#                                       test as they are (e.g. -p ctrlgit-core some_test)
#   scripts/win.sh check                sync, cargo check --workspace --all-targets --locked
#   scripts/win.sh clippy               sync, cargo clippy --workspace --all-targets --locked -- -D warnings
#   scripts/win.sh build [--release]    sync, cargo build --locked -p ctrlgit
#   scripts/win.sh package [--dry-run]  sync, scripts/package.ps1 (setup.exe and portable zip in dist\):
#                                       it packages the synced working tree, so for a release run it
#                                       on the clean checkout at the tag (checked); --dry-run writes
#                                       them to dist\dry-run\ instead
#   scripts/win.sh linux-packages [--dry-run]
#                                       the Linux packages of tag vX.Y.Z (the version in Cargo.toml) in
#                                       Docker on Windows (scripts/release_linux.sh); --dry-run builds
#                                       the synced snapshot instead, with no tag anywhere, into
#                                       dist\dry-run\ (never beside real packages)
#   scripts/win.sh fetch <dir> [--version X.Y.Z] [--dry-run]
#                                       copy dist\ctrlgit-vX.Y.Z-* (dist\dry-run\ with --dry-run)
#                                       from the Windows clone into <dir>
#   scripts/win.sh shot [<steps>] [--repo <dir> | --node-repo <folder>] [--hold <file>]... [--release] [--no-build]
#                                       the real window on Windows: builds ctrlgit (debug unless
#                                       --release), ships a throwaway repository (<dir>, default
#                                       scripts/demo-repo.sh), and has the desk agent in the desktop
#                                       session play the steps file (format in the header of
#                                       scripts/windows-desk-agent.ps1; default: activate, wait, one shot). Shots and logs
#                                       land in target/win-shots/<id>/. --hold keeps a file of the
#                                       repository open, as an editor does. --node-repo opens a
#                                       repository already on Windows, a folder under the clone's
#                                       target/ (e.g. target/bench/files100k, built there for a
#                                       benchmark), instead of shipping one; it is kept after the job.
#   scripts/win.sh run '<cmd>'          run a cmd.exe command line in the Windows clone (no sync)
#   scripts/win.sh stop                 stop a win.sh job still running on Windows (Ctrl+C or a killed
#                                       win.sh does that too; a closed SSH connection alone does not)
#
# Snapshot: the working tree (tracked and untracked files, .gitignore respected) is written as a
# commit with a temporary index (GIT_INDEX_FILE) under refs/ctrlgit-node/snapshot; the branch, the
# index and the stash are not touched. When the tree equals HEAD's, HEAD itself is synced. Only what
# the Windows clone lacks is bundled: it keeps the last synced commit under refs/ctrlgit-node/synced.
# The Windows clone is C:\Users\headless\Projects\ctrlgit (core.autocrlf=true like any Windows
# checkout), the only checkout on that machine and owned by this script: each sync checks out the
# snapshot (detached HEAD, its `main` stays where it was) with `checkout -f` and `clean -fd`, which
# discard any change made there and keep only the ignored target\ and dist\. Its target\node\ holds
# the bundles and the release staging folders.
#
# One job at a time: a lock shared by every checkout and worktree of this node, and a check that no
# job of an earlier win.sh is still running on Windows. The full output of each job is in
# target/win-logs/<time>-<cmd>.log; the exit code is the remote command's.
set -Eeuo pipefail

HOST=${CTRLGIT_WIN_HOST:-win}
CLONE='C:\Users\headless\Projects\ctrlgit'
CLONE_SCP='C:/Users/headless/Projects/ctrlgit'
NODE="$CLONE\\target\\node"                  # bundles, release staging (ignored by git)
NODE_SCP="$CLONE_SCP/target/node"
SNAP_REF=refs/ctrlgit-node/snapshot
SYNCED_REF=refs/ctrlgit-node/synced

LOG=
die() { echo "win.sh: $*" >&2; [ -z "$LOG" ] || [ -n "${IN_LOGGED:-}" ] || echo "win.sh: $*" >> "$LOG"; exit 2; }
say() { echo "win.sh: $*" >&2; }

CALLER_PWD=$PWD
ROOT=$(git rev-parse --show-toplevel 2>/dev/null) || die "run it inside the ctrlgit repository"
cd "$ROOT"
[ -f scripts/win.sh ] && [ -f Cargo.toml ] || die "$ROOT is not a ctrlgit checkout"

LOG_DIR="$ROOT/target/win-logs"
mkdir -p "$LOG_DIR"
LOCK_FILE="${XDG_RUNTIME_DIR:-$HOME/.cache}/ctrlgit-win.lock"
SSH_OPTS=(-o BatchMode=yes -o ConnectTimeout=15)

# --- helpers -------------------------------------------------------------------------------------

# Runs a PowerShell command line on Windows (the OpenSSH DefaultShell there is Windows PowerShell
# 5.1) and returns its exit code.
ps() { ssh "${SSH_OPTS[@]}" "$HOST" "$1"; }

# Runs a cmd.exe command line inside the Windows clone. The line is a single-quoted PowerShell string
# (no $ or backtick expansion), handed to cmd /c, whose exit code PowerShell passes on.
in_clone() {
  local line=${1//\'/\'\'}
  ps "cmd /c 'cd /d $CLONE && $line'; exit \$LASTEXITCODE"
}

# PowerShell that lists the PIDs of win.sh jobs running on Windows: the cmd.exe of in_clone (its
# command line starts with the cd into the clone) and the PowerShell of the release jobs, without
# the PowerShell running this very query.
REMOTE_JOBS="Get-CimInstance Win32_Process | Where-Object { \$_.ProcessId -ne \$PID -and \$_.Name -match '^(cmd|powershell)\.exe\$' -and (\$_.CommandLine -like '*cd /d $CLONE && *' -or \$_.CommandLine -like '*$NODE\\release\\*job.ps1*') } | ForEach-Object { \$_.ProcessId }"

stop_remote() {
  ps "Get-ChildItem '$CLONE\\target\\desk\\inbox' -Filter *.job -ErrorAction SilentlyContinue | Remove-Item -Force; Get-ChildItem '$CLONE\\target\\desk\\jobs' -Directory -ErrorAction SilentlyContinue | Where-Object { -not (Test-Path (Join-Path \$_.FullName 'done')) } | ForEach-Object { Set-Content (Join-Path \$_.FullName 'cancel') 'stop' }; \$ids = @($REMOTE_JOBS); foreach (\$i in \$ids) { taskkill /T /F /PID \$i 2>&1 | Out-Null }; \$c = @(docker ps -q --filter label=ctrlgit-release 2>\$null); if (\$c) { docker stop \$c | Out-Null }; 'stopped ' + \$ids.Count + ' job(s), ' + \$c.Count + ' container(s)'; exit 0"
}

REMOTE_STARTED=0
on_signal() {
  trap - INT TERM HUP
  if [ "$REMOTE_STARTED" = 1 ]; then say "interrupted: stopping the job on Windows"; stop_remote >&2 || true; fi
  exit 130
}
trap on_signal INT TERM HUP

take_lock() {
  mkdir -p "$(dirname "$LOCK_FILE")"
  exec 9>"$LOCK_FILE"
  if ! flock -n 9; then
    say "another win.sh job is running ($(cat "$LOCK_FILE.who" 2>/dev/null || echo '?')); waiting"
    flock 9
  fi
  echo "pid $$, '$CMD' from $ROOT, since $(date +%H:%M:%S)" > "$LOCK_FILE.who"
  trap 'rm -f "$LOCK_FILE.who"' EXIT
  local busy
  busy=$(ps "\$b = @($REMOTE_JOBS); \$f = '$CLONE\\target\\desk\\agent.json'; if (Test-Path \$f) { try { \$a = Get-Content -Raw \$f | ConvertFrom-Json; if (\$a.job -and ((Get-Date) - [datetime]\$a.time).TotalSeconds -lt 15) { \$b += 'desk job ' + \$a.job } } catch { } }; \$b -join ' '; exit 0" | tr -d '\r') \
    || die "cannot reach the Windows node ($HOST)"
  [ -z "$busy" ] || die "a win.sh job is still running on Windows ($busy): wait for it, or win.sh stop"
}

start_log() {
  LOG="$LOG_DIR/$(date +%Y%m%d-%H%M%S)-$1.log"
  {
    echo "# win.sh $*"
    echo "# from $ROOT at $(git rev-parse --short HEAD) on $(date -Is)"
  } > "$LOG"
  say "log: $LOG"
}

# Runs "$@" with its output shown and appended to the log; returns its exit code.
# Nested calls (a job that logs inside a job that logs) write each line once.
logged() {
  if [ -n "${IN_LOGGED:-}" ]; then "$@"; return; fi
  set +e
  ( IN_LOGGED=1; "$@" ) 2>&1 | tee -a "$LOG"
  local rc=${PIPESTATUS[0]}
  set -e
  return "$rc"
}

workspace_version() {
  sed -n '/^\[workspace\.package\]/,/^\[/s/^version *= *"\(.*\)".*/\1/p' Cargo.toml | head -1
}

check_arg() {  # arguments are put into a command line: keep them to a plain character set
  [ -n "$1" ] || die "an empty argument"
  [[ $1 =~ ^[A-Za-z0-9_:./=+@,-]+$ ]] || die "argument '$1' has characters win.sh does not pass on"
}

# --- sync ----------------------------------------------------------------------------------------

# Writes the working tree as a commit under $SNAP_REF and prints its hash. Every step is checked:
# a snapshot that silently fell back to the staged state would test other code than what is on disk.
snapshot() {
  local tmp tree prev commit big nested
  # Untracked files go along: refuse huge ones and say about nested repositories (an empty gitlink).
  big=$(git ls-files -z --others --exclude-standard | xargs -0 -r stat -c '%s %n' 2>/dev/null \
    | awk '$1 > 50*1024*1024 { sub(/^[0-9]+ /, ""); print }')
  [ -z "$big" ] || die "untracked files over 50 MB would be synced (ignore or remove them): $big"
  nested=$(git ls-files --others --exclude-standard --directory | while read -r d; do
    [[ $d == */ ]] && [ -e "$d.git" ] && echo "$d"; done || true)
  [ -z "$nested" ] || say "warning: untracked nested repositories sync as empty folders: $nested"
  tmp=$(mktemp -d) || die "mktemp failed"
  # Start from a copy of the real index (its stat data makes `add -A` fast on a big tree).
  cp "$(git rev-parse --git-path index)" "$tmp/index" 2>/dev/null || true
  GIT_INDEX_FILE="$tmp/index" git add -A || { rm -rf "$tmp"; die "git add -A failed: the snapshot would not be the working tree"; }
  tree=$(GIT_INDEX_FILE="$tmp/index" git write-tree) || { rm -rf "$tmp"; die "git write-tree failed"; }
  rm -rf "$tmp"
  if [ "$tree" = "$(git rev-parse 'HEAD^{tree}')" ]; then
    commit=$(git rev-parse HEAD)
  else
    prev=$(git rev-parse -q --verify "$SNAP_REF^{commit}" || true)
    if [ -n "$prev" ] && [ "$(git rev-parse "$prev^{tree}")" = "$tree" ] \
       && [ "$(git rev-parse -q --verify "$prev^1" || true)" = "$(git rev-parse HEAD)" ]; then
      commit=$prev                              # nothing changed since the last snapshot
    else
      commit=$(GIT_AUTHOR_NAME=ctrlgit-node GIT_AUTHOR_EMAIL=ctrlgit-node@localhost \
        GIT_COMMITTER_NAME=ctrlgit-node GIT_COMMITTER_EMAIL=ctrlgit-node@localhost \
        git commit-tree "$tree" -p HEAD -m "ctrlgit-node snapshot of the working tree on $(git rev-parse --short HEAD)") \
        || die "git commit-tree failed"
    fi
  fi
  [[ $commit =~ ^[0-9a-f]{40}$ ]] || die "no snapshot commit"
  git update-ref "$SNAP_REF" "$commit" || die "git update-ref failed"
  echo "$commit"
}

do_sync() {
  local commit remote bundle get t0=$SECONDS
  commit=$(snapshot) || exit $?
  # What the clone has: its synced commit, or nothing (no clone yet).
  remote=$(ps "if (Test-Path '$CLONE\.git') { \$r = git -C '$CLONE' rev-parse -q --verify '$SYNCED_REF^{commit}'; if (\$r) { \$r } else { 'empty' } } else { 'none' }; exit 0") \
    || die "cannot reach the Windows node ($HOST)"
  remote=$(tr -d '\r' <<<"$remote")
  [ "$remote" = empty ] && remote=
  if [ "$remote" = none ]; then
    say "creating the Windows clone $CLONE"
    ps "git init -q -b node '$CLONE'; if (\$LASTEXITCODE) { exit 1 }; git -C '$CLONE' config core.autocrlf true; git -C '$CLONE' config core.longpaths true" >/dev/null \
      || die "could not create $CLONE"
    remote=
  fi
  if [ -n "$remote" ] && git cat-file -e "$remote^{commit}" 2>/dev/null \
     && git merge-base --is-ancestor "$commit" "$remote"; then
    get="git cat-file -e $commit"                # the clone has every object already (no ^: cmd's escape)
  else
    bundle=$(mktemp --suffix=.bundle) || die "mktemp failed"
    local excl=()
    if [ -n "$remote" ] && git cat-file -e "$remote^{commit}" 2>/dev/null; then excl=("^$remote"); fi
    git bundle create -q "$bundle" "$SNAP_REF" "${excl[@]}" || { rm -f "$bundle"; die "git bundle failed"; }
    say "bundle $(du -h "$bundle" | cut -f1) (${excl[*]:-full history})"
    ps "New-Item -ItemType Directory -Force '$NODE' | Out-Null; Remove-Item -Force -ErrorAction SilentlyContinue '$NODE\\sync.bundle'" >/dev/null \
      && scp -q "${SSH_OPTS[@]}" "$bundle" "$HOST:$NODE_SCP/sync.bundle" \
      || { rm -f "$bundle"; die "could not copy the bundle to Windows"; }
    rm -f "$bundle"
    get="git fetch -q --no-tags $NODE\\sync.bundle +$SNAP_REF:refs/ctrlgit-node/incoming"
  fi
  # Always check out and clean, even when the clone is at the commit already: a sync that failed
  # halfway (a file locked by a running exe or the antivirus) or a change made there is undone. The
  # synced ref moves only once the tree matches.
  in_clone "$get && git checkout -qf --detach $commit && git clean -fdq -e target/ -e dist/ && git update-ref $SYNCED_REF $commit" \
    || die "sync failed in the Windows clone (a file locked by a running process?)"
  if [ "$remote" = "$commit" ]; then
    say "Windows clone at $(git rev-parse --short "$commit"), unchanged ($((SECONDS - t0))s)"
  else
    say "Windows clone at $(git rev-parse --short "$commit") ($((SECONDS - t0))s)"
  fi
}

# --- jobs ----------------------------------------------------------------------------------------

# Never test while Docker works on Windows: timing-sensitive tests fail under that load. Any running
# container counts, and so does a docker build / buildx client still running.
docker_guard() {
  local busy
  busy=$(ps "@(docker ps -q 2>\$null) + @(Get-CimInstance Win32_Process | Where-Object { \$_.Name -eq 'docker.exe' -and \$_.CommandLine -match ' (build|buildx|compose) ' } | ForEach-Object { 'pid' + \$_.ProcessId }) -join ' '; exit 0" | tr -d '\r') \
    || die "cannot reach the Windows node ($HOST)"
  [ -z "$busy" ] || die "Docker is busy on the Windows node ($busy): not testing now"
}

test_summary() {
  if ! grep -q '^test result:' <(tr -d '\r' < "$LOG"); then
    echo "win.sh: no test ran (see the log)" | tee -a "$LOG"; return
  fi
  tr -d '\r' < "$LOG" | awk '
    /^test result:/ {
      for (i = 1; i <= NF; i++) {
        if ($(i+1) ~ /^passed/)  p += $i
        if ($(i+1) ~ /^failed/)  f += $i
        if ($(i+1) ~ /^ignored/) g += $i
      }
      n++
    }
    /^---- .* stdout ----$/ { t = $0; sub(/^---- /, "", t); sub(/ stdout ----$/, "", t); fails[t] = 1 }
    END {
      printf "win.sh: %d test binaries: %d passed, %d failed, %d ignored\n", n, p, f, g
      for (t in fails) print "win.sh: FAILED " t
    }' | tee -a "$LOG"
}

cargo_job() {  # name, cmd.exe line
  local name=$1 line=$2 rc t0=$SECONDS
  logged do_sync || return $?
  echo "+ $line" | tee -a "$LOG"
  logged in_clone "set CARGO_TERM_COLOR=never&& $line" && rc=0 || rc=$?
  echo "win.sh: $name exit $rc after $(( (SECONDS - t0) / 60 ))m$(( (SECONDS - t0) % 60 ))s" | tee -a "$LOG"
  return "$rc"
}

# A real release packages exactly the tag: the working tree clean (untracked files too, they would be
# synced) and HEAD at tag vX.Y.Z of the version in Cargo.toml.
release_checkout_or_die() {
  local ver dirty
  ver=$(workspace_version); [ -n "$ver" ] || die "no version in Cargo.toml"
  git rev-parse -q --verify "refs/tags/v$ver" >/dev/null || die "no tag v$ver here: tag first (ask Matteo), or --dry-run"
  [ "$(git rev-parse HEAD)" = "$(git rev-parse "v$ver^{commit}")" ] || die "HEAD is not at v$ver: check out the tag's commit, or --dry-run"
  dirty=$(git status --porcelain --untracked-files=normal)
  [ -z "$dirty" ] || die "the working tree is not clean (it would be packaged): commit, stash or remove first, or --dry-run"$'\n'"$dirty"
}

linux_packages() {
  local dry=0 ver tag commit stage bundle tmpgit rc dest
  case "$#:${1:-}" in
    0:) ;;
    1:--dry-run) dry=1 ;;
    *) die "usage: win.sh linux-packages [--dry-run]" ;;
  esac
  ver=$(workspace_version); [ -n "$ver" ] || die "no version in Cargo.toml"
  tag=refs/tags/v$ver
  # Real: the tag, and the clean checkout at it (release_linux.sh is mounted from the synced tree).
  [ $dry = 1 ] || release_checkout_or_die
  logged do_sync || return $?                   # scripts\ in the clone mounts as /scripts
  bundle=$(mktemp --suffix=.bundle)
  if [ $dry = 1 ]; then
    commit=$(git rev-parse "$SNAP_REF")
    # The bundle must name the commit refs/tags/vX.Y.Z (release_linux.sh fetches that): build it from
    # a scratch repository borrowing this one's objects, so no tag is created here.
    tmpgit=$(mktemp -d)
    git init -q --bare "$tmpgit"
    echo "$(cd "$(git rev-parse --git-common-dir)" && pwd)/objects" > "$tmpgit/objects/info/alternates"
    git --git-dir="$tmpgit" update-ref "$tag" "$commit"
    git --git-dir="$tmpgit" bundle create -q "$bundle" "$tag"
    rm -rf "$tmpgit"
    stage="$NODE\\release\\v$ver-dry"
    dest="$CLONE\\dist\\dry-run"             # never beside the real packages
    say "dry run: snapshot $(git rev-parse --short "$commit") packaged as v$ver, no tag"
  else
    git bundle create -q "$bundle" "$tag" || die "git bundle failed"
    stage="$NODE\\release\\v$ver"
    dest="$CLONE\\dist"
  fi
  ps "docker info --format '{{.ServerVersion}}' *> \$null; if (\$LASTEXITCODE) { 'Docker Desktop is not running on the Windows node (it starts at the logon of headless)'; exit 1 }" \
    | tee -a "$LOG" || return 1
  ps "if (Test-Path '$stage') { Remove-Item -Recurse -Force '$stage' }; New-Item -ItemType Directory -Force '$stage\\out' | Out-Null" >/dev/null \
    && scp -q "${SSH_OPTS[@]}" "$bundle" "$HOST:${stage//\\//}/ctrlgit.bundle" \
    || { rm -f "$bundle"; die "could not copy the bundle to Windows"; }
  rm -f "$bundle"
  # The job as a PowerShell script: docker's argument parsing and cmd's quoting do not mix.
  local job; job=$(mktemp --suffix=.ps1)
  cat > "$job" <<EOF
\$ErrorActionPreference = 'Continue'
docker run --rm --label ctrlgit-release=1 --platform linux/amd64 -v "${stage}:/src:ro" -v "${CLONE}\\scripts:/scripts:ro" -v "${stage}\\out:/out" -v ctrlgit-release-cargo:/opt/cargo -v ctrlgit-release-rustup:/opt/rustup -v ctrlgit-release-target:/work/target ubuntu:22.04 bash /scripts/release_linux.sh $ver
if (\$LASTEXITCODE) { "linux build failed: exit \$LASTEXITCODE"; exit 1 }
"=== arm64 deb on an emulated arm64 system"
\$check = 'set -e; export DEBIAN_FRONTEND=noninteractive; apt-get update -q >/dev/null; apt-get install -y /out/ctrlgit-v$ver-linux-aarch64.deb >/dev/null; uname -m; test -s /usr/share/licenses/ctrlgit/THIRD_PARTY_LICENSES.txt; ctrlgit --version'
docker run --rm --label ctrlgit-release=1 --platform linux/arm64 -v "${stage}\\out:/out:ro" ubuntu:22.04 bash -c \$check
if (\$LASTEXITCODE) { "arm64 smoke test failed: exit \$LASTEXITCODE (a dpkg error under qemu happened once and passed on the retry)"; exit 1 }
New-Item -ItemType Directory -Force '${dest}' | Out-Null
Remove-Item '${dest}\\ctrlgit-v$ver-linux-*' -ErrorAction SilentlyContinue
Copy-Item '${stage}\\out\\*' '${dest}\\' -Force
Get-ChildItem '${dest}\\ctrlgit-v$ver-linux-*' | ForEach-Object { "in ${dest}: " + \$_.Name }
"=== LINUX PACKAGES OK"
EOF
  scp -q "${SSH_OPTS[@]}" "$job" "$HOST:${stage//\\//}/job.ps1" || { rm -f "$job"; die "could not copy the job to Windows"; }
  rm -f "$job"
  logged ps "powershell -NoProfile -ExecutionPolicy Bypass -File '$stage\\job.ps1'; exit \$LASTEXITCODE" && rc=0 || rc=$?
  echo "win.sh: linux-packages exit $rc" | tee -a "$LOG"
  return "$rc"
}

# --- shot ----------------------------------------------------------------------------------------

DESK="$CLONE\\target\\desk"
DESK_SCP="$CLONE_SCP/target/desk"

# Says whether the desk agent is alive (heartbeat younger than 15 s) and can use the screen.
desk_status() {
  ps "\$f = '$DESK\\agent.json'; if (-not (Test-Path \$f)) { 'missing'; exit 0 }; \$a = Get-Content -Raw \$f | ConvertFrom-Json; \$age = [int]((Get-Date) - [datetime]\$a.time).TotalSeconds; 'age=' + \$age + ' usable=' + \$a.screenUsable + ' session=' + \$a.session + ' screen=' + \$a.screen; exit 0" | tr -d '\r'
}

desk_diagnose() {
  ps "'logged on:'; query user 2>&1; 'explorer sessions: ' + ((Get-Process explorer -ErrorAction SilentlyContinue | ForEach-Object SessionId) -join ','); 'LogonUI (locked) sessions: ' + ((Get-Process LogonUI -ErrorAction SilentlyContinue | ForEach-Object SessionId) -join ','); 'desk agent processes: ' + ((Get-CimInstance Win32_Process | Where-Object { \$_.Name -eq 'powershell.exe' -and \$_.ProcessId -ne \$PID -and \$_.CommandLine -like '*windows-desk-agent.ps1*' } | ForEach-Object { 'pid ' + \$_.ProcessId + ' session ' + \$_.SessionId }) -join ', '); \$t = Get-ScheduledTask -TaskName 'CtrlGit desk agent' -ErrorAction SilentlyContinue; if (\$t) { 'task: ' + \$t.State + ', last result ' + (Get-ScheduledTaskInfo -TaskName 'CtrlGit desk agent').LastTaskResult } else { 'task: not created' }; if (Test-Path '$DESK\\agent.log') { 'agent.log:'; Get-Content '$DESK\\agent.log' -Tail 5 }; exit 0" 2>&1 | tr -d '\r' | sed 's/^/  /'
}

# Dies unless the desk agent is alive and the screen usable. A dead agent (stopped, crashed, killed)
# is started again through its logon task: starting the task Matteo created changes nothing.
# Takes a queued job back, or tells the agent to stop a running one at its next step.
cancel_desk_job() {
  ps "Remove-Item -Force -ErrorAction SilentlyContinue '$DESK\\inbox\\$2.job'; if (-not (Test-Path '$1\\done')) { Set-Content '$1\\cancel' 'cancel' }; exit 0" >/dev/null 2>&1 || true
}

desk_ready() {
  local st age usable i
  for i in 1 2; do
    st=$(desk_status) || die "cannot reach the Windows node ($HOST)"
    age=$(sed -n 's/^age=\([-0-9]*\).*/\1/p' <<<"$st")
    [ -n "$age" ] && [ "$age" -le 15 ] && break
    if [ $i = 1 ] && ps "if (Get-ScheduledTask -TaskName 'CtrlGit desk agent' -ErrorAction SilentlyContinue) { Start-ScheduledTask -TaskName 'CtrlGit desk agent'; exit 0 } else { exit 1 }" >/dev/null; then
      say "the desk agent was not running (heartbeat: ${st:-none}): started its task, waiting"
      sleep 8
      continue
    fi
    say "the desk agent is not running on Windows (heartbeat: ${st:-none})"
    desk_diagnose >&2
    die "it starts with the scheduled task 'CtrlGit desk agent' at the logon of headless; if the task is missing, Matteo creates it (windows-node skill, Desk agent)"
  done
  usable=$(sed -n 's/.*usable=\([A-Za-z]*\).*/\1/p' <<<"$st")
  if [ "$usable" != True ]; then
    desk_diagnose >&2
    die "the desktop of the Windows node is locked or taken by RDP: no screenshot possible (windows-node skill)"
  fi
  say "desk agent alive ($st)"
}

do_shot() {
  local steps= repo= node_repo= release=0 build=1 holds=() id tmp st age usable exe timeout done_text rc=0 out
  while [ $# -gt 0 ]; do
    case "$1" in
      --repo) repo=${2:?}; shift 2 ;;
      --node-repo) check_arg "${2:?}"; node_repo=$2; shift 2 ;;
      --hold) check_arg "${2:?}"; holds+=("$2"); shift 2 ;;
      --release) release=1; shift ;;
      --no-build) build=0; shift ;;
      -*) die "usage: win.sh shot [<steps>] [--repo <dir> | --node-repo <folder>] [--hold <file>]... [--release] [--no-build]" ;;
      *) [ -z "$steps" ] || die "one steps file only"; steps=$1; shift ;;
    esac
  done
  [ -z "$steps" ] || { [[ $steps == /* ]] || steps="$CALLER_PWD/$steps"; [ -f "$steps" ] || die "no steps file $steps"; }
  [ -z "$repo" ] || { [[ $repo == /* ]] || repo="$CALLER_PWD/$repo"; [ -d "$repo/.git" ] || die "$repo is not a git repository"; }
  # A throwaway repository has no network remote: the app on Windows could push to it (credentials
  # live there). file:// and plain paths are fine.
  if [ -n "$repo" ]; then
    local bad
    bad=$(git -C "$repo" remote -v | awk '{ print $2 }' | sort -u | grep -Ev '^(file://|/|\.)' || true)
    [ -z "$bad" ] || die "$repo has a network remote ($bad): shot takes throwaway repositories only (remove it, or use a file:// one)"
  fi
  # A repository already on Windows (a benchmark's, too big to ship each time): under the clone's
  # target\ only, which syncs keep and nothing else uses; the same rule on its remotes.
  if [ -n "$node_repo" ]; then
    [ -z "$repo" ] || die "--repo and --node-repo: one repository only"
    [[ $node_repo == target/?* && $node_repo != *..* ]] \
      || die "--node-repo takes a folder under the Windows clone's target/ (e.g. target/bench/files100k)"
    node_repo="$CLONE\\${node_repo//\//\\}"
    ps "if (Test-Path -LiteralPath '$node_repo\\.git') { exit 0 } else { exit 1 }" >/dev/null \
      || die "no git repository at $node_repo on Windows"
    local nbad
    nbad=$(ps "git -C '$node_repo' remote -v; exit 0" | tr -d '\r' | awk '{ print $2 }' | sort -u \
      | grep -Ev '^(file://|/|\.|[A-Za-z]:)' || true)
    [ -z "$nbad" ] || die "$node_repo has a network remote ($nbad): shot takes throwaway repositories only"
  fi

  desk_ready                                    # fail fast, before a build that may take minutes

  if [ $release = 1 ]; then exe="$CLONE\\target\\release\\ctrlgit.exe"; else exe="$CLONE\\target\\debug\\ctrlgit.exe"; fi
  if [ $build = 1 ]; then
    if [ $release = 1 ]; then cargo_job build "cargo build --release --locked -p ctrlgit" || return $?
    else cargo_job build "cargo build --locked -p ctrlgit" || return $?; fi
    desk_ready                                  # again: the build took a while
  fi

  id="$(date +%Y%m%d-%H%M%S)-$$"
  tmp=$(mktemp -d)
  mkdir -p "$tmp/$id"
  if [ -n "$node_repo" ]; then
    :
  elif [ -n "$repo" ]; then
    tar -C "$repo" -cf "$tmp/repo.tar" . || die "could not pack $repo"
  else
    scripts/demo-repo.sh "$tmp/demo" >/dev/null || die "scripts/demo-repo.sh failed"
    tar -C "$tmp/demo" -cf "$tmp/repo.tar" .
  fi
  if [ -n "$steps" ]; then cp "$steps" "$tmp/$id/steps.txt"; else printf 'activate\nsleep 5000\nshot\n' > "$tmp/$id/steps.txt"; fi
  local jobdir="$DESK\\jobs\\$id" hold_json= h repo_win
  repo_win=${node_repo:-$jobdir\\repo}
  for h in "${holds[@]}"; do hold_json+="${hold_json:+, }\"${repo_win//\\/\\\\}\\\\${h//\//\\\\}\""; done
  cat > "$tmp/$id/run.json" <<EOF
{ "exe": "${exe//\\/\\\\}", "repo": "${repo_win//\\/\\\\}", "configDir": "${jobdir//\\/\\\\}\\\\cfg", "holdOpen": [${hold_json}] }
EOF
  # steps.txt for the reader of the job folder: count the time the agent may need.
  timeout=$(awk 'BEGIN { t = 120 } { $0 = tolower($0) } /^[ \t]*sleep[ \t]/ { t += int($2 / 1000) + 1; next } /^[ \t]*activate/ { t += 60; next } /^[ \t]*[a-z]/ { t += 5 } END { print t }' "$tmp/$id/steps.txt")

  ps "New-Item -ItemType Directory -Force '$DESK\\jobs' | Out-Null" >/dev/null \
    && scp -q -r "${SSH_OPTS[@]}" "$tmp/$id" "$HOST:$DESK_SCP/jobs/" \
    && { [ -n "$node_repo" ] || scp -q "${SSH_OPTS[@]}" "$tmp/repo.tar" "$HOST:$DESK_SCP/jobs/$id/repo.tar"; } \
    || { rm -rf "$tmp"; die "could not copy the job to Windows"; }
  rm -rf "$tmp"
  # Unpack the repository, then drop the job into the inbox (written aside, then renamed: the agent
  # never reads half a file).
  local unpack=
  [ -n "$node_repo" ] || unpack="New-Item -ItemType Directory -Force '$jobdir\\repo' | Out-Null; tar -xf '$jobdir\\repo.tar' -C '$jobdir\\repo'; if (\$LASTEXITCODE) { 'tar failed'; exit 1 }; Remove-Item '$jobdir\\repo.tar'; "
  ps "${unpack}New-Item -ItemType Directory -Force '$DESK\\inbox' | Out-Null; Set-Content -Path '$DESK\\inbox\\$id.tmp' -Value '$jobdir' -Encoding ascii; Move-Item '$DESK\\inbox\\$id.tmp' '$DESK\\inbox\\$id.job'" \
    || die "could not queue the job on Windows"
  say "job $id queued; waiting up to ${timeout}s for the desk agent"

  local t0=$SECONDS
  while :; do
    done_text=$(ps "if (Test-Path '$jobdir\\done') { Get-Content '$jobdir\\done' } else { '' }; exit 0" | tr -d '\r') || true
    [ -z "$done_text" ] || break
    if [ $((SECONDS - t0)) -gt "$timeout" ]; then
      desk_diagnose >&2
      cancel_desk_job "$jobdir" "$id"
      die "the desk agent did not finish job $id within ${timeout}s: cancelled"
    fi
    sleep 2
  done

  out="$ROOT/target/win-shots/$id"
  mkdir -p "$out"
  scp -q -r "${SSH_OPTS[@]}" "$HOST:$DESK_SCP/jobs/$id/shots" "$out/" 2>/dev/null || true
  for f in drive.log app.log app.err.log done; do
    scp -q "${SSH_OPTS[@]}" "$HOST:$DESK_SCP/jobs/$id/$f" "$out/" 2>/dev/null || true
  done
  # The job folder goes (its cfg\ can hold paths past 260 characters: delete through \\?\).
  ps "[System.IO.Directory]::Delete('\\\\?\\$jobdir', \$true); exit 0" >/dev/null 2>&1 || true

  echo "--- drive.log"; tr -d '\r' < "$out/drive.log" 2>/dev/null || true
  if [ -s "$out/app.err.log" ]; then echo "--- app.err.log (last lines)"; tr -d '\r' < "$out/app.err.log" | tail -15; fi
  echo "--- result: $done_text"
  ls -1 "$out"/shots/*.png 2>/dev/null || echo "(no screenshot)"
  echo "win.sh: job folder $out"
  [ "$done_text" = ok ] && [ -n "$(ls "$out"/shots/*.png 2>/dev/null)" ] || rc=1
  return $rc
}

fetch_dist() {
  local dir=${1:-} ver src=dist files f n=0
  [ -n "$dir" ] || die "usage: win.sh fetch <dir> [--version X.Y.Z] [--dry-run]"
  shift
  [[ $dir == /* ]] || dir="$CALLER_PWD/$dir"
  ver=$(workspace_version)
  while [ $# -gt 0 ]; do
    case "$1" in
      --version) ver=${2:?}; shift 2 ;;
      --dry-run) src='dist\dry-run'; shift ;;
      *) die "usage: win.sh fetch <dir> [--version X.Y.Z] [--dry-run]" ;;
    esac
  done
  check_arg "$ver"
  files=$(ps "Get-ChildItem '$CLONE\\$src' -File -Filter 'ctrlgit-v$ver-*' -Name -ErrorAction SilentlyContinue; exit 0" | tr -d '\r') \
    || die "cannot reach the Windows node ($HOST)"
  [ -n "$files" ] || die "no ctrlgit-v$ver-* in $CLONE\\$src"
  mkdir -p "$dir" || die "cannot create $dir"
  for f in $files; do
    scp -q "${SSH_OPTS[@]}" "$HOST:$CLONE_SCP/${src//\\//}/$f" "$dir/" || die "could not copy $f"
    echo "$dir/$f"; n=$((n + 1))
  done
  say "$n file(s) from $CLONE\\$src into $dir"
}

# --- main ----------------------------------------------------------------------------------------

CMD=${1:-}
[ -n "$CMD" ] || { sed -n '2,/^set -E/p' "$0" | sed '$d; s/^# \{0,1\}//'; exit 2; }
shift

case "$CMD" in
  sync|test|check|clippy|build|package|linux-packages|fetch|shot|run) ;;
  stop) stop_remote; exit ;;
  -h|--help|help) sed -n '2,/^set -E/p' "$0" | sed '$d; s/^# \{0,1\}//'; exit 0 ;;
  *) die "unknown command '$CMD' (win.sh help)" ;;
esac

take_lock
REMOTE_STARTED=1   # from here a signal stops what runs on Windows (nothing of another job: checked above)
start_log "$CMD" "$@"

case "$CMD" in
  sync) logged do_sync ;;
  test)
    docker_guard
    for a in "$@"; do check_arg "$a"; done
    if [ "${1:-}" != "" ] && [[ $1 == -* ]]; then
      line="cargo test --locked $*"
    else
      line="cargo test --workspace --locked --no-fail-fast${*:+ $*}"
    fi
    rc=0; cargo_job test "$line" || rc=$?
    test_summary
    exit "$rc" ;;
  check)  cargo_job check "cargo check --workspace --all-targets --locked" ;;
  clippy) cargo_job clippy "cargo clippy --workspace --all-targets --locked -- -D warnings" ;;
  build)
    case "${1:-}" in
      "") cargo_job build "cargo build --locked -p ctrlgit" ;;
      --release) cargo_job build "cargo build --release --locked -p ctrlgit" ;;
      *) die "usage: win.sh build [--release]" ;;
    esac ;;
  package)
    case "$#:${1:-}" in
      0:)
        release_checkout_or_die
        cargo_job package "powershell -NoProfile -ExecutionPolicy Bypass -File scripts\\package.ps1" ;;
      1:--dry-run)
        cargo_job package "powershell -NoProfile -ExecutionPolicy Bypass -File scripts\\package.ps1 -OutDir dist\\dry-run" ;;
      *) die "usage: win.sh package [--dry-run]" ;;
    esac ;;
  linux-packages) linux_packages "$@" ;;
  fetch) logged fetch_dist "$@" ;;
  shot) logged do_shot "$@" ;;
  run)
    [ $# -eq 1 ] || die "usage: win.sh run '<cmd.exe command line>'"
    logged in_clone "$1" ;;
esac
