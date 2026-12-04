# Tries CtrlGit in the real window on a Windows machine where the shell has no desktop: a process
# started over SSH (as Claude Code is on the Windows test machine) lives in session 0, where no
# graphics backend can open a window. This script starts the app and a small input driver in the
# interactive session (session 1) through two temporary scheduled tasks, plays a steps file
# (clicks, keys, text, screenshots), then stops the app and deletes the tasks.
#
# Usage (from the repository root, any shell):
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/windows-real-window.ps1 `
#       -Repo <throwaway repository> -Out <output folder> [-Steps <steps file>] `
#       [-Exe <ctrlgit.exe>] [-ConfigDir <folder>] [-HoldOpen <file;file>]
#
#   -Repo       the repository the app opens. Use a throwaway one: the steps run real git.
#   -Out        where everything goes: shots\NN[-name].png, drive.log (what the driver did),
#               app.log (the app's stdout: the [git] trace), app.err.log (stderr: panics), and
#               cfg\ (the app's settings). Old shots and logs in it are deleted first.
#   -Steps      the steps file (format below). Without it: open the app and take one screenshot.
#   -Exe        the build to run, default target\debug\ctrlgit.exe next to this script. It must
#               be a build under a target\ folder, never the installed CtrlGit.
#   -ConfigDir  the app's settings folder (CTRLGIT_CONFIG_DIR), default <Out>\cfg, emptied at
#               each run so the app starts as on a first start. A folder you pass is kept as is.
#               The real settings folder (%APPDATA%\ctrlgit) is refused.
#   -HoldOpen   files this script keeps open for the whole run without sharing write or delete,
#               as an editor or Excel does (paths separated by ';').
#   -StartupSeconds  how long to wait for the app's process to start (default 60).
#
# Steps file, one step per line ('#' starts a comment). Coordinates are physical screen pixels,
# which are the screenshot's pixels on a single monitor:
#   activate            wait (up to 60 s) for the test window, restore it if minimized and bring
#                       it to the front
#   maximize            maximize the test window
#   click X Y | rclick X Y | dclick X Y | move X Y
#   wheel N             scroll N notches at the pointer (positive = up)
#   keys <SendKeys>     e.g. ^+p (Ctrl+Shift+P), {ENTER}, {ESC}, %f (Alt+F)
#   type <text>         literal text
#   sleep <ms>
#   shot [name]         screenshot of the whole desktop to shots\NN[-name].png
# If the file takes no screenshot, one is taken at the end.
#
# Prerequisites: someone logged on to the desktop (the test machine logs on automatically) and
# the screen not locked. Creating scheduled tasks needs no administrator rights.

[CmdletBinding()]
param(
    [string] $Repo,
    [string] $Out,
    [string] $Steps,
    [string] $Exe,
    [string] $ConfigDir,
    [string[]] $HoldOpen = @(),
    [int] $StartupSeconds = 60,
    # Internal: the role this script plays inside a scheduled task ('app' or 'drive').
    [ValidateSet('', 'app', 'drive')] [string] $Role = ''
)

$ErrorActionPreference = 'Stop'

function Get-FullPath([string] $path) {
    $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($path).TrimEnd('\')
}

# Parses a steps file into objects; throws on an unknown command or a bad argument.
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
            { $_ -in 'keys', 'type' } { [bool]$arg }
            'shot' { $arg -match '^[\w.-]*$' }
            default { $false }
        }
        if (-not $ok) { throw "Steps line ${n}: cannot run '$line'" }
        [pscustomobject]@{ Cmd = $cmd; Arg = $arg; Line = $line }
    }
}

