# Settings of the release scripts (gitea#489), with no default value specific to the author.
# Load with ". (Join-Path $PSScriptRoot 'release-env.ps1')"; assumes `Fail` is defined.

# Started by pnpm from a PowerShell 7 console, Windows PowerShell inherits the module folders of
# PowerShell 7, finds its Microsoft.PowerShell.Utility first and cannot load it: Get-FileHash and
# New-TemporaryFile are missing. Its own modules first, for this process and those it starts.
if ($PSVersionTable.PSEdition -eq 'Desktop' -and -not "$env:PSModulePath".StartsWith("$PSHOME\Modules;")) {
    $env:PSModulePath = "$PSHOME\Modules;$env:PSModulePath"
}

# Value of a setting: environment variable, otherwise `NAME=value` line of the root `.env`,
# otherwise $null. Same order as `src-tauri/build.rs`.
function Get-ReleaseSetting([string]$name) {
    $value = [Environment]::GetEnvironmentVariable($name)
    if ($value -and $value.Trim()) { return $value.Trim() }
    $envFile = Join-Path (Split-Path -Parent $PSScriptRoot) '.env'
    if (-not (Test-Path $envFile)) { return $null }
    foreach ($line in Get-Content $envFile -Encoding UTF8) {
        $line = $line.Trim()
        if ($line.StartsWith('#')) { continue }
        $key, $rest = $line -split '=', 2
        if ($key.Trim() -eq $name -and $rest) {
            $rest = $rest.Trim().Trim('"')
            if ($rest) { return $rest }
        }
    }
    return $null
}

# Public folder of the updates, without a trailing `/`. Required: it is compiled into the app
# (build.rs) and written into the manifests. Set in the environment for the build.
function Use-UpdateBaseUrl {
    $url = Get-ReleaseSetting 'SEAGLASS_UPDATE_BASE_URL'
    if (-not $url) {
        Fail ("SEAGLASS_UPDATE_BASE_URL is not set (environment or .env): public address`n" +
            "    of the updates folder, for example https://updates.example.org/seaglass")
    }
    $url = $url.TrimEnd('/')
    $env:SEAGLASS_UPDATE_BASE_URL = $url
    return $url
}

# `owner/repo` if the address is the latest GitHub release of a repository
# (`https://github.com/<owner>/<repo>/releases/latest/download`, #141), otherwise $null. Same
# rule as `apk_update::github_repo`.
function Get-GitHubUpdateRepo([string]$url) {
    if ($url -cmatch '^https://github\.com/([A-Za-z0-9_-][A-Za-z0-9_.-]*/[A-Za-z0-9_-][A-Za-z0-9_.-]*)/releases/latest/download$') {
        return $Matches[1]
    }
    return $null
}

# Where the release scripts copy the files and manifests (#232): SEAGLASS_RELEASE_DEST, or
# $null when nothing goes to a server. Optional when the app reads the GitHub release: the
# release is then the publication. Required otherwise: nothing else would serve the update.
function Get-ReleaseDest([string]$updateBase) {
    $dest = Get-ReleaseSetting 'SEAGLASS_RELEASE_DEST'
    if (-not $dest -and -not (Get-GitHubUpdateRepo $updateBase)) {
        Fail ("SEAGLASS_RELEASE_DEST is not set (environment or .env): the app reads $updateBase,`n" +
            "    so the files must be copied there")
    }
    return $dest
}

