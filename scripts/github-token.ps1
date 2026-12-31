# GitHub token of the release scripts (github-release.ps1, release-macos.ps1 #371,
# prepare-release.ps1), for their `gh` calls: never the default login of `gh`, another account
# may be signed in on the PC.
# Load with ". (Join-Path $PSScriptRoot 'github-token.ps1')", after credentials.ps1 and
# release-env.ps1; uses the script's Fail.

# Puts the token in GH_TOKEN, for this process only, and returns the login it belongs to. Never
# shown nor written. The caller restores GH_TOKEN when done.
function Use-GitHubToken {
    $token = Get-ReleaseSetting 'SEAGLASS_GITHUB_TOKEN'
    if (-not $token) { $token = Read-StoredSecret 'seaglass-github-token' }
    if (-not $token) {
        Fail "GitHub token missing: set SEAGLASS_GITHUB_TOKEN (environment or .env) or the Credential Manager entry 'seaglass-github-token'"
    }
    $env:GH_TOKEN = $token
    $token = $null
    # Under Windows PowerShell 5.1, 'Stop' turns any stderr line of a native command into a
    # terminating error.
    $ErrorActionPreference = 'Continue'
    $login = gh api user --jq .login 2>$null
    if ($LASTEXITCODE -ne 0 -or -not $login) { Fail "GitHub token refused" }
    $expectedUser = Get-ReleaseSetting 'SEAGLASS_GITHUB_USER'
    if ($expectedUser -and $login -ne $expectedUser) {
        Fail "the token belongs to '$login', not to '$expectedUser'"
    }
    $login
}
