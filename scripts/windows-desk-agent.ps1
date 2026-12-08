# The desk agent of the Windows node: a persistent process in the logged-on desktop session
# (session 1) that runs CtrlGit's real-window jobs. Processes started over SSH live in session 0,
# which has no desktop: no graphics backend can open a window there. `scripts/win.sh shot` (on the
# Linux node) drops a job here, the agent starts the test build in the real desktop, plays the
# steps (clicks, keys, text, screenshots), stops the app and writes a `done` marker.
#
# Started by ONE scheduled task at the logon of `headless` (Matteo creates it once; see the
# `windows-node` skill). It runs from the Windows checkout; when a sync changes this file it exits
# and starts the task again (so Task Scheduler keeps supervising it). One agent per session (a
# mutex); a second start exits at once. A job folder with a `cancel` file is stopped at the next
# step or within half a second of a sleep.
#
# Folders (under the checkout's target\, ignored by git, so syncs keep them; created when missing):
#   target\desk\inbox\<id>.job    a job: one line, the job folder. win.sh writes it last.
#   target\desk\jobs\<id>\        run.json, steps.txt, repo\ (the throwaway repository); the agent
#                                 writes shots\NN[-name].png, drive.log, app.log, app.err.log,
#                                 cfg\ (CTRLGIT_CONFIG_DIR) and finally `done` (ok / failed: ...).
#   target\desk\agent.json        heartbeat every second, also during a job: pid, session, time,
#                                 whether the screen is usable, the job running ('' when idle).
#   target\desk\agent.log         the agent's own log.
#
# run.json: { "exe": "<a build under target\>", "repo": "<folder>", "configDir": "<folder>",
#             "holdOpen": ["<file>", ...] }
# The exe must be a build under a target\ folder (never the installed CtrlGit); the config folder
# must not be the real settings (%APPDATA%\ctrlgit); the app is stopped by PID after checking its
# path.
#
# Steps file, one step per line ('#' starts a comment). Coordinates are physical screen pixels,
# which are the screenshot's pixels on a single monitor:
#   activate            wait (up to 60 s) for the test window, restore it if minimized and bring
#                       it to the front
#   maximize            maximize the test window
#   click X Y | rclick X Y | dclick X Y | move X Y
#   wheel N             scroll N notches at the pointer (positive = up)
#   keys <SendKeys>     e.g. ^+p (Ctrl+Shift+P), {ENTER}, {ESC}, %f (Alt+F); keys that leave the
#                       app (^{ESC}, %{TAB}, %{ESC}) are refused
#   type <text>         literal text
#   sleep <ms>
#   shot [name]         screenshot of the whole desktop to shots\NN[-name].png
#   clip [name]         the clipboard's text to shots\clipNN[-name].txt (UTF-8), e.g. a report the
#                       app copied; nothing is pasted anywhere
# If the file takes no screenshot, one is taken at the end. Input goes only to the test app: before
# each click, wheel, keys or type step its window (or one of its dialogs) must be in front.
#
# Setup, once, by Matteo (Claude does not create scheduled tasks): from the Linux node,
#   ssh win 'powershell -NoProfile -ExecutionPolicy Bypass -File C:\Users\headless\Projects\ctrlgit\scripts\windows-desk-agent.ps1 -Install'
# registers the task "CtrlGit desk agent" (at the logon of the current user, interactive, no admin
# rights) and starts it now. -Uninstall stops and removes it. If the agent ever stops,
# `win.sh shot` starts the task again (starting it is not changing it).

[CmdletBinding()]
param(
    [switch] $Install,
    [switch] $Uninstall
)

$ErrorActionPreference = 'Stop'
$Root = Split-Path -Parent $PSScriptRoot
$Desk = Join-Path $Root 'target\desk'
$Inbox = Join-Path $Desk 'inbox'
$AgentLog = Join-Path $Desk 'agent.log'
$Heartbeat = Join-Path $Desk 'agent.json'
$Self = $PSCommandPath

