# B1 — real-user right-click must open the context menu and Take Snapshot must
# produce a NEW file. Ladder: RClick center -> hover+RClick upper canvas ->
# VK_APPS -> live menu button (54,20)->(40,40). Every attempt pixel-verified.
. D:\tmp\vfm-verify\interactive-lib.ps1
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class B1 {
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, UIntPtr e);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
    [DllImport("user32.dll", SetLastError=true)] public static extern uint SendInput(uint n, INPUT[] inputs, int size);
    public delegate bool EnumProcPub(IntPtr h, IntPtr d);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProcPub cb, IntPtr d);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] public struct MOUSEINPUT { public int dx, dy; public uint mouseData, dwFlags, time; public IntPtr dwExtraInfo; }
    [StructLayout(LayoutKind.Sequential)] public struct KEYBDINPUT { public ushort wVk, wScan; public uint dwFlags, time; public IntPtr dwExtraInfo; public uint unused1, unused2; }
    [StructLayout(LayoutKind.Explicit)] public struct INPUTUNION { [FieldOffset(0)] public MOUSEINPUT mi; [FieldOffset(0)] public KEYBDINPUT ki; }
    [StructLayout(LayoutKind.Sequential)] public struct INPUT { public uint type; public INPUTUNION u; }
    public static void TapVk(ushort vk) {
        INPUT[] d = new INPUT[1]; d[0].type = 1; d[0].u.ki.wVk = vk; d[0].u.ki.dwFlags = 0;
        INPUT[] u = new INPUT[1]; u[0].type = 1; u[0].u.ki.wVk = vk; u[0].u.ki.dwFlags = 2;
        SendInput(1, d, Marshal.SizeOf(typeof(INPUT))); System.Threading.Thread.Sleep(70);
        SendInput(1, u, Marshal.SizeOf(typeof(INPUT)));
    }
    public static void Move(int x, int y) { SetCursorPos(x, y); System.Threading.Thread.Sleep(60); mouse_event(0x0001, 1, 0, 0, UIntPtr.Zero); mouse_event(0x0001, 0, 1, 0, UIntPtr.Zero); }
    public static void LClick(int x, int y) { Move(x, y); System.Threading.Thread.Sleep(140); mouse_event(0x0002,0,0,0,UIntPtr.Zero); System.Threading.Thread.Sleep(60); mouse_event(0x0004,0,0,0,UIntPtr.Zero); }
    public static void RClick(int x, int y) { Move(x, y); System.Threading.Thread.Sleep(200); mouse_event(0x0008,0,0,0,UIntPtr.Zero); System.Threading.Thread.Sleep(120); mouse_event(0x0010,0,0,0,UIntPtr.Zero); }
}
'@
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class B1Drop {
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
$py = 'C:\Users\M.S.I\.dsh\dsh-runtimes\dsh-primary-runtime\dependencies\python\python.exe'
Copy-Item 'D:\تجاربي\VLC MAINE\media\h264_1080p60.mp4' 'D:\tmp\vfm-verify\clipA.mp4' -Force
$prof = Join-Path $work 'profile-b1'
if (Test-Path $prof) { Remove-Item $prof -Recurse -Force }
$env:LIBVLC_PATH = $appDir; $env:APPDATA = $prof; $env:TMP = 'D:\tmp'; $env:TEMP = 'D:\tmp'
Remove-Item Env:VFM_TRACE_PIPELINE -ErrorAction SilentlyContinue
$out = Join-Path $work 'b1.stdout.txt'; $err = Join-Path $work 'b1.stderr.txt'
$before = @(Get-ChildItem "$env:USERPROFILE\Pictures\vfm_snapshot_*" -ErrorAction SilentlyContinue)
Write-Output ("BEFORE_SNAPSHOT_COUNT={0}" -f $before.Count)
$p = Start-Process -FilePath $exe -ArgumentList @('--size','1600x900','D:\tmp\vfm-verify\clipA.mp4') -PassThru -WorkingDirectory $appDir -RedirectStandardOutput $out -RedirectStandardError $err
$clickTime = $null
try {
    $h = [IntPtr]::Zero
    $deadline = (Get-Date).AddSeconds(30)
    while ($h -eq [IntPtr]::Zero -and (Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 500
        $script:bestArea = 0; $script:bestH = [IntPtr]::Zero
        $cb = [B1+EnumProcPub]{ param($hh, $dd)
            $owner = 0
            [B1]::GetWindowThreadProcessId($hh, [ref]$owner) | Out-Null
            if ($owner -eq $p.Id -and [B1]::IsWindowVisible($hh)) {
                $r2 = New-Object B1+RECT
                [B1]::GetWindowRect($hh, [ref]$r2) | Out-Null
                $area = ($r2.Right - $r2.Left) * ($r2.Bottom - $r2.Top)
                if ($area -gt $script:bestArea) { $script:bestArea = $area; $script:bestH = $hh }
            }
            return $true
        }
        [B1]::EnumWindows($cb, [IntPtr]::Zero) | Out-Null
        if ($script:bestArea -gt 10000) { $h = $script:bestH }
    }
    if ($h -eq [IntPtr]::Zero) { throw 'window never appeared' }
    Start-Sleep -Seconds 12   # media load + playing
    $cr = New-Object B1+RECT
    [B1]::GetClientRect($h, [ref]$cr) | Out-Null
    if ($cr.Right -lt 100) { throw 'client rect tiny' }
    $scale = $cr.Right / 1600.0
    Write-Output ("CLIENT={0}x{1} SCALE={2}" -f $cr.Right, $cr.Bottom, $scale)
    function C2S([double]$lx, [double]$ly) {
        $pt = New-Object B1+POINT
        $pt.X = [int][Math]::Round($lx * $script:scale); $pt.Y = [int][Math]::Round($ly * $script:scale)
        [B1]::ClientToScreen($h, [ref]$pt) | Out-Null
        return $pt
    }
    Shot $p 'b1-0-playing.png'

    function Test-MenuOpen([double]$mx, [double]$my, [string]$shot) {
        # menu rect (mx..mx+292, my..my+680): 5 probe points in the top strip
        Shot $p $shot
        $ps = New-Object 'System.Collections.Generic.List[string]'
        foreach ($off in @(20, 100, 180, 260, 285)) {
            $pt = C2S ($mx + $off) ($my + 12)
            $bmp = New-Object System.Drawing.Bitmap(1,1)
            $g = [System.Drawing.Graphics]::FromImage($bmp)
            $g.CopyFromScreen($pt.X, $pt.Y, 0, 0, (New-Object System.Drawing.Size(1,1))) | Out-Null
            $c = $bmp.GetPixel(0,0)
            $g.Dispose(); $bmp.Dispose()
            $ps.Add(("{0},{1},{2}" -f $c.R, $c.G, $c.B)) | Out-Null
        }
        $hits = ($ps | Where-Object { $_ -eq '24,24,24' } | Measure-Object).Count
        Write-Output ("MENU_STRIP[{0}] = {1} -> hits={2}/5" -f $shot, ($ps -join ' | '), $hits)
        return ($hits -ge 4)
    }

    $openedBy = $null; $menuX = 0.0; $menuY = 0.0

    # Attempt 1: right-click video surface center (800,450) -> menu clamps to (800,210)
    $rc = C2S 800 450
    [B1]::RClick($rc.X, $rc.Y) | Out-Null
    Start-Sleep -Milliseconds 900
    if (Test-MenuOpen 800 210 'b1-a1-rclick-center.png') { $openedBy='right-click'; $menuX=800; $menuY=210 }

    # Attempt 2: hover settled + right-click upper canvas (600,300) -> menu (600,210)
    if (-not $openedBy) {
        $rc2 = C2S 600 300
        [B1]::RClick($rc2.X, $rc2.Y) | Out-Null
        Start-Sleep -Milliseconds 900
        if (Test-MenuOpen 600 210 'b1-a2-rclick-upper.png') { $openedBy='right-click'; $menuX=600; $menuY=210 }
    }

    # Attempt 3: VK_APPS (menu key)
    if (-not $openedBy) {
        [B1]::TapVk(0x5D) | Out-Null
        Start-Sleep -Milliseconds 900
        if (Test-MenuOpen 800 210 'b1-a3-vkapps.png') { $openedBy='vk-apps'; $menuX=800; $menuY=210 }
        if (-not $openedBy) { Write-Output "VK_APPS: no custom menu (expected — the live menu is app-drawn, no ContextMenu builtin)" }
    }

    # Attempt 4: live menu button (⋮ at logical (54,20)) -> menu opens at (40,40)
    if (-not $openedBy) {
        $mb = C2S 54 20
        [B1]::LClick($mb.X, $mb.Y) | Out-Null
        Start-Sleep -Milliseconds 900
        if (Test-MenuOpen 40 40 'b1-a4-menubutton.png') { $openedBy='menu-button'; $menuX=40; $menuY=40 }
    }

    Write-Output ("OPENED_BY={0}" -f $(if ($openedBy) { $openedBy } else { 'NONE' }))

    if ($openedBy) {
        # Take Snapshot = row 6: center y = my+4+5*48+24 = my+268 ; x = mx+146
        $clickTime = Get-Date
        $row = C2S ($menuX + 146) ($menuY + 268)
        [B1]::LClick($row.X, $row.Y) | Out-Null
        Start-Sleep -Seconds 4
        $after = @(Get-ChildItem "$env:USERPROFILE\Pictures\vfm_snapshot_*" -ErrorAction SilentlyContinue)
        Write-Output ("AFTER_SNAPSHOT_COUNT={0}" -f $after.Count)
        $new = @($after | Where-Object { $before.Count -eq 0 -or -not ($before | Where-Object FullName -eq $_.FullName) })
        if ($new.Count -gt 0) {
            $n = $new | Sort-Object LastWriteTime -Descending | Select-Object -First 1
            Write-Output ("B1-RESULT: NEW FILE -> {0} ({1} bytes, written {2}) clickAt={3}" -f $n.FullName, $n.Length, $n.LastWriteTime.ToString('HH:mm:ss.fff'), $clickTime.ToString('HH:mm:ss.fff'))
            Write-Output ("TIMESTAMP_AFTER_CLICK={0}" -f ($n.LastWriteTime -ge $clickTime.AddSeconds(-2)))
        } else {
            Write-Output "B1-RESULT: FAIL — no new snapshot file from this gesture"
        }
        Shot $p 'b1-final.png'
    } else {
        Write-Output "B1-RESULT: MENU NEVER OPENED by any attempted path — feature reachability NOT proven"
        Shot $p 'b1-fail.png'
    }
    Stop-Vfm $p
} finally { if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue } }
'=== stderr tail (non-decode) ==='
Get-Content $err -ErrorAction SilentlyContinue | Where-Object { $_ -notmatch 'h264|avcodec|get_buffer|thread_get_buffer|no frame|swScale|auto scaler|vout display error' } | Select-Object -Last 5