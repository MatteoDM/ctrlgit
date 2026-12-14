//! The *Performance Report* (Help → Performance Report): what it reads off the window's thread
//! — the working tree's status timed with the in-process reader and with `git status`, the
//! tracked files, git, the system and the antivirus — and the short text it copies, with the
//! thresholds of criterion 3 of the 1.0 (`docs/reviews/PROPOSTA_CRITERI_1_0.md`) beside each
//! number. The window measures the rest (`ctrlgit-ui`, `app/perf_report.rs`).
//!
//! Nothing here writes to the repository: the reads are the refresh's own (`git status` with
//! `GIT_OPTIONAL_LOCKS=0`, so it does not rewrite the index), and the facts are read once.

use std::time::Duration;

/// Criterion 3: opening a repository of 100 000 tracked files until its graph is drawn.
pub const OPEN_LIMIT: Duration = Duration::from_secs(3);
/// Criterion 3: the status read again takes at most this many times `git status`.
pub const STATUS_RATIO_LIMIT: f64 = 1.2;
/// Criterion 3: no frame longer than this while the graph and the lists scroll.
pub const FRAME_LIMIT: Duration = Duration::from_millis(50);
/// Criterion 3: a click on a common action (stage, discard of a file, opening a diff) stops the
/// window for at most this long.
pub const CLICK_LIMIT: Duration = Duration::from_millis(100);
/// The size of repository the thresholds are set for.
pub const THRESHOLD_FILES: usize = 100_000;
/// How many times each status reader is timed (after one read of each that warms the caches).
pub const STATUS_RUNS: usize = 9;

/// Times of the same thing measured several times.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Samples(pub Vec<Duration>);

impl Samples {
    pub fn median(&self) -> Duration {
        let mut sorted = self.0.clone();
        sorted.sort();
        sorted.get(sorted.len() / 2).copied().unwrap_or_default()
    }

    pub fn max(&self) -> Duration {
        self.0.iter().max().copied().unwrap_or_default()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// The status of the working tree read by each reader, [`STATUS_RUNS`] times in turn; `Err`
/// with why a reader could not read it.
#[derive(Debug, Clone, PartialEq)]
pub struct StatusTimes {
    pub in_process: Result<Samples, String>,
    pub git: Result<Samples, String>,
}

/// Times the in-process status reader (`inproc::status_porcelain`, what the refresh runs)
/// against `git status` (`repo::working_status_with_git`, the refresh's fallback), one after
/// the other `runs` times, after one untimed read of each. `stop` is asked between reads (the
/// report's *Cancel*: `None` then), `read_done` after each one.
pub fn time_status_reads(
    root: &str,
    runs: usize,
    stop: &dyn Fn() -> bool,
    read_done: &dyn Fn(),
) -> Option<StatusTimes> {
    use std::time::Instant;
    let in_process =
        || crate::git::inproc::status_porcelain(root).map_err(|e| scrub(&e.to_string(), root));
    let git =
        || crate::repo::working_status_with_git(root).map_err(|e| scrub(&e.to_string(), root));
    // Warm: the first read opens the repository and fills the system's file cache.
    let mut in_process_times = in_process().map(|_| Vec::new());
    let mut git_times = git().map(|_| Vec::new());
    for _ in 0..runs {
        if stop() {
            return None;
        }
        if let Ok(times) = in_process_times.as_mut() {
            let started = Instant::now();
            match in_process() {
                Ok(_) => times.push(started.elapsed()),
                Err(e) => in_process_times = Err(e),
            }
        }
        read_done();
        if let Ok(times) = git_times.as_mut() {
            let started = Instant::now();
            match git() {
                Ok(_) => times.push(started.elapsed()),
                Err(e) => git_times = Err(e),
            }
        }
        read_done();
    }
    Some(StatusTimes {
        in_process: in_process_times.map(Samples),
        git: git_times.map(Samples),
    })
}

/// What the report says of the machine and the repository, read once on its thread.
#[derive(Debug, Clone, PartialEq)]
pub struct Facts {
    /// `git --version`, or why it could not be asked.
    pub git: String,
    /// The system: "Windows 11 Pro 10.0.22631", "Arch Linux (kernel 6.12.1)".
    pub system: String,
    /// The processor and how many threads it runs.
    pub cpu: String,
    /// The antivirus products and the state of their protection (Windows); empty elsewhere.
    pub antivirus: Vec<String>,
    /// The index: files tracked, sparse or not, its first regular file.
    pub tracked: Result<crate::git::inproc::TrackedFiles, String>,
    /// The git settings that change how fast `git status` is: `core.fscache=true ...`.
    pub git_settings: String,
    /// Who reads the refresh's status here.
    pub status_reader: StatusReader,
}

/// Who reads the refresh's status in this repository.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StatusReader {
    /// The in-process reader, the one the report compares with `git status`.
    #[default]
    InProcess,
    /// `git status`: the in-process reads are off in Settings.
    Git,
    /// The faster of the two, timed by the refresh itself (a sparse index).
    Faster,
}

impl StatusReader {
    fn said(self) -> &'static str {
        match self {
            StatusReader::InProcess => "in process",
            StatusReader::Git => "git status (in-process reads are off in Settings)",
            StatusReader::Faster => "the faster of the two, timed here (sparse index)",
        }
    }
}

/// The git settings that change what each status reader costs, as `key=value`, `-` for unset.
const SPEED_SETTINGS: &[&str] = &[
    "core.fscache",
    "core.untrackedCache",
    "core.fsmonitor",
    "index.sparse",
    "feature.manyFiles",
];

/// Reads [`Facts`] of the repository at `root` and of the machine: `git --version`, the index,
/// a few settings in process, and on Windows one PowerShell for the system, the processor and
/// the antivirus. On the report's thread, once.
pub fn read_facts(root: &str) -> Facts {
    let git = match crate::ops::check_git_installation() {
        crate::ops::GitInstallation::Ready { version } => version,
        crate::ops::GitInstallation::Old { version } => format!("{version} (older than tested)"),
        // Its reason can name the configured path of git.
        crate::ops::GitInstallation::Missing { .. } => "git not found".to_string(),
    };
    let tracked = crate::git::inproc::tracked_files(root)
        .map_err(|e| scrub(&e.to_string(), root))
        .or_else(|in_process| tracked_files_with_git(root).ok_or(in_process));
    let git_settings = SPEED_SETTINGS
        .iter()
        .map(|key| {
            let value = crate::git::inproc::config_string(root, key)
                .ok()
                .flatten()
                .map_or_else(|| "-".to_string(), |value| setting_said(&value));
            format!("{key}={value}")
        })
        .collect::<Vec<_>>()
        .join(" ");
    let sparse_index = crate::git::inproc::config_string(root, "index.sparse")
        .ok()
        .flatten()
        .is_some_and(|value| crate::ops::is_true(&value));
    let status_reader = if !crate::git::inproc::enabled() {
        StatusReader::Git
    } else if sparse_index {
        StatusReader::Faster
    } else {
        StatusReader::InProcess
    };
    let machine = machine();
    Facts {
        git,
        system: machine.system,
        cpu: machine.cpu,
        antivirus: machine.antivirus,
        tracked,
        git_settings,
        status_reader,
    }
}