function Write-AgentLog([string] $text) {
    try {
        New-Item -ItemType Directory -Force $Desk | Out-Null
        Add-Content -Path $AgentLog -Value ('{0:yyyy-MM-dd HH:mm:ss} [{1}] {2}' -f (Get-Date), $PID, $text)
    } catch { }
}

$TaskName = 'CtrlGit desk agent'
if ($Uninstall) {
    try { Stop-ScheduledTask -TaskName $TaskName -ErrorAction Stop } catch { }
    Get-CimInstance Win32_Process -Filter "Name='powershell.exe'" |
        Where-Object { $_.CommandLine -like '*windows-desk-agent.ps1*' -and $_.ProcessId -ne $PID } |
        ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
    Unregister-ScheduledTask -TaskName $TaskName -Confirm:$false -ErrorAction SilentlyContinue
    "Removed the task '$TaskName' and stopped the agent."
    exit 0
}
if ($Install) {
    $user = [Security.Principal.WindowsIdentity]::GetCurrent().Name
    $action = New-ScheduledTaskAction -Execute 'powershell.exe' `
        -Argument ('-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "{0}"' -f $PSCommandPath)
    $trigger = New-ScheduledTaskTrigger -AtLogOn -User $user
    # Interactive: the task runs in the user's desktop session (session 1), never in session 0.
    $principal = New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Limited
    $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries `
        -ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances IgnoreNew `
        -RestartCount 999 -RestartInterval (New-TimeSpan -Minutes 1)
    Register-ScheduledTask -TaskName $TaskName -Action $action -Trigger $trigger -Principal $principal `
        -Settings $settings -Description 'CtrlGit real-window jobs for scripts/win.sh shot (scripts/windows-desk-agent.ps1)' -Force | Out-Null
    Start-ScheduledTask -TaskName $TaskName
    Start-Sleep -Seconds 5
    $hb = Join-Path $Desk 'agent.json'
    if (Test-Path $hb) { "Task '$TaskName' registered for $user and started: $(Get-Content -Raw $hb)" }
    else { "Task '$TaskName' registered for $user and started; no heartbeat yet (see $AgentLog)" }
    exit 0
}

# Anything that stops the agent outside a job goes to its log (the task only shows exit code 1).
trap { Write-AgentLog "FATAL $($_.Exception.Message) at line $($_.InvocationInfo.ScriptLineNumber)"; exit 1 }

$session = (Get-Process -Id $PID).SessionId
if ($session -eq 0) {
    Write-AgentLog 'refusing to run in session 0 (over SSH or as a service): start it from the logon task'
    exit 1
}
$mutex = New-Object System.Threading.Mutex($false, 'Local\CtrlGitDeskAgent')
if (-not $mutex.WaitOne(0)) { exit 0 }    # another agent runs in this session

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class CtrlGitDeskNative {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, int d, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern IntPtr OpenInputDesktop(uint flags, bool inherit, uint access);
  [DllImport("user32.dll")] public static extern bool CloseDesktop(IntPtr h);
  [DllImport("kernel32.dll")] public static extern uint SetThreadExecutionState(uint flags);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll", EntryPoint = "GetWindowThreadProcessId")] static extern uint GetPid(IntPtr h, out uint pid);
  public static uint ForegroundPid() { uint p = 0; GetPid(GetForegroundWindow(), out p); return p; }
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  // The largest visible top-level window of a process: its real window, not the small helper
  // window that Process.MainWindowHandle may name.
  public static IntPtr LargestWindow(uint pid) {
    IntPtr best = IntPtr.Zero; long bestArea = 0;
    EnumWindows(delegate (IntPtr h, IntPtr l) {
      uint p; GetWindowThreadProcessId(h, out p);
      if (p != pid || !IsWindowVisible(h)) return true;
      RECT r; GetWindowRect(h, out r);
      long area = (long)(r.Right - r.Left) * (r.Bottom - r.Top);
      if (area > bestArea) { bestArea = area; best = h; }
      return true;
    }, IntPtr.Zero);
    return best;
  }
  // Windows lets a background process take the foreground only after an input event: a tap of Alt.
  public static bool Activate(IntPtr h) {
    keybd_event(0x12, 0, 0, UIntPtr.Zero); keybd_event(0x12, 0, 2, UIntPtr.Zero);
    BringWindowToTop(h);
    return SetForegroundWindow(h);
  }
}
'@
[void][CtrlGitDeskNative]::SetProcessDPIAware()

