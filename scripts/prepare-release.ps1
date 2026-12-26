<#
.SYNOPSIS
  Prepares a release: gives the notes of `changes/` a version number and a publication date.

.DESCRIPTION
  1. Reads the notes (`changes/*.md`, changes/README.md), newest first.
  2. Picks the version: the last `v*` tag plus one patch (-Minor for a release with new features,
     -Version for a given number). If VERSION is already above the last tag (prepared, not
     published yet), that version is kept: the new notes are added to it and its date is
     brought to today.
  3. Writes VERSION, src-tauri/Cargo.toml, src-tauri/Cargo.lock and the CHANGELOG.md section
     "## <version> (published <today>)", and deletes the notes.
  4. Commits on a new branch `release-<version>` (-NoCommit leaves the files as they are).

  Nothing is pushed, built or published: open the pull request, merge it, then run
  `pnpm release:all -Publish` from `main`, on the same day so that the date is right.

.EXAMPLE
  pnpm release:prepare -DryRun   # shows the version and the section, changes nothing
  pnpm release:prepare
#>
param(
    [switch]$Minor,
    [string]$Version,
    [switch]$DryRun,
    [switch]$NoCommit
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

function Fail($message) { Write-Host "ERROR: $message" -ForegroundColor Red; exit 1 }
function Step($message) { Write-Host "==> $message" -ForegroundColor Cyan }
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

if (-not $DryRun -and (git status --porcelain)) { Fail "there are uncommitted changes" }

# --- Version ----------------------------------------------------------------------------
$current = (Read-Text 'VERSION').Trim()
if ($current -notmatch '^\d+\.\d+\.\d+$') { Fail "invalid VERSION: '$current'" }
$last = Get-PreviousReleaseVersion ([version]'9999.0.0')
$pending = $last -and [version]$current -gt $last
if ($pending) {
    if ($Minor -or $Version) { Fail "$current is prepared but not published: publish it first" }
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
$title = "## $next (published $(Get-Date -Format 'yyyy-MM-dd'))"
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
# branch was created.
if ($log -ceq $before) {
    Write-Host "$next is already prepared for today, nothing to do. From main: pnpm release:all -Publish" -ForegroundColor Green
    exit 0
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

# --- Files ------------------------------------------------------------------------------
if (-not $NoCommit) {
    $branch = "release-$next"
    # Prepared a second time: the first branch, already merged, may still be here.
    for ($i = 2; git branch --list $branch; $i++) { $branch = "release-$next-$i" }
    git switch --quiet -c $branch
    if ($LASTEXITCODE -ne 0) { Fail "could not create the branch $branch" }
}
foreach ($path in $texts.Keys) { Write-Text $path $texts[$path] }
foreach ($note in $notes) { Remove-Item -LiteralPath $note.path }

if ($NoCommit) { Write-Host "`nFiles written, nothing committed." -ForegroundColor Green; exit 0 }
git add --all -- VERSION CHANGELOG.md src-tauri/Cargo.toml src-tauri/Cargo.lock changes
git commit --quiet -m "chore(release): $next"
if ($LASTEXITCODE -ne 0) { Fail "commit failed" }
Write-Host "`nCommitted on $branch. Next: push it, merge its pull request, then from main:" -ForegroundColor Green
Write-Host "    pnpm release:all -Publish"
exit 0
