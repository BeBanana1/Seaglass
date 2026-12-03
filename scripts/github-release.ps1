<#
.SYNOPSIS
  Creates (or completes) the GitHub release of a version already published (#108).

.DESCRIPTION
  Called by `release.ps1`, `release-android.ps1` or `release-linux.ps1` with -Publish, or by
  `release-all.ps1` once the tag is pushed, or alone if that step failed. Nothing is rebuilt:
  the attachments are exactly the files published on the update server, taken from
  `release/` (those that exist; at least the installer, the APK or the AppImage):
    release/<version>/Seaglass_<version>_x64-setup.exe
    release/<version>/Seaglass_<version>_x64-setup.exe.sig   (if it exists)
    release/latest.json                       (only if it describes this version)
    release/<version>/Seaglass_<version>_arm64.apk
    release/android.json                      (only if it describes this version)
    release/<version>/Seaglass_<version>_amd64.AppImage
    release/<version>/Seaglass_<version>_amd64.AppImage.sig  (if it exists)
    release/linux.json                        (only if it describes this version)

  The release uses the `v<version>` tag (which must already be on origin), the title
  "Seaglass <version>" and the entries of CHANGELOG.md since the previous tag, every platform
  (#49; without a log section for the version: the manifest's notes, then the git log). If it already exists, its notes stay and attachments with the same name are replaced.

  The manifests attached are copies (`release/github/`) whose addresses point to the
  release's own attachments (#141): builds compiled with the GitHub address
  (`https://github.com/<owner>/<repo>/releases/latest/download`) read them there. So that
  `latest/download/` never serves a half-uploaded release, a new release is created without
  being "Latest", the packages go up before the manifests, every manifest address is checked
  against the attachments, and only then the release becomes "Latest" (unless a higher `v*`
  tag exists: a rerun for an older version never moves it back). A platform missing from the
  latest release has no manifest there (404, no update): publish with `release-all.ps1`.

  Then writes `release/github.json` (#139), the download links of the website: for each
  platform attached (windows, android, linux), the version and the attachment's address as
  GitHub gives it, merged with the previous file (a run that only attaches the APK keeps the
  Windows entry). It goes to SEAGLASS_RELEASE_DEST next to the other manifests; the page only
  uses an entry whose version is the one of the platform's manifest, otherwise the server's
  link. Without a destination, or if the copy fails: a warning, the release stays.

  Goes through the GitHub CLI (`gh`), never through its default login: the token is given
  explicitly, so that a release never goes out under another account signed in on the PC.

  Settings:
    SEAGLASS_GITHUB_TOKEN  token of the account that owns the release (fine-grained,
                           "Contents: Read and write" on the repository; environment or
                           .env, never embedded in the app by build.rs); otherwise the
                           generic Credential Manager entry "seaglass-github-token"
                           (cmdkey /generic:seaglass-github-token /user:seaglass /pass)
    SEAGLASS_GITHUB_REPO   repository `owner/name` (required; environment or .env)
    SEAGLASS_GITHUB_USER   expected login of the token (optional; checked if set)

.EXAMPLE
  powershell -File scripts/github-release.ps1   # version from VERSION
  powershell -File scripts/github-release.ps1 -Version 0.4.7
#>
param([string]$Version)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
. (Join-Path $PSScriptRoot 'credentials.ps1')
. (Join-Path $PSScriptRoot 'release-notes.ps1')

function Fail($message) { Write-Host "ERROR: $message" -ForegroundColor Red; exit 1 }
function Step($message) { Write-Host "==> $message" -ForegroundColor Cyan }

if (-not (Get-Command gh -ErrorAction SilentlyContinue)) { Fail "GitHub CLI (gh) not found" }
if (-not $Version) { $Version = (Get-Content (Join-Path $root 'VERSION') -Raw).Trim() }
if ($Version -notmatch '^\d+\.\d+\.\d+$') { Fail "invalid version: '$Version'" }
$tag = "v$Version"
# No default value (#489).
. (Join-Path $PSScriptRoot 'release-env.ps1')
$repo = Get-ReleaseSetting 'SEAGLASS_GITHUB_REPO'
if (-not $repo) { Fail "SEAGLASS_GITHUB_REPO is required (environment or .env)" }
$expectedUser = Get-ReleaseSetting 'SEAGLASS_GITHUB_USER'

Step "GitHub release $tag"

# --- Files ------------------------------------------------------------------------------
# A manifest is only attached to the version it describes (the last one built); its notes are
# the fallback when CHANGELOG.md has no section for the version.
function Read-Manifest([string]$name) {
    $path = Join-Path $root "release\$name"
    if (-not (Test-Path $path)) { return $null }
    $manifest = Get-Content $path -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($manifest.version -ne $Version) {
        Write-Host "    release\$name does not describe $Version`: not attached"
        return $null
    }
    @{ name = $name; manifest = $manifest; notes = $manifest.notes }
}

$packages = @()
$manifests = @()
$notes = $null
$setup = Join-Path $root "release\$Version\Seaglass_${Version}_x64-setup.exe"
if (Test-Path $setup) {
    $packages += $setup
    # Versions before #108 did not keep the signature in release/.
    if (Test-Path "$setup.sig") { $packages += "$setup.sig" }
    $desktop = Read-Manifest 'latest.json'
    if ($desktop) { $manifests += $desktop; $notes = $desktop.notes }
}
$apk = Join-Path $root "release\$Version\Seaglass_${Version}_arm64.apk"
if (Test-Path $apk) {
    $packages += $apk
    $android = Read-Manifest 'android.json'
    if ($android) {
        $manifests += $android
        if (-not $notes) { $notes = $android.notes }
    }
}
$appImage = Join-Path $root "release\$Version\Seaglass_${Version}_amd64.AppImage"
if (Test-Path $appImage) {
    $packages += $appImage
    # Updater signature, since #314.
    if (Test-Path "$appImage.sig") { $packages += "$appImage.sig" }
    $linux = Read-Manifest 'linux.json'
    if ($linux) {
        $manifests += $linux
        if (-not $notes) { $notes = $linux.notes }
    }
}
if (-not $packages) { Fail "no installer, APK or AppImage of $Version in release\" }

# Copies of the manifests pointing to this release's attachments (#141). An address whose
# file is not attached here stops everything: the manifest would announce a missing file.
$packageNames = @($packages | ForEach-Object { Split-Path $_ -Leaf })
$githubDir = Join-Path $root 'release\github'
New-Item -ItemType Directory -Force $githubDir | Out-Null
$expectedUrls = @()
function ConvertTo-ReleaseUrl([string]$url, [string]$manifestName) {
    $leaf = ($url -split '/')[-1]
    if ($packageNames -notcontains $leaf) { Fail "release\$manifestName announces $leaf, which is not attached" }
    $githubUrl = "https://github.com/$repo/releases/download/$tag/$leaf"
    $script:expectedUrls += $githubUrl
    $githubUrl
}
$manifestFiles = @()
foreach ($entry in $manifests) {
    $manifest = $entry.manifest
    if ($manifest.platforms) {
        foreach ($platform in $manifest.platforms.PSObject.Properties) {
            $platform.Value.url = ConvertTo-ReleaseUrl $platform.Value.url $entry.name
        }
    } else {
        $manifest.url = ConvertTo-ReleaseUrl $manifest.url $entry.name
    }
    $path = Join-Path $githubDir $entry.name
    # UTF-8 without BOM: the updaters read strict JSON.
    [System.IO.File]::WriteAllText($path, ($manifest | ConvertTo-Json -Depth 5), [System.Text.UTF8Encoding]::new($false))
    $manifestFiles += $path
}

# The release holds every platform: all of the log's entries, prefixes kept (#49).
try {
    $fromLog = Get-ReleaseNotes $Version 'all'
    if ($fromLog) { $notes = $fromLog; Write-Host "    notes taken from CHANGELOG.md" }
} catch {
    Write-Host "    $($_.Exception.Message): manifest notes kept"
}
if (-not $notes) {
    Write-Host "    notes taken from git"
    $tags = @(git tag --list 'v*' --sort=v:refname)
    $index = [array]::IndexOf($tags, $tag)
    $range = if ($index -gt 0) { "$($tags[$index - 1])..$tag" } else { $tag }
    $notes = (git log $range --no-merges --pretty=format:'- %s' -n 30) -join "`n"
}

# Without the tag on origin, `gh release create` would make one on the default branch.
$remoteTag = git ls-remote --tags origin "refs/tags/$tag"
if ($LASTEXITCODE -ne 0) { Fail "cannot read the tags of origin" }
if (-not $remoteTag) { Fail "tag $tag is not on origin (push it first)" }

# --- Token ------------------------------------------------------------------------------
# Never shown nor written; only this process's `gh` calls see it.
$token = Get-ReleaseSetting 'SEAGLASS_GITHUB_TOKEN'
if (-not $token) { $token = Read-StoredSecret 'seaglass-github-token' }
if (-not $token) {
    Fail "GitHub token missing: set SEAGLASS_GITHUB_TOKEN (environment or .env) or the Credential Manager entry 'seaglass-github-token'"
}
$previousToken = $env:GH_TOKEN
$env:GH_TOKEN = $token
$token = $null

# Under Windows PowerShell 5.1, 'Stop' turns any stderr line of a native command into a
# terminating error ("release not found" is an expected answer): every `gh` call below
# checks $LASTEXITCODE instead.
$ErrorActionPreference = 'Continue'
try {
    $login = gh api user --jq .login 2>$null
    if ($LASTEXITCODE -ne 0 -or -not $login) { Fail "GitHub token refused" }
    if ($expectedUser -and $login -ne $expectedUser) {
        Fail "the token belongs to '$login', not to '$expectedUser'"
    }
    Write-Host "    as $login"

    gh release view $tag -R $repo --json id 2>$null | Out-Null
    if ($LASTEXITCODE -eq 0) {
        Write-Host "    existing release, attachments updated"
    } else {
        $notesFile = New-TemporaryFile
        try {
            [System.IO.File]::WriteAllText($notesFile.FullName, $notes, [System.Text.UTF8Encoding]::new($false))
            # Not "Latest" yet: latest/download/ keeps serving the previous complete release.
            gh release create $tag -R $repo --verify-tag --latest=false --title "Seaglass $Version" --notes-file $notesFile.FullName | Out-Null
            if ($LASTEXITCODE -ne 0) { Fail "release creation failed" }
        } finally { Remove-Item $notesFile.FullName -ErrorAction SilentlyContinue }
        Write-Host "    release created"
    }

    # Packages first, manifests last (#141); --clobber replaces an attachment with the same name.
    gh release upload $tag -R $repo --clobber @packages
    if ($LASTEXITCODE -ne 0) { Fail "attachment upload failed (packages)" }
    if ($manifestFiles) {
        gh release upload $tag -R $repo --clobber @manifestFiles
        if ($LASTEXITCODE -ne 0) { Fail "attachment upload failed (manifests)" }
    }
    foreach ($file in @($packages) + @($manifestFiles)) {
        $size = [math]::Round((Get-Item $file).Length / 1MB, 1)
        Write-Host "    $(Split-Path $file -Leaf) ($size MB)"
    }

    # Addresses as GitHub serves them, rather than rebuilt by hand.
    $assets = gh release view $tag -R $repo --json assets --jq '.assets[] | [.name, .url] | @tsv'
    if ($LASTEXITCODE -ne 0) { Fail "cannot read the attachments of the release" }
    $served = @($assets | ForEach-Object { ("$_" -split "`t", 2)[-1].Trim() })
    foreach ($url in $expectedUrls) {
        if ($served -notcontains $url) { Fail "a manifest announces $url, which the release does not serve" }
    }

    # "Latest" only for the highest version: a rerun for an older one never moves it back.
    $highest = @(git tag --list 'v*' | Where-Object { $_ -match '^v\d+\.\d+\.\d+$' } |
        Sort-Object { [version]$_.Substring(1) })[-1]
    if ($highest -eq $tag) {
        gh release edit $tag -R $repo --latest | Out-Null
        if ($LASTEXITCODE -ne 0) { Fail "could not mark the release as Latest" }
        Write-Host "    marked Latest"
    } else {
        Write-Host "    $highest is newer: $tag not marked Latest"
    }
} finally { $env:GH_TOKEN = $previousToken }

Write-Host "GitHub release: https://github.com/$repo/releases/tag/$tag" -ForegroundColor Green

# --- Website links (#139) ---------------------------------------------------------------
# Everything above is done: a failure here is only a warning, the page keeps the server's links.
function Warn($message) { Write-Host "WARNING: $message" -ForegroundColor Yellow }

$urls = @{}
foreach ($line in @($assets)) {
    $name, $url = "$line" -split "`t", 2
    if ($name -and $url) { $urls[$name.Trim()] = $url.Trim() }
}
$linksPath = Join-Path $root 'release\github.json'
$links = [ordered]@{}
if (Test-Path $linksPath) {
    try {
        $previous = Get-Content $linksPath -Raw -Encoding UTF8 | ConvertFrom-Json -ErrorAction Stop
        foreach ($property in $previous.PSObject.Properties) { $links[$property.Name] = $property.Value }
    } catch { Warn "release\github.json unreadable: rewritten" }
}
$platformFiles = [ordered]@{ windows = $setup; android = $apk; linux = $appImage }
$added = @()
foreach ($platform in $platformFiles.Keys) {
    $file = $platformFiles[$platform]
    if (-not (Test-Path $file)) { continue }
    $url = $urls[(Split-Path $file -Leaf)]
    if (-not $url -or -not $url.StartsWith('https://github.com/')) {
        Warn "no GitHub address for $(Split-Path $file -Leaf)"
        continue
    }
    $links[$platform] = [ordered]@{ version = $Version; url = $url }
    $added += $platform
}
if (-not $added) { Warn "no website link written"; exit 0 }
$json = $links | ConvertTo-Json -Depth 3
[System.IO.File]::WriteAllText($linksPath, $json, [System.Text.UTF8Encoding]::new($false))
Write-Host "    website links: release\github.json ($($added -join ', '))"

$dest = Get-ReleaseSetting 'SEAGLASS_RELEASE_DEST'
if (-not $dest) {
    Warn "SEAGLASS_RELEASE_DEST not set: release\github.json not published, the website keeps the server's links"
    exit 0
}
# Same target forms as the release scripts: "host:..." / "user@host:..." or a folder.
if ($dest -match '^[^\\/:]{2,}:') {
    $sshHost, $remotePath = $dest -split ':', 2
    scp $linksPath "$dest/github.json"
    if ($LASTEXITCODE -ne 0) { Warn "scp failed (github.json): the website keeps the server's links"; exit 0 }
    # scp carries over Windows permissions that are too wide.
    ssh -n $sshHost "chmod 644 '$remotePath/github.json'"
    if ($LASTEXITCODE -ne 0) { Warn "could not set the permissions of github.json on the server" }
} else {
    try {
        New-Item -ItemType Directory -Force $dest | Out-Null
        Copy-Item $linksPath (Join-Path $dest 'github.json') -Force -ErrorAction Stop
    } catch { Warn "copy failed (github.json): $($_.Exception.Message)"; exit 0 }
}
Write-Host "    website links published: github.json" -ForegroundColor Green
exit 0