# The screen is usable when this session owns the input desktop: false while locked (LogonUI), on
# the secure desktop, or when the console was taken by RDP.
function Test-ScreenUsable {
    $h = [CtrlGitDeskNative]::OpenInputDesktop(0, $false, 0x0100)   # DESKTOP_SWITCHDESKTOP
    if ($h -eq [IntPtr]::Zero) { return $false }
    [void][CtrlGitDeskNative]::CloseDesktop($h)
    return $true
}

$script:currentJob = ''
# Never throws: a failed heartbeat must not keep the agent from its inbox.
function Write-Heartbeat {
    try {
        $state = @{
            pid = $PID; session = $session; time = (Get-Date).ToString('o')
            screenUsable = (Test-ScreenUsable); job = $script:currentJob
            screen = ('{0}x{1}' -f [System.Windows.Forms.SystemInformation]::VirtualScreen.Width, [System.Windows.Forms.SystemInformation]::VirtualScreen.Height)
        }
        $tmp = "$Heartbeat.tmp"
        [System.IO.File]::WriteAllText($tmp, ($state | ConvertTo-Json -Compress))
        if (Test-Path $Heartbeat) { [System.IO.File]::Replace($tmp, $Heartbeat, [NullString]::Value) } else { [System.IO.File]::Move($tmp, $Heartbeat) }
    } catch { }
}

# The script's last write time, or $null while a sync has it removed or half written.
function Get-ScriptStamp { try { (Get-Item -LiteralPath $Self -ErrorAction Stop).LastWriteTimeUtc } catch { $null } }

# Parses a steps file (the format in the header); throws on a bad line.
function Read-Steps([string[]] $lines) {
    $n = 0
    foreach ($raw in $lines) {
        $n++
        $line = $raw.Trim()
        if (-not $line -or $line.StartsWith('#')) { continue }
        $parts = $line -split '\s+', 2
        $cmd = $parts[0].ToLowerInvariant()
        $arg = if ($parts.Count -gt 1) { $parts[1].Trim() } else { '' }
        $ok = switch ($cmd) {
            { $_ -in 'activate', 'maximize' } { -not $arg }
            { $_ -in 'click', 'rclick', 'dclick', 'move' } { $arg -match '^-?\d+\s+-?\d+$' }
            'wheel' { $arg -match '^-?\d+$' }
            'sleep' { $arg -match '^\d+$' }
            # Keys that leave the test app (Start menu, task switching) are refused: a job drives
            # CtrlGit, not the desktop.
            'keys' { [bool]$arg -and $arg -notmatch '\^\{ESC\}|%\{(TAB|ESC)\}|%\(\{TAB\}' }
            'type' { [bool]$arg }
            { $_ -in 'shot', 'clip' } { $arg -match '^[\w.-]*$' }
            default { $false }
        }
        if (-not $ok) { throw "Steps line ${n}: cannot run '$line'" }
        [pscustomobject]@{ Cmd = $cmd; Arg = $arg; Line = $line }
    }
}

