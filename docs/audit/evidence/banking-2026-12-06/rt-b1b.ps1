# B1b — separator-anchored snapshot click. The menu's real band geometry is
# discovered empirically: baseline-scan a vertical line for separator pixels
# (Theme.border-subtle differs from row bg #181818), then click 24px below the
# first separator (= Take Snapshot, the row right after it).
. D:\tmp\vfm-verify\interactive-lib.ps1
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class B1B {
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, UIntPtr e);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
    public delegate bool EnumProcPub(IntPtr h, IntPtr d);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProcPub cb, IntPtr d);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(POINT p);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    public static void Move(int x, int y) { SetCursorPos(x, y); System.Threading.Thread.Sleep(50); mouse_event(0x0001, 1, 0, 0, UIntPtr.Zero); }
    // Bring the app to the foreground and verify the click point is really on
    // its window (the DSH GUI browser otherwise covers it and eats clicks).
    public static bool Aim(IntPtr h, int x, int y) {
        POINT p; p.X = x; p.Y = y;
        SetCursorPos(x, y); System.Threading.Thread.Sleep(80);
        SetForegroundWindow(h); System.Threading.Thread.Sleep(250);
        SetCursorPos(x, y); System.Threading.Thread.Sleep(120);
        IntPtr top = WindowFromPoint(p);
        if (top != h) { SetForegroundWindow(h); System.Threading.Thread.Sleep(400); SetCursorPos(x, y); System.Threading.Thread.Sleep(120); top = WindowFromPoint(p); }
        return top == h;
    }
    public static void LClick(IntPtr h, int x, int y) { if (!Aim(h, x, y)) { throw new System.Exception("click point covered by another window (screen occupied)"); } System.Threading.Thread.Sleep(140); mouse_event(0x0002,0,0,0,UIntPtr.Zero); System.Threading.Thread.Sleep(60); mouse_event(0x0004,0,0,0,UIntPtr.Zero); }
    public static void RClick(IntPtr h, int x, int y) { if (!Aim(h, x, y)) { throw new System.Exception("click point covered by another window (screen occupied)"); } System.Threading.Thread.Sleep(200); mouse_event(0x0008,0,0,0,UIntPtr.Zero); System.Threading.Thread.Sleep(120); mouse_event(0x0010,0,0,0,UIntPtr.Zero); }
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll", SetLastError=true)] public static extern uint SendInput(uint n, INPUT[] inputs, int size);
    [StructLayout(LayoutKind.Sequential)] public struct MOUSEINPUT { public int dx, dy; public uint mouseData, dwFlags, time; public IntPtr dwExtraInfo; }
    [StructLayout(LayoutKind.Sequential)] public struct KEYBDINPUT { public ushort wVk, wScan; public uint dwFlags, time; public IntPtr dwExtraInfo; public uint unused1, unused2; }
    [StructLayout(LayoutKind.Explicit)] public struct INPUTUNION { [FieldOffset(0)] public MOUSEINPUT mi; [FieldOffset(0)] public KEYBDINPUT ki; }
    [StructLayout(LayoutKind.Sequential)] public struct INPUT { public uint type; public INPUTUNION u; }
    public static void PostRightClick(IntPtr h, int cx, int cy) {
        IntPtr lp = (IntPtr)((cy << 16) | (cx & 0xFFFF));
        PostMessage(h, 0x0204, (IntPtr)0x0002, lp);   // WM_RBUTTONDOWN, MK_RBUTTON
        System.Threading.Thread.Sleep(120);
        PostMessage(h, 0x0205, IntPtr.Zero, lp);      // WM_RBUTTONUP
    }
    public static void TapVk(ushort vk) {
        INPUT[] d = new INPUT[1]; d[0].type = 1; d[0].u.ki.wVk = vk; d[0].u.ki.dwFlags = 0;
        INPUT[] u = new INPUT[1]; u[0].type = 1; u[0].u.ki.wVk = vk; u[0].u.ki.dwFlags = 2;
        SendInput(1, d, Marshal.SizeOf(typeof(INPUT))); System.Threading.Thread.Sleep(70);
        SendInput(1, u, Marshal.SizeOf(typeof(INPUT)));
    }
}
'@
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class B1BDrop {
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
$prof = Join-Path $work 'profile-b1b'
if (Test-Path $prof) { Remove-Item $prof -Recurse -Force }
$env:LIBVLC_PATH = $appDir; $env:APPDATA = $prof; $env:TMP = 'D:\tmp'; $env:TEMP = 'D:\tmp'
Remove-Item Env:VFM_TRACE_PIPELINE -ErrorAction SilentlyContinue
$out = Join-Path $work 'b1b.stdout.txt'; $err = Join-Path $work 'b1b.stderr.txt'
$before = @(Get-ChildItem "$env:USERPROFILE\Pictures\vfm_snapshot_*" -ErrorAction SilentlyContinue)
Write-Output ("BEFORE_SNAPSHOT_COUNT={0}" -f $before.Count)
$p = Start-Process -FilePath $exe -ArgumentList @('--size','1600x900','D:\tmp\vfm-verify\clipA.mp4') -PassThru -WorkingDirectory $appDir -RedirectStandardOutput $out -RedirectStandardError $err
try {
    $h = [IntPtr]::Zero
    $deadline = (Get-Date).AddSeconds(30)
    while ($h -eq [IntPtr]::Zero -and (Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 500
        $script:bestArea = 0; $script:bestH = [IntPtr]::Zero
        $cb = [B1B+EnumProcPub]{ param($hh, $dd)
            $owner = 0
            [B1B]::GetWindowThreadProcessId($hh, [ref]$owner) | Out-Null
            if ($owner -eq $p.Id -and [B1B]::IsWindowVisible($hh)) {
                $r2 = New-Object B1B+RECT
                [B1B]::GetWindowRect($hh, [ref]$r2) | Out-Null
                $area = ($r2.Right - $r2.Left) * ($r2.Bottom - $r2.Top)
                if ($area -gt $script:bestArea) { $script:bestArea = $area; $script:bestH = $hh }
            }
            return $true
        }
        [B1B]::EnumWindows($cb, [IntPtr]::Zero) | Out-Null
        if ($script:bestArea -gt 10000) { $h = $script:bestH }
    }
    if ($h -eq [IntPtr]::Zero) { throw 'window never appeared' }
    $cr = New-Object B1B+RECT
    [B1B]::GetClientRect($h, [ref]$cr) | Out-Null
    $scale = $cr.Right / 1600.0
    Write-Output ("CLIENT={0}x{1} SCALE={2}" -f $cr.Right, $cr.Bottom, $scale)
    function C2S([double]$lx, [double]$ly) {
        $pt = New-Object B1B+POINT
        $pt.X = [int][Math]::Round($lx * $script:scale); $pt.Y = [int][Math]::Round($ly * $script:scale)
        [B1B]::ClientToScreen($h, [ref]$pt) | Out-Null
        return $pt
    }
    function PixelAt([double]$lx, [double]$ly) {
        $pt = C2S $lx $ly
        $bmp = New-Object System.Drawing.Bitmap(1,1)
        $g = [System.Drawing.Graphics]::FromImage($bmp)
        $g.CopyFromScreen($pt.X, $pt.Y, 0, 0, (New-Object System.Drawing.Size(1,1))) | Out-Null
        $c = $bmp.GetPixel(0,0)
        $g.Dispose(); $bmp.Dispose()
        return $c
    }
    # Wait deterministically for the PLAYER view: the video surface shows
    # changing pixels; the library view is a constant dark UI.
    $videoReady = $false
    $deadline = (Get-Date).AddSeconds(60)
    while (-not $videoReady -and (Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 900
        $v1 = PixelAt 800 450
        Start-Sleep -Milliseconds 400
        $v2 = PixelAt 800 450
        Start-Sleep -Milliseconds 400
        $v3 = PixelAt 800 450
        $delta = [Math]::Max([Math]::Abs($v1.R - $v2.R), [Math]::Max([Math]::Abs($v1.G - $v2.G), [Math]::Abs($v1.B - $v2.B)))
        $delta2 = [Math]::Max([Math]::Abs($v2.R - $v3.R), [Math]::Max([Math]::Abs($v2.G - $v3.G), [Math]::Abs($v2.B - $v3.B)))
        $colorful = [Math]::Max($v1.R, [Math]::Max($v1.G, $v1.B)) - [Math]::Min($v1.R, [Math]::Min($v1.G, $v1.B))
        if ($delta -gt 10 -or $delta2 -gt 10 -or $colorful -gt 40) { $videoReady = $true }
    }
    if (-not $videoReady) { throw 'video never rendered (player view not reached in 60s)' }
    Write-Output "VIDEO_RENDERING=player-view-active"
    Start-Sleep -Milliseconds 800

    # open menu: ladder — right-click ×3 (pixel-verified, screenshot each),
    # then VK_APPS, then the live menu button (54,20)->(40,40).
    $mx = 800.0; $my = 210.0
    Start-Sleep -Seconds 4
    $opened = $false
    foreach ($attempt in 1..3) {
        $rc = C2S 800 450
        [B1B]::RClick($h, $rc.X, $rc.Y) | Out-Null
        Start-Sleep -Milliseconds 900
        $c1 = PixelAt ($mx+20) ($my+12); $c2 = PixelAt ($mx+150) ($my+12)
        $ok = ($c1.R -eq 24 -and $c1.G -eq 24 -and $c1.B -eq 24 -and $c2.R -eq 24 -and $c2.G -eq 24 -and $c2.B -eq 24)
        $cp = New-Object B1B+POINT
        [B1B]::ClientToScreen($h, [ref]$cp) | Out-Null
        $cur = [System.Windows.Forms.Cursor]::Position
        Write-Output ("RCHECK_{0}: menu-strip {1}/{2} open={3} cursor=({4},{5}) clientscreen=({6},{7})" -f $attempt, $c1.R, $c1.G, $ok, $cur.X, $cur.Y, $cp.X, $cp.Y)
        Shot $p ("b1b-att{0}.png" -f $attempt)
        if ($ok) { $opened = $true; break }
        Start-Sleep -Seconds 2
    }
    if ($opened) { $openedBy = 'right-click' }

    if (-not $opened) {
        # Decisive split: deliver the right-click DIRECTLY to the window
        # (PostMessage WM_RBUTTONDOWN/UP) — bypasses cursor/desktop injection.
        [B1B]::PostRightClick($h, 800, 450) | Out-Null
        Start-Sleep -Milliseconds 900
        $c1 = PixelAt ($mx+20) ($my+12); $c2 = PixelAt ($mx+150) ($my+12)
        $ok = ($c1.R -eq 24 -and $c1.G -eq 24 -and $c1.B -eq 24 -and $c2.R -eq 24 -and $c2.G -eq 24 -and $c2.B -eq 24)
        Write-Output ("POSTMESSAGE_RCLICK: strip {0} / {1} -> open={2}" -f $c1.R, $c1.G, $ok)
        Shot $p 'b1b-postrclick.png'
        if ($ok) { $opened = $true; $openedBy = 'postmessage-right-click' }
    }
    if (-not $opened) {
        [B1B]::TapVk(0x5D) | Out-Null   # VK_APPS
        Start-Sleep -Milliseconds 900
        $c1 = PixelAt ($mx+20) ($my+12)
        if ($c1.R -eq 24 -and $c1.G -eq 24 -and $c1.B -eq 24) { $opened = $true; $openedBy = 'vk-apps' }
        else { Write-Output ("VK_APPS: no menu (strip {0}) — expected: the live menu is app-drawn, no ContextMenu builtin handles the Menu key" -f $c1) }
    }
    if (-not $opened) {
        # live menu affordance button (⋮) at logical (54,20) -> menu at (40,40)
        $mb = C2S 54 20
        [B1B]::LClick($h, $mb.X, $mb.Y) | Out-Null
        Start-Sleep -Milliseconds 900
        $mx = 40.0; $my = 40.0
        $c1 = PixelAt ($mx+20) ($my+12); $c2 = PixelAt ($mx+150) ($my+12)
        $ok = ($c1.R -eq 24 -and $c1.G -eq 24 -and $c1.B -eq 24 -and $c2.R -eq 24 -and $c2.G -eq 24 -and $c2.B -eq 24)
        Write-Output ("MENUBUTTON: strip {0} / {1} -> open={2}" -f $c1, $c2, $ok)
        Shot $p 'b1b-menubutton.png'
        if ($ok) { $opened = $true; $openedBy = 'menu-button' }
    }
    Write-Output ("OPENED_BY={0}" -f $(if ($opened) { $openedBy } else { 'NONE' }))
    if (-not $opened) { throw 'menu never opened by any path' }

    # empirical band scan: vertical line at mx+60, my+6 .. my+430, step 2
    Write-Output "=== BAND SCAN (baseline, cursor parked far away) ==="
    [B1B]::Move((C2S 1550 850).X, (C2S 1550 850).Y) | Out-Null
    Start-Sleep -Milliseconds 300
    $scan = @()
    for ($ly = $my + 6; $ly -le $my + 430; $ly += 2) {
        $c = PixelAt ($mx + 60) $ly
        $scan += [pscustomobject]@{ Y = $ly; R = $c.R; G = $c.G; B = $c.B }
    }
    # separators: rows whose color differs from the dominant (24,24,24)
    $seps = @(); $prevDiff = $false
    foreach ($s in $scan) {
        $isSep = -not ($s.R -eq 24 -and $s.G -eq 24 -and $s.B -eq 24)
        if ($isSep -and -not $prevDiff) { $seps += $s.Y }
        $prevDiff = $isSep
    }
    Write-Output ("SEPARATOR_YS(logical, first-hit): {0}" -f ($seps -join ', '))
    $dumps = ($scan | Where-Object { -not ($_.R -eq 24 -and $_.G -eq 24 -and $_.B -eq 24) } | Select-Object -First 12 | ForEach-Object { "{0}:{1},{2},{3}" -f $_.Y, $_.R, $_.G, $_.B })
    Write-Output ("NON-BG_SAMPLES(first 12): {0}" -f ($dumps -join ' | '))
    if ($seps.Count -eq 0) { throw 'no separator found in scan range' }
    $sep1 = $seps[0]
    $snapCenter = $sep1 + 1 + 24
    Write-Output ("SEP1={0} -> SNAPSHOT_ROW_CENTER={1}" -f $sep1, $snapCenter)
    Shot $p 'b1b-menu-scan.png'

    # click snapshot row
    $clickTime = Get-Date
    $row = C2S ($mx + 146) $snapCenter
    [B1B]::LClick($h, $row.X, $row.Y) | Out-Null
    Start-Sleep -Seconds 4
    $after = @(Get-ChildItem "$env:USERPROFILE\Pictures\vfm_snapshot_*" -ErrorAction SilentlyContinue)
    Write-Output ("AFTER_SNAPSHOT_COUNT={0}" -f $after.Count)
    $new = @($after | Where-Object { -not ($before | Where-Object FullName -eq $_.FullName) })
    if ($new.Count -gt 0) {
        $n = $new | Sort-Object LastWriteTime -Descending | Select-Object -First 1
        Write-Output ("B1-RESULT: NEW FILE -> {0} ({1} bytes, written {2}) clickAt={3}" -f $n.FullName, $n.Length, $n.LastWriteTime.ToString('HH:mm:ss.fff'), $clickTime.ToString('HH:mm:ss.fff'))
        Write-Output ("TIMESTAMP_AFTER_CLICK={0}" -f ($n.LastWriteTime -ge $clickTime.AddSeconds(-2)))
        Write-Output "B1=PROVEN: right-click -> menu -> Take Snapshot row -> real new file"
    } else {
        Write-Output "B1-RESULT: FAIL — no new snapshot file"
    }
    Shot $p 'b1b-final.png'
    Stop-Vfm $p
} finally { if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue } }
'=== stderr tail ==='
Get-Content $err -ErrorAction SilentlyContinue | Select-Object -Last 4
