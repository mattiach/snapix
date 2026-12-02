# Render Snapix's interface (preview\ui, the photos in preview\photos) into preview\screenshots at
# 150 %, then every page in preview\src into preview\renders\wide (1920x1080) and
# preview\renders\square (1200x1200), with headless Edge. Set EDGE_PATH if Edge is installed
# somewhere else.
#   powershell -ExecutionPolicy Bypass -File preview\render.ps1
$ErrorActionPreference = 'Stop'
$edge = if ($env:EDGE_PATH) { $env:EDGE_PATH } else { "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe" }
if (-not (Test-Path $edge)) { throw "Edge not found at $edge; set EDGE_PATH" }

function Save-Page($html, $png, $size, $scale) {
    $url = ([Uri]$html).AbsoluteUri
    $edgeArgs = @('--headless=new', '--disable-gpu', '--hide-scrollbars', "--force-device-scale-factor=$scale",
        '--allow-file-access-from-files', '--virtual-time-budget=5000', "--window-size=$size",
        "--screenshot=$png", $url)
    $p = Start-Process $edge $edgeArgs -Wait -PassThru -WindowStyle Hidden
    if ($p.ExitCode -ne 0 -or -not (Test-Path $png)) { throw "Edge failed on $html" }
}

# The screens: the capture overlay full screen, the editor in a 1200x780 window (sizes in points).
$shots = Join-Path $PSScriptRoot 'screenshots'
New-Item -ItemType Directory -Force $shots | Out-Null
foreach ($page in Get-ChildItem (Join-Path $PSScriptRoot 'ui') -Filter *.html) {
    $size = if ($page.BaseName -like '1-*') { '1280,720' } else { '1200,780' }
    $png = Join-Path $shots (($page.BaseName -split '-')[0] + '.png')
    Save-Page $page.FullName $png $size 1.5
    Write-Host "screenshots\$(Split-Path $png -Leaf)"
}

$sizes = @{ wide = '1920,1080'; square = '1200,1200' }
foreach ($layout in $sizes.Keys) {
    $out = Join-Path $PSScriptRoot "renders\$layout"
    New-Item -ItemType Directory -Force $out | Out-Null
    foreach ($page in Get-ChildItem (Join-Path $PSScriptRoot 'src') -Filter *.html) {
        Save-Page $page.FullName (Join-Path $out ($page.BaseName + '.png')) $sizes[$layout] 1
        Write-Host "renders\$layout\$($page.BaseName).png"
    }
}