function Invoke-Job([string] $dir) {
    $log = Join-Path $dir 'drive.log'
    $cancel = Join-Path $dir 'cancel'
    function Write-Note([string] $text) { Add-Content -Path $log -Value ('{0:HH:mm:ss} {1}' -f (Get-Date), $text) }
    # Between steps and during sleeps: the heartbeat, and a `cancel` marker from win.sh (timeout,
    # Ctrl+C, win.sh stop) ends the job.
    function Wait-Checked([int] $ms) {
        $until = (Get-Date).AddMilliseconds($ms)
        do {
            if (Test-Path -LiteralPath $cancel) { throw 'cancelled by win.sh' }
            Write-Heartbeat
            $left = ($until - (Get-Date)).TotalMilliseconds
            if ($left -gt 0) { Start-Sleep -Milliseconds ([Math]::Min(500, [int]$left)) }
        } while ((Get-Date) -lt $until)
    }
    $run = Get-Content -Raw -Encoding UTF8 (Join-Path $dir 'run.json') | ConvertFrom-Json
    $exe = [System.IO.Path]::GetFullPath($run.exe)
    $repo = [System.IO.Path]::GetFullPath($run.repo)
    $configDir = [System.IO.Path]::GetFullPath($run.configDir)
    if ($exe -notmatch '\\target\\[^\\]+\\ctrlgit\.exe$') { throw "$exe is not a build under a target\ folder" }
    if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { throw "no build at $exe" }
    if (-not (Test-Path -LiteralPath $repo -PathType Container)) { throw "no repository at $repo" }
    $realConfig = Join-Path ([Environment]::GetFolderPath('ApplicationData')) 'ctrlgit'
    if ($configDir.TrimEnd('\') -ieq $realConfig) { throw "$configDir holds the real settings" }
    if (-not (Test-ScreenUsable)) { throw 'the screen is locked or the console session is taken (RDP?): see the windows-node skill' }

    $shots = Join-Path $dir 'shots'
    New-Item -ItemType Directory -Force $shots, $configDir | Out-Null
    $steps = @(Read-Steps (Get-Content -Encoding UTF8 (Join-Path $dir 'steps.txt')))
    $script:shotCount = 0
    $script:clipCount = 0
    $held = @()
    $app = $null
    $jobStart = Get-Date
    try {
        foreach ($h in @($run.holdOpen)) {
            if (-not $h) { continue }
            $held += [System.IO.File]::Open([System.IO.Path]::GetFullPath($h), 'Open', 'Read', 'Read')
            Write-Note "holding open $h"
        }
        $env:CTRLGIT_CONFIG_DIR = $configDir
        $env:RUST_BACKTRACE = '1'
        # -NoNewWindow: the debug build is a console program; it shares the agent's hidden console
        # instead of opening a terminal window that would show in the shots.
        $app = Start-Process -FilePath $exe -ArgumentList ('"{0}"' -f $repo) -WorkingDirectory $repo -PassThru -NoNewWindow `
            -RedirectStandardOutput (Join-Path $dir 'app.log') -RedirectStandardError (Join-Path $dir 'app.err.log')
        Write-Note "started $exe (pid $($app.Id)) on $repo, settings in $configDir"

        function Get-TestWindow {
            $p = Get-Process -Id $app.Id -ErrorAction SilentlyContinue
            if (-not $p -or $p.Path -ine $exe) { return [IntPtr]::Zero }
            $h = [CtrlGitDeskNative]::LargestWindow([uint32]$app.Id)
            # Not the window's creation size: wait for the real one.
            $r = New-Object CtrlGitDeskNative+RECT
            if ($h -ne [IntPtr]::Zero -and [CtrlGitDeskNative]::GetWindowRect($h, [ref]$r) -and ($r.Right - $r.Left) -ge 200) { return $h }
            return [IntPtr]::Zero
        }
        function Invoke-Click([int] $x, [int] $y, [uint32] $down, [uint32] $up, [int] $times) {
            [void][CtrlGitDeskNative]::SetCursorPos($x, $y); Start-Sleep -Milliseconds 120
            for ($i = 0; $i -lt $times; $i++) {
                [CtrlGitDeskNative]::mouse_event($down, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 40
                [CtrlGitDeskNative]::mouse_event($up, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 80
            }
        }
        function Save-Shot([string] $name) {
            Start-Sleep -Milliseconds 600
            $b = [System.Windows.Forms.SystemInformation]::VirtualScreen
            $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
            $g = [System.Drawing.Graphics]::FromImage($bmp)
            try {
                $g.CopyFromScreen($b.Left, $b.Top, 0, 0, $bmp.Size)
                $script:shotCount++
                $file = '{0:D2}{1}.png' -f $script:shotCount, $(if ($name) { "-$name" } else { '' })
                $bmp.Save((Join-Path $shots $file), [System.Drawing.Imaging.ImageFormat]::Png)
                Write-Note "screenshot $file ($($b.Width)x$($b.Height))"
            } finally { $g.Dispose(); $bmp.Dispose() }
        }

        function Save-Clip([string] $name) {
            $text = Get-Clipboard -Raw
            if ($null -eq $text) { $text = '' }
            $script:clipCount++
            $file = 'clip{0:D2}{1}.txt' -f $script:clipCount, $(if ($name) { "-$name" } else { '' })
            [System.IO.File]::WriteAllText((Join-Path $shots $file), $text, (New-Object System.Text.UTF8Encoding $false))
            Write-Note "clipboard $file ($($text.Length) characters)"
        }

        # Input goes only to the test app: before each input step its window (or one of its own
        # dialogs) must be in front; one attempt to bring it back, then the job stops.
        function Assert-AppInFront {
            if ([CtrlGitDeskNative]::ForegroundPid() -eq [uint32]$app.Id) { return }
            $h = Get-TestWindow
            if ($h -ne [IntPtr]::Zero) { [void][CtrlGitDeskNative]::Activate($h); Start-Sleep -Milliseconds 300 }
            if ([CtrlGitDeskNative]::ForegroundPid() -ne [uint32]$app.Id) { throw 'the test app is not in front: input refused (a job only drives CtrlGit)' }
        }

        foreach ($s in $steps) {
            Write-Note "step: $($s.Line)"
            if ($s.Cmd -in 'click', 'rclick', 'dclick', 'wheel', 'keys', 'type') { Assert-AppInFront }
            $xy = $s.Arg -split '\s+'
            switch ($s.Cmd) {
                'activate' {
                    $h = [IntPtr]::Zero
                    for ($i = 0; $i -lt 120 -and $h -eq [IntPtr]::Zero; $i++) {
                        if ($app.HasExited) { throw 'the app exited: see app.err.log' }
                        $h = Get-TestWindow
                        if ($h -eq [IntPtr]::Zero) { Wait-Checked 500 }
                    }
                    if ($h -eq [IntPtr]::Zero) { throw 'no test window after 60 s' }
                    if ([CtrlGitDeskNative]::IsIconic($h)) { [void][CtrlGitDeskNative]::ShowWindow($h, 9) }
                    $front = [CtrlGitDeskNative]::Activate($h)
                    $r = New-Object CtrlGitDeskNative+RECT
                    [void][CtrlGitDeskNative]::GetWindowRect($h, [ref]$r)
                    Write-Note "activated pid $($app.Id) (foreground: $front), window $($r.Left),$($r.Top) to $($r.Right),$($r.Bottom)"
                }
                'maximize' {
                    $h = Get-TestWindow
                    if ($h -eq [IntPtr]::Zero) { throw 'no test window' }
                    [void][CtrlGitDeskNative]::ShowWindow($h, 3)
                }
                'click' { Invoke-Click $xy[0] $xy[1] 0x2 0x4 1 }
                'dclick' { Invoke-Click $xy[0] $xy[1] 0x2 0x4 2 }
                'rclick' { Invoke-Click $xy[0] $xy[1] 0x8 0x10 1 }
                'move' { [void][CtrlGitDeskNative]::SetCursorPos([int]$xy[0], [int]$xy[1]) }
                'wheel' { [CtrlGitDeskNative]::mouse_event(0x800, 0, 0, 120 * [int]$s.Arg, [UIntPtr]::Zero) }
                'keys' { [System.Windows.Forms.SendKeys]::SendWait($s.Arg) }
                'type' { [System.Windows.Forms.SendKeys]::SendWait(($s.Arg -replace '([+^%~(){}\[\]])', '{$1}')) }
                'sleep' { Wait-Checked ([int]$s.Arg) }
                'shot' { Save-Shot $s.Arg }
                'clip' { Save-Clip $s.Arg }
            }
            Wait-Checked 150
        }
        if ($script:shotCount -eq 0) { Save-Shot '' }
    } catch {
        if (-not (Test-ScreenUsable)) { throw "$_ (the screen got locked or the console was taken during the job)" }
        throw
    } finally {
        # The test app and what it started (askpass, difftool helpers, git), by PID, only if it is
        # still this build; then any other process of this build started during the job. Never the
        # installed CtrlGit.
        if ($app) {
            $p = Get-Process -Id $app.Id -ErrorAction SilentlyContinue
            if ($p -and $p.Path -ieq $exe) { taskkill /T /F /PID $app.Id 2>&1 | Out-Null; Write-Note "stopped the app (pid $($app.Id)) and its children" }
        }
        Get-Process ctrlgit -ErrorAction SilentlyContinue |
            Where-Object { $_.Path -ieq $exe -and $_.StartTime -ge $jobStart -and (-not $app -or $_.Id -ne $app.Id) } |
            ForEach-Object { Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue; Write-Note "stopped a leftover $exe (pid $($_.Id))" }
        foreach ($f in $held) { $f.Dispose() }
        Remove-Item Env:\CTRLGIT_CONFIG_DIR -ErrorAction SilentlyContinue
    }
}

Write-AgentLog "agent started in session $session ($Self)"
$started = Get-ScriptStamp
# Keep the display on and the machine awake while the agent runs (ES_CONTINUOUS | SYSTEM | DISPLAY).
# (0x80000003 would be a negative Int32 literal in PowerShell: spell the uint out.)
[void][CtrlGitDeskNative]::SetThreadExecutionState([uint32]2147483651)
while ($true) {
    Write-Heartbeat
    try {
        New-Item -ItemType Directory -Force $Inbox | Out-Null
        # A sync changed this file: start the logon task again, so the new agent is supervised by
        # Task Scheduler like this one. The helper waits for this process to exit (the task ignores
        # a start while an instance runs). A script that is missing (a sync from an older branch)
        # changes nothing: this agent goes on.
        $now = Get-ScriptStamp
        if ($now -and $now -ne $started) {
            Start-Sleep -Seconds 2                      # let git finish writing it
            Write-AgentLog 'script changed: restarting through the task'
            $helper = "Wait-Process -Id $PID -ErrorAction SilentlyContinue; Start-ScheduledTask -TaskName '$TaskName'"
            Start-Process powershell.exe -WindowStyle Hidden -ArgumentList ('-NoProfile -WindowStyle Hidden -Command "{0}"' -f $helper)
            $mutex.ReleaseMutex(); $mutex.Dispose()
            exit 0
        }
        foreach ($jobFile in @(Get-ChildItem $Inbox -Filter *.job -File | Sort-Object Name)) {
            $dir = (Get-Content -Raw $jobFile.FullName).Trim()
            Remove-Item -Force $jobFile.FullName
            if (-not (Test-Path -LiteralPath $dir -PathType Container)) { Write-AgentLog "job $($jobFile.Name): no folder $dir"; continue }
            $script:currentJob = $jobFile.BaseName
            Write-AgentLog "job $($jobFile.BaseName): start"
            $result = 'ok'
            try { Invoke-Job $dir } catch {
                $result = "failed: $_"
                Add-Content -Path (Join-Path $dir 'drive.log') -Value ('{0:HH:mm:ss} ERROR {1}' -f (Get-Date), $_)
            }
            Set-Content -Path (Join-Path $dir 'done') -Value $result -Encoding ascii
            $script:currentJob = ''
            Write-AgentLog "job $($jobFile.BaseName): $result"
            Write-Heartbeat
        }
    } catch {
        Write-AgentLog "ERROR $_"
        Start-Sleep -Seconds 4                          # no log flood when something keeps failing
    }
    Start-Sleep -Seconds 1
}
