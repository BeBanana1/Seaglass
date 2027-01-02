<#
.SYNOPSIS
  Builds then publishes Seaglass for Windows, Android, Linux and macOS, on the same commit.

.DESCRIPTION
  1. Checks the git tree, the `v<version>` tag (absent, or already on HEAD) and, with
     -Publish, that the version was prepared (`prepare-release.ps1`).
  2. Builds the Windows installer (`release.ps1`), the APK (`release-android.ps1`), then
     the AppImage (`release-linux.ps1`, in WSL), without publishing anything: if a build
     fails, nothing is online. GitHub builds the macOS app meanwhile (`release-macos.ps1`,
     #371: started first). GitHub is often short of Macs: if it has not finished by then, macOS
     does not hold the others back, it is added to the release afterwards (step 4).
  3. With -Publish: publishes Android, Linux, macOS then Windows (`-PublishOnly`: the files of
     the step 2 build, checked through their stamp), sets the tag, then creates the GitHub
     release with the files of every platform (`github-release.ps1`). Windows goes last: it
     uploads latest.json, which also announces the AppImage and the macOS app to the updater
     (gitea#314). The server copies only happen when SEAGLASS_RELEASE_DEST is set (#232): without
     it, the GitHub release is the publication, and its failure stops the script.
  4. If macOS was not ready: waits for it, then adds it to the release (`release-macos.ps1
     -Publish`). A failure there leaves the other platforms published.
  5. With -Publish and SEAGLASS_SITE_DEST set: republishes the website (`publish-site.ps1`),
     whose download page is built from the release just published (#232). Once, after macOS:
     a page built before would offer no macOS app at all.

  -SkipLinux leaves Linux out (WSL or its build distribution missing).
  macOS is only included with SEAGLASS_MACOS_RELEASE=1 (environment or .env); -SkipMacos leaves it
  out once (GitHub short of Macs).
  A platform left out is not published even if it was already built on this commit (#422), and its
  own script then has to build it again before publishing it.

  Keys, passwords and environment variables: those of release.ps1, release-android.ps1,
  release-linux.ps1, release-macos.ps1 and github-release.ps1. Each step runs in its own
  PowerShell process;
  the first one that fails stops everything.

.EXAMPLE
  powershell -File scripts/release-all.ps1            # builds everything, publishes nothing
  powershell -File scripts/release-all.ps1 -Publish   # builds, publishes, tags, GitHub release
  powershell -File scripts/release-all.ps1 -Publish -Notes "- Playback fix"
#>
param(
    [switch]$Publish,
    [string]$Notes,
    # Without the Linux AppImage (WSL or its build distribution missing).
    [switch]$SkipLinux,
    # Without macOS, even with SEAGLASS_MACOS_RELEASE=1.
    [switch]$SkipMacos
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

function Fail($message) { Write-Host "ERROR: $message" -ForegroundColor Red; exit 1 }
function Step($message) { Write-Host "`n=== $message ===" -ForegroundColor Magenta }
. (Join-Path $PSScriptRoot 'release-env.ps1')
. (Join-Path $PSScriptRoot 'release-notes.ps1')
. (Join-Path $PSScriptRoot 'build-stamp.ps1')

# Each script in its own process: its `exit` and its environment variables do not affect
# this one. Called directly (not in a function) so that their output goes to the console
# without being captured, colors included; exit code in $LASTEXITCODE.
$ps = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File')
$windows = Join-Path $PSScriptRoot 'release.ps1'
$android = Join-Path $PSScriptRoot 'release-android.ps1'
$linux = Join-Path $PSScriptRoot 'release-linux.ps1'
$macos = Join-Path $PSScriptRoot 'release-macos.ps1'
$github = Join-Path $PSScriptRoot 'github-release.ps1'
$site = Join-Path $PSScriptRoot 'publish-site.ps1'

# --- 1. Checks -------------------------------------------------------------------
# Repeated by each script; done here to fail before the builds.
$version = (Get-Content VERSION -Raw).Trim()
if ($version -notmatch '^\d+\.\d+\.\d+$') { Fail "invalid VERSION: '$version'" }
$tag = "v$version"
if (git status --porcelain) { Fail "there are uncommitted changes" }
if ($Publish) {
    Assert-ReleaseBranch
    Assert-ReleasePrepared $version
    # $null: no server copy, the GitHub release is the publication (#232).
    $dest = Get-ReleaseDest (Use-UpdateBaseUrl)
    if ((git tag --list $tag) -and (git rev-parse "$tag^{commit}") -ne (git rev-parse HEAD)) {
        Fail "tag $tag exists on another commit: run 'pnpm release:prepare' first"
    }
}
$buildArgs = if ($Notes) { @('-Notes', $Notes) } else { @() }
$withMacos = (Test-MacosRelease) -and -not $SkipMacos
# True once the macOS app is built, signed and part of what is published with the others.
$macosReady = $false

# --- 2. Builds --------------------------------------------------------------------------
# The builds write the notes of the desktop updates, without macOS's changes: its app may never come,
# or after the others. release-macos.ps1 writes latest.json again with them once the app is signed,
# whatever the setting (release-notes.ps1). Put back afterwards: the console may be kept.
$macosSetting = $env:SEAGLASS_MACOS_RELEASE
$env:SEAGLASS_MACOS_RELEASE = '0'
try {
    # GitHub's Mac first: it works while this PC builds the rest.
    if ($withMacos) {
        Step "macOS ${version}: starting the build on GitHub"
        powershell @ps $macos -StartOnly
        if ($LASTEXITCODE -ne 0) { Fail "macOS build not started, nothing was published (or rerun with -SkipMacos)" }
    }
    # Only what this run builds goes out (#422). latest.json announces, and the GitHub release
    # attaches, every platform whose stamp is of this commit: an older build of a platform left out,
    # or of a Mac that is not ready in time, would go with the others. A platform built below gets
    # its stamp again. Without -Publish too: these builds can be published later (-PublishOnly).
    Clear-BuildStamp 'linux'
    Clear-BuildStamp 'macos'
    Step "Windows ${version}: build"
    powershell @ps $windows @buildArgs
    if ($LASTEXITCODE -ne 0) { Fail "Windows build failed, nothing was published" }
    Step "Android ${version}: build"
    powershell @ps $android @buildArgs
    if ($LASTEXITCODE -ne 0) { Fail "Android build failed, nothing was published" }
    if ($SkipLinux) {
        Write-Host "`nLinux left out (-SkipLinux)" -ForegroundColor Yellow
    } else {
        Step "Linux ${version}: build"
        powershell @ps $linux @buildArgs
        if ($LASTEXITCODE -ne 0) { Fail "Linux build failed, nothing was published (or rerun with -SkipLinux)" }
    }
    if ($withMacos -and $Publish) {
        Step "macOS ${version}: signature, if GitHub has finished"
        powershell @ps $macos @buildArgs -IfReady
        # A build that failed too: the reason shows again at step 4, once the others are online.
        $macosReady = $LASTEXITCODE -eq 0
        if (-not $macosReady) { Write-Host "`nmacOS is not ready: published after the others" -ForegroundColor Yellow }
    } elseif ($withMacos) {
        Step "macOS ${version}: waiting for GitHub, then signature"
        powershell @ps $macos @buildArgs
        if ($LASTEXITCODE -ne 0) { Fail "macOS build failed (or rerun with -SkipMacos)" }
        $macosReady = $true
    } else {
        $why = if ($SkipMacos) { '-SkipMacos' } else { 'SEAGLASS_MACOS_RELEASE is not 1' }
        Write-Host "`nmacOS left out ($why)" -ForegroundColor Yellow
    }
} finally { $env:SEAGLASS_MACOS_RELEASE = $macosSetting }
$names = @('Windows', 'Android') + @(if (-not $SkipLinux) { 'Linux' }) + @(if ($macosReady) { 'macOS' })
$platforms = ($names[0..($names.Count - 2)] -join ', ') + " and $($names[-1])"

if (-not $Publish) {
    Write-Host "`n$platforms builds done, nothing was published (add -Publish)." -ForegroundColor Green
    exit 0
}

# --- 3. Publishing ---------------------------------------------------------------------
# Windows last: its publication uploads latest.json, which also announces the AppImage
# (gitea#314) and the macOS app; it checks that every announced file is already online.
Step "Android ${version}: publishing"
powershell @ps $android -PublishOnly -SkipGitHubRelease
if ($LASTEXITCODE -ne 0) {
    Fail "Android publishing failed, nothing else was published (rerun: powershell -File scripts/release-all.ps1 -Publish)"
}
if (-not $SkipLinux) {
    Step "Linux ${version}: publishing"
    powershell @ps $linux -PublishOnly -SkipGitHubRelease
    if ($LASTEXITCODE -ne 0) {
        Fail ("Android is published but not Linux nor what follows. To finish:`n" +
            "    powershell -File scripts/release-linux.ps1 -PublishOnly`n" +
            $(if ($macosReady) { "    powershell -File scripts/release-macos.ps1 -PublishOnly`n" }) +
            "    powershell -File scripts/release.ps1 -PublishOnly")
    }
}
if ($macosReady) {
    Step "macOS ${version}: publishing"
    powershell @ps $macos -PublishOnly -SkipGitHubRelease
    if ($LASTEXITCODE -ne 0) {
        Fail ("$(($names | Where-Object { $_ -notin 'Windows', 'macOS' }) -join ' and ') published, but neither macOS nor Windows. To finish:`n" +
            "    powershell -File scripts/release-macos.ps1 -PublishOnly`n" +
            "    powershell -File scripts/release.ps1 -PublishOnly")
    }
}
Step "Windows ${version}: publishing (latest.json last)"
powershell @ps $windows -PublishOnly -SkipGitHubRelease
if ($LASTEXITCODE -ne 0) {
    Fail ("$(($names | Where-Object { $_ -ne 'Windows' }) -join ' and ') published, but not Windows nor the updater manifest. To finish:`n" +
        "    powershell -File scripts/release.ps1 -PublishOnly")
}

# With a server copy, everything is already online there: a failure here is only a warning
# (gitea#108). Without one (#232), the GitHub release is the publication.
Step "GitHub release $tag"
powershell @ps $github -Version $version
if ($LASTEXITCODE -ne 0) {
    $redo = "To redo it alone: powershell -File scripts/github-release.ps1"
    if (-not $dest) { Fail "GitHub release failed: $tag is tagged but not published.`n    $redo" }
    Write-Host ("WARNING: GitHub release not created, the updates stay published on the server.`n" +
        "    Builds that read the GitHub release (#141) do not see it yet.`n    $redo") -ForegroundColor Yellow
}
Write-Host "`nSeaglass $version published for $platforms." -ForegroundColor Green

# --- 4. macOS, if it was not ready ------------------------------------------------------
$macosMissing = $withMacos -and -not $macosReady
$finishMacos = "    powershell -File scripts/release-macos.ps1 -Publish`n" +
    $(if ($dest) { "    powershell -File scripts/release.ps1 -PublishOnly -SkipGitHubRelease`n" }) +
    $(if (Get-ReleaseSetting 'SEAGLASS_SITE_DEST') { "    powershell -File scripts/publish-site.ps1" })
if ($macosMissing) {
    Step "macOS ${version}: waiting for GitHub, then publishing"
    Write-Host ("The others are online: this can be interrupted, and finished later with:`n$finishMacos")
    powershell @ps $macos @buildArgs -Publish
    # Server copy: only the Windows publication uploads latest.json there, which now announces macOS.
    if ($LASTEXITCODE -eq 0 -and $dest) { powershell @ps $windows -PublishOnly -SkipGitHubRelease }
    $macosMissing = $LASTEXITCODE -ne 0
}

# --- 5. Website -------------------------------------------------------------------------
# The download page is built from the release (#232): republish the site, demo included. A
# failure leaves the previous page, which still offers the previous version.
if (Get-ReleaseSetting 'SEAGLASS_SITE_DEST') {
    Step "Website"
    powershell @ps $site
    if ($LASTEXITCODE -ne 0) {
        Write-Host ("WARNING: website not republished, its download page still shows the previous version.`n" +
            "    To redo it alone: powershell -File scripts/publish-site.ps1") -ForegroundColor Yellow
    }
} else {
    Write-Host "SEAGLASS_SITE_DEST not set: website not republished." -ForegroundColor Yellow
}
if ($macosMissing) {
    Write-Host ("`nWARNING: Seaglass $version is published WITHOUT macOS. To add it:`n$finishMacos") -ForegroundColor Yellow
}
