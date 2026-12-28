param(
    [ValidateSet('patch', 'minor', 'major')]
    [string]$Part = 'patch'
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$tomlPath = Join-Path $root 'Cargo.toml'
$issPath = Join-Path $root 'dist\win\snapix.iss'
$lockPath = Join-Path $root 'Cargo.lock'
$manifestPath = Join-Path $root 'dist\win\msix\AppxManifest.xml'

$toml = [IO.File]::ReadAllText($tomlPath)
$match = [regex]::Match($toml, '(?m)^[ \t]*version = "(\d+)\.(\d+)\.(\d+)"\r?$')
if (-not $match.Success) {
    throw 'Versione workspace non trovata in Cargo.toml'
}

$major = [int]$match.Groups[1].Value
$minor = [int]$match.Groups[2].Value
$patch = [int]$match.Groups[3].Value
$oldVersion = "$major.$minor.$patch"

switch ($Part) {
    'major' { $major++; $minor = 0; $patch = 0 }
    'minor' { $minor++; $patch = 0 }
    'patch' { $patch++ }
}
$newVersion = "$major.$minor.$patch"

$iss = [IO.File]::ReadAllText($issPath)
$issPattern = '(?m)^(#define AppVersion ")' + [regex]::Escape($oldVersion) + '("\r?)$'
if (-not [regex]::IsMatch($iss, $issPattern)) {
    throw "La versione in snapix.iss non corrisponde a Cargo.toml ($oldVersion)"
}

$lock = [IO.File]::ReadAllText($lockPath)
$lockPattern = '(?ms)(\[\[package\]\]\r?\nname = "(?:snapix|snapix-core|snapix-win)"\r?\nversion = ")' +
    [regex]::Escape($oldVersion) + '(")'
$lockMatches = [regex]::Matches($lock, $lockPattern)
if ($lockMatches.Count -ne 3) {
    throw "Attese 3 voci Snapix versione $oldVersion in Cargo.lock, trovate $($lockMatches.Count)"
}

# MSIX uses four numbers, the last one always 0. The old value is not compared with Cargo.toml:
# the manifest may be behind, and the bump realigns it.
$manifest = [IO.File]::ReadAllText($manifestPath)
$manifestPattern = '(<Identity\s[^>]*?\bVersion=")\d+\.\d+\.\d+\.\d+(")'
if ([regex]::Matches($manifest, $manifestPattern).Count -ne 1) {
    throw 'Versione Identity non trovata in AppxManifest.xml'
}

$toml = [regex]::Replace(
    $toml,
    '(?m)^([ \t]*version = ")[^"]+("\r?)$',
    "`${1}$newVersion`${2}",
    1
)
$iss = [regex]::Replace($iss, $issPattern, "`${1}$newVersion`${2}")
$lock = [regex]::Replace($lock, $lockPattern, [System.Text.RegularExpressions.MatchEvaluator]{
    param($m)
    $m.Groups[1].Value + $newVersion + $m.Groups[2].Value
})
$manifest = [regex]::Replace($manifest, $manifestPattern, "`${1}$newVersion.0`${2}")

$utf8 = [System.Text.UTF8Encoding]::new($false)
[IO.File]::WriteAllText($tomlPath, $toml, $utf8)
[IO.File]::WriteAllText($issPath, $iss, $utf8)
[IO.File]::WriteAllText($lockPath, $lock, $utf8)
[IO.File]::WriteAllText($manifestPath, $manifest, $utf8)

Write-Host "Updated version: $oldVersion -> $newVersion"