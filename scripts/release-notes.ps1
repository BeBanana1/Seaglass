# Release notes from CHANGELOG.md (#49), for the update manifests (latest.json, windows.json,
# android.json, linux.json, macos.json: the app's update dialog and the website's download page) and the
# GitHub release. Before, they were the commit subjects since the previous tag (ci:, chore:,
# docs: and all), which users read in the update dialog.
# Load with ". (Join-Path $PSScriptRoot 'release-notes.ps1')", with release-env.ps1.
#
# A release covers every version since the previous v* tag, so the notes hold the entries of
# all of them, newest first. Entries are filtered like the app's version log
# (src-tauri/src/commands/changelog.rs): `chore:` dropped, a platform prefix only kept where it
# applies, and removed when it is the platform's own.
#   windows, linux, macos, android: the manifests of one platform
#   desktop: latest.json, shared by Windows, Linux and macOS (keeps their prefixes visible);
#     "macOS:" entries only when the release includes it (-WithMacos, by default the setting
#     SEAGLASS_MACOS_RELEASE, #371)
#   all: the GitHub release, which holds every platform (keeps every prefix)

# Platforms that keep an entry with this prefix.
$ReleaseNotesPrefixes = [ordered]@{
    'Android:' = @('android')
    'Windows:' = @('windows', 'desktop')
    'Linux:'   = @('linux', 'desktop')
    'macOS:'   = @('macos', 'desktop')
    'Desktop:' = @('windows', 'linux', 'macos', 'desktop')
}

# The entry as shown on $platform, or $null when it is not for it.
function Select-ReleaseNotesEntry([string]$text, [string]$platform, [bool]$withMacos) {
    if ($text.StartsWith('chore:', [StringComparison]::Ordinal)) { return $null }
    if ($platform -eq 'all') { return $text }
    foreach ($prefix in $ReleaseNotesPrefixes.Keys) {
        if (-not $text.StartsWith($prefix, [StringComparison]::Ordinal)) { continue }
        if ($ReleaseNotesPrefixes[$prefix] -notcontains $platform) { return $null }
        if ($prefix -eq 'macOS:' -and $platform -eq 'desktop' -and -not $withMacos) { return $null }
        if ($platform -eq 'desktop' -and $prefix -ne 'Desktop:') { return $text }
        # "Desktop: the bars..." becomes "The bars..."
        $rest = $text.Substring($prefix.Length).TrimStart()
        if (-not $rest) { return $null }
        return $rest.Substring(0, 1).ToUpperInvariant() + $rest.Substring(1)
    }
    $text
}

# Highest v* tag below $version, as a [version], or $null.
function Get-PreviousReleaseVersion([version]$version) {
    $previous = $null
    foreach ($tag in @(git tag --list 'v*')) {
        $parsed = $null
        if (-not [version]::TryParse($tag.Substring(1), [ref]$parsed)) { continue }
        if ($parsed -lt $version -and (-not $previous -or $parsed -gt $previous)) { $previous = $parsed }
    }
    $previous
}

# Notes waiting for a version (`changes/*.md`, changes/README.md), newest first (by the commit
# that added them): @{ path; entries }. Throws on a line that is not an entry, which the app and
# this file would drop silently. Same rule as check-version.sh.
function Get-ChangeNotes {
    $dir = Join-Path (Split-Path -Parent $PSScriptRoot) 'changes'
    if (-not (Test-Path $dir)) { return }
    $notes = foreach ($file in Get-ChildItem $dir -Filter '*.md' | Where-Object { $_.Name -ne 'README.md' }) {
        $lines = [IO.File]::ReadAllText($file.FullName, [Text.Encoding]::UTF8) -split '\r?\n' | Where-Object { $_.Trim() }
        foreach ($line in $lines) {
            if (-not $line.StartsWith('- ', [StringComparison]::Ordinal)) {
                throw "changes/$($file.Name): not an entry starting with '- ': $line"
            }
        }
        if (-not $lines) { throw "changes/$($file.Name): no entry" }
        $added = git log -1 --diff-filter=A --format=%ct -- "changes/$($file.Name)"
        [pscustomobject]@{ path = $file.FullName; entries = @($lines); added = [long]"0$added" }
    }
    $notes | Sort-Object -Property @{ Expression = 'added'; Descending = $true }, path
}

# Highlights waiting for a version (`changes/highlights/*.json`, #515), in the order of the notes:
# @{ path; text }. The app's tests check what they say; here, only that the file can be read, before
# it goes into a file the app embeds.
function Get-ChangeHighlights {
    $dir = Join-Path (Split-Path -Parent $PSScriptRoot) 'changes\highlights'
    if (-not (Test-Path $dir)) { return }
    $highlights = foreach ($file in Get-ChildItem $dir -File) {
        $at = "changes/highlights/$($file.Name)"
        if ($file.Extension -ne '.json') { throw "${at}: not a .json file" }
        $text = [IO.File]::ReadAllText($file.FullName, [Text.Encoding]::UTF8).Trim()
        try { $null = ConvertFrom-Json $text } catch { throw "${at}: not valid JSON: $_" }
        if (-not $text.StartsWith('{', [StringComparison]::Ordinal)) { throw "${at}: not one highlight" }
        $added = git log -1 --diff-filter=A --format=%ct -- $at
        [pscustomobject]@{ path = $file.FullName; text = $text; added = [long]"0$added" }
    }
    $highlights | Sort-Object -Property @{ Expression = 'added'; Descending = $true }, path
}

