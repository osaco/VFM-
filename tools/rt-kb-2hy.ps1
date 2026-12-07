# rt-kb-2hy.ps1 — keyboard/scancode regression harness for the 2HY canonical tree.
# Adapted from MAINE rt-kb.ps1: same keybd_event-scancode technique, retargeted to
# the 2HY CLI/exe via tools/resolve-target.ps1. Tests the observable keyboard
# effects: the fullscreen round-trip (F) as the end-to-end scancode proof.
#
# NOTE (VFM-020 evidence, 7 Dec 13:04): the first write of this file was edited
# in place by an external process minutes after creation — the exe-resolution
# and evidence-header lines were stripped (both harness files touched at the
# same instant). This version restores them; the committed content is the
# tamper-evident reference.
#
# Measurements:
#   1. F (scancode 0x21) -> the window goes fullscreen (rect == the monitor bounds).
#   2. F again -> restored.
# Each step is rect-verified; the target exe gets an evidence header.

param(
    [string]$DataDir = (Join-Path $env:TEMP ("vfm-2hy-kb-" + [guid]::NewGuid().ToString("N").Substring(0, 8)))
)

$ErrorActionPreference = "Stop"
$tools = $PSScriptRoot
. (Join-Path $tools "resolve-target.ps1")
$targetDir = Get-ResolvedTargetDir
$exe = Join-Path $targetDir "release\VFM.exe"
$env:LIBVLC_PATH = Join-Path (Split-Path $tools) "vendor\libvlc"
if (-not (Test-Path -LiteralPath $exe)) { throw "release exe not found: $exe (build first: cargo build --release -p vfm-app)" }

Add-Type @'
using System;
using System.Runtime.InteropServices;
public class KB2 {
    [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    public delegate bool EnumProc(IntPtr h, IntPtr d);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr d);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    public static void TapScan(byte scan) {
        keybd_event(0, scan, 0x0008, UIntPtr.Zero);            // down, scancode flag
        System.Threading.Thread.Sleep(60);
        keybd_event(0, scan, 0x0008 | 0x0002, UIntPtr.Zero);   // up
    }
}
'@
Add-Type -AssemblyName System.Windows.Forms

# evidence header (row-1 discipline)
Write-EvidenceHeader -ArtifactPath $exe -Label "rt-kb-2hy target exe"

# launch with a data-dir profile (isolated state)
$proc = Start-Process -FilePath $exe -ArgumentList @("--data-dir", $DataDir) -PassThru -WorkingDirectory (Split-Path $exe)
Start-Sleep -Seconds 6
$proc.Refresh()
"ALIVE=$(-not $proc.HasExited)  PID=$($proc.Id)"

# find the main visible window of the pid
$script:mainH = [IntPtr]::Zero
$cb = [KB2+EnumProc]{ param($h, $d)
    $owner = 0
    [KB2]::GetWindowThreadProcessId($h, [ref]$owner) | Out-Null
    if ($owner -eq $proc.Id -and [KB2]::IsWindowVisible($h)) {
        $r = New-Object KB2+RECT
        [KB2]::GetWindowRect($h, [ref]$r) | Out-Null
        if (($r.Right - $r.Left) -gt 200) { $script:mainH = $h; return $false }
    }
    return $true
}
[KB2]::EnumWindows($cb, [IntPtr]::Zero) | Out-Null
if ($script:mainH -eq [IntPtr]::Zero) { throw "no visible main window" }
$wr = New-Object KB2+RECT
[KB2]::GetWindowRect($script:mainH, [ref]$wr) | Out-Null
$blW = $wr.Right - $wr.Left; $blH = $wr.Bottom - $wr.Top
"BASELINE_RECT: $($wr.Left),$($wr.Top) ${blW}x${blH}"

# measurement 1: F -> fullscreen (rect == the primary-screen bounds)
[KB2]::TapScan(0x21)   # F scancode
Start-Sleep -Seconds 2
$fr = New-Object KB2+RECT
[KB2]::GetWindowRect($script:mainH, [ref]$fr) | Out-Null
$vs = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$fsW = $fr.Right - $fr.Left; $fsH = $fr.Bottom - $fr.Top
"FULLSCREEN: ${fsW}x${fsH}  screen=$($vs.Width)x$($vs.Height)"
$fsOk = [Math]::Abs($fsW - $vs.Width) -le 8 -and [Math]::Abs($fsH - $vs.Height) -le 8
"FS_MATCH=$fsOk"

# measurement 2: F again -> restore
[KB2]::TapScan(0x21)
Start-Sleep -Seconds 2
$r2 = New-Object KB2+RECT
[KB2]::GetWindowRect($script:mainH, [ref]$r2) | Out-Null
$r2W = $r2.Right - $r2.Left; $r2H = $r2.Bottom - $r2.Top
"RESTORED: ${r2W}x${r2H}  (baseline ${blW}x${blH})"
$restoreOk = [Math]::Abs($r2W - $blW) -le 4 -and [Math]::Abs($r2H - $blH) -le 4
"RESTORE_MATCH=$restoreOk"

# cleanup
if (-not $proc.HasExited) {
    $proc.CloseMainWindow() | Out-Null
    Start-Sleep -Seconds 4
    if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force }
}
"VERDICT: fs=$fsOk restore=$restoreOk"
"DONE"
