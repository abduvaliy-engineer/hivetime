<#
.SYNOPSIS
hivetime installer for Windows: builds the desktop app from source with cargo and installs it for this user (Q170).

.DESCRIPTION
Commands, the same as hivetime.sh on Linux and macOS:
  install [VERSION]      Build and install a release (e.g. 0.1.0 or v0.1.0). Without VERSION:
                         the newest release, or the default branch when there is no release yet.
  update                 Install the newest release if it is newer.
  uninstall [-Purge] [-Yes]
                         Remove the app. -Purge also deletes the login and the time entries
                         kept on this computer.
  status                 Show what is installed and what is available.
  version                Print the installed version.

Needs git, cargo (https://rustup.rs) and the Visual Studio Build Tools with
"Desktop development with C++" (the linker Rust uses on Windows). No administrator rights.

.EXAMPLE
powershell -ExecutionPolicy Bypass -File .\hivetime.ps1 install
#>
param(
    [Parameter(Position = 0)][string]$Command,
    [Parameter(Position = 1)][string]$Version,
    [switch]$Purge,
    [switch]$Yes
)

$ErrorActionPreference = 'Stop'

$RepoUrl = if ($env:HIVETIME_REPO) { $env:HIVETIME_REPO } else { 'https://github.com/abduvaliy-engineer/hivetime.git' }
# The app keeps its login and time entries in the roaming app data folder (the dirs crate's config and data dir).
$UserDir = Join-Path $env:APPDATA 'hivetime'
# The source and the install record stay on this computer.
$LocalDir = Join-Path $env:LOCALAPPDATA 'hivetime'
$SrcDir = Join-Path $LocalDir 'src'
$Stamp = Join-Path $LocalDir 'installed'
$BinDir = Join-Path $env:LOCALAPPDATA 'Programs\hivetime'
$Bin = Join-Path $BinDir 'hivetime.exe'
$Shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'hivetime.lnk'

function Say([string]$Text) { Write-Output $Text }

function Die([string]$Text) {
    [Console]::Error.WriteLine("hivetime.ps1: $Text")
    exit 1
}

function Need([string]$Tool, [string]$Hint) {
    if (-not (Get-Command $Tool -ErrorAction SilentlyContinue)) { Die "$Tool is not installed. $Hint" }
}

# Runs git and stops on failure; git's own message is already on the screen.
function Run-Git {
    & git @args
    if ($LASTEXITCODE -ne 0) { Die "git $($args -join ' ') failed" }
}

# True when this user runs the installed binary; another copy (a dev build) does not count.
function App-Running {
    [bool](Get-Process -Name hivetime -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $Bin })
}

# Read from the install record: a GUI build prints nothing for --version on Windows.
function Installed-Version {
    if (Test-Path $Stamp) { "hivetime " + (Get-Content $Stamp).Split(' ')[2] }
}

# Clones the source once, then only fetches, so updates do not download everything again.
function Sync-Source {
    Need git 'Install it from https://git-scm.com/download/win.'
    if (Test-Path (Join-Path $SrcDir '.git')) {
        Run-Git -C $SrcDir fetch --quiet --tags --force --prune origin
    } else {
        New-Item -ItemType Directory -Force -Path $LocalDir | Out-Null
        Run-Git clone --quiet $RepoUrl $SrcDir
    }
}

function Newest-Release {
    $tags = & git -C $SrcDir tag --list 'v[0-9]*.[0-9]*.[0-9]*'
    $tags | Where-Object { $_ -match '^v\d+\.\d+\.\d+$' } | Sort-Object { [version]$_.Substring(1) } -Descending | Select-Object -First 1
}

# The git ref to build: a vX.Y.Z tag, or the default branch when nothing is released.
function Resolve-Ref([string]$Wanted) {
    if ($Wanted) {
        if ($Wanted -notmatch '^v?\d+\.\d+\.\d+$') { Die "'$Wanted' is not a version like 1.2.3" }
        $tag = 'v' + $Wanted.TrimStart('v')
        & git -C $SrcDir rev-parse --quiet --verify "refs/tags/$tag" | Out-Null
        if ($LASTEXITCODE -ne 0) {
            Die "release $tag does not exist. Releases: $((& git -C $SrcDir tag --list 'v*') -join ' ')"
        }
        return $tag
    }
    $newest = Newest-Release
    if ($newest) { $newest } else { 'origin/HEAD' }
}

function Cargo-Version {
    $line = Get-Content (Join-Path $SrcDir 'desktop\Cargo.toml') | Where-Object { $_ -match '^version = "(.*)"$' } | Select-Object -First 1
    $line -replace '^version = "(.*)"$', '$1'
}

function Write-Shortcut {
    $shell = New-Object -ComObject WScript.Shell
    $link = $shell.CreateShortcut($Shortcut)
    $link.TargetPath = $Bin
    $link.WorkingDirectory = $BinDir
    $link.Description = 'Track time on project tasks'
    $link.Save()
}

