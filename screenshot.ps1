<#
  Launch PCCare.exe on a real Windows runner, wait for its window, capture it, and print
  diagnostics (window title, listview style, row count) to the CI log.

  Used twice by the workflow:
    screenshot.ps1 -ExePath ... -Tag window   -Desktop            # every device
    screenshot.ps1 -ExePath ... -Tag problems -AppArgs --problems-only   # filter on
#>
param(
    [Parameter(Mandatory = $true)][string]$ExePath,
    [string]$OutDir = "artifacts",
    [string]$Tag = "window",
    [string[]]$AppArgs = @(),
    [switch]$ProblemsOnly,
    [switch]$Desktop
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms

Add-Type -TypeDefinition @"
using System;
using System.Text;
using System.Runtime.InteropServices;
public class NativeShot {
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left; public int Top; public int Right; public int Bottom; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT r);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int cmd);
    [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr hWnd, int x, int y, int w, int h, bool repaint);
    [DllImport("user32.dll")] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
    [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr hWnd, int index);
    [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr hWnd, uint msg, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr hWnd, StringBuilder text, int max);
}
"@

function Get-Text($h) {
    $sb = New-Object System.Text.StringBuilder 512
    [void][NativeShot]::GetWindowTextW($h, $sb, 512)
    return $sb.ToString()
}

function Save-Shot($hwnd, $path) {
    $rect = New-Object NativeShot+RECT
    [void][NativeShot]::GetWindowRect($hwnd, [ref]$rect)
    $w = $rect.Right - $rect.Left
    $h = $rect.Bottom - $rect.Top
    if ($w -le 0 -or $h -le 0) { throw "window has no size ($w x $h)" }
    $bmp = New-Object System.Drawing.Bitmap $w, $h
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $hdc = $g.GetHdc()
    $ok = [NativeShot]::PrintWindow($hwnd, $hdc, 2)
    $g.ReleaseHdc($hdc)
    $g.Dispose()
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    $kb = [Math]::Round((Get-Item $path).Length / 1KB, 1)
    Write-Host "saved $path (${w}x${h}, PrintWindow=$ok, ${kb}KB)"
    return @{ Rect = $rect; Width = $w; Height = $h }
}

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$exe = (Resolve-Path $ExePath).Path
Write-Host "=== $Tag === exe: $exe ($((Get-Item $exe).Length) bytes) args: $($AppArgs -join ' ')"
$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
Write-Host "screen: $($screen.Width)x$($screen.Height)"

if ($ProblemsOnly) {
    $env:PCCARE_PROBLEMS_ONLY = "1"
    Write-Host "starting with the Problems-only filter on (PCCARE_PROBLEMS_ONLY=1)"
}
if ($AppArgs.Count -gt 0) {
    $proc = Start-Process -FilePath $exe -ArgumentList $AppArgs -PassThru
} else {
    $proc = Start-Process -FilePath $exe -PassThru
}

$hwnd = [IntPtr]::Zero
for ($i = 0; $i -lt 80; $i++) {
    Start-Sleep -Milliseconds 500
    $proc.Refresh()
    if ($proc.HasExited) { throw "PCCare exited before showing a window (exit code $($proc.ExitCode))" }
    if ($proc.MainWindowHandle -ne [IntPtr]::Zero) { $hwnd = $proc.MainWindowHandle; break }
}
if ($hwnd -eq [IntPtr]::Zero) { throw "PCCare never showed a main window (40s)" }
Write-Host "window: $hwnd  title: $(Get-Text $hwnd)"

[void][NativeShot]::ShowWindow($hwnd, 5)
[void][NativeShot]::MoveWindow($hwnd, 0, 0, [Math]::Min(1000, $screen.Width), [Math]::Min(700, $screen.Height), $true)
[void][NativeShot]::SetForegroundWindow($hwnd)
Start-Sleep -Seconds 4

$lv = [NativeShot]::FindWindowEx($hwnd, [IntPtr]::Zero, "SysListView32", $null)
if ($lv -ne [IntPtr]::Zero) {
    $style = [NativeShot]::GetWindowLong($lv, -16)
    Write-Host ("listview: $lv style 0x{0:X8} LVS_REPORT={1}" -f $style, (($style -band 0x1) -ne 0))
    $rows = [NativeShot]::SendMessage($lv, 0x1004, [IntPtr]::Zero, [IntPtr]::Zero)   # LVM_GETITEMCOUNT
    Write-Host "rows shown in the list: $rows"
} else {
    Write-Host "no SysListView32 child found"
}

$shot = Save-Shot $hwnd (Join-Path $OutDir "pccare-$Tag.png")

if ($Desktop) {
    $bmp2 = New-Object System.Drawing.Bitmap $shot.Width, $shot.Height
    $g2 = [System.Drawing.Graphics]::FromImage($bmp2)
    $g2.CopyFromScreen($shot.Rect.Left, $shot.Rect.Top, 0, 0, (New-Object System.Drawing.Size($shot.Width, $shot.Height)))
    $g2.Dispose()
    $bmp2.Save((Join-Path $OutDir "pccare-screen.png"), [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp2.Dispose()
    Write-Host "saved $(Join-Path $OutDir 'pccare-screen.png') (desktop capture)"
}

try {
    if (-not $proc.HasExited) {
        [void]$proc.CloseMainWindow()
        Start-Sleep -Seconds 2
        $proc.Refresh()
        if (-not $proc.HasExited) { $proc.Kill() }
    }
    Write-Host "exit code: $($proc.ExitCode)"
} catch {
    Write-Host "close: $($_.Exception.Message)"
}
