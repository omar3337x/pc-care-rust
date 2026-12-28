<#
  Launch PCCare.exe, wait for its main window, capture it, save PNGs.
  Runs on a real Windows runner (GitHub windows-latest) as a smoke test.
#>
param(
    [Parameter(Mandatory = $true)][string]$ExePath,
    [string]$OutDir = "artifacts"
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms

Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public class NativeShot {
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left; public int Top; public int Right; public int Bottom; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT r);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int cmd);
    [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr hWnd, int x, int y, int w, int h, bool repaint);
}
"@

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$exe = (Resolve-Path $ExePath).Path
Write-Host "exe: $exe ($((Get-Item $exe).Length) bytes)"
$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
Write-Host "screen: $($screen.Width)x$($screen.Height)"

$proc = Start-Process -FilePath $exe -PassThru
$hwnd = [IntPtr]::Zero
for ($i = 0; $i -lt 80; $i++) {
    Start-Sleep -Milliseconds 500
    $proc.Refresh()
    if ($proc.HasExited) { throw "PCCare exited before showing a window (exit code $($proc.ExitCode))" }
    if ($proc.MainWindowHandle -ne [IntPtr]::Zero) { $hwnd = $proc.MainWindowHandle; break }
}
if ($hwnd -eq [IntPtr]::Zero) { throw "PCCare never showed a main window (40s)" }
Write-Host "main window handle: $hwnd"

[void][NativeShot]::ShowWindow($hwnd, 5)   # SW_SHOW
[void][NativeShot]::MoveWindow($hwnd, 0, 0, [Math]::Min(1000, $screen.Width), [Math]::Min(700, $screen.Height), $true)
[void][NativeShot]::SetForegroundWindow($hwnd)
Start-Sleep -Seconds 4                      # let the device scan + repaint finish

$rect = New-Object NativeShot+RECT
[void][NativeShot]::GetWindowRect($hwnd, [ref]$rect)
$w = $rect.Right - $rect.Left
$h = $rect.Bottom - $rect.Top
Write-Host "window rect: $($rect.Left),$($rect.Top) ${w}x${h}"
if ($w -le 0 -or $h -le 0) { throw "window has no size ($w x $h)" }

# 1) window contents via PrintWindow (works even if the window is partly off-screen)
$bmp = New-Object System.Drawing.Bitmap $w, $h
$g = [System.Drawing.Graphics]::FromImage($bmp)
$hdc = $g.GetHdc()
$pw = [NativeShot]::PrintWindow($hwnd, $hdc, 2)
$g.ReleaseHdc($hdc)
$g.Dispose()
$windowPng = Join-Path $OutDir "pccare-window.png"
$bmp.Save($windowPng, [System.Drawing.Imaging.ImageFormat]::Png)
Write-Host "PrintWindow ok=$pw -> $windowPng"

# 2) the same region grabbed off the desktop (independent path, in case PrintWindow is blank)
$bmp2 = New-Object System.Drawing.Bitmap $w, $h
$g2 = [System.Drawing.Graphics]::FromImage($bmp2)
$g2.CopyFromScreen($rect.Left, $rect.Top, 0, 0, (New-Object System.Drawing.Size($w, $h)))
$g2.Dispose()
$screenPng = Join-Path $OutDir "pccare-screen.png"
$bmp2.Save($screenPng, [System.Drawing.Imaging.ImageFormat]::Png)
Write-Host "desktop capture -> $screenPng"

# 3) sanity numbers on the pixels so a blank capture is obvious in the log
foreach ($pair in @(@("window", $bmp, $windowPng), @("screen", $bmp2, $screenPng))) {
    $name = $pair[0]; $img = $pair[1]; $path = $pair[2]
    $colored = 0; $sampled = 0; $dark = 0
    for ($y = 0; $y -lt $h; $y += 7) {
        for ($x = 0; $x -lt $w; $x += 7) {
            $p = $img.GetPixel($x, $y)
            $sampled++
            if ($p.R -lt 250 -or $p.G -lt 250 -or $p.B -lt 250) { $colored++ }
            if ($p.R -lt 120 -and $p.G -lt 120 -and $p.B -lt 120) { $dark++ }
        }
    }
    $pct = [Math]::Round(100.0 * $colored / $sampled, 1)
    Write-Host "$name : sampled=$sampled non-white=$colored ($pct%) dark=$dark file=$([Math]::Round((Get-Item $path).Length / 1KB, 1))KB"
}

$bmp.Dispose(); $bmp2.Dispose()

# 4) close it cleanly
try {
    if (-not $proc.HasExited) {
        [void]$proc.CloseMainWindow()
        Start-Sleep -Seconds 2
        $proc.Refresh()
        if (-not $proc.HasExited) { $proc.Kill() }
    }
    Write-Host "PCCare exit code: $($proc.ExitCode)"
} catch {
    Write-Host "close: $($_.Exception.Message)"
}

foreach ($f in @($windowPng, $screenPng)) {
    if (-not (Test-Path $f)) { throw "missing capture $f" }
}
Write-Host "screenshot step finished"
