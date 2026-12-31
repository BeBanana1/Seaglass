<#
.SYNOPSIS
  Prepares a release: gives the notes of `changes/` a version number and a publication date, and
  opens its pull request. With -Publish, publishes it once merged: the whole release, one command.

.DESCRIPTION
  1. Brings `main` up to date, then reads the notes (`changes/*.md`, changes/README.md), newest
     first.
  2. Picks the version: the last `v*` tag plus one patch (-Minor for a release with new features,
     -Version for a given number). If VERSION is already above the last tag (prepared, not
     published yet), that version is kept: the new notes are added to it and its date is
     brought to today.
  3. Writes VERSION, src-tauri/Cargo.toml, src-tauri/Cargo.lock and the CHANGELOG.md section
     "## <version> (published <today>)", and deletes the notes.
  4. Commits on a new branch `release-<version>` (-NoCommit leaves the files as they are).
  5. Pushes the branch and opens its pull request, title and description filled in, in the browser.
     Without SEAGLASS_GITHUB_REPO, nothing is pushed: the branch is left to merge by hand.
  6. With -Publish: waits until someone merges it (never done here), then starts over from the
     merged `main`. Nothing left to prepare: runs `release-all.ps1 -Publish`. A note merged
     meanwhile, or another day: completes the version first, with a second pull request.

  Interrupted at any point, the same command takes over: it finds the branch waiting on origin, or
  the version already merged.

  Settings: SEAGLASS_GITHUB_REPO and the token of github-release.ps1, which also needs "Pull
  requests: Read and write". Without that permission, the browser opens the form of the pull
  request, filled in: it only remains to create it.

.EXAMPLE
  pnpm release:prepare -DryRun           # shows the version and the section, changes nothing
  pnpm release:prepare                   # up to the pull request
  pnpm release:prepare -Minor -Publish   # everything: merge the pull request when it opens
