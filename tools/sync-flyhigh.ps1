<#
.SYNOPSIS
Syncs vendor/flyhigh/ with upstream getflyhigh/flyhigh-engine with zero manual patches.

.DESCRIPTION
Fetches upstream getflyhigh/flyhigh-engine into .tools/flyhigh, checks out the requested
branch/tag/commit, mirrors crates/flyhigh-engine, crates/flyhigh-options, shaders, models,
LICENSE, and NOTICE into vendor/flyhigh/, automatically generates the trimmed 2-member
vendor/flyhigh/Cargo.toml, updates FlyHigh versions in Cargo.lock, and updates UPSTREAM.md.

.EXAMPLE
.\tools\sync-flyhigh.ps1
.\tools\sync-flyhigh.ps1 -Ref v0.25.1
.\tools\sync-flyhigh.ps1 -Ref main -NoFetch
#>
param(
    [string]$Ref = 'main',
    [string]$RepoUrl = 'https://github.com/getflyhigh/flyhigh-engine.git',
    [switch]$NoFetch
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $root

$upstream = Join-Path $root '.tools\flyhigh'
$vendor   = Join-Path $root 'vendor\flyhigh'

if (!(Test-Path -LiteralPath $upstream)) {
    Write-Host "Cloning $RepoUrl into $upstream ..." -ForegroundColor Cyan
    git clone $RepoUrl $upstream
    if ($LASTEXITCODE -ne 0) { throw 'git clone failed' }
} elseif (!$NoFetch) {
    Write-Host "Fetching upstream updates in $upstream ..." -ForegroundColor Cyan
    git -C $upstream fetch --tags --force origin
    if ($LASTEXITCODE -ne 0) { throw 'git fetch failed' }
}

# Resolve target ref (prefer origin/<Ref> for branch names when available)
$resolved = $null
foreach ($candidate in @("origin/$Ref", $Ref)) {
    $sha = git -C $upstream rev-parse --verify "$candidate^{commit}" 2>$null
    if ($LASTEXITCODE -eq 0 -and $sha) {
        $resolved = $candidate
        break
    }
}
if (!$resolved) { throw "Could not resolve ref '$Ref' in $upstream" }

git -C $upstream checkout --detach $resolved
if ($LASTEXITCODE -ne 0) { throw "git checkout $resolved failed" }

$commit = (git -C $upstream rev-parse HEAD).Trim()
$short  = $commit.Substring(0, 7)
$date   = Get-Date -Format 'yyyy-MM-dd'
$tag    = (git -C $upstream describe --tags --abbrev=0 2>$null)
if ($LASTEXITCODE -ne 0 -or !$tag) { $tag = '' } else { $tag = $tag.Trim() }

$cargoText = Get-Content -LiteralPath (Join-Path $upstream 'Cargo.toml') -Raw -Encoding UTF8
if ($cargoText -notmatch '(?m)^version\s*=\s*"([^"]+)"') {
    throw 'Could not parse workspace version from upstream Cargo.toml'
}
$version = $Matches[1]

Write-Host "Syncing FlyHigh Engine v$version ($short, ref=$resolved) -> vendor/flyhigh/" -ForegroundColor Green

function Mirror-Dir([string]$src, [string]$dst) {
    if (Test-Path -LiteralPath $dst) {
        Remove-Item -LiteralPath $dst -Recurse -Force
    }
    New-Item -ItemType Directory -Path (Split-Path -Parent $dst) -Force | Out-Null
    Copy-Item -LiteralPath $src -Destination $dst -Recurse -Force
}

Mirror-Dir (Join-Path $upstream 'crates\flyhigh-engine')  (Join-Path $vendor 'crates\flyhigh-engine')
Mirror-Dir (Join-Path $upstream 'crates\flyhigh-options') (Join-Path $vendor 'crates\flyhigh-options')
Mirror-Dir (Join-Path $upstream 'shaders')                (Join-Path $vendor 'shaders')
Mirror-Dir (Join-Path $upstream 'models')                 (Join-Path $vendor 'models')

foreach ($doc in @('LICENSE', 'NOTICE', 'README.md')) {
    $srcDoc = Join-Path $upstream $doc
    if (Test-Path -LiteralPath $srcDoc) {
        Copy-Item -LiteralPath $srcDoc -Destination (Join-Path $vendor $doc) -Force
    }
}

# Generate slim 2-member Cargo.toml automatically so unvendored crates (capi/web/cli/examples) are omitted
$slimCargo = $cargoText -replace '(?m)^members\s*=\s*\[[^\]]*\]', 'members = ["crates/flyhigh-options", "crates/flyhigh-engine"]'
$slimCargo = $slimCargo -replace '(?m)^#\s*flyhigh-web.*\r?\n', ''
$slimCargo = $slimCargo -replace '(?m)^default-members\s*=\s*\[[^\]]*\]\r?\n', ''
[IO.File]::WriteAllText((Join-Path $vendor 'Cargo.toml'), $slimCargo, [Text.UTF8Encoding]::new($false))

# Normalize WGSL shaders to LF (build.ps1 enforces LF-only WGSL files)
Get-ChildItem -LiteralPath (Join-Path $vendor 'shaders') -Recurse -Filter *.wgsl -File | ForEach-Object {
    $raw = [IO.File]::ReadAllText($_.FullName)
    if ($raw.Contains("`r")) {
        [IO.File]::WriteAllText($_.FullName, $raw.Replace("`r`n", "`n").Replace("`r", "`n"), [Text.UTF8Encoding]::new($false))
    }
}

# Sync FlyHigh model checksums in packaging/models.ps1
$modelsPs1Path = Join-Path $root 'packaging\models.ps1'
if (Test-Path -LiteralPath $modelsPs1Path) {
    $modelsPs1 = Get-Content -LiteralPath $modelsPs1Path -Raw -Encoding UTF8
    $modelsRoot = Join-Path $vendor 'models'
    Get-ChildItem -LiteralPath $modelsRoot -Recurse -File | ForEach-Object {
        $rel = $_.FullName.Substring($modelsRoot.Length + 1).Replace('\', '/')
        if ($rel.EndsWith('.json')) {
            $bytes = [Text.Encoding]::UTF8.GetBytes([IO.File]::ReadAllText($_.FullName).Replace("`r`n", "`n"))
            $ms = [IO.MemoryStream]::new($bytes)
            try { $hash = (Get-FileHash -InputStream $ms -Algorithm SHA256).Hash.ToLowerInvariant() } finally { $ms.Dispose() }
        } else {
            $hash = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        }
        $escaped = [regex]::Escape($rel)
        $modelsPs1 = [regex]::Replace($modelsPs1, "('$escaped'\s*=\s*')[0-9a-fA-F]{64}(')", "`${1}$hash`${2}")
    }
    [IO.File]::WriteAllText($modelsPs1Path, $modelsPs1, [Text.UTF8Encoding]::new($false))
}

# Sync Cargo.lock package versions for flyhigh-engine and flyhigh-options
$lockPath = Join-Path $root 'Cargo.lock'
if (Test-Path -LiteralPath $lockPath) {
    $lock = Get-Content -LiteralPath $lockPath -Raw -Encoding UTF8
    $lock = [regex]::Replace($lock, '(?m)(name = "flyhigh-(?:engine|options)"\r?\nversion = ")[^"]+(")', "`${1}$version`${2}")
    [IO.File]::WriteAllText($lockPath, $lock, [Text.UTF8Encoding]::new($false))
}

# Update UPSTREAM.md FlyHigh Engine row and section
$upstreamDoc = Join-Path $root 'UPSTREAM.md'
if (Test-Path -LiteralPath $upstreamDoc) {
    $md = Get-Content -LiteralPath $upstreamDoc -Raw -Encoding UTF8
    $verLabel = if ($tag -eq "v$version" -and $commit -eq (git -C $upstream rev-parse "$tag^{commit}" 2>$null)) {
        "``v$version``"
    } else {
        "``v$version`` (``$Ref``)"
    }
    $newRow = "| **FlyHigh Engine** | [getflyhigh/flyhigh-engine](https://github.com/getflyhigh/flyhigh-engine) | $verLabel | [``$commit``](https://github.com/getflyhigh/flyhigh-engine/commit/$commit) | $date | Code: Apache 2.0; Weights: CC BY-NC 4.0 | ``vendor/flyhigh/`` |"
    $md = [regex]::Replace($md, '(?m)^\| \*\*FlyHigh Engine\*\* \|.*$', $newRow)
    $md = [regex]::Replace($md, '(?m)^- \*\*Merged `main` commit\*\*:.*$', "- **Merged ``$Ref`` commit**: ``$commit``")
    [IO.File]::WriteAllText($upstreamDoc, $md, [Text.UTF8Encoding]::new($false))
}

Write-Host ''
Write-Host "Done! FlyHigh Engine synced to v$version ($commit)." -ForegroundColor Green
Write-Host 'Next steps:' -ForegroundColor Yellow
Write-Host '  1. Review: git status && git diff vendor/flyhigh/Cargo.toml UPSTREAM.md'
Write-Host '  2. Test:   .\build.ps1 -Test'
