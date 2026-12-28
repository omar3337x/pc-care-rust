<#
  Launch PCCare.exe on a real Windows runner, wait for its window, capture it,
  then flip the "Problems only" filter and capture again.
  Also prints diagnostics (list style, header control, row counts) to the CI log.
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
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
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
}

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
Write-Host "main window handle: $hwnd  title: $(Get-Text $hwnd)"

[void][NativeShot]::ShowWindow($hwnd, 5)   # SW_SHOW
[void][NativeShot]::MoveWindow($hwnd, 0, 0, [Math]::Min(1000, $screen.Width), [Math]::Min(700, $screen.Height), $true)
[void][NativeShot]::SetForegroundWindow($hwnd)
Start-Sleep -Seconds 4                      # let the device scan + repaint finish

# ---- diagnostics: what the ListView and its header actually are ----
$lv = [NativeShot]::FindWindowEx($hwnd, [IntPtr]::Zero, "SysListView32", $null)
Write-Host "listview handle: $lv"
if ($lv -ne [IntPtr]::Zero) {
    $style = [NativeShot]::GetWindowLong($lv, -16)   # GWL_STYLE
    Write-Host ("listview style: 0x{0:X8} (LVS_REPORT={1} LVS_NOCOLUMNHEADER={2})" -f $style, (($style -band 0x1) -ne 0), (($style -band 0x800) -ne 0))
    $header = [NativeShot]::FindWindowEx($lv, [IntPtr]::Zero, "SysHeader32", $null)
    Write-Host "header control: $header visible: $([NativeShot]::IsWindowVisible($header))"
    $rows = [NativeShot]::SendMessage($lv, 0x1004, [IntPtr]::Zero, [IntPtr]::Zero)   # LVM_GETITEMCOUNT
    Write-Host "rows in list (all devices): $rows"
}

Save-Shot $hwnd (Join-Path $OutDir "pccare-window.png")

# desktop grab of the same region (independent path)
$rect = New-Object NativeShot+RECT
[void][NativeShot]::GetWindowRect($hwnd, [ref]$rect)
$w = $rect.Right - $rect.Left
$h = $rect.Bottom - $rect.Top
$bmp2 = New-Object System.Drawing.Bitmap $w, $h
$g2 = [System.Drawing.Graphics]::FromImage($bmp2)
$g2.CopyFromScreen($rect.Left, $rect.Top, 0, 0, (New-Object System.Drawing.Size($w, $h)))
$g2.Dispose()
$bmp2.Save((Join-Path $OutDir "pccare-screen.png"), [System.Drawing.Imaging.ImageFormat]::Png)
$bmp2.Dispose()
Write-Host "saved $(Join-Path $OutDir 'pccare-screen.png') (desktop capture)"

# ---- flip the "Problems only" checkbox and capture again ----
$checkBox = [IntPtr]::Zero
$child = [NativeShot]::FindWindowEx($hwnd, [IntPtr]::Zero, "Button", $null)
while ($child -ne [IntPtr]::Zero) {
    $t = Get-Text $child
    Write-Host "button: '$t'"
    if ($t -match 'Problems') { $checkBox = $child }
    $child = [NativeShot]::FindWindowEx($hwnd, $child, "Button", $null)
}
if ($checkBox -ne [IntPtr]::Zero) {
    [void][NativeShot]::SendMessage($checkBox, 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero)  # BM_CLICK
    Start-Sleep -Seconds 2
    $rows2 = [NativeShot]::SendMessage($lv, 0x1004, [IntPtr]::Zero, [IntPtr]::Zero)
    Write-Host "rows in list (Problems only): $rows2"
    Save-Shot $hwnd (Join-Path $OutDir "pccare-problems.png")
} else {
    Write-Host "could not find the Problems only checkbox"
}

# ---- close ----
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

foreach ($f in @("pccare-window.png", "pccare-screen.png")) {
    if (-not (Test-Path (Join-Path $OutDir $f))) { throw "missing capture $f" }
}
Write-Host "screenshot step finished"
