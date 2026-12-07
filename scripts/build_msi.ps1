# Build the MSI from an already-built release exe, using the standalone WiX 3 command-line tools.
#   powershell -ExecutionPolicy Bypass -File scripts\build_msi.ps1 -Version 1.2.0
param([Parameter(Mandatory = $true)][string]$Version)

$ErrorActionPreference = 'Stop'
if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw "Version must look like 1.2.0, got '$Version'" }
$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root 'target\release\snapix.exe'
if (-not (Test-Path $exe)) { throw "Release exe not found: $exe. Build it first with cargo build --release -p snapix." }

$candle = Get-Command candle.exe -ErrorAction SilentlyContinue
$light = Get-Command light.exe -ErrorAction SilentlyContinue
if (-not $candle -or -not $light) {
    $wixBin = "${env:ProgramFiles(x86)}\WiX Toolset v3.14\bin"
    if (-not (Test-Path (Join-Path $wixBin 'candle.exe'))) { throw 'WiX 3 command-line tools not found. Install WiX Toolset 3.14.1 (winget install --id WiXToolset.WiXToolset --exact), then reopen the terminal.' }
    $candle = Join-Path $wixBin 'candle.exe'
    $light = Join-Path $wixBin 'light.exe'
} else {
    $candle = $candle.Source
    $light = $light.Source
}

Push-Location $root
try {
    $outDir = 'target\installer'
    $objDir = 'target\msi-obj'
    New-Item -ItemType Directory -Force $outDir, $objDir | Out-Null
    $rtf = 'target\release\License.rtf'
    $body = ([IO.File]::ReadAllText((Join-Path $root 'LICENSE.md')) -replace '\\', '\\' -replace '\{', '\{' -replace '\}', '\}').Trim() -replace '\r?\n', "\par`n"
    [IO.File]::WriteAllText((Join-Path $root $rtf), "{\rtf1\ansi\deff0{\fonttbl{\f0 Segoe UI;}}\f0\fs18 $body\par}", [Text.Encoding]::ASCII)

    $wixobj = Join-Path $root "$objDir\snapix.wixobj"
    $msi = Join-Path $root "$outDir\snapix-$Version-x64.msi"
    & $candle -nologo -arch x64 "-dVersion=$Version" "-dLicenseRtf=$rtf" "-out" $wixobj 'dist\win\snapix.wxs'
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    & $light -nologo -ext WixUIExtension -out $msi $wixobj
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    Remove-Item "$outDir\*.wixpdb" -ErrorAction SilentlyContinue
    Write-Host "MSI created: $msi"
} finally {
    Pop-Location
}
