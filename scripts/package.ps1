# Packages a release build into dist/ on Windows, like the CI "Package (Windows)" step: the
# portable zip and the Inno Setup installer (packaging/windows/ctrlgit.iss). Linux and macOS use
# scripts/package.sh.
#
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File scripts/package.ps1 [-OutDir <folder>]
# -OutDir: where the two files go (default dist; scripts/win.sh package --dry-run passes dist\dry-run).
# Older files of the same version there are deleted first, so a failed run leaves none behind.
# Needs Inno Setup 6 (https://jrsoftware.org/isinfo.php), installed for all users or per user,
# and cargo-about (`cargo install --locked --features cli cargo-about`) for the third-party
# license notices.

param([string] $OutDir = 'dist')

$ErrorActionPreference = 'Stop'
Set-Location (Split-Path -Parent $PSScriptRoot)

cargo build --release --locked -p ctrlgit
if ($LASTEXITCODE -ne 0) { throw "cargo build failed with exit code $LASTEXITCODE" }

# "path+file:///.../apps/ctrlgit#0.7.0" or "...#ctrlgit@0.7.0": the version is after the last # or @.
$version = (cargo pkgid -p ctrlgit) -replace '.*[#@]', ''
if ($LASTEXITCODE -ne 0 -or -not $version) { throw "Could not read the ctrlgit version" }

$iscc = @(
    (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'),
    (Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe'),
    (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe')
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw "Inno Setup 6 not found: install it from https://jrsoftware.org/isinfo.php" }

New-Item -ItemType Directory -Force $OutDir, target\package | Out-Null
$name = "ctrlgit-v$version-windows-x86_64"
Remove-Item (Join-Path $OutDir "$name*") -ErrorAction SilentlyContinue
$exe = (Resolve-Path 'target\release\ctrlgit.exe').Path

# The notices of the crates built into the binary (as scripts/third_party_licenses.sh does).
$notices = 'target\package\THIRD_PARTY_LICENSES.txt'
# packaging/about.toml covers every platform: their crates are needed, and a build fetches only
# this one's ("failed to download ... --frozen was specified").
cargo fetch --locked
if ($LASTEXITCODE -ne 0) { throw "cargo fetch failed with exit code $LASTEXITCODE" }
cargo about generate --frozen --fail --workspace -c packaging/about.toml -o $notices packaging/about.hbs
if ($LASTEXITCODE -ne 0) { throw "cargo about failed with exit code $LASTEXITCODE (cargo install --locked --features cli cargo-about)" }

# Portable build: unzip anywhere and run, nothing installed.
Compress-Archive -Path $exe, README.md, LICENSE, $notices -DestinationPath (Join-Path $OutDir "$name-portable.zip") -Force

& $iscc /Qp "/DAppVersion=$version" "/DSourceExe=$exe" "/DOutputDir=$((Resolve-Path $OutDir).Path)" packaging\windows\ctrlgit.iss
if ($LASTEXITCODE -ne 0) { throw "ISCC failed with exit code $LASTEXITCODE" }

Get-ChildItem (Join-Path $OutDir "$name*") | ForEach-Object { Write-Host "Wrote $($_.FullName)" }