/// A setting's value as the report says it: a boolean as git reads it, anything else (the path
/// of an fsmonitor hook, a number) only as "set", so the text names no file.
fn setting_said(value: &str) -> String {
    let value = value.trim();
    if crate::ops::is_true(value) {
        "true".to_string()
    } else if ["false", "no", "off", "0", ""].contains(&value.to_ascii_lowercase().as_str()) {
        "false".to_string()
    } else {
        "set".to_string()
    }
}

/// `text` (an error of git or of the in-process reader) without the repository's path, its git
/// folders or the user's home folder in it: the report names no file or folder. A linked
/// worktree's git folder lies in the main working tree's (`…/main/.git/worktrees/wt`), and git
/// and gix name it when its index cannot be read (the release review of 0.31, minor 15).
fn scrub(text: &str, root: &str) -> String {
    let git_dirs = crate::git::gitdir::resolve_git_dirs(std::path::Path::new(root));
    let mut folders: Vec<(String, &str)> = Vec::new();
    if let Some(dirs) = &git_dirs {
        for dir in [&dirs.git_dir, &dirs.common_dir] {
            // `<root>/.git` stays `<repository>/.git`.
            if !dir.starts_with(root) {
                folders.push((as_written(dir), "<repository's git folder>"));
            }
        }
        // The main working tree that holds a linked worktree's git folder.
        if let Some(main) = dirs
            .common_dir
            .file_name()
            .filter(|name| *name == ".git")
            .and(dirs.common_dir.parent())
            .filter(|main| !std::path::Path::new(root).starts_with(main))
        {
            folders.push((as_written(main), "<main working tree>"));
        }
    }
    scrub_places(
        text,
        std::iter::once((root.to_string(), "<repository>"))
            .chain(folders)
            .chain(
                ["HOME", "USERPROFILE"]
                    .iter()
                    .filter_map(std::env::var_os)
                    .map(|home| (home.to_string_lossy().to_string(), "~")),
            ),
    )
}

/// `path` as git and a user write it: without the `\\?\` that `canonicalize` puts before a
/// Windows path (git prints `C:/Users/…`, not `\\?\C:\Users\…`).
fn as_written(path: &std::path::Path) -> String {
    let path = path.to_string_lossy();
    match path.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}"),
        None => path.strip_prefix(r"\\?\").unwrap_or(&path).to_string(),
    }
}

/// `text` with each place replaced by what it is said as, the longest place first.
fn scrub_places<'a>(text: &str, places: impl Iterator<Item = (String, &'a str)>) -> String {
    let mut out = text.to_string();
    let mut both = Vec::new();
    // Git for Windows prints `D:/src/proj`, the window holds `D:\src\proj`, and an error that
    // quotes a path in Rust's debug form (gix's, `"D:\\src\\proj"`) doubles each backslash: the
    // three forms (the targeted review of 0.32, minor 12).
    for (place, said) in places {
        both.push((place.replace('\\', "/"), said));
        let backslashed = place.replace('/', "\\");
        both.push((backslashed.replace('\\', "\\\\"), said));
        both.push((backslashed, said));
    }
    // The longest first: the repository inside the home is said as `<repository>`, not `~/…`,
    // and a linked worktree's git folder before the main one's that holds it.
    both.sort_by_key(|(place, _)| std::cmp::Reverse(place.len()));
    for (place, said) in both {
        if place.len() > 1 {
            out = out.replace(&place, said);
        }
    }
    out
}

/// The files tracked, counted from `git ls-files -z` when the in-process reads are off.
fn tracked_files_with_git(root: &str) -> Option<crate::git::inproc::TrackedFiles> {
    // `-t -s`: "H 100644 <id> 0\t<path>"; `H` is a file of the working tree (`S` a
    // skip-worktree one), its mode a regular file's (not a submodule's or a link's).
    let listed = crate::git::exec::git_exec(root, &["ls-files", "-z", "-t", "-s"]).ok()?;
    let mut paths = std::collections::HashSet::new();
    let mut first_file = None;
    for entry in listed.split('\0').filter(|entry| !entry.is_empty()) {
        let Some((info, path)) = entry.split_once('\t') else {
            continue;
        };
        paths.insert(path);
        let mut info = info.split(' ');
        let (tag, mode, _, stage) = (info.next(), info.next(), info.next(), info.next());
        if first_file.is_none()
            && tag == Some("H")
            && matches!(mode, Some("100644" | "100755"))
            && stage == Some("0")
        {
            first_file = Some(path.to_string());
        }
    }
    Some(crate::git::inproc::TrackedFiles {
        count: paths.len(),
        sparse: false,
        first_file,
    })
}

/// The system, the processor and the antivirus.
#[derive(Debug, Clone, Default, PartialEq)]
struct Machine {
    system: String,
    cpu: String,
    antivirus: Vec<String>,
}

fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

#[cfg(windows)]
fn machine() -> Machine {
    // One PowerShell for all of it: each process start is what the antivirus slows.
    // `root/SecurityCenter2` lists the antivirus products Windows knows of (Windows clients
    // only), `Get-MpComputerStatus` Defender's own state.
    const SCRIPT: &str = "$ErrorActionPreference = 'SilentlyContinue'; \
        [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false; \
        $os = Get-CimInstance Win32_OperatingSystem; \
        if ($os) { 'os|' + $os.Caption + '|' + $os.Version }; \
        $cpu = Get-CimInstance Win32_Processor | Select-Object -First 1; \
        if ($cpu) { 'cpu|' + $cpu.Name.Trim() }; \
        Get-CimInstance -Namespace root/SecurityCenter2 -ClassName AntivirusProduct | \
            ForEach-Object { 'av|' + $_.displayName + '|' + $_.productState }; \
        $mp = Get-MpComputerStatus; \
        if ($mp) { 'defender|' + $mp.RealTimeProtectionEnabled + '|' + $mp.AMRunningMode }";
    let mut command = std::process::Command::new("powershell.exe");
    command
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            SCRIPT,
        ])
        .stdin(std::process::Stdio::null());
    crate::git::exec::hide_console_window(&mut command);
    let output = output_within(command, Duration::from_secs(30));
    let mut machine = parse_windows_machine(&output.unwrap_or_default());
    if machine.system.is_empty() {
        machine.system = "Windows".to_string();
    }
    if machine.antivirus.is_empty() {
        machine
            .antivirus
            .push("not read (root/SecurityCenter2 and Defender did not answer)".to_string());
    }
    machine.cpu = with_threads(&machine.cpu);
    machine
}

