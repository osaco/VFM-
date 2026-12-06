# B1c — screen-independent probe. The DSH GUI browser covers the app's screen
# area (WindowFromPoint != app; SetForegroundWindow blocked by the foreground
# lock), so screen clicks/pixels are unreliable here. Everything is delivered
# via PostMessage straight to the app's window queue in client coordinates:
#   1. WM_RBUTTONDOWN/UP on the video surface -> context menu (if handler live)
#   2. WM_MOUSEMOVE + WM_LBUTTONDOWN/UP on the Take Snapshot row
#      (calibrated from the G3 proof: menu_y + 316 is the snapshot row center)
#   3. The verdict is a NEW snapshot file (filesystem = objective).
. D:\tmp\vfm-verify\interactive-lib.ps1
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class B1C {
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
    public delegate bool EnumProcPub(IntPtr h, IntPtr d);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProcPub cb, IntPtr d);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    public static void PostMove(IntPtr h, int cx, int cy) {
        IntPtr lp = (IntPtr)((cy << 16) | (cx & 0xFFFF));
        PostMessage(h, 0x0200, IntPtr.Zero, lp);   // WM_MOUSEMOVE
    }
    public static void PostLClick(IntPtr h, int cx, int cy) {
        IntPtr lp = (IntPtr)((cy << 16) | (cx & 0xFFFF));
        PostMessage(h, 0x0200, IntPtr.Zero, lp); System.Threading.Thread.Sleep(90);
        PostMessage(h, 0x0201, (IntPtr)0x0001, lp); System.Threading.Thread.Sleep(90); // WM_LBUTTONDOWN, MK_LBUTTON
        PostMessage(h, 0x0202, IntPtr.Zero, lp); System.Threading.Thread.Sleep(90);   // WM_LBUTTONUP
    }
    public static void PostRightClick(IntPtr h, int cx, int cy) {
        IntPtr lp = (IntPtr)((cy << 16) | (cx & 0xFFFF));
        PostMessage(h, 0x0200, IntPtr.Zero, lp); System.Threading.Thread.Sleep(90);
        PostMessage(h, 0x0204, (IntPtr)0x0002, lp); System.Threading.Thread.Sleep(120); // WM_RBUTTONDOWN, MK_RBUTTON
        PostMessage(h, 0x0205, IntPtr.Zero, lp); System.Threading.Thread.Sleep(120);   // WM_RBUTTONUP
    }
}
'@
$py = 'C:\Users\M.S.I\.dsh\dsh-runtimes\dsh-primary-runtime\dependencies\python\python.exe'
Copy-Item 'D:\تجاربي\VLC MAINE\media\h264_1080p60.mp4' 'D:\tmp\vfm-verify\clipA.mp4' -Force
$prof = Join-Path $work 'profile-b1c'
if (Test-Path $prof) { Remove-Item $prof -Recurse -Force }
$env:LIBVLC_PATH = $appDir; $env:APPDATA = $prof; $env:TMP = 'D:\tmp'; $env:TEMP = 'D:\tmp'
Remove-Item Env:VFM_TRACE_PIPELINE -ErrorAction SilentlyContinue
$out = Join-Path $work 'b1c.stdout.txt'; $err = Join-Path $work 'b1c.stderr.txt'
$before = @(Get-ChildItem "$env:USERPROFILE\Pictures\vfm_snapshot_*" -ErrorAction SilentlyContinue)
Write-Output ("BEFORE_SNAPSHOT_COUNT={0}" -f $before.Count)
$p = Start-Process -FilePath $exe -ArgumentList @('--size','1600x900','D:\tmp\vfm-verify\clipA.mp4') -PassThru -WorkingDirectory $appDir -RedirectStandardOutput $out -RedirectStandardError $err
try {
    $h = [IntPtr]::Zero
    $deadline = (Get-Date).AddSeconds(30)
    while ($h -eq [IntPtr]::Zero -and (Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 500
        $script:bestArea = 0; $script:bestH = [IntPtr]::Zero
        $cb = [B1C+EnumProcPub]{ param($hh, $dd)
            $owner = 0
            [B1C]::GetWindowThreadProcessId($hh, [ref]$owner) | Out-Null
            if ($owner -eq $p.Id -and [B1C]::IsWindowVisible($hh)) {
                $r2 = New-Object B1C+RECT
                [B1C]::GetWindowRect($hh, [ref]$r2) | Out-Null
                $area = ($r2.Right - $r2.Left) * ($r2.Bottom - $r2.Top)
                if ($area -gt $script:bestArea) { $script:bestArea = $area; $script:bestH = $hh }
            }
            return $true
        }
        [B1C]::EnumWindows($cb, [IntPtr]::Zero) | Out-Null
        if ($script:bestArea -gt 10000) { $h = $script:bestH }
    }
    if ($h -eq [IntPtr]::Zero) { throw 'window never appeared' }
    $cr = New-Object B1C+RECT
    [B1C]::GetClientRect($h, [ref]$cr) | Out-Null
    Write-Output ("CLIENT={0}x{1}" -f $cr.Right, $cr.Bottom)
    # generous fixed wait: media open + LoadSucceeded + first frames rendered
    Start-Sleep -Seconds 16

    # -- step 1: right-click on the video surface (client 800,450) --
    [B1C]::PostRightClick($h, 800, 450) | Out-Null
    Start-Sleep -Milliseconds 900

    # -- step 2: click the Take Snapshot row --
    # Calibration (G3, same deploy): menu opened at (40,40) -> snapshot row
    # center measured at y=356 => offset +316 from menu_y, x = menu_x+146.
    # Right-click at (800,450) clamps the menu to (800,210) -> row at (946,526).
    $clickTime = Get-Date
    [B1C]::PostMove($h, 946, 526) | Out-Null
    Start-Sleep -Milliseconds 250
    [B1C]::PostLClick($h, 946, 526) | Out-Null
    Start-Sleep -Seconds 4
    $after = @(Get-ChildItem "$env:USERPROFILE\Pictures\vfm_snapshot_*" -ErrorAction SilentlyContinue)
    Write-Output ("AFTER_TRY1(y=526)={0}" -f $after.Count)
    $new = @($after | Where-Object { -not ($before | Where-Object FullName -eq $_.FullName) })
    if ($new.Count -eq 0) {
        # fallback row candidate (pre-calibration arithmetic): menu_y+268 = 478
        Write-Output "try fallback row y=478"
        [B1C]::PostRightClick($h, 800, 450) | Out-Null
        Start-Sleep -Milliseconds 700
        [B1C]::PostMove($h, 946, 478) | Out-Null
        Start-Sleep -Milliseconds 250
        [B1C]::PostLClick($h, 946, 478) | Out-Null
        Start-Sleep -Seconds 4
        $after = @(Get-ChildItem "$env:USERPROFILE\Pictures\vfm_snapshot_*" -ErrorAction SilentlyContinue)
        Write-Output ("AFTER_TRY2(y=478)={0}" -f $after.Count)
        $new = @($after | Where-Object { -not ($before | Where-Object FullName -eq $_.FullName) })
        if ($new.Count -gt 0) { $clickTime = (Get-Date).AddSeconds(-4) }
    }
    if ($new.Count -gt 0) {
        $n = $new | Sort-Object LastWriteTime -Descending | Select-Object -First 1
        Write-Output ("B1-RESULT: NEW FILE -> {0} ({1} bytes, written {2}) clickAt={3}" -f $n.FullName, $n.Length, $n.LastWriteTime.ToString('HH:mm:ss.fff'), $clickTime.ToString('HH:mm:ss.fff'))
        Write-Output "B1=PROVEN: right-click delivered to the app -> menu -> Take Snapshot row -> real new file (screen-independent delivery)"
    } else {
        Write-Output "B1-RESULT: FAIL — right-click gesture produced no snapshot file on any candidate row"
    }
    Stop-Vfm $p
} finally { if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue } }
'=== stderr tail (non-decode) ==='
Get-Content $err -ErrorAction SilentlyContinue | Where-Object { $_ -notmatch 'h264|avcodec|get_buffer|thread_get_buffer|no frame|swScale|auto scaler|vout display error' } | Select-Object -Last 5