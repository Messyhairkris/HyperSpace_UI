<#
Brings HyperSpace up to date on this computer: fetches the newest build that GitHub made, and puts it in
place. "Update HyperSpace.cmd" beside this folder starts it with a double-click.

  tools\update.ps1            fetch, put in place, open HyperSpace
  tools\update.ps1 -Build     build it here instead, from this folder ("Rebuild HyperSpace.cmd")
  tools\update.ps1 -Small     the same, and the small player, for programs you give away (much slower)
  tools\update.ps1 -Back      go back to the version before this one
  tools\update.ps1 -NoStart   do not open HyperSpace at the end

It works while HyperSpace is open: the open one carries on as it is, and the next start is the new one.
#>
param(
    [string]$To = (Join-Path $env:LOCALAPPDATA 'Programs\HyperSpace'),
    [switch]$Build,
    [switch]$Small,
    [switch]$Back,
    [switch]$NoStart,
    # For trying this script out: leave the Start menu alone.
    [switch]$NoShortcut,
    # Where on GitHub the builds are.
    [string]$At = 'Messyhairkris/HyperSpace_UI'
)
$ErrorActionPreference = 'Stop'
# Windows PowerShell draws its progress bar so often that a download takes many times as long.
$ProgressPreference = 'SilentlyContinue'
$root = Split-Path $PSScriptRoot
$clock = [Diagnostics.Stopwatch]::StartNew()
$programs = 'hyperspace.exe', 'hyperspace-player.exe', 'stack-cli.exe'
$previous = Join-Path $To 'previous'

