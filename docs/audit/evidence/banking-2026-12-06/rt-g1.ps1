# G1 final: (A) text-field guard, (B) video-surface Shift+S -> real snapshot file.
. D:\tmp\vfm-verify\interactive-lib.ps1
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class VfmClick3 {
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, UIntPtr e);
    public static void Click(int x, int y) { SetCursorPos(x, y); System.Threading.Thread.Sleep(120); mouse_event(0x0002,0,0,0,UIntPtr.Zero); mouse_event(0x0004,0,0,0,UIntPtr.Zero); }
}
'@
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class VfmDrop {
    [DllImport("kernel32.dll")] public static extern IntPtr GlobalAlloc(uint flags, UIntPtr bytes);
    [DllImport("kernel32.dll")] public static extern IntPtr GlobalLock(IntPtr h);
    [DllImport("kernel32.dll")] public static extern bool GlobalUnlock(IntPtr h);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
    public static bool Drop(IntPtr hwnd, string[] files) {
        int header = 20; int bytes = header;
        foreach (string f in files) { bytes = bytes + (f.Length + 1) * 2 + 2; }
        IntPtr h = GlobalAlloc(0x0042, (UIntPtr)(uint)bytes);
        if (h == IntPtr.Zero) { return false; }
        IntPtr ptr = GlobalLock(h);
        if (ptr == IntPtr.Zero) { return false; }
        try {
            System.Runtime.InteropServices.Marshal.WriteInt32(ptr, 0, header);
            System.Runtime.InteropServices.Marshal.WriteInt32(ptr, 16, 1);
            long off = header;
            foreach (string f in files) {
                byte[] utf = System.Text.Encoding.Unicode.GetBytes(f + "\0");
                System.Runtime.InteropServices.Marshal.Copy(utf, 0, (IntPtr)((long)ptr + off), utf.Length);
                off = off + utf.Length;
            }
            System.Runtime.InteropServices.Marshal.WriteInt16(ptr, (int)off, (short)0);
        } finally { GlobalUnlock(h); }
        return PostMessage(hwnd, 0x0233, h, IntPtr.Zero);
    }
}
'@
Copy-Item 'D:\تجاربي\VLC MAINE\media\h264_1080p60.mp4' 'D:\tmp\vfm-verify\clipA.mp4' -Force
$prof = Join-Path $work 'profile-g1'
if (Test-Path $prof) { Remove-Item $prof -Recurse -Force }
$env:LIBVLC_PATH = $appDir; $env:APPDATA = $prof; $env:TMP = 'D:\tmp'; $env:TEMP = 'D:\tmp'
Remove-Item Env:VFM_TRACE_PIPELINE -ErrorAction SilentlyContinue
$out = Join-Path $work 'g1.stdout.txt'; $err = Join-Path $work 'g1.stderr.txt'
# No media: stays on library view (search field reachable at a known spot).
$p = Start-Process -FilePath $exe -ArgumentList @('--size', '1600x900') -PassThru -WorkingDirectory $appDir -RedirectStandardOutput $out -RedirectStandardError $err
try {
    $h = [IntPtr]::Zero
    $deadline = (Get-Date).AddSeconds(30)
    while ($h -eq [IntPtr]::Zero -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 500; $h = Get-Hwnd $p }
    if ($h -eq [IntPtr]::Zero) { throw 'window never appeared' }
    Write-Output "window found at $((Get-Date).ToString('HH:mm:ss'))"
    Send-Keys $p '{ESC}' | Out-Null; Start-Sleep -Milliseconds 600
    $r = New-Object VfmWin+RECT
    [VfmWin]::GetWindowRect($h, [ref]$r) | Out-Null
    # Library search box (non-compact): container x = W-390, w=325, y=15, h=40.
    $sx = $r.Left + (($r.Right - $r.Left) - 390) + 160
    $sy = $r.Top + 15 + 20
    [VfmClick3]::Click($sx, $sy) | Out-Null
    Start-Sleep -Milliseconds 600
    Send-Keys $p 'f' | Out-Null;   Start-Sleep -Milliseconds 500     # 'f' -> Fullscreen binding
    Send-Keys $p ' ' | Out-Null;   Start-Sleep -Milliseconds 500     # Space -> PlayPause
    Send-Keys $p '+s' | Out-Null;  Start-Sleep -Milliseconds 900     # Shift+S -> Snapshot
    Shot $p 'g1-a-search-typed.png'
    $r2 = New-Object VfmWin+RECT
    [VfmWin]::GetWindowRect($h, [ref]$r2) | Out-Null
    $snaps = Get-ChildItem "$env:USERPROFILE\Pictures\vfm_snapshot_*.png" -ErrorAction SilentlyContinue
    Write-Output ("G1-A: rectSame={0} snapCount={1} (expect true / 0)" -f (($r2.Right-$r2.Left) -eq ($r.Right-$r.Left)), $snaps.Count)

    # ---- B: drop media (player view opens, playing), click surface, Shift+S ----
    [VfmDrop]::Drop($h, @('D:\tmp\vfm-verify\clipA.mp4')) | Out-Null
    Start-Sleep -Seconds 7
    [VfmClick3]::Click([int](($r.Left+$r.Right)/2), [int](($r.Top+$r.Bottom)/2)) | Out-Null
    Start-Sleep -Milliseconds 500
    Send-Keys $p '+s' | Out-Null
    Start-Sleep -Seconds 4
    $snaps2 = Get-ChildItem "$env:USERPROFILE\Pictures\vfm_snapshot_*.png" -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending
    if ($snaps2) {
        $n = $snaps2 | Select-Object -First 1
        Write-Output ("G1-B: SNAPSHOT CREATED -> {0} ({1} bytes, {2})" -f $n.FullName, $n.Length, $n.LastWriteTime)
    } else {
        Write-Output "G1-B: FAIL — no vfm_snapshot_*.png in Pictures"
    }
    Shot $p 'g1-b-after-surface.png'
    Stop-Vfm $p
} finally { if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue } }
'=== stderr tail ==='
Get-Content $err -Tail 4 -ErrorAction SilentlyContinue