# The text of `highlights.json` with these ones first in $version: a new version at the top, or the one
# already there (prepared, not published yet). As text, like the log: ConvertTo-Json would rewrite the
# whole file its own way.
function Add-Highlights([string]$json, [string]$version, [string[]]$highlights) {
    $eol = if ($json.Contains("`r`n")) { "`r`n" } else { "`n" }
    $items = @($highlights | ForEach-Object {
        @($_ -split '\r?\n' | ForEach-Object { "      $_".TrimEnd() }) -join $eol
    }) -join ",$eol"
    $first = [regex]::Match($json, '^\s*\[\s*\{\s*"version"\s*:\s*"([^"]+)"\s*,\s*"highlights"\s*:\s*\[')
    if ($first.Success -and $first.Groups[1].Value -eq $version) {
        $result = $json.Insert($first.Length, "$eol$items,")
    } else {
        $release = @('  {', "    `"version`": `"$version`",", '    "highlights": [', $items, '    ]', '  }') -join $eol
        $older = $json.Trim().Substring(1).Trim()
        $result = if ($older -eq ']') { "[$eol$release$eol]$eol" } else { "[$eol$release,$eol  $older$eol" }
    }
    $releases = ConvertFrom-Json $result
    if (@($releases)[0].version -ne $version) { throw "src-tauri/highlights.json: $version could not be added" }
    $result
}

# Before publishing: the version went through prepare-release.ps1 (its CHANGELOG.md section
# carries the publication date, compiled into the app) and no note was merged since. Throws
# otherwise, like the other functions here: `Fail` belongs to the scripts that load this file.
function Assert-ReleasePrepared([string]$version) {
    $redo = "run 'pnpm release:prepare' and merge its pull request first"
    if (@(Get-ChangeNotes) + @(Get-ChangeHighlights)) { throw "changes/ holds notes or highlights that are not in ${version}: $redo" }
    $path = Join-Path (Split-Path -Parent $PSScriptRoot) 'CHANGELOG.md'
    $title = "(?m)^## $([regex]::Escape($version)) \(published (\d{4}-\d{2}-\d{2})\)"
    $match = [regex]::Match([IO.File]::ReadAllText($path, [Text.Encoding]::UTF8), $title)
    if (-not $match.Success) { throw "CHANGELOG.md has no '## $version (published <date>)' section: $redo" }
    if ($match.Groups[1].Value -ne (Get-Date -Format 'yyyy-MM-dd')) {
        Write-Host "WARNING: CHANGELOG.md says $version was published on $($match.Groups[1].Value)" -ForegroundColor Yellow
    }
}

# "- entry" lines of the versions after the previous tag up to $version, for $platform. Throws if
# CHANGELOG.md has no section for $version: a release without its log entry is a mistake.
function Get-ReleaseNotes(
    [string]$version,
    [ValidateSet('windows', 'linux', 'macos', 'android', 'desktop', 'all')][string]$platform,
    [bool]$WithMacos = (Test-MacosRelease)
) {
    $target = [version]$version
    $previous = Get-PreviousReleaseVersion $target
    $path = Join-Path (Split-Path -Parent $PSScriptRoot) 'CHANGELOG.md'
    # Read as UTF-8 whatever the code page: the log holds non-ASCII text (U+203A in
    # "Settings > Application"). This file stays ASCII: PowerShell 5.1 reads it as ANSI.
    $lines = [IO.File]::ReadAllText($path, [Text.Encoding]::UTF8) -split '\r?\n'

    $found = $false
    $inRange = $false
    $entries = New-Object System.Collections.Generic.List[string]
    foreach ($line in $lines) {
        if ($line.StartsWith('## ', [StringComparison]::Ordinal)) {
            $title = ($line.Substring(3) -split ' ', 2)[0]
            $section = $null
            $inRange = [version]::TryParse($title, [ref]$section) -and
                $section -le $target -and (-not $previous -or $section -gt $previous)
            if ($inRange -and $section -eq $target) { $found = $true }
            continue
        }
        if (-not $inRange -or -not $line.StartsWith('- ', [StringComparison]::Ordinal)) { continue }
        $kept = Select-ReleaseNotesEntry $line.Substring(2) $platform $WithMacos
        if ($kept) { $entries.Add("- $kept") }
    }
    if (-not $found) { throw "CHANGELOG.md has no '## $version' section: add the version's entry first" }
    $entries -join "`n"
}