function Say([string]$text) { Write-Host $text }
function Stop-Here([string]$text) { Write-Host ''; Write-Host $text -ForegroundColor Yellow; exit 1 }
function Get-Version([string]$folder) {
    $file = Join-Path $folder 'version.txt'
    if (Test-Path $file) { (Get-Content $file -TotalCount 1).Trim() } else { '' }
}
# Runs git and gives what it wrote; $null when it failed.
function Read-Git {
    $was = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    try { $out = & git -C $root @args 2>$null; if ($LASTEXITCODE -eq 0) { @($out) } else { $null } } finally { $ErrorActionPreference = $was }
}
# Runs cargo and says which part it is at; what went wrong when it fails.
function Build-Parts {
    $ErrorActionPreference = 'Continue'
    $said = New-Object System.Collections.Generic.List[string]
    # Three parts at once when there is memory for it; else as many as .cargo\config.toml says.
    $free = (Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1MB
    $atOnce = if ($free -gt 2 -and [Environment]::ProcessorCount -ge 4) { @('-j', '3') } else { @() }
    & cargo build --locked @atOnce @args 2>&1 | ForEach-Object {
        $line = "$_"
        if ($line -match '^\s+Compiling (\S+)') { Say "  $($Matches[1])" } else { $said.Add($line) }
    }
    $script:built = $LASTEXITCODE -eq 0
    if (-not $script:built) { $said | Where-Object { $_ -notmatch 'lints\.cargo|Zcargo-lints|nightly|manifest\)|^\s*$|RemoteException$' } | ForEach-Object { Say $_ } }
}
# The builds GitHub made, the newest first; nothing when it cannot be reached.
function Get-Builds {
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    try { $all = Invoke-RestMethod "https://api.github.com/repos/$At/releases?per_page=20" -UserAgent 'HyperSpace-updater' -TimeoutSec 20 } catch { return }
    $all | Where-Object { -not $_.draft -and -not $_.prerelease -and $_.tag_name -match '^build-\d+$' } | Sort-Object { Get-Number $_.tag_name } -Descending
}
# The number in "build-12" and in "build 12, 2026-12-29"; 0 for a version that was built here.
function Get-Number([string]$name) { if ($name -match '^build[- ](\d+)') { [int]$Matches[1] } else { 0 } }
# Fetches a build and unpacks it into $into, when it is exactly what GitHub made.
function Receive-Build($build, [string]$into) {
    $file = $build.assets | Where-Object { $_.name -eq 'HyperSpace-windows.zip' }
    if (-not $file -or -not "$($file.browser_download_url)".StartsWith("https://github.com/$At/")) { Stop-Here 'That build has no program for Windows, so nothing was changed.' }
    Say ('Fetching {0} ({1:0.0} MB)...' -f $build.name, ($file.size / 1MB))
    $zip = "$into.zip"
    try { Invoke-WebRequest $file.browser_download_url -OutFile $zip -UseBasicParsing -UserAgent 'HyperSpace-updater' }
    catch { Stop-Here "It could not be fetched, so nothing was changed: $($_.Exception.Message)" }
    $sum = (Get-FileHash $zip -Algorithm SHA256).Hash
    if ("$($file.digest)" -ne "sha256:$sum") { Remove-Item $zip; Stop-Here 'What arrived is not what GitHub made, so nothing was changed. Try again in a moment.' }
    if (Test-Path $into) { Remove-Item $into -Recurse -Force }
    Expand-Archive $zip $into
    Remove-Item $zip
}
# Puts $from in the place of $to. A program that is running can be moved out of the way, not overwritten.
function Switch-File([string]$from, [string]$to, [string]$aside) {
    if (Test-Path $aside) {
        try { Remove-Item $aside -Force } catch { Move-Item $aside "$aside.$(Get-Date -Format yyyyMMddHHmmss).old" -Force }
    }
    if (Test-Path $to) { Move-Item $to $aside -Force }
    Move-Item $from $to -Force
}

# All of it or nothing: a program that is running can be moved, one that something else is reading cannot.
function Assert-Movable([string[]]$files) {
    foreach ($file in $files | Where-Object { Test-Path $_ }) {
        try { Move-Item $file "$file.try"; Move-Item "$file.try" $file }
        catch { Stop-Here "Something else is using $file, so nothing was changed. Try again in a moment." }
    }
}

New-Item -ItemType Directory -Force $To, $previous | Out-Null
# What was still running when an earlier update moved it aside.
Get-ChildItem $previous -Filter *.old | ForEach-Object { try { Remove-Item $_.FullName -Force } catch { } }

if ($Back) {
    if (-not (Test-Path (Join-Path $previous 'hyperspace.exe'))) { Stop-Here 'There is no earlier version to go back to.' }
    $all = $programs + 'version.txt'
    Assert-Movable (@($all | ForEach-Object { Join-Path $previous $_ }) + @($all | ForEach-Object { Join-Path $To $_ }))
    foreach ($name in $all) {
        $old = Join-Path $previous $name
        if (-not (Test-Path $old)) { continue }
        $between = Join-Path $To "$name.back"
        Move-Item $old $between -Force
        Switch-File $between (Join-Path $To $name) $old
    }
    Say "Back at $(Get-Version $To). The other one is kept: the same again goes forward."
    if (-not $NoStart) { Start-Process (Join-Path $To 'hyperspace.exe') }
    exit 0
}

$before = Get-Version $To
$sources = @{}
if (-not ($Build -or $Small)) {
    # 1. and 2. GitHub has built and tested it already.
    Say 'Looking for a newer build on GitHub...'
    $builds = @(Get-Builds)
    if (-not $builds) { Stop-Here "GitHub could not be reached, or has no build yet, so nothing was changed.`nTo build HyperSpace here instead: ""Rebuild HyperSpace.cmd""." }
    $all = -not ($programs + 'examples' | Where-Object { -not (Test-Path (Join-Path $To $_)) })
    if ($all -and (Get-Number $before) -ge (Get-Number $builds[0].tag_name)) {
        Say "There is nothing newer: $before"
        if (-not $NoStart -and -not (Get-Process hyperspace -ErrorAction SilentlyContinue)) { Start-Process (Join-Path $To 'hyperspace.exe') }
        exit 0
    }
    $from = Join-Path $To 'new'
    Receive-Build $builds[0] $from
    $example = Join-Path $from 'examples\arcade.stack'
    $commit = Get-Version $from
    # Coming from a version that was built here, only the newest says what is new.
    $since = if (Get-Number $before) { $builds | Where-Object { (Get-Number $_.tag_name) -gt (Get-Number $before) } } else { $builds[0] }
    $news = @($since | ForEach-Object { "$($_.body)" -split "`r?`n" } | Where-Object { $_ -match '^- ' } | ForEach-Object { "  $_" })
} else {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { Stop-Here 'Rust is not installed, or this window does not know it: see https://rustup.rs' }

    # 1. What is new, when this folder came from somewhere that has more.
    $upstream = Read-Git rev-parse --abbrev-ref '@{upstream}'
    if ($upstream) {
        Say "Looking for something new in $upstream..."
        if ($null -eq (Read-Git fetch --quiet)) {
            Say '  It could not be reached; going on with what is here.'
        } else {
            $behind = [int](Read-Git rev-list --count 'HEAD..@{upstream}')[0]
            if ($behind -and (Read-Git status --porcelain --untracked-files=no)) {
                Say "  There are $behind new changes, and changes of your own here: those are left as they are."
            } elseif ($behind -and $null -eq (Read-Git merge --ff-only --quiet '@{upstream}')) {
                Say '  This folder has gone its own way; going on with what is here.'
            } else {
                Say "  $behind new changes."
            }
        }
    }

    # 2. Only what changed is built. The player and the editor share nearly everything.
    Say 'Building what changed...'
    Push-Location $root
    try {
        Build-Parts -p hyperspace-desktop -p hyperspace-player -p stack-cli --features 'hyperspace-desktop/windowed,hyperspace-player/windowed'
        if (-not $built) { Stop-Here 'It does not build; the reason is above. What you had is still in place.' }
        if ($Small) {
            Say 'Building the small player. This takes several minutes...'
            Build-Parts --profile player -p hyperspace-player
            if (-not $built) { Stop-Here 'The small player does not build; the reason is above. What you had is still in place.' }
        }
    } finally { Pop-Location }
    $from = Join-Path $root 'target\debug'
    $example = Join-Path $root 'examples\arcade.stack'
    if ($Small) { $sources['hyperspace-player.exe'] = Join-Path $root 'target\player\hyperspace-player.exe' }
    $commit = @(Read-Git log -1 --format='%h %cs')[0]
    if (Read-Git status --porcelain --untracked-files=no) { $commit = "$commit and changes since" }
    $was = ($before -split ' ')[0]
    $news = @(if ($was -and -not (Get-Number $before)) { Read-Git log --format='  - %s' "$was..HEAD" })
}
$ready = $clock.Elapsed

# 3. Try it before it takes the place of what works.
$ErrorActionPreference = 'Continue'
$answer = & (Join-Path $from 'stack-cli.exe') validate $example 2>&1 | Out-String
$ErrorActionPreference = 'Stop'
if ($LASTEXITCODE) { Stop-Here "The new version does not open an example, so it was not put in place:`n$answer" }

# 4. In place, the one before kept.
foreach ($name in $programs) { if (-not $sources[$name]) { $sources[$name] = Join-Path $from $name } }
$changed = @($programs | Where-Object {
        $now = Join-Path $To $_
        -not (Test-Path $now) -or (Get-FileHash $now).Hash -ne (Get-FileHash $sources[$_]).Hash
    })
# Fetched again because a program was missing or damaged: then the version before stays the one it was.
$again = $commit -eq $before -and -not ($Build -or $Small)
if ($again -and $changed) {
    Assert-Movable @($changed | ForEach-Object { Join-Path $To $_ })
    foreach ($name in $changed) { Switch-File $sources[$name] (Join-Path $To $name) (Join-Path $previous "$name.old") }
} elseif ($changed) {
    Assert-Movable @($changed | ForEach-Object { Join-Path $To $_ })
    # All of the version before is kept together, also what did not change.
    foreach ($name in $programs + 'version.txt') {
        $now = Join-Path $To $name
        if ($name -in $changed) {
            Copy-Item $sources[$name] "$now.new" -Force
            Switch-File "$now.new" $now (Join-Path $previous $name)
        } elseif (Test-Path $now) {
            try { Copy-Item $now (Join-Path $previous $name) -Force } catch { }
        }
    }
}
Set-Content (Join-Path $To 'version.txt') $commit
# File > Open an example looks beside the program. What somebody else has put into that folder stays.
Copy-Item (Join-Path $(if ($Build -or $Small) { $root } else { $from }) 'examples') $To -Recurse -Force
if (-not ($Build -or $Small)) {
    foreach ($name in 'LICENSE', 'THIRD-PARTY.txt') { Copy-Item (Join-Path $from $name) $To -Force }
    Remove-Item $from -Recurse -Force
}

if (-not $NoShortcut) {
    $link = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path ([Environment]::GetFolderPath('Programs')) 'HyperSpace.lnk'))
    $link.TargetPath = Join-Path $To 'hyperspace.exe'
    $link.WorkingDirectory = [Environment]::GetFolderPath('MyDocuments')
    $link.Description = 'Design programs as stacks of cards'
    $link.Save()
}

Say ''
if ($changed) {
    Say "HyperSpace is up to date: $commit"
    if ($news) { Say 'New in it:'; $news | Select-Object -First 15 | ForEach-Object { Say $_ } }
    if (Get-Process hyperspace -ErrorAction SilentlyContinue) { Say 'The HyperSpace that is open is still the old one: save your work, close it and start it again.' }
} else {
    Say "Nothing had changed: $commit"
}
Say ("{0} in {1:m\:ss}, all done in {2:m\:ss}. It is in {3}" -f $(if ($Build -or $Small) { 'Built' } else { 'Fetched' }), $ready, $clock.Elapsed, $To)
if (-not $NoStart -and -not (Get-Process hyperspace -ErrorAction SilentlyContinue)) { Start-Process (Join-Path $To 'hyperspace.exe') }
exit 0