# Public address of SEAGLASS_RELEASE_DEST, written into the manifests published there (#141).
# By default the updates folder itself. When the app reads the GitHub release, the release
# must go to the repository the app reads; the manifests then carry the GitHub address
# (github-release.ps1 rewrites them to the attachments), unless a server also gets a copy
# (SEAGLASS_RELEASE_DEST, #232): SEAGLASS_RELEASE_DEST_URL is then its public address.
function Get-ServerBaseUrl([string]$updateBase) {
    $url = Get-ReleaseSetting 'SEAGLASS_RELEASE_DEST_URL'
    $repo = Get-GitHubUpdateRepo $updateBase
    if ($repo) {
        $releaseRepo = Get-ReleaseSetting 'SEAGLASS_GITHUB_REPO'
        if (-not $releaseRepo -or $releaseRepo -cne $repo) {
            Fail ("SEAGLASS_UPDATE_BASE_URL reads the releases of $repo, but SEAGLASS_GITHUB_REPO is " +
                "'$releaseRepo':`n    the app would refuse every update")
        }
        if (-not (Get-ReleaseSetting 'SEAGLASS_RELEASE_DEST')) { return $updateBase }
        if (-not $url) {
            Fail ("SEAGLASS_RELEASE_DEST_URL is not set (environment or .env): public address of`n" +
                "    SEAGLASS_RELEASE_DEST, written into the manifests copied there")
        }
    }
    if (-not $url) { return $updateBase }
    $url = $url.TrimEnd('/')
    if (-not $url.StartsWith('https://') -or (Get-GitHubUpdateRepo $url)) {
        Fail "SEAGLASS_RELEASE_DEST_URL must be the https:// address of the server folder"
    }
    return $url
}

# True if releases include macOS (#371): SEAGLASS_MACOS_RELEASE=1 (environment or .env). Off by
# default: it needs a GitHub repository whose Actions build the app (docs/macos.md, "Releases").
function Test-MacosRelease { (Get-ReleaseSetting 'SEAGLASS_MACOS_RELEASE') -eq '1' }

# GitHub release of a version just published (gitea#108), from release.ps1, release-android.ps1,
# release-linux.ps1 and release-macos.ps1. With a server copy ($dest) it is a complement: a failure only warns, the
# server already serves the update. Without one (#232) it is the publication itself: a
# failure stops the script. $what names what was published ("the installer"...).
function Invoke-GitHubRelease([string]$version, [string]$dest, [string]$what) {
    try {
        & (Join-Path $PSScriptRoot 'github-release.ps1') -Version $version
        $ok = $LASTEXITCODE -eq 0
    } catch {
        Write-Host "ERROR: $_" -ForegroundColor Red
        $ok = $false
    }
    if ($ok) { return }
    $redo = "To redo it alone: powershell -File scripts/github-release.ps1"
    if (-not $dest) { Fail "GitHub release failed: $what is not published.`n    $redo" }
    Write-Host ("WARNING: GitHub release not done, $what stays published on the server.`n" +
        "    Builds that read the GitHub release (#141) do not see it yet.`n    $redo") -ForegroundColor Yellow
}

# Public key of the desktop updater, compiled into the app (build.rs): variable
# SEAGLASS_UPDATER_PUBKEY, otherwise the `<private key>.pub` file of `tauri signer generate`.
# Set in the environment for the build.
function Use-UpdaterPubkey([string]$keyPath) {
    $pubkey = Get-ReleaseSetting 'SEAGLASS_UPDATER_PUBKEY'
    if (-not $pubkey) {
        $pubPath = "$keyPath.pub"
        if (-not (Test-Path $pubPath)) {
            Fail "updater public key not found: $pubPath (or variable SEAGLASS_UPDATER_PUBKEY)"
        }
        $pubkey = (Get-Content $pubPath -Raw).Trim()
    }
    $env:SEAGLASS_UPDATER_PUBKEY = $pubkey
}

# `--config` file of the Tauri CLI with the public key set by Use-UpdaterPubkey: the CLI
# checks the signature of the updater artifacts with `plugins.updater.pubkey`, which is empty
# in `tauri.conf.json`. Temporary file (UTF-8 without BOM), to delete after the build.
function New-UpdaterConfig {
    $path = [IO.Path]::GetTempFileName()
    $json = @{ plugins = @{ updater = @{ pubkey = $env:SEAGLASS_UPDATER_PUBKEY } } } | ConvertTo-Json -Compress
    [IO.File]::WriteAllText($path, $json, (New-Object Text.UTF8Encoding $false))
    return $path
}