/// The output of `command`, or `None` when it fails or takes longer than `limit` (then it is
/// stopped): a PowerShell that a policy holds must not hold the report.
#[cfg(windows)]
fn output_within(mut command: std::process::Command, limit: Duration) -> Option<String> {
    use std::io::Read;
    let mut child = command
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        // Bytes, then lossy: a name in another code page loses a letter, not the whole output.
        let mut bytes = Vec::new();
        let _ = stdout.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    });
    let started = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < limit => {
                std::thread::sleep(Duration::from_millis(50));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    reader.join().ok()
}

#[cfg(target_os = "linux")]
fn machine() -> Machine {
    let release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let name = release
        .lines()
        .find_map(|line| line.strip_prefix("PRETTY_NAME="))
        .map(|name| name.trim_matches('"').to_string())
        .unwrap_or_else(|| "Linux".to_string());
    let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    let cpu = std::fs::read_to_string("/proc/cpuinfo")
        .unwrap_or_default()
        .lines()
        .find_map(|line| {
            let (key, value) = line.split_once(':')?;
            (key.trim() == "model name").then(|| value.trim().to_string())
        })
        .unwrap_or_default();
    Machine {
        system: format!("{name} (kernel {})", kernel.trim()),
        cpu: with_threads(&cpu),
        antivirus: Vec::new(),
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
fn machine() -> Machine {
    let mut command = std::process::Command::new("sw_vers");
    command
        .arg("-productVersion")
        .stdin(std::process::Stdio::null());
    let version = command
        .output()
        .ok()
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
        .unwrap_or_default();
    Machine {
        system: format!("{} {version}", std::env::consts::OS),
        cpu: with_threads(""),
        antivirus: Vec::new(),
    }
}

fn with_threads(cpu: &str) -> String {
    if cpu.is_empty() {
        format!("{} threads", threads())
    } else {
        format!("{cpu}, {} threads", threads())
    }
}

/// What the PowerShell of [`machine`] printed, a fact a line (`kind|value|...`): the system,
/// the processor, each antivirus with whether it is on (bit `0x1000` of its `productState`) and
/// its signatures out of date (`0x10`), and Defender's real-time protection.
#[cfg_attr(not(windows), allow(dead_code))]
fn parse_windows_machine(output: &str) -> Machine {
    let mut machine = Machine::default();
    // A byte-order mark, if one is written, is not part of the first line.
    let output = output.trim_start_matches('\u{feff}');
    for line in output.lines().map(str::trim) {
        let mut parts = line.split('|');
        match (parts.next(), parts.next(), parts.next()) {
            (Some("os"), Some(caption), version) => {
                machine.system = match version.filter(|v| !v.is_empty()) {
                    Some(version) => format!("{} {version}", caption.trim()),
                    None => caption.trim().to_string(),
                };
            }
            (Some("cpu"), Some(name), _) => machine.cpu = name.trim().to_string(),
            (Some("av"), Some(name), state) => {
                let state = state.and_then(|state| state.trim().parse::<u32>().ok());
                machine.antivirus.push(match state {
                    Some(state) => format!(
                        "{} ({}{})",
                        name.trim(),
                        if state & 0x1000 != 0 { "on" } else { "off" },
                        if state & 0x10 != 0 {
                            ", signatures out of date"
                        } else {
                            ""
                        }
                    ),
                    None => name.trim().to_string(),
                });
            }
            (Some("defender"), Some(real_time), mode) => {
                let on = real_time.trim().eq_ignore_ascii_case("true");
                let mode = mode
                    .map(str::trim)
                    .filter(|mode| !mode.is_empty())
                    .map(|mode| format!(", {mode} mode"))
                    .unwrap_or_default();
                machine.antivirus.push(format!(
                    "Defender real-time protection {}{mode}",
                    if on { "on" } else { "off" }
                ));
            }
            _ => {}
        }
    }
    machine
}

/// The frames timed while the report scrolled a view.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Frames {
    pub count: usize,
    /// The longest frame: the window's code and its drawing, without the wait for the screen.
    pub worst: Duration,
    pub p90: Duration,
    /// The longest time between two frames (drawing and the wait for the screen included).
    pub longest_gap: Duration,
}

impl Frames {
    /// The statistics of these frame times and the gaps between the frames.
    pub fn of(times: &[Duration], gaps: &[Duration]) -> Option<Self> {
        if times.is_empty() {
            return None;
        }
        let mut sorted = times.to_vec();
        sorted.sort();
        Some(Frames {
            count: sorted.len(),
            worst: *sorted.last().unwrap_or(&Duration::ZERO),
            p90: sorted[(sorted.len() * 9 / 10).min(sorted.len() - 1)],
            longest_gap: gaps.iter().max().copied().unwrap_or_default(),
        })
    }
}

/// A click timed by the report: how long the window stopped from the click until what it
/// opens is on screen (or its job is queued).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Click {
    /// The worst over the runs: the click's own code on the window's thread.
    pub handler: Duration,
    /// The worst over the runs: the longest frame from the click until it settled.
    pub worst_frame: Duration,
    /// Until what the click opens is drawn (a diff), when it opens something.
    pub until_shown: Option<Duration>,
    /// What it was done on and what else was timed, said after the numbers.
    pub detail: String,
}

impl Click {
    /// How long the window stopped: its longest frame, the click's code included.
    pub fn stopped(&self) -> Duration {
        self.handler.max(self.worst_frame)
    }
}

/// Everything the report found; what was not measured is `None` and said so.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    /// "0.31.0, release build".
    pub ctrlgit: String,
    pub facts: Option<Facts>,
    pub commits_loaded: usize,
    pub changes_listed: usize,
    pub open: Option<Samples>,
    pub status: Option<StatusTimes>,
    pub graph_frames: Option<Frames>,
    pub list_frames: Option<Frames>,
    pub stage: Option<Click>,
    pub discard: Option<Click>,
    pub diff: Option<Click>,
    /// The refresh a stage or a discard ends with (an incremental one, run without them).
    pub refresh_after: Option<Click>,
    /// Anything that could not be measured, and why.
    pub notes: Vec<String>,
}