# --- Role 'app': runs in the interactive session and starts the test build. ---------------------
if ($Role -eq 'app') {
    $run = Get-Content -Raw -Encoding UTF8 (Join-Path $Out 'run.json') | ConvertFrom-Json
    $env:CTRLGIT_CONFIG_DIR = $run.configDir
    $env:RUST_BACKTRACE = '1'
    $p = Start-Process -FilePath $run.exe -ArgumentList ('"{0}"' -f $run.repo) `
        -WorkingDirectory $run.repo -NoNewWindow -PassThru `
        -RedirectStandardOutput (Join-Path $Out 'app.log') `
        -RedirectStandardError (Join-Path $Out 'app.err.log')
    Set-Content -Path (Join-Path $Out 'app.pid') -Value $p.Id -Encoding ascii
    $p.WaitForExit()
    exit 0
}

# --- Role 'drive': runs in the interactive session and plays the steps. -------------------------
if ($Role -eq 'drive') {
    $log = Join-Path $Out 'drive.log'
    function Write-Note([string] $text) { Add-Content -Path $log -Value ('{0:HH:mm:ss} {1}' -f (Get-Date), $text) }
    try {
        Add-Type -AssemblyName System.Windows.Forms, System.Drawing
        Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class CtrlGitDriveNative {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, int d, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
}
'@
        [void][CtrlGitDriveNative]::SetProcessDPIAware()
        $run = Get-Content -Raw -Encoding UTF8 (Join-Path $Out 'run.json') | ConvertFrom-Json
        $appPid = [int](Get-Content (Join-Path $Out 'app.pid'))
        $shots = Join-Path $Out 'shots'
        $script:shotCount = 0

        function Get-TestWindow {
            $p = Get-Process -Id $appPid -ErrorAction SilentlyContinue
            if ($p -and $p.Path -ieq $run.exe -and $p.MainWindowHandle -ne [IntPtr]::Zero) { return $p.MainWindowHandle }
            return [IntPtr]::Zero
        }
        function Invoke-Click([int] $x, [int] $y, [uint32] $down, [uint32] $up, [int] $times) {
            [void][CtrlGitDriveNative]::SetCursorPos($x, $y); Start-Sleep -Milliseconds 120
            for ($i = 0; $i -lt $times; $i++) {
                [CtrlGitDriveNative]::mouse_event($down, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 40
                [CtrlGitDriveNative]::mouse_event($up, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 80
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
                $path = Join-Path $shots $file
                $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
                Write-Note "screenshot $path ($($b.Width)x$($b.Height) from $($b.Left),$($b.Top))"
            } finally { $g.Dispose(); $bmp.Dispose() }
        }

        $all = @(Read-Steps (Get-Content -Encoding UTF8 (Join-Path $Out 'steps.txt')))
        foreach ($s in $all) {
            Write-Note "step: $($s.Line)"
            $xy = $s.Arg -split '\s+'
            switch ($s.Cmd) {
                'activate' {
                    $h = [IntPtr]::Zero
                    for ($i = 0; $i -lt 120 -and $h -eq [IntPtr]::Zero; $i++) {
                        if (-not (Get-Process -Id $appPid -ErrorAction SilentlyContinue)) { throw 'the app exited: see app.err.log' }
                        $h = Get-TestWindow
                        if ($h -eq [IntPtr]::Zero) { Start-Sleep -Milliseconds 500 }
                    }
                    if ($h -eq [IntPtr]::Zero) { throw 'no test window after 60 s' }
                    # SW_RESTORE only when minimized: on a maximized window it would restore it down.
                    if ([CtrlGitDriveNative]::IsIconic($h)) { [void][CtrlGitDriveNative]::ShowWindow($h, 9) }
                    $front = [CtrlGitDriveNative]::SetForegroundWindow($h)
                    $r = New-Object CtrlGitDriveNative+RECT
                    [void][CtrlGitDriveNative]::GetWindowRect($h, [ref]$r)
                    Write-Note "activated pid $appPid (foreground: $front), window $($r.Left),$($r.Top) to $($r.Right),$($r.Bottom)"
                }
                'maximize' {
                    $h = Get-TestWindow
                    if ($h -eq [IntPtr]::Zero) { throw 'no test window' }
                    [void][CtrlGitDriveNative]::ShowWindow($h, 3)
                }
                'click' { Invoke-Click $xy[0] $xy[1] 0x2 0x4 1 }
                'dclick' { Invoke-Click $xy[0] $xy[1] 0x2 0x4 2 }
                'rclick' { Invoke-Click $xy[0] $xy[1] 0x8 0x10 1 }
                'move' { [void][CtrlGitDriveNative]::SetCursorPos([int]$xy[0], [int]$xy[1]) }
                'wheel' { [CtrlGitDriveNative]::mouse_event(0x800, 0, 0, 120 * [int]$s.Arg, [UIntPtr]::Zero) }
                'keys' { [System.Windows.Forms.SendKeys]::SendWait($s.Arg) }
                'type' { [System.Windows.Forms.SendKeys]::SendWait(($s.Arg -replace '([+^%~(){}\[\]])', '{$1}')) }
                'sleep' { Start-Sleep -Milliseconds ([int]$s.Arg) }
                'shot' { Save-Shot $s.Arg }
            }
            Start-Sleep -Milliseconds 150
        }
        if ($script:shotCount -eq 0) { Save-Shot '' }
    } catch {
        Write-Note "ERROR $_"
        if ("$_" -match 'handle is invalid') { Write-Note 'hint: the screen is locked, or nobody is logged on to the desktop' }
    }
    Set-Content -Path (Join-Path $Out 'drive.done') -Value (Get-Date) -Encoding ascii
    exit 0
}

# --- Main role: prepares the run, starts both tasks, cleans up. ---------------------------------
if (-not $Repo -or -not $Out) {
    throw 'Usage: windows-real-window.ps1 -Repo <throwaway repository> -Out <output folder> [-Steps <file>] [-Exe <ctrlgit.exe>] [-ConfigDir <folder>] [-HoldOpen <file;file>]'
}
$Repo = Get-FullPath $Repo
$Out = Get-FullPath $Out
if (-not (Test-Path -LiteralPath $Repo -PathType Container)) { throw "No folder at $Repo" }

if ($Exe) { $Exe = Get-FullPath $Exe } else { $Exe = Join-Path (Split-Path -Parent $PSScriptRoot) 'target\debug\ctrlgit.exe' }
if ($Exe -notmatch '\\target\\[^\\]+\\ctrlgit\.exe$') { throw "$Exe is not a build under a target\ folder: this script runs and stops only test builds" }
if (-not (Test-Path -LiteralPath $Exe -PathType Leaf)) { throw "No build at ${Exe}: run 'cargo build -p ctrlgit' first, or pass -Exe" }

$emptyConfig = -not $ConfigDir
$ConfigDir = if ($ConfigDir) { Get-FullPath $ConfigDir } else { Join-Path $Out 'cfg' }
$realConfig = Join-Path ([Environment]::GetFolderPath('ApplicationData')) 'ctrlgit'
if ($ConfigDir -ieq $realConfig) { throw "$ConfigDir holds the real settings: pass a scratch folder" }

$stepLines = if ($Steps) { Get-Content -Encoding UTF8 -LiteralPath (Get-FullPath $Steps) } else { @('activate', 'sleep 5000', 'shot') }
$parsed = @(Read-Steps $stepLines)
# Enough time for every sleep, 60 s per window wait and a few seconds per other step.
$driveTimeout = 60
foreach ($s in $parsed) {
    $driveTimeout += switch ($s.Cmd) { 'sleep' { [int]([int]$s.Arg / 1000) + 1 } 'activate' { 60 } default { 5 } }
}

$desktop = @(Get-Process explorer -ErrorAction SilentlyContinue | Where-Object { $_.SessionId -ne 0 })
if (-not $desktop) { throw 'Nobody is logged on to the desktop: log on (or reboot the machine, which logs on automatically) and try again' }
if (Get-Process LogonUI -ErrorAction SilentlyContinue | Where-Object { $_.SessionId -eq $desktop[0].SessionId }) {
    Write-Warning 'The desktop looks locked: the screenshots will fail until it is unlocked'
}

New-Item -ItemType Directory -Force $Out, (Join-Path $Out 'shots') | Out-Null
Remove-Item (Join-Path $Out 'shots\*.png') -ErrorAction SilentlyContinue
foreach ($f in 'drive.log', 'drive.done', 'app.pid', 'app.log', 'app.err.log') {
    Remove-Item (Join-Path $Out $f) -ErrorAction SilentlyContinue
}
if ($emptyConfig -and (Test-Path -LiteralPath $ConfigDir)) {
    # Through \\?\: under a long scratch path the app's avatar cache goes past 260 characters, which
    # the app writes but Remove-Item in Windows PowerShell 5.1 cannot delete.
    $long = if ($ConfigDir.StartsWith('\\')) { '\\?\UNC\' + $ConfigDir.Substring(2) } else { '\\?\' + $ConfigDir }
    [System.IO.Directory]::Delete($long, $true)
}
New-Item -ItemType Directory -Force $ConfigDir | Out-Null
Set-Content -Path (Join-Path $Out 'steps.txt') -Value $stepLines -Encoding UTF8
@{ exe = $Exe; repo = $Repo; configDir = $ConfigDir } | ConvertTo-Json | Set-Content -Path (Join-Path $Out 'run.json') -Encoding UTF8

$started = Get-Date
$appTask = "CtrlGitRealWindow-$PID-App"
$driveTask = "CtrlGitRealWindow-$PID-Drive"
$held = @()
$failed = $false
try {
    foreach ($h in @($HoldOpen | ForEach-Object { $_ -split ';' } | Where-Object { $_ })) {
        $held += [System.IO.File]::Open((Get-FullPath $h), 'Open', 'Read', 'Read')
        Write-Host "Holding open: $(Get-FullPath $h)"
    }

    # Interactive logon: the task runs in the logged-on user's desktop session, like schtasks /it.
    # The cmdlets, not schtasks.exe: its /tr is limited to 261 characters and its status is localized.
    $principal = New-ScheduledTaskPrincipal -UserId ([Security.Principal.WindowsIdentity]::GetCurrent().Name) -LogonType Interactive -RunLevel Limited
    $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit (New-TimeSpan -Hours 2) -MultipleInstances IgnoreNew
    foreach ($t in @(@($appTask, 'app'), @($driveTask, 'drive'))) {
        $action = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument ('-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "{0}" -Role {1} -Out "{2}"' -f $PSCommandPath, $t[1], $Out)
        Register-ScheduledTask -TaskName $t[0] -Action $action -Principal $principal -Settings $settings -Force | Out-Null
    }

    Write-Host "Starting $Exe on $Repo (settings in $ConfigDir)"
    Start-ScheduledTask -TaskName $appTask
    $pidFile = Join-Path $Out 'app.pid'
    for ($i = 0; $i -lt $StartupSeconds -and -not (Test-Path $pidFile); $i++) { Start-Sleep -Seconds 1 }
    if (-not (Test-Path $pidFile)) {
        $r = (Get-ScheduledTaskInfo -TaskName $appTask).LastTaskResult
        throw ('The app did not start within {0} s (task result 0x{1:X8})' -f $StartupSeconds, $r)
    }

    # Windows ignores a start of a task that is still running: one driver run plays every step.
    Write-Host "Playing $($parsed.Count) steps (at most $driveTimeout s)"
    Start-ScheduledTask -TaskName $driveTask
    $done = Join-Path $Out 'drive.done'
    $sw = [Diagnostics.Stopwatch]::StartNew()
    while (-not (Test-Path $done) -and $sw.Elapsed.TotalSeconds -lt $driveTimeout) {
        Start-Sleep -Seconds 1
        if ($sw.Elapsed.TotalSeconds -gt 15 -and (Get-ScheduledTask -TaskName $driveTask).State -ne 'Running' -and -not (Test-Path $done)) {
            $r = (Get-ScheduledTaskInfo -TaskName $driveTask).LastTaskResult
            throw ('The driver stopped without finishing (task result 0x{0:X8})' -f $r)
        }
    }
    if (-not (Test-Path $done)) { throw "The driver did not finish within $driveTimeout s" }
} catch {
    $failed = $true
    Write-Host "FAILED: $_" -ForegroundColor Red
} finally {
    # The test app by PID, only if it is this build, started by this run; never the installed CtrlGit.
    $ids = @()
    if (Test-Path (Join-Path $Out 'app.pid')) { $ids += [int](Get-Content (Join-Path $Out 'app.pid')) }
    $ids += @(Get-Process ctrlgit -ErrorAction SilentlyContinue |
            Where-Object { $_.Path -ieq $Exe -and $_.StartTime -ge $started } | ForEach-Object { $_.Id })
    foreach ($id in ($ids | Sort-Object -Unique)) {
        $p = Get-Process -Id $id -ErrorAction SilentlyContinue
        if ($p -and $p.Path -ieq $Exe) {
            Stop-Process -Id $id -Force -ErrorAction SilentlyContinue
            Write-Host "Stopped the test app (pid $id)"
        }
    }
    foreach ($t in $appTask, $driveTask) {
        try { Stop-ScheduledTask -TaskName $t -ErrorAction Stop } catch { }
        try { Unregister-ScheduledTask -TaskName $t -Confirm:$false -ErrorAction Stop } catch { }
    }
    foreach ($f in $held) { $f.Dispose() }
}

Write-Host ''
Write-Host 'Screenshots:'
$pngs = @(Get-ChildItem (Join-Path $Out 'shots') -Filter *.png -ErrorAction SilentlyContinue | Sort-Object Name)
$pngs | ForEach-Object { Write-Host "  $($_.FullName)" }
if (-not $pngs) { Write-Host '  (none)' }
Write-Host 'Driver log:'
Get-Content (Join-Path $Out 'drive.log') -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "  $_" }
$errLog = Join-Path $Out 'app.err.log'
if ((Test-Path $errLog) -and (Get-Item $errLog).Length -gt 0) {
    Write-Host "App stderr (last lines of $errLog):"
    Get-Content $errLog -Tail 15 | ForEach-Object { Write-Host "  $_" }
}
Write-Host "Git trace: $(Join-Path $Out 'app.log')"
$driveErrors = Select-String -Path (Join-Path $Out 'drive.log') -Pattern ' ERROR ' -SimpleMatch -ErrorAction SilentlyContinue
if ($failed -or $driveErrors -or -not $pngs) { exit 1 }
exit 0