#>
param(
    [switch]$Minor,
    [string]$Version,
    [switch]$Publish,
    [switch]$DryRun,
    [switch]$NoCommit
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

function Fail($message) { Write-Host "ERROR: $message" -ForegroundColor Red; exit 1 }
function Step($message) { Write-Host "==> $message" -ForegroundColor Cyan }
. (Join-Path $PSScriptRoot 'credentials.ps1')
. (Join-Path $PSScriptRoot 'release-env.ps1')
. (Join-Path $PSScriptRoot 'github-token.ps1')
. (Join-Path $PSScriptRoot 'release-notes.ps1')

# Read and written as UTF-8 without BOM whatever the code page. This file stays ASCII:
# PowerShell 5.1 reads it as ANSI.
$utf8 = New-Object Text.UTF8Encoding $false
function Read-Text([string]$path) { [IO.File]::ReadAllText((Join-Path $root $path), $utf8) }
function Write-Text([string]$path, [string]$text) { [IO.File]::WriteAllText((Join-Path $root $path), $text, $utf8) }

# The text of a file with exactly one match replaced, or stops: a silent miss would leave two
# versions in the tree.
function Get-Replaced([string]$path, [string]$pattern, [string]$replacement) {
    $text = Read-Text $path
    $regex = New-Object Text.RegularExpressions.Regex $pattern
    $count = $regex.Matches($text).Count
    if ($count -ne 1) { Fail "${path}: $count matches for the version instead of 1" }
    $regex.Replace($text, $replacement, 1)
}

# Reads `main` and the release branches of origin, forgetting those deleted there. In one call, so
# that both are of the same moment: a branch gone without its commit in `main` was not merged.
function Sync-Origin {
    git fetch --quiet --prune origin '+refs/heads/main:refs/remotes/origin/main' '+refs/heads/release-*:refs/remotes/origin/release-*'
    $LASTEXITCODE -eq 0
}

# A release starts from what is merged: fast-forwards `main`, or stops. Another branch (or a
# detached HEAD, in a worktree) passes if it is exactly there.
function Update-Main {
    if ((git branch --show-current) -eq 'main') {
        git merge --quiet --ff-only origin/main
        if ($LASTEXITCODE -ne 0) { Fail "main cannot be brought to origin/main" }
    }
    if ((git rev-parse HEAD) -ne (git rev-parse origin/main)) {
        Fail "HEAD is not origin/main: switch to 'main', without commits of its own"
    }
}

# Release branch of origin that is not merged yet, or $null. Older than the last release: a leftover.
function Get-WaitingBranch {
    git branch --remotes --no-merged origin/main --format '%(refname:short)' --list 'origin/release-*' |
        Where-Object { $_ -match '^origin/release-(\d+\.\d+\.\d+)(-\d+)?$' -and [version]$Matches[1] -gt $last } |
        ForEach-Object { $_.Substring('origin/'.Length) } |
        Select-Object -Last 1
}

# Returns once the branch is in `main`. Its tip is read again each time: the notes can still be
# corrected on the pull request.
function Wait-Merge([string]$branch) {
    Step "waiting for the merge of $branch"
    Write-Host "    Ctrl+C to stop: the same command takes over from there"
    while ($true) {
        $tip = git rev-parse --quiet --verify "refs/remotes/origin/$branch"
        if ($tip) { $commit = $tip }
        git merge-base --is-ancestor $commit origin/main
        if ($LASTEXITCODE -eq 0) { return }
        if (-not $tip) { Fail "$branch was deleted without being merged: nothing was published" }
        Start-Sleep -Seconds 15
        if (-not (Sync-Origin)) { Write-Host "    origin does not answer, trying again" -ForegroundColor Yellow }
    }
}

# Creates the pull request and returns its address, or $null if GitHub refused.
function New-PullRequest([string]$branch, [string]$subject, [string]$body) {
    $file = New-TemporaryFile
    $previousToken = $env:GH_TOKEN
    # `gh` writes on stderr too (github-token.ps1): its exit code decides.
    $ErrorActionPreference = 'Continue'
    try {
        [IO.File]::WriteAllText($file.FullName, $body, $utf8)
        Use-GitHubToken | Out-Null
        $url = gh pr create -R $repo --base main --head $branch --title $subject --body-file $file.FullName
        if ($LASTEXITCODE -eq 0) { "$(@($url)[-1])".Trim() }
    } finally {
        $env:GH_TOKEN = $previousToken
        Remove-Item $file.FullName -ErrorAction SilentlyContinue
    }
}

if ($Publish -and $NoCommit) { Fail "-NoCommit leaves nothing to publish: without -Publish" }
if (-not $DryRun -and (git status --porcelain)) { Fail "there are uncommitted changes" }
$ps = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File')
$repo = Get-ReleaseSetting 'SEAGLASS_GITHUB_REPO'
# With a repository on GitHub, and unless only files are asked for.
$online = $repo -and -not $DryRun -and -not $NoCommit
if ($Publish -and -not $DryRun) {
    if (-not $repo) { Fail "-Publish needs SEAGLASS_GITHUB_REPO (environment or .env): use release-all.ps1" }
    if ((git branch --show-current) -ne 'main') { Fail "-Publish runs from 'main'" }
}

# --- Where the release stands -----------------------------------------------------------
$last = Get-PreviousReleaseVersion ([version]'9999.0.0')
if ($online) {
    if (-not (Sync-Origin)) { Fail "cannot read origin" }
    $waiting = Get-WaitingBranch
    if ($waiting -and -not $Publish) {
        Fail ("$waiting is not merged yet: https://github.com/$repo/pulls`n" +
            "    To prepare it again, close its pull request and delete the branch first.")
    }
    if ($waiting) { Wait-Merge $waiting }
    Update-Main
}

# --- Version ----------------------------------------------------------------------------
$current = (Read-Text 'VERSION').Trim()
if ($current -notmatch '^\d+\.\d+\.\d+$') { Fail "invalid VERSION: '$current'" }
$pending = $last -and [version]$current -gt $last
if ($pending) {
    # The options that gave this number are accepted: the same command takes over.
    if (($Minor -and $current -notmatch '\.0$') -or ($Version -and $Version -ne $current)) {
        Fail "$current is prepared but not published: publish it first"
    }
    $next = $current
} elseif ($Version) {
    if ($Version -notmatch '^\d+\.\d+\.\d+$') { Fail "invalid version: '$Version'" }
    if ([version]$Version -le [version]$current) { Fail "$Version is not above $current" }
    $next = $Version
} else {
    $v = [version]$current
    $next = if ($Minor) { "$($v.Major).$($v.Minor + 1).0" } else { "$($v.Major).$($v.Minor).$($v.Build + 1)" }
}

# --- Section ----------------------------------------------------------------------------
$notes = @(Get-ChangeNotes)
if (-not $notes -and -not $pending) { Fail "no note in changes/: nothing to release since $current" }
$entries = @($notes | ForEach-Object { $_.entries })
$today = Get-Date -Format 'yyyy-MM-dd'
$title = "## $next (published $today)"
$log = Read-Text 'CHANGELOG.md'
$eol = if ($log.Contains("`r`n")) { "`r`n" } else { "`n" }
$first = [regex]::Match($log, '(?m)^## (\S+)[^\r\n]*(\r?\n){2}')
if (-not $first.Success) { Fail "CHANGELOG.md has no version section" }
$before = $log
if ($pending) {
    if ($first.Groups[1].Value -ne $next) { Fail "CHANGELOG.md does not start with $next" }
    $added = ($entries | ForEach-Object { "$_$eol" }) -join ''
    $log = $log.Substring(0, $first.Index) + $title + $eol + $eol + $added + $log.Substring($first.Index + $first.Length)
} else {
    $section = (@($title, '') + $entries + @('', '')) -join $eol
    $log = $log.Insert($first.Index, $section)
}

# Prepared earlier today, and no note since: a commit with nothing in it would fail, after the
# branch was created. It only remains to publish.
if ($log -ceq $before) {
    if (-not $Publish -or $DryRun) {
        Write-Host "$next is already prepared for today, nothing to do. From main: pnpm release:all -Publish" -ForegroundColor Green
        exit 0
    }
    Step "$next is merged: building and publishing"
    # In its own process, and not in a function: its output goes to the console as it is.
    powershell @ps (Join-Path $PSScriptRoot 'release-all.ps1') -Publish
    exit $LASTEXITCODE
}

# Every new text before the first change, dry run included (#353): a file that does not match stops
# here, without a branch or half of the files written.
$texts = [ordered]@{ 'CHANGELOG.md' = $log }
if (-not $pending) {
    $number = [regex]::Escape($current)
    $texts['VERSION'] = Get-Replaced 'VERSION' $number $next
    $texts['src-tauri/Cargo.toml'] = Get-Replaced 'src-tauri/Cargo.toml' "(?m)^version = `"$number`"" "version = `"$next`""
    $texts['src-tauri/Cargo.lock'] = Get-Replaced 'src-tauri/Cargo.lock' "(?m)(^name = `"seaglass`"\r?\nversion = )`"$number`"" "`$1`"$next`""
}

Step "$current -> $next, $($notes.Count) note(s)"
Write-Host $title
$entries | ForEach-Object { Write-Host $_ }
if ($DryRun) { exit 0 }

# A missing or refused token stops here, before the branch.
if ($online) {
    if (-not (Get-Command gh -ErrorAction SilentlyContinue)) { Fail "GitHub CLI (gh) not found" }
    $previousToken = $env:GH_TOKEN
    try { Step "GitHub, as $(Use-GitHubToken)" } finally { $env:GH_TOKEN = $previousToken }
}

# --- Files ------------------------------------------------------------------------------
if (-not $NoCommit) {
    $start = git branch --show-current
    $base = git rev-parse --short HEAD
    $branch = "release-$next"
    # Prepared a second time: the first branch, already merged, may still be here or on origin.
    for ($i = 2; git for-each-ref "refs/heads/$branch" "refs/remotes/origin/$branch"; $i++) { $branch = "release-$next-$i" }
    git switch --quiet -c $branch
    if ($LASTEXITCODE -ne 0) { Fail "could not create the branch $branch" }
}
foreach ($path in $texts.Keys) { Write-Text $path $texts[$path] }
foreach ($note in $notes) { Remove-Item -LiteralPath $note.path }

if ($NoCommit) { Write-Host "`nFiles written, nothing committed." -ForegroundColor Green; exit 0 }
$subject = "chore(release): $next"
git add --all -- VERSION CHANGELOG.md src-tauri/Cargo.toml src-tauri/Cargo.lock changes
git commit --quiet -m $subject
if ($LASTEXITCODE -ne 0) { Fail "commit failed" }
if (-not $online) {
    Write-Host "`nCommitted on $branch. Next: push it, merge its pull request, then from main:" -ForegroundColor Green
    Write-Host "    pnpm release:all -Publish"
    exit 0
}

# --- Pull request -----------------------------------------------------------------------
# Back on `main` first: what comes after the merge runs from there.
if ($start -eq 'main') {
    git switch --quiet main
    if ($LASTEXITCODE -ne 0) { Fail "could not go back to main" }
}
git push --quiet --set-upstream origin $branch
if ($LASTEXITCODE -ne 0) {
    Fail "$branch is committed but not pushed. To start again: git branch -D $branch, then the same command"
}

$noteCount = if ($notes.Count -eq 1) { '1 note' } else { "$($notes.Count) notes" }
$what = if ($pending) {
    "Version $next, prepared but not published yet: its date in ``CHANGELOG.md`` becomes $today" +
        $(if ($notes) { ", and its section takes the $noteCount merged since, removed from ``changes/``" }) + '.'
} else {
    "Version $next, from the $noteCount merged since ${current}: ``VERSION``, ``Cargo.toml``, " +
        "``Cargo.lock``, the ``CHANGELOG.md`` section, and the notes of ``changes/`` removed."
}
$after = if ($Publish) {
    'The command that opened this pull request waits for the merge, then builds and publishes.'
} else {
    "``pnpm release:prepare -Publish`` from ``main`` builds and publishes. On another day than " +
        "$today, it first opens a pull request that corrects the date."
}
$body = @(
    '**What changes**', '', "$what No code change.", ''
    '**How it was checked**', '', "Written by ``pnpm release:prepare`` from ``main`` ($base). The CI of this pull request checks the version and the app.", ''
    '**After the merge**', '', $after
) -join "`n"

$url = New-PullRequest $branch $subject $body
if ($url) {
    Write-Host "`nPull request opened: $url" -ForegroundColor Green
} else {
    $url = "https://github.com/$repo/compare/main...${branch}?expand=1" +
        "&title=$([uri]::EscapeDataString($subject))&body=$([uri]::EscapeDataString($body))"
    Write-Host ("`nWARNING: the pull request could not be created (the token needs `"Pull requests: Read and write`").`n" +
        "    Its form opens in the browser, filled in: create it there.") -ForegroundColor Yellow
}
try { Start-Process $url } catch { Write-Host "    To open in a browser: $url" }

if (-not $Publish) {
    Write-Host "Once it is merged:"
    Write-Host "    pnpm release:prepare -Publish"
    exit 0
}
# Starts over: waits for this branch, then publishes from the merged `main`, or completes the
# version first (a note merged meanwhile, another day).
powershell @ps $PSCommandPath -Publish
exit $LASTEXITCODE
