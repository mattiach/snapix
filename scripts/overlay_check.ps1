# Manual check of the capture overlay on the interactive desktop. It TAKES OVER THE MOUSE AND SCREEN for ~4 s:
# close anything you are watching first. Starts an isolated Snapix, captures, drags (300,300)-(900,700)
# and reads the clipboard back. Screenshots and the log go to %TEMP%\snapix-overlay-check.
#   powershell -STA -ExecutionPolicy Bypass -File scripts\overlay_check.ps1
param([string]$Out = "$env:TEMP\snapix-overlay-check")
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Out | Out-Null
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type -Namespace W -Name U -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint f, int dx, int dy, uint d, UIntPtr e);
'@
[W.U]::SetProcessDpiAwarenessContext([IntPtr]-4) | Out-Null

function Shot([string]$name) {
    $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($b.X, $b.Y, 0, 0, $bmp.Size)
    $bmp.Save("$Out\$name.png"); $g.Dispose(); $bmp.Dispose()
}

$data = "$Out\data"; New-Item -ItemType Directory -Force $data | Out-Null
Remove-Item "$data\snapix.log" -ErrorAction SilentlyContinue
Set-Content "$data\settings.toml" "language = `"it`"`n[hotkeys]`ncapture = `"Ctrl+Alt+Shift+F18`"" -Encoding ascii
$env:SNAPIX_INSTANCE = "-overlaycheck"; $env:SNAPIX_DATA_DIR = $data
$exe = Join-Path (Split-Path -Parent $PSScriptRoot) "target\release\snapix.exe"
$p = Start-Process $exe -PassThru
Start-Sleep -Milliseconds 1500          # GPU ready
[W.U]::SetCursorPos(700, 500) | Out-Null
Shot "before"
& $exe --capture
Start-Sleep -Milliseconds 600
Shot "overlay-idle"
# drag (300,300) -> (900,700)
[W.U]::SetCursorPos(300, 300) | Out-Null; Start-Sleep -Milliseconds 100
[W.U]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 100
foreach ($i in 1..10) { [W.U]::SetCursorPos(300 + 60 * $i, 300 + 40 * $i) | Out-Null; Start-Sleep -Milliseconds 20 }
Start-Sleep -Milliseconds 300
Shot "overlay-drag"
[W.U]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
Start-Sleep -Milliseconds 800
$img = [System.Windows.Forms.Clipboard]::GetImage()
if ($img) { "clipboard image: $($img.Width) x $($img.Height)"; $img.Save("$Out\clipboard.png") } else { "clipboard: no image" }
& $exe --quit
Start-Sleep -Milliseconds 500
"exited: $($p.HasExited)"
Get-Content "$data\snapix.log"
