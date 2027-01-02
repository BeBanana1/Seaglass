<#
.SYNOPSIS
  Builds and publishes the project website (site/, gitea#517, Astro + Starlight since #18).
.DESCRIPTION
  Builds the site (`pnpm build` in site/: copies the README screenshots and the icon, runs
  Astro, then moves the inline code out of the pages for the server's CSP), then copies
  site/dist/ to SEAGLASS_SITE_DEST. The download page reads /downloads.json, written here
  (#232) from the manifests of the latest release (`<SEAGLASS_UPDATE_BASE_URL>/<platform>.json`
  for windows, android, linux and macos: the GitHub release's attachments, or a server folder), so
  visitors make no request to GitHub. A platform without its manifest gets no card; none at
  all stops the publication. `release-all.ps1 -Publish` runs this script after the release.
  The app demo (/try/, #28) is built after the site, into site/dist/try/: the app's own
  interface and themes with its mock backend (`vite build --mode demo`), from the latest
  published version (highest v* tag) checked out in a temporary git worktree, so the demo
  matches what can be downloaded rather than the work in progress. A tag older than the demo
  mode falls back to the working tree, with a warning.
  Assets (scripts, styles, images: hashed names under /_astro/ and /try/assets/) are copied
  before the pages that load them, so a page never goes online before what it needs. Files of
  older builds are left in place (unreferenced hashed assets, harmless). On a scp target, the
  permissions are reset to 755 / 644 afterwards (Windows permissions are too wide).
  Settings (environment, then .env at the root):
    SEAGLASS_SITE_DEST   destination: local folder or UNC, or scp target
                         "user@host:/path" or "ssh-alias:/path"
    SEAGLASS_UPDATE_BASE_URL
                         where the manifests are read, the address built into the app
.PARAMETER DemoRef
  Git reference the demo is built from, instead of the latest v* tag ("HEAD": the working
  tree as it is, uncommitted changes included).
.PARAMETER NoPublish
  Builds the site and the demo into site/dist/ and stops, for `pnpm --dir site preview`.
.EXAMPLE
  powershell -File scripts/publish-site.ps1
.EXAMPLE
  powershell -File scripts/publish-site.ps1 -NoPublish -DemoRef HEAD
#>
param([string]$DemoRef, [switch]$NoPublish)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

function Fail($message) { Write-Host "ERROR: $message" -ForegroundColor Red; exit 1 }
function Step($message) { Write-Host "==> $message" -ForegroundColor Cyan }
# Runs a native command, whose exit code the caller checks. When the output of this script is
# captured (`*> log`), Windows PowerShell 5.1 turns each line of stderr into an error, and 'Stop'
# would end the script on a mere warning: git and ssh write some although all is well.
function Invoke-Native([scriptblock]$command) {
    $ErrorActionPreference = 'Continue'
    & $command
}

. (Join-Path $PSScriptRoot 'release-env.ps1')

$dest = Get-ReleaseSetting 'SEAGLASS_SITE_DEST'
if (-not $dest -and -not $NoPublish) { Fail "SEAGLASS_SITE_DEST is not set (environment or .env)" }
if ($dest) { $dest = $dest.TrimEnd('/', '\') }
$site = Join-Path $root 'site'
$dist = Join-Path $site 'dist'

# The demo build of the app (#28) into $out, from $ref ("" = the working tree). The command
# line lives here rather than in a package.json script, so an older tag only needs to know
# `--mode demo`.
function Build-Demo($ref, $out) {
    $tree = $root
    if ($ref) {
        $tree = Join-Path $env:TEMP "seaglass-demo-$PID"
        Invoke-Native { git worktree add --detach -- $tree $ref }
        if ($LASTEXITCODE -ne 0) { Fail "could not check out $ref for the demo" }
    }
    try {
        Invoke-Native { pnpm --dir $tree install --frozen-lockfile }
        if ($LASTEXITCODE -ne 0) { Fail "pnpm install failed for the demo" }
        Invoke-Native { pnpm --dir $tree exec vite build --mode demo --base /try/ --outDir $out --emptyOutDir }
        if ($LASTEXITCODE -ne 0) { Fail "the demo build failed" }
    } finally {
        if ($ref) {
            Invoke-Native { git worktree remove --force $tree }
            # A warning, not `Fail`: it would hide the error that ended the build (#271).
            if ($LASTEXITCODE -ne 0) { Write-Warning "could not remove the demo worktree $tree (git worktree prune)" }
        }
    }
}

# The download page's data (#232): each platform's manifest of the latest release, read from
# the address built into the app (for GitHub, `releases/latest/download/` redirects to the
# release marked Latest), written to $path as { windows, android, linux, macos }. A missing manifest
# (404) leaves its platform out. Returns the platforms written.
function Write-Downloads($path) {
    $base = Get-ReleaseSetting 'SEAGLASS_UPDATE_BASE_URL'
    if (-not $base) { Fail "SEAGLASS_UPDATE_BASE_URL is not set (environment or .env): the download page reads its manifests there" }
    $base = $base.TrimEnd('/')
    $downloads = [ordered]@{}
    foreach ($id in 'windows', 'android', 'linux', 'macos') {
        $url = "$base/$id.json"
        # To a file: GitHub serves attachments as application/octet-stream, which
        # Invoke-WebRequest would hand back as bytes.
        $tmp = [IO.Path]::GetTempFileName()
        try {
            try {
                Invoke-WebRequest -Uri $url -OutFile $tmp -UseBasicParsing -TimeoutSec 30
            } catch {
                $status = $_.Exception.Response.StatusCode.value__
                if ($status -eq 404) { Write-Host "    $id`: no manifest ($url)"; continue }
                Fail "could not read $url`: $($_.Exception.Message)"
            }
            $manifest = [IO.File]::ReadAllText($tmp, [Text.Encoding]::UTF8) | ConvertFrom-Json
        } finally {
            Remove-Item $tmp -ErrorAction SilentlyContinue
        }
        if ("$($manifest.version)" -notmatch '^\d+\.\d+\.\d+$' -or "$($manifest.url)" -notmatch '^https://' -or
            -not ($manifest.size -is [int] -or $manifest.size -is [long])) {
            Fail "$url is not a download manifest (version, https url, size)"
        }
        $downloads[$id] = [ordered]@{
            version = $manifest.version
            url     = $manifest.url
            size    = $manifest.size
            notes   = "$($manifest.notes)"
        }
        Write-Host "    $id $($manifest.version)"
    }
    if ($downloads.Count) {
        [IO.File]::WriteAllText($path, ($downloads | ConvertTo-Json -Depth 3), (New-Object Text.UTF8Encoding $false))
    }
    @($downloads.Keys)
}

Step "build"
Invoke-Native { pnpm --dir $site install --frozen-lockfile }
if ($LASTEXITCODE -ne 0) { Fail "pnpm install failed in site/" }
Invoke-Native { pnpm --dir $site build }
if ($LASTEXITCODE -ne 0) { Fail "the website build failed" }

Step "download page"
$found = Write-Downloads (Join-Path $dist 'downloads.json')
if (-not $found) {
    if (-not $NoPublish) { Fail "no release manifest found: the download page would offer nothing" }
    Write-Host "WARNING: no release manifest found, the download page offers nothing" -ForegroundColor Yellow
}

if (-not $DemoRef) {
    $DemoRef = git tag --list 'v*' --sort=-v:refname | Select-Object -First 1
    if (-not $DemoRef) { Fail "no v* tag: pass -DemoRef" }
}
$demoRef = $DemoRef
if ($demoRef -eq 'HEAD') {
    $demoRef = ''
} elseif (-not (git ls-tree --name-only $demoRef -- src/lib/mock/demo.ts)) {
    Write-Host "WARNING: $DemoRef has no demo mode yet (#28): the demo is built from the working tree" -ForegroundColor Yellow
    $demoRef = ''
}
if ($demoRef) {
    $catalogPath = Join-Path $site 'src\assets\themes.json'
    $catalog = Get-Content $catalogPath -Raw -Encoding UTF8 | ConvertFrom-Json
    $galleryIds = @($catalog | ForEach-Object { $_.variants } | ForEach-Object { $_.id })
    $demoThemes = Invoke-Native { git show "${demoRef}:src/lib/themes.ts" }
    if ($LASTEXITCODE -ne 0) { Fail "could not read src/lib/themes.ts from $demoRef" }
    $demoIds = @([regex]::Matches(($demoThemes -join "`n"), '\bid:\s*"([^"]+)"') | ForEach-Object { $_.Groups[1].Value })
    $missing = @($galleryIds | Where-Object { $demoIds -notcontains $_ })
    if ($missing.Count -gt 0) {
        Fail "the demo ref $demoRef lacks $($missing.Count) theme(s) linked from the website gallery ($($missing -join ', ')): publish after tagging the next release, or pass -DemoRef HEAD"
    }
}
Step "demo from $(if ($demoRef) { $demoRef } else { 'the working tree' })"
$try = Join-Path $dist 'try'
Build-Demo $demoRef $try
# The demo must never carry the maintainer's fixtures (account library, real catalog): their
# covers come from TIDAL's image paths, never from the invented catalog. Checking the path
# rather than the bare host avoids false positives on older tags (such as v0.5.188) that
# checked the bare host in JS.
if (Get-ChildItem $try -Recurse -File | Select-String -Pattern 'resources\.tidal\.com/images/|images\.tidal\.com/' -List) {
    Fail "the demo build contains catalog data from the fixtures"
}

if ($NoPublish) {
    Write-Host "Site and demo built in $dist (pnpm --dir site preview)." -ForegroundColor Green
    exit 0
}

# Relative paths with forward slashes, assets first, pages (*.html) last.
$all = Get-ChildItem $dist -Recurse -File | ForEach-Object {
    $_.FullName.Substring($dist.Length + 1).Replace('\', '/')
}
$assets = @($all | Where-Object { $_ -notlike '*.html' })
$pages = @($all | Where-Object { $_ -like '*.html' })
foreach ($page in 'index.html', 'fr/index.html', 'download/index.html', 'fr/download/index.html', 'try/index.html') {
    if (-not ($pages -contains $page)) { Fail "the build has no $page" }
}
# An asset: copied before the pages, so the download page never goes online without it.
if (-not ($assets -contains 'downloads.json')) { Fail "the build has no downloads.json" }

Step "website -> $dest"
# scp target: "host:..." or "user@host:..." (at least 2 characters before ":", so as not to
# mistake a drive letter such as "D:" for a host).
$ssh = Split-SshDestination $dest
if ($ssh) {
    $sshHost, $remotePath = $ssh
    # One archive per group, sent over a single ssh connection each. Written to a file first, both
    # before anything is sent (#423): piped into ssh, a tar that could not read a file went
    # unnoticed, and pages could go online without it. Windows' own tar (#271): a GNU tar found
    # first in `PATH` (Git, MSYS2) reads `G:\…` as a remote host.
    $list = Join-Path $env:TEMP "seaglass-site-files-$PID.txt"
    $archives = @('assets', 'pages' | ForEach-Object { Join-Path $env:TEMP "seaglass-site-$_-$PID.tar" })
    try {
        foreach ($i in 0, 1) {
            [IO.File]::WriteAllLines($list, [string[]]@($assets, $pages)[$i])
            Invoke-Native { & "$env:SystemRoot\System32\tar.exe" -C $dist -cf $archives[$i] -T $list }
            if ($LASTEXITCODE -ne 0) { Fail "could not read every file of $dist, nothing was sent" }
        }
        foreach ($archive in $archives) {
            # Through cmd: Windows PowerShell 5.1 has no `<`, and would re-encode a binary stream.
            Invoke-Native { cmd /c "ssh $sshHost `"mkdir -p '$remotePath' && tar -C '$remotePath' -xf -`" < `"$archive`"" }
            if ($LASTEXITCODE -ne 0) { Fail "copy to the server failed" }
        }
    } finally {
        Remove-Item (@($list) + $archives) -ErrorAction SilentlyContinue
    }
    Invoke-Native { ssh -n $sshHost "find '$remotePath' -type d -exec chmod 755 {} + && find '$remotePath' -type f -exec chmod 644 {} +" }
    if ($LASTEXITCODE -ne 0) { Fail "could not set the permissions on the server" }
} else {
    foreach ($file in $assets + $pages) {
        $target = Join-Path $dest $file
        New-Item -ItemType Directory -Force (Split-Path -Parent $target) | Out-Null
        Copy-Item (Join-Path $dist $file) $target -Force
    }
}

Write-Host "Website published ($($all.Count) files)." -ForegroundColor Green
