<#
.SYNOPSIS
  Has GitHub build the macOS app, then signs and (on request) publishes it (#371).

.DESCRIPTION
  Only a Mac can build the app: GitHub does it (`.github/workflows/macos-app.yml`, started by
  this script), and the updater's key stays on this PC.
  1. Checks the git tree, the version and that this commit is on GitHub.
  2. Starts the workflow on this commit, or takes the last run started for it, and waits. A run
     for which GitHub found no Mac is started again, up to 7 times; any other failure stops here.
  3. Downloads its files and refuses them unless they are of this commit and this version, with
     this update address, this public key and every service set in this PC's `.env`.
  4. Signs the update archive (same key as Windows and Linux, `signing-key.ps1`), then puts the
     files to publish in `release/`:
       release/macos.json                                     read by the download page
       release/<version>/Seaglass_<version>_aarch64.dmg
       release/<version>/Seaglass_<version>_aarch64.app.tar.gz(.sig)   for the updater
     `release/latest.json` is written again (`updater-manifest.ps1`) and, as for Linux, only
     uploaded by the Windows publication.
  5. With -Publish: server copy if SEAGLASS_RELEASE_DEST is set, tag, GitHub release, as
     release-linux.ps1 does.

  -StartOnly stops once the workflow is started: release-all.ps1 does it first, so that the Mac
  works while the PC builds the other platforms. If the last run of this commit failed, it starts
  a new one.
  -IfReady does not wait: exit code 2 if GitHub has not finished. release-all.ps1 then publishes the
  other platforms first. A run for which GitHub found no Mac is started again on the way.
  -Rebuild starts a new run even if this commit has one (after changing a repository secret).
  -PublishOnly skips steps 2 to 4 and publishes the last build, if it was made on this commit.

  Once the version's tag is on GitHub, macOS can be added to the release from the tag's commit at
  any time, even if `main` has moved on (after a `git pull`: `git switch --detach v<version>`).

  Settings (environment or .env), on top of those of release-linux.ps1:
    SEAGLASS_GITHUB_REPO    repository `owner/name` (required)
    SEAGLASS_GITHUB_TOKEN   see github-release.ps1; the token also needs "Actions: Read and write"
  The repository needs the secrets listed in docs/macos.md, "Releases".

.EXAMPLE
  powershell -File scripts/release-macos.ps1               # builds into release/
  powershell -File scripts/release-macos.ps1 -Publish      # builds, publishes and tags
  powershell -File scripts/release-macos.ps1 -PublishOnly  # publishes the last build
#>
param(
    [switch]$Publish,
    [string]$Notes,
    # Starts the build on GitHub and returns.
    [switch]$StartOnly,
    # Exit code 2 instead of waiting for GitHub.
    [switch]$IfReady,
    # A new run, even if this commit already has one.
    [switch]$Rebuild,
    # Publishes the last build instead of making a new one (implies -Publish).
    [switch]$PublishOnly,
    # The GitHub release is made by the caller (release-all.ps1).
    [switch]$SkipGitHubRelease
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

function Fail($message) { Write-Host "ERROR: $message" -ForegroundColor Red; exit 1 }
function Step($message) { Write-Host "==> $message" -ForegroundColor Cyan }
. (Join-Path $PSScriptRoot 'build-stamp.ps1')
. (Join-Path $PSScriptRoot 'updater-manifest.ps1')
. (Join-Path $PSScriptRoot 'release-notes.ps1')
. (Join-Path $PSScriptRoot 'release-env.ps1')
if ($PublishOnly) { $Publish = $true }

$workflow = 'macos-app.yml'
# `run-name` of the workflow when this script starts it.
$runTitle = 'macOS release'
# Settings the workflow takes from repository secrets: one set here and missing there would give an
# app without that service.
$secretNames = 'TIDAL_CLIENT_ID', 'TIDAL_CLIENT_SECRET', 'SEAGLASS_RELAY_BASE_URL', 'SEAGLASS_RELAY_KEY',
    'DISCORD_CLIENT_ID', 'LASTFM_API_KEY', 'LASTFM_API_SECRET'

# --- 1. Checks --------------------------------------------------------------------------
$version = (Get-Content VERSION -Raw).Trim()
if ($version -notmatch '^\d+\.\d+\.\d+$') { Fail "invalid VERSION: '$version'" }
$tag = "v$version"
# No -AllowDirty: GitHub builds a commit, not this folder.
if (git status --porcelain) { Fail "there are uncommitted changes" }
$head = (git rev-parse HEAD).Trim()
$tagExists = [bool](git tag --list $tag)
if ($Publish) {
    # First: `main` that has moved on also fails the two others, which would not say what to do.
    if ($tagExists -and (git rev-parse "$tag^{commit}") -ne $head) {
        Fail ("tag $tag is on another commit. To add macOS to that release, run this again after`n" +
            "    git switch --detach $tag`n(then 'git switch main'). For a new version: 'pnpm release:prepare'.")
    }
    Assert-ReleaseBranch $tag
    Assert-ReleasePrepared $version
}

$updateBase = Use-UpdateBaseUrl
# The manifests and files published to the server carry its own address (#141): the same one
# unless the app reads the GitHub release.
$serverUrl = Get-ServerBaseUrl $updateBase
# $null: no server copy, the GitHub release is the publication (#232).
$dest = Get-ReleaseDest $updateBase
$dmgName = "Seaglass_${version}_aarch64.dmg"
$archiveName = "Seaglass_${version}_aarch64.app.tar.gz"
$out = Join-Path $root "release\$version"
$dmgOut = Join-Path $out $dmgName
$archiveOut = Join-Path $out $archiveName
$sigOut = "$archiveOut.sig"
$manifestPath = Join-Path $root 'release\macos.json'

# Runs `gh api` and returns its JSON, or $null if it failed.
function Get-GitHubJson([string]$path) {
    $ErrorActionPreference = 'Continue'
    $json = gh api $path 2>$null
    if ($LASTEXITCODE -ne 0) { return $null }
    ($json -join "`n") | ConvertFrom-Json
}

# Runs this script started for this commit, newest first.
function Get-ReleaseRuns {
    $found = Get-GitHubJson "repos/$repo/actions/workflows/$workflow/runs?event=workflow_dispatch&head_sha=$head&per_page=50"
    if (-not $found) { Fail "cannot read the runs of $workflow in ${repo}: does the token have `"Actions: Read and write`"?" }
    @($found.workflow_runs | Where-Object { $_.display_title -eq $runTitle } | Sort-Object id -Descending)
}

function Start-ReleaseRun {
    $known = @(Get-ReleaseRuns | ForEach-Object { $_.id })
    $previousPreference = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    $answer = gh workflow run $workflow -R $repo --ref $ref -f "update_base_url=$updateBase" -f "updater_pubkey=$env:SEAGLASS_UPDATER_PUBKEY" 2>&1 | ForEach-Object { "$_" }
    $code = $LASTEXITCODE
    $ErrorActionPreference = $previousPreference
    if ($code -ne 0) { Fail "GitHub did not start ${workflow}:`n    $($answer -join "`n    ")" }
    # The run shows up a few seconds later.
    foreach ($try in 1..12) {
        Start-Sleep -Seconds 5
        $new = @(Get-ReleaseRuns | Where-Object { $known -notcontains $_.id })
        if ($new) { return $new[0] }
    }
    Fail "the run started on GitHub cannot be found: did '$ref' move? See https://github.com/$repo/actions/workflows/$workflow"
}

# True if the run ended because GitHub found no Mac for it: no step of its job was ever run. The run
# has then failed, its job alone is "cancelled"; a run cancelled by someone is left alone.
function Test-NoRunner($run) {
    if ($run.conclusion -ne 'failure') { return $false }
    $jobs = Get-GitHubJson "repos/$repo/actions/runs/$($run.id)/jobs"
    if (-not $jobs -or -not $jobs.jobs) { return $false }
    -not @($jobs.jobs | Where-Object { $_.runner_name -or $_.steps })
}

# GitHub refuses if the run has already been started again, by the -IfReady of a moment ago for
# instance, which it can go on describing as finished for a while: only a real refusal stops here.
function Restart-ReleaseRun($run) {
    foreach ($try in 1..6) {
        $previousPreference = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        gh run rerun $run.id -R $repo 2>$null | Out-Null
        $code = $LASTEXITCODE
        $ErrorActionPreference = $previousPreference
        if ($code -eq 0) { return }
        Start-Sleep -Seconds 10
        $fresh = Get-GitHubJson "repos/$repo/actions/runs/$($run.id)"
        if ($fresh -and ($fresh.run_attempt -gt $run.run_attempt -or $fresh.status -ne 'completed')) { return }
    }
    Fail "could not start the run again: $($run.html_url)"
}

# Waits for the end of a run; returns it. Long: nothing else waits for it (release-all.ps1), and
# GitHub takes 15 minutes to say that it has no Mac.
function Wait-ReleaseRun($run) {
    $deadline = (Get-Date).AddMinutes(150)
    $retries = 0
    $shown = ''
    # Attempt waited for: GitHub can go on describing the previous one for a while after a rerun.
    $attempt = $run.run_attempt
    while ($true) {
        if ($run.run_attempt -lt $attempt) {
            # Not the new attempt yet.
        } elseif ($run.status -eq 'completed') {
            if ($run.conclusion -eq 'success') { return $run }
            if ($retries -ge 7 -or -not (Test-NoRunner $run)) {
                Fail ("the macOS build ended with '$($run.conclusion)': $($run.html_url)`n" +
                    "    For a new one: powershell -File scripts/release-macos.ps1 -Rebuild")
            }
            $retries++
            Write-Host "    GitHub found no Mac, asking again ($retries of 7)" -ForegroundColor Yellow
            Restart-ReleaseRun $run
            $attempt = $run.run_attempt + 1
        } elseif ($run.status -ne $shown) {
            $shown = $run.status
            Write-Host "    $(Get-Date -Format 'HH:mm') $shown"
        }
        if ((Get-Date) -gt $deadline) { Fail "still no macOS build after 2 h 30: $($run.html_url)" }
        Start-Sleep -Seconds 20
        # A failed reading is tried again on the next round.
        $fresh = Get-GitHubJson "repos/$repo/actions/runs/$($run.id)"
        if ($fresh) { $run = $fresh }
    }
}

# Key identifier of a minisign public key or signature in Tauri's form (base64 of the file): the 8
# bytes after the algorithm, on its second line.
function Get-MinisignKeyId([string]$encoded) {
    $text = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($encoded.Trim()))
    $bytes = [Convert]::FromBase64String(($text -split '\r?\n')[1].Trim())
    [BitConverter]::ToString($bytes, 2, 8)
}

if (-not $PublishOnly) {
    # --- 2. Build on GitHub -----------------------------------------------------------------
    if (-not (Get-Command gh -ErrorAction SilentlyContinue)) { Fail "GitHub CLI (gh) not found" }
    $repo = Get-ReleaseSetting 'SEAGLASS_GITHUB_REPO'
    if (-not $repo) { Fail "SEAGLASS_GITHUB_REPO is required (environment or .env)" }
    $keyPath = if ($env:SEAGLASS_SIGNING_KEY) { $env:SEAGLASS_SIGNING_KEY } else { Join-Path $HOME '.tauri\seaglass.key' }
    if (-not (Test-Path $keyPath)) { Fail "signing key not found: $keyPath" }
    Use-UpdaterPubkey $keyPath

    # The workflow starts on a branch or a tag, at the commit GitHub has for it. The version's tag
    # once it is there: unlike `main`, it does not move.
    if ((Get-PublishedTagCommit $tag) -eq $head) {
        $ref = $tag
    } else {
        $ref = "$(git symbolic-ref --short -q HEAD)".Trim()
        if (-not $ref) { Fail "HEAD is detached: GitHub builds a branch or a published tag" }
        $remote = "$(git ls-remote origin "refs/heads/$ref")".Split("`t")[0].Trim()
        if ($remote -ne $head) { Fail "'$ref' is not at this commit on GitHub: push it first" }
    }

    . (Join-Path $PSScriptRoot 'credentials.ps1')
    . (Join-Path $PSScriptRoot 'github-token.ps1')
    $previousToken = $env:GH_TOKEN
    try {
        Step "Seaglass $version for macOS, on GitHub"
        Write-Host "    as $(Use-GitHubToken)"
        $run = $null
        if (-not $Rebuild) {
            # The last one, even failed: Wait-ReleaseRun says why, rather than a new run hiding it.
            $run = @(Get-ReleaseRuns)[0]
            if ($StartOnly -and $run -and $run.status -eq 'completed' -and $run.conclusion -ne 'success') {
                Write-Host "    the last run ended with '$($run.conclusion)': $($run.html_url)"
                $run = $null
            }
        }
        if ($run) {
            Write-Host "    run already there ($($run.status)): $($run.html_url)"
        } else {
            $run = Start-ReleaseRun
            Write-Host "    started: $($run.html_url)"
        }
        if ($StartOnly) { exit 0 }
        if ($IfReady -and ($run.status -ne 'completed' -or (Test-NoRunner $run))) {
            if ($run.status -eq 'completed') {
                Write-Host "    GitHub found no Mac, asking again" -ForegroundColor Yellow
                Restart-ReleaseRun $run
            } else {
                Write-Host "    not finished"
            }
            exit 2
        }
        # Asked now rather than after the wait.
        Step "signing key"
        . (Join-Path $PSScriptRoot 'signing-key.ps1')
        $keyPassword = Get-SigningKeyPassword $keyPath
        Step "macOS build"
        $run = Wait-ReleaseRun $run

        # --- 3. Files of the run ----------------------------------------------------------------
        Step "files"
        $download = Join-Path $root 'release\.build\macos'
        if (Test-Path $download) { Remove-Item $download -Recurse -Force }
        New-Item -ItemType Directory -Force $download | Out-Null
        $ErrorActionPreference = 'Continue'
        gh run download $run.id -R $repo -n release -D $download 2>$null
        $code = $LASTEXITCODE
        $ErrorActionPreference = 'Stop'
        if ($code -ne 0) { Fail "could not download the files of $($run.html_url) (kept 30 days; -Rebuild makes new ones)" }
    } finally { $env:GH_TOKEN = $previousToken }

    $buildPath = Join-Path $download 'build.json'
    if (-not (Test-Path $buildPath)) { Fail "the run left no build.json" }
    $build = Get-Content $buildPath -Raw -Encoding UTF8 | ConvertFrom-Json
    $redo = "    then run this script again with -Rebuild"
    if ($build.commit -ne $head) { Fail "GitHub built $($build.commit), not $head" }
    if ($build.version -ne $version) { Fail "GitHub built $($build.version), not $version" }
    if ($build.updateBaseUrl -cne $updateBase -or $build.updaterPubkey -cne $env:SEAGLASS_UPDATER_PUBKEY) {
        Fail "this build does not have this PC's update address or public key: it would never update itself.`n    Run this script again with -Rebuild"
    }
    $missing = @($secretNames | Where-Object { (Get-ReleaseSetting $_) -and $build.settings -notcontains $_ })
    if ($missing) {
        Fail ("set in .env but not in the secrets of ${repo}: $($missing -join ', ').`n" +
            "    Add them (Settings > Secrets and variables > Actions),`n$redo")
    }
    foreach ($name in $dmgName, $archiveName) {
        $file = Join-Path $download $name
        if (-not (Test-Path $file)) { Fail "the run left no $name" }
        if ((Get-FileHash $file -Algorithm SHA256).Hash -ne "$($build.files.$name)") { Fail "$name does not match build.json" }
    }
    Write-Host "    built on $($head.Substring(0, 8)), $version"

    # --- 4. Signature and files to publish --------------------------------------------------
    # Signed where it was downloaded: github-release.ps1 attaches whatever is in release\<version>\.
    Step "signature of the update"
    $dmg = Join-Path $download $dmgName
    $archive = Join-Path $download $archiveName
    $sig = "$archive.sig"
    $signArgs = @('tauri', 'signer', 'sign', '--app-version', $version)
    # An empty variable is a missing one under PowerShell 5.1: Tauri would ask for the password.
    if (-not $keyPassword) { $signArgs += '--password=' }
    $env:TAURI_SIGNING_PRIVATE_KEY = (Get-Content $keyPath -Raw).Trim()
    $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = $keyPassword
    try {
        pnpm @signArgs $archive | Out-Null
        $signExit = $LASTEXITCODE
    } finally {
        Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY, Env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD -ErrorAction SilentlyContinue
        $keyPassword = $null
    }
    if ($signExit -ne 0 -or -not (Test-Path $sig)) { Fail "the update could not be signed" }
    # `tauri build` compares the two keys for the other platforms, `signer sign` does not.
    if ((Get-MinisignKeyId (Get-Content $sig -Raw)) -ne (Get-MinisignKeyId $env:SEAGLASS_UPDATER_PUBKEY)) {
        Fail "the private key does not go with the public key built into the app: no update would be accepted"
    }
    New-Item -ItemType Directory -Force $out | Out-Null
    Clear-BuildStamp 'macos'
    Remove-Item $dmgOut, $archiveOut, $sigOut -ErrorAction SilentlyContinue
    Move-Item $dmg, $archive, $sig $out

    Step "manifest"
    # From CHANGELOG.md (#49): macos.json gets macOS's entries, latest.json (shared) the desktop ones.
    # The latter with macOS's, whatever the setting: latest.json now announces it.
    $desktopNotes = if ($Notes) { $Notes } else { Get-ReleaseNotes $version 'desktop' -WithMacos $true }
    if (-not $Notes) { $Notes = Get-ReleaseNotes $version 'macos' }
    $item = Get-Item $dmgOut
    $manifest = [ordered]@{
        version  = $version
        url      = "$serverUrl/$version/$dmgName"
        sha256   = (Get-FileHash $dmgOut -Algorithm SHA256).Hash.ToLowerInvariant()
        size     = $item.Length
        notes    = $Notes
        pub_date = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
    }
    [System.IO.File]::WriteAllText($manifestPath, ($manifest | ConvertTo-Json -Depth 3), [System.Text.UTF8Encoding]::new($false))
    Write-BuildStamp 'macos' $version
    $announced = Write-UpdaterManifest $version $desktopNotes $serverUrl
    $size = [math]::Round($item.Length / 1MB, 1)
    Write-Host "    disk image: release\$version\$dmgName ($size MB)"
    Write-Host "    manifest  : release\macos.json -> $serverUrl/macos.json"
    Write-Host "    updater   : release\latest.json ($($announced -join ', ')), uploaded by the Windows publication"
} else {
    Assert-BuildStamp 'macos' $version @($dmgOut, $archiveOut, $sigOut, $manifestPath)
    $manifest = Get-Content $manifestPath -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($manifest.version -ne $version) { Fail "release\macos.json does not describe $version" }
    if ((Get-FileHash $dmgOut -Algorithm SHA256).Hash.ToLowerInvariant() -ne $manifest.sha256) {
        Fail "the disk image no longer matches release\macos.json"
    }
    Write-Host "    reusing the $version build of this commit"
}

# --- 5. Publishing ----------------------------------------------------------------------
if (-not $Publish) {
    Write-Host "Build done, nothing was published (add -Publish)." -ForegroundColor Green
    exit 0
}

if ($dest) {
    Step "publishing to $dest"
    # The manifest goes last: the page only offers the version once the disk image is in place.
    $ssh = Split-SshDestination $dest
    if ($ssh) {
        $sshHost, $remotePath = $ssh
        ssh -n $sshHost "mkdir -p '$remotePath/$version' && chmod 755 '$remotePath/$version'"
        if ($LASTEXITCODE -ne 0) { Fail "could not create the version folder" }
        scp $dmgOut $archiveOut $sigOut "$dest/$version/"
        if ($LASTEXITCODE -ne 0) { Fail "scp failed (disk image and update)" }
        # Readable before the manifest announces them.
        ssh -n $sshHost "chmod 644 '$remotePath/$version/$dmgName' '$remotePath/$version/$archiveName' '$remotePath/$version/$archiveName.sig'"
        if ($LASTEXITCODE -ne 0) { Fail "could not set the permissions on the server" }
        scp $manifestPath "$dest/macos.json"
        if ($LASTEXITCODE -ne 0) { Fail "scp failed (manifest)" }
        ssh -n $sshHost "chmod 644 '$remotePath/macos.json'"
        if ($LASTEXITCODE -ne 0) { Fail "could not set manifest permissions on the server" }
    } else {
        New-Item -ItemType Directory -Force (Join-Path $dest $version) | Out-Null
        Copy-Item $dmgOut, $archiveOut, $sigOut (Join-Path $dest $version) -Force
        Copy-Item $manifestPath (Join-Path $dest 'macos.json') -Force
    }
} else {
    Write-Host "    no SEAGLASS_RELEASE_DEST: the GitHub release is the publication"
}

if ($tagExists) {
    Write-Host "    tag $tag already set on HEAD"
} else {
    Step "tag $tag"
    git tag -a $tag -m "Seaglass $version"
    if ($LASTEXITCODE -ne 0) { Fail "could not create the tag $tag" }
    git push origin $tag
    if ($LASTEXITCODE -ne 0) { Fail "tag push failed" }
}
if ($SkipGitHubRelease) {
    Write-Host "Seaglass $version ready, GitHub release left to the caller." -ForegroundColor Green
    exit 0
}
Invoke-GitHubRelease $version $dest 'the macOS app'
Write-Host "Seaglass $version published for macOS." -ForegroundColor Green
Write-Host "    updates: offered once latest.json is uploaded by the Windows publication (release.ps1)"
