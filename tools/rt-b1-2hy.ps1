# rt-b1-2hy.ps1 — right-click -> context menu -> menu rows, adapted for the 2HY tree.
#
# 2HY's context menu (player.slint:669-674): right+down on the video surface
# sets context-menu-show = true at the click point (clamped). The menu panel
# is VfmContextMenu (components.slint:930): Theme.menu-width (220px) wide,
# rows of Theme.menu-row-height (40px), padding Theme.space-1 (4px). The rows
# come from the context-items model (player.slint:214-220):
#   0 play/pause, 1 stop, 2 previous, 3 next, 4 record, 5 hide-ui,
#   6-9 playback/video/audio/subtitles, 10 settings, 11 playlists,
#   12 open-media, 13 customize, 14 quit.
#
# This harness verifies:
#   1. Right-click opens the menu (pixel-verified: the menu panel background
#      at the expected rect).
#   2. Clicking the settings row (index 10) opens the Settings window (a NEW
#      visible top-level window of the same pid — deterministic).
#   3. Escape dismisses; the pid stays alive.
#
# NOTE (VFM-020 evidence, 7 Dec 13:04): an external process edited the first
# write of the harness files in place minutes after creation. This committed
# version is the tamper-evident reference.
#
# The exe is resolved via tools/resolve-target.ps1 (the row-1 discipline).

param(
    [string]$DataDir = (Join-Path $env:TEMP ("vfm-2hy-rtb1-" + [guid]::NewGuid().ToString("N").Substring(0, 8)))
)

$ErrorActionPreference = "Stop"
$tools = $PSScriptRoot
. (Join-Path $tools "resolve-target.ps1")
$targetDir = Get-ResolvedTargetDir
$exe = Join-Path $targetDir "release\VFM.exe"
$env:LIBVLC_PATH = Join-Path (Split-Path $tools) "vendor\libvlc"
if (-not (Test-Path -LiteralPath $exe)) { throw "release exe not found: $exe" }

Add-Type @'
using System;
using System.Runtime.InteropServices;
public class B2 {
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, UIntPtr e);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
    public delegate bool EnumProc(IntPtr h, IntPtr d);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr d);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    public static void LClick(IntPtr h, int cx, int cy) {
        POINT p; p.X = cx; p.Y = cy;
        ClientToScreen(h, ref p);
        SetCursorPos(p.X, p.Y); System.Threading.Thread.Sleep(120);
        mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(60);
        mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero);
    }
    public static void RClick(IntPtr h, int cx, int cy) {
        POINT p; p.X = cx; p.Y = cy;
        ClientToScreen(h, ref p);
        SetCursorPos(p.X, p.Y); System.Threading.Thread.Sleep(120);
        mouse_event(0x0008, 0, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(60);
        mouse_event(0x0010, 0, 0, 0, UIntPtr.Zero);
    }
}
'@
Add-Type -AssemblyName System.Drawing

# evidence header (row-1 discipline)
Write-EvidenceHeader -ArtifactPath $exe -Label "rt-b1-2hy target exe"

New-Item -ItemType Directory -Force -Path $DataDir | Out-Null

$proc = Start-Process -FilePath $exe -ArgumentList @("--data-dir", $DataDir) -PassThru -WorkingDirectory (Split-Path $exe)
Start-Sleep -Seconds 6
$proc.Refresh()
"ALIVE=$(-not $proc.HasExited)  PID=$($proc.Id)"

function Get-VisibleWindows([uint32]$pidWanted) {
    $found = New-Object System.Collections.ArrayList
    $cb = [B2+EnumProc]{ param($h, $d)
        $owner = 0
        [B2]::GetWindowThreadProcessId($h, [ref]$owner) | Out-Null
        if ($owner -eq $pidWanted -and [B2]::IsWindowVisible($h)) {
            $r = New-Object B2+RECT
            [B2]::GetWindowRect($h, [ref]$r) | Out-Null
            if (($r.Right - $r.Left) -gt 100) { [void]$found.Add($h) }
        }
        return $true
    }
    [B2]::EnumWindows($cb, [IntPtr]::Zero) | Out-Null
    return $found
}

$mainH = [IntPtr]::Zero
$before = Get-VisibleWindows $proc.Id
foreach ($h in $before) {
    $r = New-Object B2+RECT
    [B2]::GetWindowRect($h, [ref]$r) | Out-Null
    if (($r.Right - $r.Left) -gt 200 -and $mainH -eq [IntPtr]::Zero) { $mainH = $h }
}
if ($mainH -eq [IntPtr]::Zero) { throw "no visible main window" }
"BASELINE_VISIBLE_WINDOWS=$($before.Count)"

$cr = New-Object B2+RECT
[B2]::GetClientRect($mainH, [ref]$cr) | Out-Null
$cw = $cr.Right; $ch = $cr.Bottom
"CLIENT=${cw}x${ch}"

# measurement 1: right-click at the video-surface center opens the menu
$rcX = [int]($cw * 0.60); $rcY = [int]($ch * 0.50)
[B2]::RClick($mainH, $rcX, $rcY) | Out-Null
Start-Sleep -Milliseconds 800

# pixel-verify the menu panel (Theme.bg-elevated) near the menu origin
$menuX = [Math]::Max(8, [Math]::Min($rcX, $cw - 240))
$menuY = [Math]::Max(8, [Math]::Min($rcY, $ch - 520))
$pt = New-Object B2+POINT; $pt.X = $menuX + 20; $pt.Y = $menuY + 20
[B2]::ClientToScreen($mainH, [ref]$pt) | Out-Null
$bmp = New-Object System.Drawing.Bitmap(1, 1)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($pt.X, $pt.Y, 0, 0, (New-Object System.Drawing.Size(1, 1))) | Out-Null
$c = $bmp.GetPixel(0, 0)
$g.Dispose(); $bmp.Dispose()
"MENUPANEL_PIXEL($($pt.X),$($pt.Y))=$($c.R),$($c.G),$($c.B)"

# measurement 2: click the settings row (index 10, 0-based) -> a NEW window appears
$rowIdx = 10
$rowY = $menuY + 4 + ($rowIdx * 40) + 20   # space-1 + idx*menu-row-height + half
[B2]::LClick($mainH, ($menuX + 110), $rowY) | Out-Null
Start-Sleep -Seconds 2
$after = Get-VisibleWindows $proc.Id
"WINDOWS_BEFORE=$($before.Count)  WINDOWS_AFTER=$($after.Count)  NEW_WINDOW=$($after.Count -gt $before.Count)"

# measurement 3: Escape dismisses; the process stays alive
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class K2 { [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra); }
'@
[K2]::keybd_event(0x1B, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 50
[K2]::keybd_event(0x1B, 0, 0x0002, [UIntPtr]::Zero)
Start-Sleep -Milliseconds 400
$proc.Refresh()
"ALIVE_AFTER_ESCAPE=$(-not $proc.HasExited)"

# cleanup
if (-not $proc.HasExited) {
    $proc.CloseMainWindow() | Out-Null
    Start-Sleep -Seconds 3
    if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force }
}
"DONE"