/// `1 234` ms or `1.2` ms: whole milliseconds from 10 on.
pub fn ms(duration: Duration) -> String {
    let ms = duration.as_secs_f64() * 1000.0;
    if ms >= 10.0 {
        format!("{ms:.0} ms")
    } else {
        format!("{ms:.1} ms")
    }
}

/// `value` with `decimals` decimals, or more when that many would write a value whose verdict
/// against `limit` is not the value's own: "100.4 ms" against 100 ms, never "100 ms" and *FAIL*
/// (the release review of 0.31, minor 25), and "44.96 ms" against 50 ms, never "45 ms" and
/// *pass* where 45 ms is *near* (the targeted review of 0.32, minor 13).
fn beside_limit(value: f64, limit: f64, decimals: usize) -> String {
    let mut decimals = decimals;
    let rounded = |decimals: usize| {
        let scale = 10f64.powi(decimals as i32);
        (value * scale).round() / scale
    };
    let verdict = Verdict::of(value, limit);
    while Verdict::of(rounded(decimals), limit) != verdict && decimals < 6 {
        decimals += 1;
    }
    format!("{value:.decimals$}")
}

/// A duration against a limit in milliseconds, as [`ms`] writes it unless that would hide
/// that it is over the limit.
fn ms_beside(duration: Duration, limit: Duration) -> String {
    let value = duration.as_secs_f64() * 1000.0;
    let decimals = if value >= 10.0 { 0 } else { 1 };
    format!(
        "{} ms",
        beside_limit(value, limit.as_secs_f64() * 1000.0, decimals)
    )
}

fn seconds(duration: Duration) -> String {
    format!("{:.2} s", duration.as_secs_f64())
}

/// `100,001`.
pub fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A measure passes while it is within this share of its limit; from there to the limit it is
/// [`Verdict::Near`].
pub const NEAR_SHARE: f64 = 0.9;

/// How a measure stands against its limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    /// Within the limit, but less than a tenth under it: it passes.
    Near,
    Fail,
}

impl Verdict {
    /// `value` against `limit`, both in the same unit. A value that is not a number fails: no
    /// measure can be one today, and one that could would pass every comparison below
    /// (the targeted review of 0.32, minor 14).
    pub fn of(value: f64, limit: f64) -> Self {
        // 90 % of 50 ms is 0.045000000000000005 s in floating point: a tolerance far below
        // any digit the report writes keeps 45 ms *near*, as 90 % says.
        if value > limit || value.is_nan() || limit.is_nan() {
            Verdict::Fail
        } else if value >= limit * NEAR_SHARE - limit.abs() * 1e-9 {
            Verdict::Near
        } else {
            Verdict::Pass
        }
    }

    /// The word the report writes: "pass", "near" or "FAIL".
    pub fn word(self) -> &'static str {
        match self {
            Verdict::Pass => "pass",
            Verdict::Near => "near",
            Verdict::Fail => "FAIL",
        }
    }
}

/// One line of the report's table: a measure with its value, its limit and its verdict, or the
/// heading of a measure of several parts (no value).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Row {
    /// "1. Open until the graph is drawn", or a part: "graph (180 frames)".
    pub measure: String,
    /// A part of the measure above it (graph, lists; stage, discard, …): indented.
    pub part: bool,
    pub value: String,
    pub limit: String,
    /// `None` for a heading and for what was not measured.
    pub verdict: Option<Verdict>,
    /// How the value was found, a line each, under the row.
    pub details: Vec<String>,
}

/// The report as the window shows it and the clipboard gets it, laid out once.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Shown {
    /// "Criterion 3 of CtrlGit 1.0, set for 100,000 tracked files".
    pub scope: String,
    pub rows: Vec<Row>,
    /// What it was measured on: ("Git", "git version 2.47.1"), …
    pub context: Vec<(&'static str, String)>,
    /// How it was measured, a line each.
    pub how: Vec<String>,
    /// What could not be measured, and why.
    pub notes: Vec<String>,
}

/// The table's column headings.
pub const COLUMNS: [&str; 4] = ["Measure", "Value", "Limit", "Result"];
/// The headings of the blocks after the table.
pub const CONTEXT: &str = "Context";
pub const HOW: &str = "How it was measured";
pub const NOTES: &str = "Notes";
/// The report's last line.
pub const NOTHING_CHANGED: &str = "Nothing in the repository was changed: stage and discard were timed up to the job queue \
     and not run.";

/// How far a part's name and a row's details are indented in the copied text.
const PART_INDENT: &str = "   ";
const DETAIL_INDENT: &str = "     ";

impl Row {
    fn heading(measure: &str) -> Self {
        Row {
            measure: measure.to_string(),
            ..Row::default()
        }
    }

    fn not_measured(measure: &str, limit: String) -> Self {
        Row {
            measure: measure.to_string(),
            value: "not measured".to_string(),
            limit,
            ..Row::default()
        }
    }

    /// The result column: the verdict's word, or "-" when there is none to give.
    pub fn result(&self) -> &'static str {
        match (self.verdict, self.value.is_empty()) {
            (Some(verdict), _) => verdict.word(),
            (None, true) => "",
            (None, false) => "-",
        }
    }
}

