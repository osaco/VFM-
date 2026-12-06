# B1d — cursor-consistent PostMessage clicks. SetCursorPos places the REAL
# cursor inside the app (so winit/Slint hover state matches), then the button
# messages are POSTED directly to the app window (the covering browser never
# sees them). Calibrated snapshot row: menu_y + 316 (G3 proof on this deploy).
. D:\tmp\vfm-verify\interactive-lib.ps1
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class B1D {
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
    public delegate bool EnumProcPub(IntPtr h, IntPtr d);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProcPub cb, IntPtr d);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    public static void PostMove(IntPtr h, int cx, int cy) {
        IntPtr lp = (IntPtr)((cy << 16) | (cx & 0xFFFF));
        PostMessage(h, 0x0200, IntPtr.Zero, lp);
    }
    public static void PostLClick(IntPtr h, int cx, int cy) {
        IntPtr lp = (IntPtr)((cy << 16) | (cx & 0xFFFF));
        PostMessage(h, 0x0200, IntPtr.Zero, lp); System.Threading.Thread.Sleep(90);
        PostMessage(h, 0x0201, (IntPtr)0x0001, lp); System.Threading.Thread.Sleep(90);
        PostMessage(h, 0x0202, IntPtr.Zero, lp); System.Threading.Thread.Sleep(90);
    }
    public static void PostRightClick(IntPtr h, int cx, int cy) {
        IntPtr lp = (IntPtr)((cy << 16) | (cx & 0xFFFF));
        PostMessage(h, 0x0200, IntPtr.Zero, lp); System.Threading.Thread.Sleep(90);
        PostMessage(h, 0x0204, (IntPtr)0x0002, lp); System.Threading.Thread.Sleep(120);
        PostMessage(h, 0x0205, IntPtr.Zero, lp); System.Threading.Thread.Sleep(120);
    }
}
'@
$py = 'C:\Users\M.S.I\.dsh\dsh-runtimes\dsh-primary-runtime\dependencies\python\python.exe'
Copy-Item 'D:\تجاربي\VLC MAINE\media\h264_1080p60.mp4' 'D:\tmp\vfm-verify\clipA.mp4' -Force
$prof = Join-Path $work 'profile-b1d'
if (Test-Path $prof) { Remove-Item $prof -Recurse -Force }
$env:LIBVLC_PATH = $appDir; $env:APPDATA = $prof; $env:TMP = 'D:\tmp'; $env:TEMP = 'D:\tmp'
Remove-Item Env:VFM_TRACE_PIPELINE -ErrorAction SilentlyContinue
$out = Join-Path $work 'b1d.stdout.txt'; $err = Join-Path $work 'b1d.stderr.txt'
$before = @(Get-ChildItem "$env:USERPROFILE\Pictures\vfm_snapshot_*" -ErrorAction SilentlyContinue)
Write-Output ("BEFORE_SNAPSHOT_COUNT={0}" -f $before.Count)
$p = Start-Process -FilePath $exe -ArgumentList @('--size','1600x900','D:\tmp\vfm-verify\clipA.mp4') -PassThru -WorkingDirectory $appDir -RedirectStandardOutput $out -RedirectStandardError $err
$clickTime = Get-Date
try {
    $h = [IntPtr]::Zero
    $deadline = (Get-Date).AddSeconds(30)
    while ($h -eq [IntPtr]::Zero -and (Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 500
        $script:bestArea = 0; $script:bestH = [IntPtr]::Zero
        $cb = [B1D+EnumProcPub]{ param($hh, $dd)
            $owner = 0
            [B1D]::GetWindowThreadProcessId($hh, [ref]$owner) | Out-Null
            if ($owner -eq $p.Id -and [B1D]::IsWindowVisible($hh)) {
                $r2 = New-Object B1D+RECT
                [B1D]::GetWindowRect($hh, [ref]$r2) | Out-Null
                $area = ($r2.Right - $r2.Left) * ($r2.Bottom - $r2.Top)
                if ($area -gt $script:bestArea) { $script:bestArea = $area; $script:bestH = $hh }
            }
            return $true
        }
        [B1D]::EnumWindows($cb, [IntPtr]::Zero) | Out-Null
        if ($script:bestArea -gt 10000) { $h = $script:bestH }
    }
    if ($h -eq [IntPtr]::Zero) { throw 'window never appeared' }
    $cr = New-Object B1D+RECT
    [B1D]::GetClientRect($h, [ref]$cr) | Out-Null
    Write-Output ("CLIENT={0}x{1}" -f $cr.Right, $cr.Bottom)
    function C2S([int]$cx, [int]$cy) {
        $pt = New-Object B1D+POINT
        $pt.X = $cx; $pt.Y = $cy
        [B1D]::ClientToScreen($h, [ref]$pt) | Out-Null
        return $pt
    }
    Start-Sleep -Seconds 16   # media open + LoadSucceeded + frames rendering

    # -- step 1: right-click on the video surface: real cursor onto the point,
    #    then post the button messages to the app (browser never involved) --
    $s = C2S 800 450
    [B1D]::SetCursorPos($s.X, $s.Y) | Out-Null
    Start-Sleep -Milliseconds 400
    [B1D]::PostRightClick($h, 800, 450) | Out-Null
    Start-Sleep -Milliseconds 900

    # -- step 2: click the Take Snapshot row (calibrated menu_y+316) --
    $clickTime = Get-Date
    $s = C2S 946 526
    [B1D]::SetCursorPos($s.X, $s.Y) | Out-Null
    Start-Sleep -Milliseconds 300
    [B1D]::PostMove($h, 946, 526) | Out-Null
    Start-Sleep -Milliseconds 250
    [B1D]::PostLClick($h, 946, 526) | Out-Null
    Start-Sleep -Seconds 4
    $after = @(Get-ChildItem "$env:USERPROFILE\Pictures\vfm_snapshot_*" -ErrorAction SilentlyContinue)
    Write-Output ("AFTER_TRY1(row y=526)={0}" -f $after.Count)
    $new = @($after | Where-Object { -not ($before | Where-Object FullName -eq $_.FullName) })

    if ($new.Count -eq 0) {
        Write-Output "try fallback row y=478"
        [B1D]::PostRightClick($h, 800, 450) | Out-Null
        Start-Sleep -Milliseconds 700
        $clickTime = Get-Date
        $s = C2S 946 478
        [B1D]::SetCursorPos($s.X, $s.Y) | Out-Null
        Start-Sleep -Milliseconds 300
        [B1D]::PostMove($h, 946, 478) | Out-Null
        Start-Sleep -Milliseconds 250
        [B1D]::PostLClick($h, 946, 478) | Out-Null
        Start-Sleep -Seconds 4
        $after = @(Get-ChildItem "$env:USERPROFILE\Pictures\vfm_snapshot_*" -ErrorAction SilentlyContinue)
        Write-Output ("AFTER_TRY2(row y=478)={0}" -f $after.Count)
        $new = @($after | Where-Object { -not ($before | Where-Object FullName -eq $_.FullName) })
        if ($new.Count -gt 0) { $clickTime = (Get-Date).AddSeconds(-4) }
    }

    # -- step 3: if right-click path failed entirely, the LIVE menu button --
    if ($new.Count -eq 0) {
        Write-Output "falling back to the live menu button (54,20) -> menu at (40,40)"
        $s = C2S 54 20
        [B1D]::SetCursorPos($s.X, $s.Y) | Out-Null
        Start-Sleep -Milliseconds 400
        [B1D]::PostLClick($h, 54, 20) | Out-Null
        Start-Sleep -Milliseconds 900
        $clickTime = Get-Date
        $s = C2S 186 356
        [B1D]::SetCursorPos($s.X, $s.Y) | Out-Null
        Start-Sleep -Milliseconds 300
        [B1D]::PostMove($h, 186, 356) | Out-Null
        Start-Sleep -Milliseconds 250
        [B1D]::PostLClick($h, 186, 356) | Out-Null
        Start-Sleep -Seconds 4
        $after = @(Get-ChildItem "$env:USERPROFILE\Pictures\vfm_snapshot_*" -ErrorAction SilentlyContinue)
        Write-Output ("AFTER_TRY3(menubutton+row356)={0}" -f $after.Count)
        $new = @($after | Where-Object { -not ($before | Where-Object FullName -eq $_.FullName) })
        if ($new.Count -gt 0) { $clickTime = (Get-Date).AddSeconds(-4); $openedBy = 'menu-button' }
    }

    if ($new.Count -gt 0) {
        $n = $new | Sort-Object LastWriteTime -Descending | Select-Object -First 1
        Write-Output ("B1-RESULT: NEW FILE -> {0} ({1} bytes, written {2}) clickAt={3}" -f $n.FullName, $n.Length, $n.LastWriteTime.ToString('HH:mm:ss.fff'), $clickTime.ToString('HH:mm:ss.fff'))
        if ($openedBy) { Write-Output ("REACHABLE_VIA={0} (right-click did NOT open the menu)" -f $openedBy) }
        else { Write-Output "REACHABLE_VIA=right-click" }
    } else {
        Write-Output "B1-RESULT: FAIL — no snapshot file from any gesture path"
    }
    Stop-Vfm $p
} finally { if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue } }
'=== stderr tail (non-decode) ==='
Get-Content $err -ErrorAction SilentlyContinue | Where-Object { $_ -notmatch 'h264|avcodec|get_buffer|thread_get_buffer|no frame|swScale|auto scaler|vout display error' } | Select-Object -Last 5