# Splits "host:/path" or "user@host:/path" after validating host and remote path characters
# so ssh shell commands never see whitespace, quotes, or metacharacters. Returns $null for a
# local folder or UNC path.
function Split-SshDestination([string]$dest) {
    if ($dest -notmatch '^[^\\/:]{2,}:') { return $null }
    $sshHost, $remotePath = $dest -split ':', 2
    if ($sshHost -notmatch '^[A-Za-z0-9._@-]+$' -or $sshHost.StartsWith('-')) {
        Fail "invalid ssh host in destination: '$sshHost'"
    }
    # Not starting with "-" either: `mkdir` and `chmod` would read it as an option.
    if ($remotePath -notmatch '^[A-Za-z0-9._/~][A-Za-z0-9._/~-]*$') {
        Fail "invalid remote path in destination: '$remotePath'"
    }
    return @($sshHost, $remotePath)
}

# Newest version folder of an Android SDK component (`ndk`, `build-tools`), or $null. Previews
# ("37.0.0-rc1") are left out: [version] cannot read them, and a release is not built with one.
function Get-NewestSdkFolder([string]$path) {
    Get-ChildItem $path -Directory -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -match '^\d+(\.\d+){1,3}$' } |
        Sort-Object { [version]$_.Name } -Descending | Select-Object -First 1
}

# Commit of a tag on origin (the one it points to, for an annotated tag), or $null.
function Get-PublishedTagCommit([string]$tag) {
    # Under PowerShell 5.1, 'Stop' would turn a line of git on stderr into a terminating error if the
    # output of the script is captured: the exit code decides.
    $ErrorActionPreference = 'Continue'
    $lines = @(git ls-remote origin "refs/tags/$tag" "refs/tags/$tag^{}")
    if ($LASTEXITCODE -ne 0) { Fail "cannot read the tags of origin" }
    if (-not $lines) { return $null }
    "$($lines[-1])".Split("`t")[0].Trim()
}

# Ensures -Publish only runs from a local `main` branch matching `origin/main`.
# With $tag: or from the commit this tag has on origin. The release has begun there; what is left
# of it (macOS most often, #371) can be published after `main` has moved on.
function Assert-ReleaseBranch([string]$tag) {
    if ($tag) {
        $published = Get-PublishedTagCommit $tag
        if ($published -and $published -eq (git rev-parse HEAD)) { return }
    }
    $previousPreference = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $branch = (git symbolic-ref --short -q HEAD 2>$null | Out-String).Trim()
        $symExit = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previousPreference
    }
    if ($symExit -ne 0 -or -not $branch) {
        Fail "HEAD is detached: switch to 'main' and run 'git pull' before publishing"
    }
    if ($branch -ne 'main') {
        Fail "current branch is '$branch', not 'main': switch to 'main' and run 'git pull' before publishing"
    }

    $previousPreference = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $fetchOut = git fetch --quiet origin main 2>&1 | ForEach-Object { "$_" }
        $fetchExit = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previousPreference
    }
    if ($fetchExit -ne 0) {
        $detail = ($fetchOut -join "`n").Trim()
        if ($detail) {
            Fail "could not fetch origin/main:`n$detail"
        }
        Fail "could not fetch origin/main"
    }

    $head = (git rev-parse HEAD | Out-String).Trim()
    if ($LASTEXITCODE -ne 0 -or -not $head) { Fail "could not resolve HEAD" }
    $remote = (git rev-parse FETCH_HEAD | Out-String).Trim()
    if ($LASTEXITCODE -ne 0 -or -not $remote) { Fail "could not resolve FETCH_HEAD (origin/main)" }
    if ($head -eq $remote) { return }

    $counts = (git rev-list --left-right --count "$head...$remote" | Out-String).Trim()
    if ($LASTEXITCODE -ne 0 -or $counts -notmatch '^(\d+)\s+(\d+)$') {
        Fail "main does not match origin/main: run 'git pull' before publishing"
    }
    $ahead = [int]$Matches[1]
    $behind = [int]$Matches[2]
    if ($ahead -gt 0 -and $behind -gt 0) {
        Fail "main has diverged from origin/main ($ahead ahead, $behind behind): sync main before publishing"
    }
    if ($behind -gt 0) {
        Fail "main is $behind commit(s) behind origin/main: run 'git pull' before publishing"
    }
    Fail "main has $ahead unpushed commit(s) not on origin/main: merge via PR before publishing"
}