impl Report {
    /// The report laid out as a table, then its context: what the window draws and
    /// [`Shown::text`] writes.
    pub fn shown(&self) -> Shown {
        let facts = self.facts.as_ref();
        let tracked = facts.and_then(|facts| facts.tracked.as_ref().ok());
        let scope = format!(
            "Criterion 3 of CtrlGit 1.0, set for {} tracked files{}",
            thousands(THRESHOLD_FILES),
            tracked.map_or(String::new(), |tracked| {
                if tracked.count < THRESHOLD_FILES / 2 {
                    format!(" (this repository has {})", thousands(tracked.count))
                } else {
                    String::new()
                }
            })
        );
        let mut rows = Vec::new();

        // 1. The open.
        const OPEN: &str = "1. Open until the graph is drawn";
        rows.push(match &self.open {
            Some(open) if !open.is_empty() => Row {
                measure: OPEN.to_string(),
                value: seconds_beside(open.median(), OPEN_LIMIT),
                limit: seconds(OPEN_LIMIT),
                verdict: Some(Verdict::of(
                    open.median().as_secs_f64(),
                    OPEN_LIMIT.as_secs_f64(),
                )),
                details: vec![format!(
                    "median of {}, max {}",
                    open.len(),
                    seconds(open.max())
                )],
                ..Row::default()
            },
            _ => Row::not_measured(OPEN, seconds(OPEN_LIMIT)),
        });

        // 2. The status.
        const STATUS: &str = "2. Status read again";
        let ratio_limit = format!("{STATUS_RATIO_LIMIT} ×");
        rows.push(match &self.status {
            Some(StatusTimes {
                in_process: Ok(ours),
                git: Ok(git),
            }) if !ours.is_empty() && !git.is_empty() => {
                let ratio = ours.median().as_secs_f64() / git.median().as_secs_f64().max(1e-9);
                let mut details = vec![format!(
                    "in process {} against git status {}: medians of {}, max {} and {}",
                    ms(ours.median()),
                    ms(git.median()),
                    ours.len(),
                    ms(ours.max()),
                    ms(git.max())
                )];
                // The release review of 0.31, minor 16: the verdict is the in-process reader's,
                // which the refresh may not use here.
                if facts.is_some_and(|facts| facts.status_reader == StatusReader::Faster) {
                    details.push(
                        "the in-process reader against git status; with the sparse index the \
                         refresh uses the faster of the two"
                            .to_string(),
                    );
                }
                Row {
                    measure: STATUS.to_string(),
                    value: format!("{} ×", beside_limit(ratio, STATUS_RATIO_LIMIT, 2)),
                    limit: ratio_limit,
                    verdict: Some(Verdict::of(ratio, STATUS_RATIO_LIMIT)),
                    details,
                    ..Row::default()
                }
            }
            Some(StatusTimes { in_process, git }) => {
                let side = |name: &str, times: &Result<Samples, String>| match times {
                    Ok(times) if !times.is_empty() => {
                        format!("{name} {} (median of {})", ms(times.median()), times.len())
                    }
                    Ok(_) => format!("{name} not timed"),
                    Err(e) => format!("{name} could not read it ({e})"),
                };
                Row {
                    measure: STATUS.to_string(),
                    value: "not compared".to_string(),
                    limit: ratio_limit,
                    details: vec![side("in process", in_process), side("git status", git)],
                    ..Row::default()
                }
            }
            None => Row::not_measured(STATUS, ratio_limit),
        });

        // 3. The frames.
        const FRAMES: &str = "3. Scrolling, the longest frame";
        let frames: Vec<(&str, &Frames)> =
            [("graph", &self.graph_frames), ("lists", &self.list_frames)]
                .into_iter()
                .filter_map(|(name, frames)| frames.as_ref().map(|f| (name, f)))
                .collect();
        if frames.is_empty() {
            rows.push(Row::not_measured(FRAMES, ms(FRAME_LIMIT)));
        } else {
            rows.push(Row::heading(FRAMES));
            for (name, f) in frames {
                rows.push(Row {
                    measure: format!("{name} ({} frames)", thousands(f.count)),
                    part: true,
                    value: ms_beside(f.worst, FRAME_LIMIT),
                    limit: ms(FRAME_LIMIT),
                    verdict: Some(Verdict::of(
                        f.worst.as_secs_f64(),
                        FRAME_LIMIT.as_secs_f64(),
                    )),
                    details: Vec::new(),
                });
            }
        }

        // 4. The clicks.
        const CLICKS: &str = "4. Clicks, the window stopped at most";
        let clicks: Vec<(&str, &Click)> = [
            ("stage", &self.stage),
            ("discard", &self.discard),
            ("diff", &self.diff),
            ("the refresh after them", &self.refresh_after),
        ]
        .into_iter()
        .filter_map(|(name, click)| click.as_ref().map(|c| (name, c)))
        .collect();
        if clicks.is_empty() {
            rows.push(Row::not_measured(CLICKS, ms(CLICK_LIMIT)));
        } else {
            rows.push(Row::heading(CLICKS));
            for (name, click) in &clicks {
                rows.push(Row {
                    measure: name.to_string(),
                    part: true,
                    value: ms_beside(click.stopped(), CLICK_LIMIT),
                    limit: ms(CLICK_LIMIT),
                    verdict: Some(Verdict::of(
                        click.stopped().as_secs_f64(),
                        CLICK_LIMIT.as_secs_f64(),
                    )),
                    details: Vec::new(),
                });
            }
        }

        // The context.
        let mut context = vec![("CtrlGit", self.ctrlgit.clone())];
        if let Some(facts) = facts {
            context.extend([
                ("Git", facts.git.clone()),
                ("System", facts.system.clone()),
                ("Processor", facts.cpu.clone()),
            ]);
            if !facts.antivirus.is_empty() {
                context.push(("Antivirus", facts.antivirus.join("; ")));
            }
        }
        let files = match (tracked, facts.map(|f| &f.tracked)) {
            (Some(tracked), _) => format!(
                "{} tracked files{}",
                thousands(tracked.count),
                if tracked.sparse {
                    " (sparse index)"
                } else {
                    ""
                }
            ),
            (None, Some(Err(e))) => format!("tracked files not counted ({e})"),
            _ => "tracked files not counted".to_string(),
        };
        context.push((
            "Repository",
            format!(
                "{files}; {} commits loaded, {} changes",
                thousands(self.commits_loaded),
                thousands(self.changes_listed)
            ),
        ));
        if let Some(facts) = facts {
            context.push(("Git settings", facts.git_settings.clone()));
            context.push(("Status read by", facts.status_reader.said().to_string()));
        }

        // How.
        let mut how = Vec::new();
        for (name, click) in &clicks {
            if !click.detail.is_empty() {
                how.push(format!("{name}: {}", click.detail));
            }
        }
        if self.status.is_some() {
            how.push(
                "git status run as CtrlGit runs it (core.fsmonitor=false, no optional locks), \
                 after one untimed read of each"
                    .to_string(),
            );
        }
        if let Some(graph) = &self.graph_frames {
            how.push(format!(
                "longest gap between frames while scrolling the graph {}, p90 frame {}",
                ms(graph.longest_gap),
                ms(graph.p90)
            ));
        }

        Shown {
            scope,
            rows,
            context,
            how,
            notes: self.notes.clone(),
        }
    }

    /// The report as the clipboard gets it: [`Shown::text`].
    pub fn text(&self) -> String {
        self.shown().text()
    }
}

/// A duration against a limit in seconds: [`seconds`], unless that would hide that it is over.
fn seconds_beside(duration: Duration, limit: Duration) -> String {
    format!(
        "{} s",
        beside_limit(duration.as_secs_f64(), limit.as_secs_f64(), 2)
    )
}

/// `text` (a git error can hold several lines) with its lines after the first under the first.
fn indented(text: &str, indent: &str) -> String {
    text.trim_end().replace('\n', &format!("\n{indent}"))
}

/// `text` padded with spaces to `width` characters.
fn padded(text: &str, width: usize) -> String {
    format!(
        "{text}{}",
        " ".repeat(width.saturating_sub(text.chars().count()))
    )
}

