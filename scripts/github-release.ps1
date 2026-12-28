<#
.SYNOPSIS
  Creates (or completes) the GitHub release of a version already published (gitea#108).

.DESCRIPTION
  Called by `release.ps1`, `release-android.ps1`, `release-linux.ps1` or `release-macos.ps1`
  with -Publish, or by `release-all.ps1` once the tag is pushed, or alone if that step failed.
  Nothing is rebuilt: the attachments are the files of the build, taken from `release/` (those
  that exist; at least the installer, the APK, the AppImage or the macOS disk image). Those of
  macOS are left out if they were built on another commit than the tag's: a release made without
  macOS (`-SkipMacos`) can find older ones there.
    release/<version>/Seaglass_<version>_x64-setup.exe
    release/<version>/Seaglass_<version>_x64-setup.exe.sig   (if it exists)
    release/latest.json                       (only if it describes this version)
    release/windows.json                      (only if it describes this version)
    release/<version>/Seaglass_<version>_arm64.apk
    release/android.json                      (only if it describes this version)
    release/<version>/Seaglass_<version>_amd64.AppImage
    release/<version>/Seaglass_<version>_amd64.AppImage.sig  (if it exists)
    release/linux.json                        (only if it describes this version)
    release/<version>/Seaglass_<version>_aarch64.dmg                 (#371)
    release/<version>/Seaglass_<version>_aarch64.app.tar.gz(.sig)    the macOS update
    release/macos.json                        (only if it describes this version)

  The release uses the `v<version>` tag (which must already be on origin), the title
  "Seaglass <version>" and the entries of CHANGELOG.md since the previous tag, every platform
  (#49; without a log section for the version: the manifest's notes, then the git log). If it already exists, its notes stay, the packages it lacks are added (macOS often comes after the
  others, #371) and those that changed are replaced; the others stay online, untouched.

  The manifests attached are copies (`release/github/`) whose addresses point to the
  release's own attachments (#141): builds compiled with the GitHub address
  (`https://github.com/<owner>/<repo>/releases/latest/download`) read them there, and so does
  `publish-site.ps1` for the download page (windows.json, android.json, linux.json, macos.json,
  #232). So that `latest/download/` never serves a half-uploaded release, a new release is created without
  being "Latest", the packages go up before the manifests, every manifest address is checked
  against the attachments, and only then the release becomes "Latest" (unless a higher `v*`
  tag exists: a rerun for an older version never moves it back). A platform missing from the
  latest release has no manifest there (404, no update): publish with `release-all.ps1`.

  Goes through the GitHub CLI (`gh`), never through its default login: the token is given
  explicitly, so that a release never goes out under another account signed in on the PC.

  Settings:
    SEAGLASS_GITHUB_TOKEN  token of the account that owns the release (fine-grained,
                           "Contents: Read and write" on the repository, and "Actions: Read and
                           write" for release-macos.ps1; environment or .env, never embedded in
                           the app by build.rs); otherwise the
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
# No default value (gitea#489).
. (Join-Path $PSScriptRoot 'release-env.ps1')
. (Join-Path $PSScriptRoot 'github-token.ps1')
. (Join-Path $PSScriptRoot 'build-stamp.ps1')
$repo = Get-ReleaseSetting 'SEAGLASS_GITHUB_REPO'
if (-not $repo) { Fail "SEAGLASS_GITHUB_REPO is required (environment or .env)" }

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

# False if the platform's files of $Version come from another commit than the tag's, or from a build
# that did not finish. The stamp only tells of the last build: the files of an older version pass.
function Test-BuiltFromTag([string]$platform) {
    $path = Get-BuildStampPath $platform
    if (-not (Test-Path $path)) { return $false }
    $stamp = Get-Content $path -Raw -Encoding UTF8 | ConvertFrom-Json
    $stamp.version -ne $Version -or $stamp.commit -eq (git rev-parse -q --verify "$tag^{commit}")
}

$packages = @()
$manifests = @()
$notes = $null
$setup = Join-Path $root "release\$Version\Seaglass_${Version}_x64-setup.exe"
if (Test-Path $setup) {
    $packages += $setup
    # Versions before gitea#108 did not keep the signature in release/.
    if (Test-Path "$setup.sig") { $packages += "$setup.sig" }
    $desktop = Read-Manifest 'latest.json'
    if ($desktop) { $manifests += $desktop; $notes = $desktop.notes }
    # The download page's manifest (#232), read by publish-site.ps1.
    $page = Read-Manifest 'windows.json'
    if ($page) { $manifests += $page }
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
    # Updater signature, since gitea#314.
    if (Test-Path "$appImage.sig") { $packages += "$appImage.sig" }
    $linux = Read-Manifest 'linux.json'
    if ($linux) {
        $manifests += $linux
        if (-not $notes) { $notes = $linux.notes }
    }
}
$dmg = Join-Path $root "release\$Version\Seaglass_${Version}_aarch64.dmg"
if ((Test-Path $dmg) -and -not (Test-BuiltFromTag 'macos')) {
    Write-Host "    macOS files not built from $tag`: not attached" -ForegroundColor Yellow
} elseif (Test-Path $dmg) {
    $packages += $dmg
    $update = Join-Path $root "release\$Version\Seaglass_${Version}_aarch64.app.tar.gz"
    $packages += @($update, "$update.sig" | Where-Object { Test-Path $_ })
    $macos = Read-Manifest 'macos.json'
    if ($macos) {
        $manifests += $macos
        if (-not $notes) { $notes = $macos.notes }
    }
}
if (-not $packages) { Fail "no installer, APK, AppImage or macOS disk image of $Version in release\" }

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
# Never shown nor written; only this process's `gh` calls see it (github-token.ps1).
$previousToken = $env:GH_TOKEN

# Under Windows PowerShell 5.1, 'Stop' turns any stderr line of a native command into a
# terminating error ("release not found" is an expected answer): every `gh` call below
# checks $LASTEXITCODE instead.
$ErrorActionPreference = 'Continue'
try {
    Write-Host "    as $(Use-GitHubToken)"

    gh release view $tag -R $repo --json id 2>$null | Out-Null
    if ($LASTEXITCODE -eq 0) {
        Write-Host "    existing release, attachments updated"
        # Replacing a package takes it offline during the upload, while people may be downloading it:
        # those already there, with the same content, are left alone.
        $online = gh api "repos/$repo/releases/tags/$tag" --jq '.assets[] | [.name, .state, .digest] | @tsv'
        if ($LASTEXITCODE -ne 0) { Fail "cannot read the attachments of the release" }
        $same = @($online | ForEach-Object { "$_".Trim() })
        $packages = @($packages | Where-Object {
            $digest = 'sha256:' + (Get-FileHash $_ -Algorithm SHA256).Hash.ToLowerInvariant()
            $same -notcontains (@((Split-Path $_ -Leaf), 'uploaded', $digest) -join "`t")
        })
        # latest.json only knows this folder's last builds. A platform the release announces and that
        # another build has replaced here since stays in it: its users would get no more updates.
        $updater = Join-Path $githubDir 'latest.json'
        if ($manifestFiles -contains $updater -and ($same -match '^latest\.json\t')) {
            $onlineDir = Join-Path $githubDir 'online'
            gh release download $tag -R $repo -p latest.json -D $onlineDir --clobber
            if ($LASTEXITCODE -ne 0) { Fail "cannot read the latest.json of the release" }
            $announced = (Get-Content (Join-Path $onlineDir 'latest.json') -Raw -Encoding UTF8 | ConvertFrom-Json).platforms
            $manifest = Get-Content $updater -Raw -Encoding UTF8 | ConvertFrom-Json
            $kept = @($announced.PSObject.Properties | Where-Object { -not $manifest.platforms.($_.Name) })
            foreach ($platform in $kept) {
                $manifest.platforms | Add-Member -NotePropertyName $platform.Name -NotePropertyValue $platform.Value
                $expectedUrls += $platform.Value.url
                Write-Host "    latest.json: $($platform.Name) kept as published"
            }
            if ($kept) {
                [System.IO.File]::WriteAllText($updater, ($manifest | ConvertTo-Json -Depth 5), [System.Text.UTF8Encoding]::new($false))
            }
        }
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
    if ($packages) {
        gh release upload $tag -R $repo --clobber @packages
        if ($LASTEXITCODE -ne 0) { Fail "attachment upload failed (packages)" }
    }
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
exit 0