function Install-Ref([string]$Ref) {
    Need cargo 'Install Rust from https://rustup.rs and open a new terminal.'
    Run-Git -C $SrcDir checkout --quiet --detach $Ref
    $version = Cargo-Version
    if ($Ref -like 'v*' -and "v$version" -ne $Ref) {
        Die "release $Ref says version $version in desktop/Cargo.toml; refusing a mislabeled build"
    }
    Say "Building hivetime $version from $Ref (the first build takes a few minutes)..."
    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $SrcDir 'desktop\target' }
    $env:CARGO_TARGET_DIR = $target
    & cargo build --quiet --release --locked --manifest-path (Join-Path $SrcDir 'desktop\Cargo.toml')
    if ($LASTEXITCODE -ne 0) {
        Die 'the build failed. If it says link.exe was not found, install the Visual Studio Build Tools with "Desktop development with C++".'
    }
    New-Item -ItemType Directory -Force -Path $BinDir | Out-Null
    # Windows cannot overwrite a running program but can rename it, so a running copy keeps working.
    $old = "$Bin.old"
    Remove-Item $old -Force -ErrorAction SilentlyContinue
    if (Test-Path $Bin) { Move-Item $Bin $old -Force }
    Copy-Item (Join-Path $target 'release\hivetime.exe') $Bin
    Write-Shortcut
    $commit = & git -C $SrcDir rev-parse --short HEAD
    Set-Content -Path $Stamp -Value "$Ref $commit $version" -Encoding Ascii
    Say "Installed $(Installed-Version) to $Bin"
    if (App-Running) { Say 'hivetime is running: restart it to use the new version.' }
}

function Cmd-Install {
    Sync-Source
    Install-Ref (Resolve-Ref $Version)
}

function Cmd-Update {
    if (-not (Test-Path $Bin)) { Die "hivetime is not installed. Run: .\hivetime.ps1 install" }
    Sync-Source
    $ref = Resolve-Ref ''
    $commit = & git -C $SrcDir rev-parse --short "$ref^{commit}"
    $current = if (Test-Path $Stamp) { (Get-Content $Stamp).Split(' ') } else { @('', '') }
    if ($current[0] -eq $ref -and $current[1] -eq $commit) {
        Say "already up to date: $(Installed-Version) ($ref)"
        return
    }
    # Never downgrade: a release older than the installed one is skipped.
    if ($ref -like 'v*' -and $current[0] -like 'v*' -and [version]$ref.Substring(1) -le [version]$current[0].Substring(1)) {
        Say "already up to date: $(Installed-Version) ($($current[0]))"
        return
    }
    Install-Ref $ref
}

function Cmd-Uninstall {
    # A running app holds an open time entry; closing it stops the timer cleanly first.
    if (App-Running) { Die 'hivetime is running. Close it first so the running timer is stopped and saved.' }
    Remove-Item $Bin, "$Bin.old", $Shortcut, $Stamp -Force -ErrorAction SilentlyContinue
    Remove-Item $SrcDir -Recurse -Force -ErrorAction SilentlyContinue
    Say 'Removed the hivetime app.'
    if ($Purge) {
        if (-not $Yes) {
            $answer = Read-Host 'Delete your login and the time entries on this computer? [y/N]'
            if ($answer -notmatch '^[Yy]$') {
                Say "Kept $UserDir."
                return
            }
        }
        Remove-Item $UserDir, $LocalDir -Recurse -Force -ErrorAction SilentlyContinue
        Say "Deleted $UserDir."
    } else {
        Say "Kept your login and time entries ($UserDir). Use -Purge to delete them."
    }
}

function Cmd-Status {
    if (Test-Path $Bin) {
        Say "installed: $(Installed-Version) at $Bin"
        if (Test-Path $Stamp) {
            $ref, $commit, $null = (Get-Content $Stamp).Split(' ')
            if ($ref -like 'v*') { Say "release: $ref (commit $commit)" }
            else { Say "release: none, built from the default branch (commit $commit)" }
        }
        if (App-Running) { Say 'running: yes' } else { Say 'running: no' }
    } else {
        Say 'hivetime is not installed'
    }
    if (Test-Path (Join-Path $SrcDir '.git')) {
        $newest = Newest-Release
        Say "newest release here: $(if ($newest) { $newest } else { 'none yet' }) (run update to fetch newer ones)"
    }
    if (Test-Path (Join-Path $UserDir 'config.json')) { Say "login saved: $(Join-Path $UserDir 'config.json')" }
    if (Test-Path (Join-Path $UserDir 'hivetime.db')) { Say "time entries: $(Join-Path $UserDir 'hivetime.db')" }
}

function Cmd-Version {
    if (Test-Path $Bin) { Installed-Version } else { Say 'hivetime is not installed' }
}

switch ($Command) {
    'install' { Cmd-Install }
    'update' { Cmd-Update }
    'uninstall' { Cmd-Uninstall }
    'status' { Cmd-Status }
    { $_ -in 'version', '--version' } { Cmd-Version }
    { $_ -in 'help', '-h', '--help' } { Get-Help $PSCommandPath -Detailed }
    default {
        Get-Help $PSCommandPath -Detailed
        exit 1
    }
}