impl Shown {
    /// Plain text with the table's columns aligned (in a fixed-width font), to paste in a chat:
    /// the title, the scope, the table, then the context, how it was measured and the notes.
    pub fn text(&self) -> String {
        let name = |row: &Row| {
            if row.part {
                format!("{PART_INDENT}{}", row.measure)
            } else {
                row.measure.clone()
            }
        };
        // A heading has no value: its name may run into the columns.
        let widths = [
            self.rows
                .iter()
                .filter(|row| !row.value.is_empty())
                .map(|row| name(row).chars().count())
                .chain([COLUMNS[0].len()])
                .max()
                .unwrap_or_default(),
            self.rows
                .iter()
                .map(|row| row.value.chars().count())
                .chain([COLUMNS[1].len()])
                .max()
                .unwrap_or_default(),
            self.rows
                .iter()
                .map(|row| row.limit.chars().count())
                .chain([COLUMNS[2].len()])
                .max()
                .unwrap_or_default(),
            COLUMNS[3].len(),
        ];
        let line = |cells: [&str; 4]| {
            let mut out = String::new();
            for (i, cell) in cells.iter().enumerate() {
                if i + 1 == cells.len() {
                    out.push_str(cell);
                } else {
                    out.push_str(&padded(cell, widths[i]));
                    out.push_str("  ");
                }
            }
            out.trim_end().to_string()
        };

        let mut out = format!("CtrlGit Performance Report\n{}\n\n", self.scope);
        out.push_str(&line(COLUMNS));
        out.push('\n');
        out.push_str(&line(
            widths
                .map(|width| "-".repeat(width))
                .each_ref()
                .map(String::as_str),
        ));
        out.push('\n');
        for row in &self.rows {
            if row.value.is_empty() {
                out.push_str(&name(row));
            } else {
                out.push_str(&line([&name(row), &row.value, &row.limit, row.result()]));
            }
            out.push('\n');
            for detail in &row.details {
                out.push_str(&format!(
                    "{DETAIL_INDENT}{}\n",
                    indented(detail, DETAIL_INDENT)
                ));
            }
        }

        out.push_str(&format!("\n{CONTEXT}\n"));
        let key_width = self
            .context
            .iter()
            .map(|(key, _)| key.len())
            .max()
            .unwrap_or_default();
        for (key, value) in &self.context {
            let under = " ".repeat(2 + key_width + 2);
            out.push_str(&format!(
                "  {}  {}\n",
                padded(key, key_width),
                indented(value, &under)
            ));
        }
        for (heading, lines) in [(HOW, &self.how), (NOTES, &self.notes)] {
            if !lines.is_empty() {
                out.push_str(&format!("\n{heading}\n"));
                for line in lines {
                    out.push_str(&format!("  - {}\n", indented(line, "    ")));
                }
            }
        }
        out.push_str(&format!("\n{NOTHING_CHANGED}\n"));
        out
    }
}

#[cfg(test)]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
mod tests {
    use super::*;

    fn ms_(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn samples_give_the_median_and_the_max() {
        let samples = Samples(vec![ms_(30), ms_(10), ms_(20), ms_(90), ms_(40)]);
        assert_eq!(samples.median(), ms_(30));
        assert_eq!(samples.max(), ms_(90));
        assert_eq!(Samples::default().median(), Duration::ZERO);
    }

    #[test]
    fn numbers_are_written_for_a_chat() {
        assert_eq!(thousands(100_001), "100,001");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1_000), "1,000");
        assert_eq!(ms(Duration::from_micros(4_150)), "4.2 ms");
        assert_eq!(ms(ms_(188)), "188 ms");
    }

    #[test]
    fn the_antivirus_and_the_system_are_read_from_the_powershell_lines() {
        let machine = parse_windows_machine(
            "os|Microsoft Windows 11 Pro|10.0.22631\r\n\
             cpu|13th Gen Intel(R) Core(TM) i7-1365U  \r\n\
             av|Contoso Endpoint|266240\r\n\
             av|Microsoft Defender Antivirus|393472\r\n\
             av|Old Shield|266256\r\n\
             defender|False|Passive\r\n",
        );
        assert_eq!(machine.system, "Microsoft Windows 11 Pro 10.0.22631");
        assert_eq!(machine.cpu, "13th Gen Intel(R) Core(TM) i7-1365U");
        assert_eq!(
            machine.antivirus,
            vec![
                // 266240 = 0x041000: on, up to date.
                "Contoso Endpoint (on)".to_string(),
                // 393472 = 0x060100: off.
                "Microsoft Defender Antivirus (off)".to_string(),
                // 266256 = 0x041010: on, signatures out of date.
                "Old Shield (on, signatures out of date)".to_string(),
                "Defender real-time protection off, Passive mode".to_string(),
            ]
        );
        assert_eq!(parse_windows_machine(""), Machine::default());
        // A byte-order mark before the first line loses nothing.
        assert_eq!(
            parse_windows_machine("\u{feff}os|Microsoft Windows 11 Pro|10.0.22631\r\n").system,
            "Microsoft Windows 11 Pro 10.0.22631"
        );
    }

    fn full_report() -> Report {
        Report {
            ctrlgit: "0.31.0, release build".to_string(),
            facts: Some(Facts {
                git: "git version 2.47.1".to_string(),
                system: "Windows 11 Pro 10.0.22631".to_string(),
                cpu: "i7, 12 threads".to_string(),
                antivirus: vec!["Contoso Endpoint (on)".to_string()],
                tracked: Ok(crate::git::inproc::TrackedFiles {
                    count: 100_001,
                    sparse: false,
                    first_file: Some("a.txt".to_string()),
                }),
                git_settings: "core.fscache=true".to_string(),
                status_reader: StatusReader::InProcess,
            }),
            commits_loaded: 1_000,
            changes_listed: 3,
            open: Some(Samples(vec![ms_(800), ms_(900), ms_(850)])),
            status: Some(StatusTimes {
                in_process: Ok(Samples(vec![ms_(188); 9])),
                git: Ok(Samples(vec![ms_(94); 9])),
            }),
            graph_frames: Frames::of(&[ms_(3), ms_(6)], &[ms_(17), ms_(20)]),
            list_frames: Frames::of(&[ms_(2)], &[]),
            stage: Some(Click {
                handler: ms_(1),
                worst_frame: ms_(3),
                until_shown: None,
                detail: String::new(),
            }),
            discard: Some(Click {
                handler: ms_(2),
                worst_frame: ms_(120),
                until_shown: None,
                detail: "its question's guard read 35 ms".to_string(),
            }),
            diff: None,
            refresh_after: None,
            notes: vec!["no diff to open".to_string()],
        }
    }

    #[test]
    fn large_repo_performance_report__each_measure_is_a_row_with_its_limit_and_verdict() {
        let shown = full_report().shown();
        let row = |measure: &str| {
            shown
                .rows
                .iter()
                .find(|row| row.measure == measure)
                .unwrap_or_else(|| panic!("{measure:?} not in {:?}", shown.rows))
                .clone()
        };
        let open = row("1. Open until the graph is drawn");
        assert_eq!(
            (open.value.as_str(), open.limit.as_str(), open.result()),
            ("0.85 s", "3.00 s", "pass")
        );
        assert_eq!(open.details, vec!["median of 3, max 0.90 s".to_string()]);
        let status = row("2. Status read again");
        assert_eq!(
            (
                status.value.as_str(),
                status.limit.as_str(),
                status.result()
            ),
            ("2.00 ×", "1.2 ×", "FAIL")
        );
        let heading = row("3. Scrolling, the longest frame");
        assert_eq!((heading.value.as_str(), heading.result()), ("", ""));
        let graph = row("graph (2 frames)");
        assert!(graph.part);
        assert_eq!(
            (graph.value.as_str(), graph.limit.as_str(), graph.result()),
            ("6.0 ms", "50 ms", "pass")
        );
        let discard = row("discard");
        assert_eq!(
            (
                discard.value.as_str(),
                discard.limit.as_str(),
                discard.result()
            ),
            ("120 ms", "100 ms", "FAIL")
        );
        assert_eq!(
            shown.context.first(),
            Some(&("CtrlGit", "0.31.0, release build".to_string()))
        );
        assert!(
            shown
                .context
                .contains(&("Antivirus", "Contoso Endpoint (on)".to_string())),
            "{:?}",
            shown.context
        );
        assert!(
            shown
                .how
                .contains(&"discard: its question's guard read 35 ms".to_string())
        );
        assert_eq!(shown.notes, vec!["no diff to open".to_string()]);
    }

    #[test]
    fn large_repo_performance_report__a_measure_close_to_its_limit_is_near() {
        assert_eq!(Verdict::of(89.0, 100.0), Verdict::Pass);
        assert_eq!(Verdict::of(90.0, 100.0), Verdict::Near);
        assert_eq!(Verdict::of(100.0, 100.0), Verdict::Near);
        assert_eq!(Verdict::of(100.4, 100.0), Verdict::Fail);
        // 90 % in seconds, where floating point puts 0.9 × 50 ms a hair above 45 ms.
        assert_eq!(Verdict::of(0.045, 0.05), Verdict::Near);
        assert_eq!(Verdict::of(0.09, 0.1), Verdict::Near);
        assert_eq!(Verdict::of(0.0449, 0.05), Verdict::Pass);
        let mut report = full_report();
        report.list_frames = Frames::of(&[ms_(47)], &[]);
        let lists = report
            .shown()
            .rows
            .into_iter()
            .find(|row| row.measure == "lists (1 frames)")
            .expect("the lists' row");
        assert_eq!(lists.result(), "near");
    }

    /// The release review of 0.31, minor 25.
    #[test]
    fn large_repo_performance_report__no_value_over_its_limit_is_written_as_the_limit() {
        let mut report = full_report();
        report.stage = Some(Click {
            handler: Duration::from_micros(100_400),
            ..Click::default()
        });
        report.discard = Some(Click {
            handler: Duration::from_micros(99_600),
            ..Click::default()
        });
        report.open = Some(Samples(vec![Duration::from_millis(3_004)]));
        let rows = report.shown().rows;
        let said = |measure: &str| {
            let row = rows
                .iter()
                .find(|row| row.measure.starts_with(measure))
                .expect("its row");
            (row.value.clone(), row.result())
        };
        assert_eq!(said("stage"), ("100.4 ms".to_string(), "FAIL"));
        assert_eq!(said("discard"), ("100 ms".to_string(), "near"));
        assert_eq!(said("1. Open"), ("3.004 s".to_string(), "FAIL"));
        assert_eq!(beside_limit(1.2004, 1.2, 2), "1.2004");
        assert_eq!(beside_limit(1.19, 1.2, 2), "1.19");
    }

    /// The targeted review of 0.32, minor 13: at 90 % of the limit, where *pass* turns *near*,
    /// the value written says which side it is on.
    #[test]
    fn large_repo_performance_report__no_value_under_the_near_edge_is_written_as_the_edge() {
        let mut report = full_report();
        report.stage = Some(Click {
            handler: Duration::from_micros(89_960),
            ..Click::default()
        });
        report.discard = Some(Click {
            handler: Duration::from_millis(90),
            ..Click::default()
        });
        report.list_frames = Frames::of(&[Duration::from_micros(44_960)], &[]);
        report.open = Some(Samples(vec![Duration::from_micros(2_699_600)]));
        let rows = report.shown().rows;
        let said = |measure: &str| {
            let row = rows
                .iter()
                .find(|row| row.measure.starts_with(measure))
                .expect("its row");
            (row.value.clone(), row.result())
        };
        assert_eq!(said("stage"), ("89.96 ms".to_string(), "pass"));
        assert_eq!(said("discard"), ("90 ms".to_string(), "near"));
        assert_eq!(said("lists"), ("44.96 ms".to_string(), "pass"));
        assert_eq!(said("1. Open"), ("2.6996 s".to_string(), "pass"));
        assert_eq!(beside_limit(1.0799, 1.2, 2), "1.0799");
        assert_eq!(beside_limit(1.08, 1.2, 2), "1.08");
        assert_eq!(beside_limit(1.07, 1.2, 2), "1.07");
    }

    /// The targeted review of 0.32, minor 14.
    #[test]
    fn large_repo_performance_report__a_measure_that_is_not_a_number_fails() {
        assert_eq!(Verdict::of(f64::NAN, 100.0), Verdict::Fail);
        assert_eq!(Verdict::of(50.0, f64::NAN), Verdict::Fail);
        assert_eq!(Verdict::of(f64::INFINITY, 100.0), Verdict::Fail);
    }

    /// The release review of 0.31, minor 16.
    #[test]
    fn large_repo_performance_report__with_a_sparse_index_the_status_verdict_says_what_it_compares()
    {
        let mut report = full_report();
        let status = |report: &Report| {
            report
                .shown()
                .rows
                .into_iter()
                .find(|row| row.measure == "2. Status read again")
                .expect("the status row")
        };
        assert_eq!(status(&report).details.len(), 1);
        if let Some(facts) = report.facts.as_mut() {
            facts.status_reader = StatusReader::Faster;
        }
        let row = status(&report);
        assert!(
            row.details
                .iter()
                .any(|line| line.contains("the refresh uses the faster of the two")),
            "{:?}",
            row.details
        );
    }

    #[test]
    fn large_repo_performance_report__the_copied_text_has_its_columns_aligned() {
        let text = full_report().text();
        assert!(text.starts_with("CtrlGit Performance Report\n"), "{text}");
        let lines: Vec<&str> = text.lines().collect();
        let header = lines
            .iter()
            .position(|line| line.starts_with("Measure"))
            .expect("the header");
        let at = |line: &str, word: &str| line.find(word).map(|byte| line[..byte].chars().count());
        let columns = ["Value", "Limit", "Result"].map(|word| at(lines[header], word).unwrap());
        // Each measure's value, limit and result start under their headings.
        for (measure, cells) in [
            (
                "1. Open until the graph is drawn",
                ["0.85 s", "3.00 s", "pass"],
            ),
            ("2. Status read again", ["2.00 ×", "1.2 ×", "FAIL"]),
            ("   graph (2 frames)", ["6.0 ms", "50 ms", "pass"]),
            ("   discard", ["120 ms", "100 ms", "FAIL"]),
        ] {
            let line = lines
                .iter()
                .find(|line| line.starts_with(measure))
                .unwrap_or_else(|| panic!("{measure:?} not in:\n{text}"));
            for (cell, column) in cells.iter().zip(columns) {
                assert_eq!(
                    at(line, cell),
                    Some(column),
                    "{cell:?} in {line:?}:\n{text}"
                );
            }
        }
        assert!(
            text.contains("\nContext\n  CtrlGit         0.31.0, release build\n"),
            "{text}"
        );
        assert!(
            text.contains("\n  Antivirus       Contoso Endpoint (on)\n"),
            "{text}"
        );
        assert!(text.contains("\nNotes\n  - no diff to open\n"), "{text}");
        assert!(text.ends_with(&format!("{NOTHING_CHANGED}\n")), "{text}");
    }

    #[test]
    fn what_was_not_measured_is_said() {
        let shown = Report {
            ctrlgit: "0.31.0, debug build".to_string(),
            status: Some(StatusTimes {
                in_process: Err("index.sparse".to_string()),
                git: Ok(Samples(vec![ms_(50)])),
            }),
            ..Report::default()
        }
        .shown();
        let said: Vec<(&str, &str, &str)> = shown
            .rows
            .iter()
            .map(|row| (row.measure.as_str(), row.value.as_str(), row.result()))
            .collect();
        assert_eq!(
            said,
            vec![
                ("1. Open until the graph is drawn", "not measured", "-"),
                ("2. Status read again", "not compared", "-"),
                ("3. Scrolling, the longest frame", "not measured", "-"),
                ("4. Clicks, the window stopped at most", "not measured", "-"),
            ]
        );
        assert_eq!(
            shown.rows[1].details,
            vec![
                "in process could not read it (index.sparse)".to_string(),
                "git status 50 ms (median of 1)".to_string()
            ]
        );
    }

    #[test]
    fn a_small_repository_says_the_thresholds_are_for_a_larger_one() {
        let mut report = full_report();
        if let Some(Ok(tracked)) = report.facts.as_mut().map(|f| &mut f.tracked) {
            tracked.count = 1_234;
        }
        assert_eq!(
            report.shown().scope,
            "Criterion 3 of CtrlGit 1.0, set for 100,000 tracked files (this repository has 1,234)"
        );
        assert_eq!(
            full_report().shown().scope,
            "Criterion 3 of CtrlGit 1.0, set for 100,000 tracked files"
        );
    }

    #[test]
    fn a_root_is_scrubbed_whichever_slashes_git_prints() {
        let said = scrub(
            "fatal: detected dubious ownership in repository at 'D:/src/proj'; \
             D:\\src\\proj\\.git; safe.directory D:/src/proj",
            "D:\\src\\proj",
        );
        assert!(!said.contains("proj"), "{said}");
        assert!(said.contains("at '<repository>'"), "{said}");
        let said = scrub("could not read /srv/work/repo/.git/index", "/srv/work/repo");
        assert_eq!(said, "could not read <repository>/.git/index");
    }

    /// The targeted review of 0.32, minor 12: gix quotes a path in Rust's debug form, each
    /// backslash doubled.
    #[test]
    fn large_repo_performance_report__a_windows_path_quoted_by_gix_is_scrubbed() {
        let said = scrub(
            "Could not open \"C:\\\\Users\\\\x\\\\repo\\\\.git\\\\index\"",
            "C:\\Users\\x\\repo",
        );
        assert_eq!(said, "Could not open \"<repository>\\\\.git\\\\index\"");
        let said = scrub("at \"C:\\\\Users\\\\x\\\\repo\"", "C:/Users/x/repo");
        assert_eq!(said, "at \"<repository>\"");
    }

    #[test]
    fn large_repo_performance_report__a_windows_path_is_scrubbed_as_git_writes_it() {
        assert_eq!(
            as_written(std::path::Path::new(r"\\?\C:\src\main\.git\worktrees\wt")),
            r"C:\src\main\.git\worktrees\wt"
        );
        assert_eq!(
            as_written(std::path::Path::new(r"\\?\UNC\server\share\main\.git")),
            r"\\server\share\main\.git"
        );
        let said = scrub_places(
            "fatal: C:/src/main/.git/worktrees/wt/index: index file open failed",
            [(
                as_written(std::path::Path::new(r"\\?\C:\src\main\.git\worktrees\wt")),
                "<repository's git folder>",
            )]
            .into_iter(),
        );
        assert_eq!(
            said,
            "fatal: <repository's git folder>/index: index file open failed"
        );
    }

    #[test]
    fn large_repo_performance_report__a_multi_line_error_stays_under_its_line() {
        let shown = Report {
            ctrlgit: "0.32.0".to_string(),
            status: Some(StatusTimes {
                in_process: Err("first line\nsecond line".to_string()),
                git: Ok(Samples(vec![ms_(50)])),
            }),
            notes: vec!["a note\nits second line".to_string()],
            ..Report::default()
        };
        let text = shown.text();
        assert!(
            text.contains("\n     in process could not read it (first line\n     second line)\n"),
            "{text}"
        );
        assert!(
            text.contains("\n  - a note\n    its second line\n"),
            "{text}"
        );
    }

    #[test]
    fn a_setting_that_holds_a_path_is_only_said_as_set() {
        assert_eq!(setting_said("true"), "true");
        assert_eq!(setting_said("No"), "false");
        assert_eq!(setting_said(".git/hooks/fsmonitor-watchman"), "set");
    }
}
