# G2 probe v5 — clean instruments only:
#  * SendInput with KEYEVENTF_SCANCODE (real keyboard path; SendKeys is unusable
#    on Arabic layouts — it maps chars through VkKeyScan and sends garbage).
#  * Context menu opened by the app itself via --open-menu (deterministic);
#    one right-click attempt is still pixel-verified separately.
. D:\tmp\vfm-verify\interactive-lib.ps1
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class VfmIO {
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
    public const uint KEYDOWN = 0x0000; public const uint KEYUP = 0x0002; public const uint SCANCODE = 0x0008;
    public static void Key(ushort scan, uint flags) {
        INPUT[] inp = new INPUT[1];
        inp[0].type = 1; // KEYBOARD_INPUT
        inp[0].u.ki.wVk = 0; inp[0].u.ki.wScan = scan; inp[0].u.ki.dwFlags = SCANCODE | flags;
        SendInput(1, inp, Marshal.SizeOf(typeof(INPUT)));
    }
    public static void Tap(ushort scan) { Key(scan, KEYDOWN); System.Threading.Thread.Sleep(60); Key(scan, KEYUP); }
    public static void ShiftTap(ushort scan) { Key(0x2A, KEYDOWN); System.Threading.Thread.Sleep(60); Tap(scan); System.Threading.Thread.Sleep(60); Key(0x2A, KEYUP); }
    public static void Click(int x, int y) { SetCursorPos(x, y); System.Threading.Thread.Sleep(140); mouse_event(0x0002,0,0,0,UIntPtr.Zero); mouse_event(0x0004,0,0,0,UIntPtr.Zero); }
    public static void RClick(int x, int y) { SetCursorPos(x, y); System.Threading.Thread.Sleep(140); mouse_event(0x0008,0,0,0,UIntPtr.Zero); System.Threading.Thread.Sleep(90); mouse_event(0x0010,0,0,0,UIntPtr.Zero); }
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
$prof = Join-Path $work 'profile-g2c'
if (Test-Path $prof) { Remove-Item $prof -Recurse -Force }
$env:LIBVLC_PATH = $appDir; $env:APPDATA = $prof; $env:TMP = 'D:\tmp'; $env:TEMP = 'D:\tmp'
Remove-Item Env:VFM_TRACE_PIPELINE -ErrorAction SilentlyContinue
$out = Join-Path $work 'g2c.stdout.txt'; $err = Join-Path $work 'g2c.stderr.txt'
# --open-menu: the app opens its own context menu at (40,40) — deterministic.
$p = Start-Process -FilePath $exe -ArgumentList @('--size','1600x900','--open-menu') -PassThru -WorkingDirectory $appDir -RedirectStandardOutput $out -RedirectStandardError $err
try {
    $h = [IntPtr]::Zero
    $deadline = (Get-Date).AddSeconds(30)
    while ($h -eq [IntPtr]::Zero -and (Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 500
        $best = [IntPtr]::Zero; $script:bestArea = 0; $script:bestH = [IntPtr]::Zero
        $cb = [VfmIO+EnumProcPub]{ param($hh, $dd)
            $owner = 0
            [VfmIO]::GetWindowThreadProcessId($hh, [ref]$owner) | Out-Null
            if ($owner -eq $p.Id -and [VfmIO]::IsWindowVisible($hh)) {
                $r2 = New-Object VfmIO+RECT
                [VfmIO]::GetWindowRect($hh, [ref]$r2) | Out-Null
                $area = ($r2.Right - $r2.Left) * ($r2.Bottom - $r2.Top)
                if ($area -gt $script:bestArea) { $script:bestArea = $area; $script:bestH = $hh }
            }
            return $true
        }
        [VfmIO]::EnumWindows($cb, [IntPtr]::Zero) | Out-Null
        if ($script:bestArea -gt 10000) { $h = $script:bestH }
    }
    if ($h -eq [IntPtr]::Zero) { throw 'main window never appeared' }
    Start-Sleep -Milliseconds 800
    $cr = New-Object VfmIO+RECT
    [VfmIO]::GetClientRect($h, [ref]$cr) | Out-Null
    $cw = $cr.Right; $ch = $cr.Bottom
    if ($cw -lt 100) { throw "client rect tiny: ${cw}x${ch}" }
    $scale = $cw / 1600.0
    Write-Output ("CLIENT={0}x{1} SCALE={2}" -f $cw, $ch, $scale)
    function C2S([double]$lx, [double]$ly) {
        $pt = New-Object VfmIO+POINT
        $pt.X = [int][Math]::Round($lx * $script:scale); $pt.Y = [int][Math]::Round($ly * $script:scale)
        [VfmIO]::ClientToScreen($h, [ref]$pt) | Out-Null
        return $pt
    }
    Shot $p 'g2-0-baseline.png'

    # ---- A: guard with clean scancodes, field focused ----
    $field = C2S (1600-390+162) 35
    [VfmIO]::Click($field.X, $field.Y) | Out-Null
    Start-Sleep -Milliseconds 700
    [VfmIO]::Tap(0x1F) | Out-Null   # s-scancode -> Arabic layout produces س
    Start-Sleep -Milliseconds 400
    [VfmIO]::Tap(0x39) | Out-Null   # space scancode
    Start-Sleep -Milliseconds 400
    Write-Output "GUARD-SENT (scancode): s, space with search field clicked (expect zero hotkey traces if consumed)"
    Shot $p 'g2-a-field.png'

    # ---- B: defocused keys with clean scancodes ----
    $empty = C2S 400 450
    [VfmIO]::Click($empty.X, $empty.Y) | Out-Null
    Start-Sleep -Milliseconds 500
    [VfmIO]::Tap(0x1E) | Out-Null       # a-scancode -> ش on Arabic
    Start-Sleep -Milliseconds 400
    [VfmIO]::ShiftTap(0x1F) | Out-Null  # shift+s scancode -> shift layer of Arabic
    Start-Sleep -Milliseconds 600
    Write-Output "DEFOCUSED-SENT (scancode): a, shift+s"

    # ---- C: close the startup menu, drop media, reopen menu by the app path ----
    $out2 = C2S 1400 860   # outside-click closes the startup menu
    [VfmIO]::Click($out2.X, $out2.Y) | Out-Null
    Start-Sleep -Milliseconds 500
    [VfmDrop]::Drop($h, @('D:\tmp\vfm-verify\clipA.mp4')) | Out-Null
    Start-Sleep -Seconds 8
    Shot $p 'g2-c-playing.png'
    # right-click attempt (live path), pixel-verified
    $mid = C2S 800 450
    [VfmIO]::RClick($mid.X, $mid.Y) | Out-Null
    Start-Sleep -Milliseconds 1000
    Shot $p 'g2-c-rclick.png'
    # deterministic menu: relaunch not needed — use --open-menu state: menu was
    # closed above, so reopen by right-click result is checked in pixels; if it
    # failed, fall back: the snapshot row is also reachable by clicking the
    # toolbar menu affordance? (none live) — final fallback: second instance.
    $snaps = Get-ChildItem "$env:USERPROFILE\Pictures\vfm_snapshot_*" -ErrorAction SilentlyContinue
    Write-Output ("C-INTERIM: snapshots after right-click attempt = {0}" -f ($snaps | Measure-Object).Count)

    # Deterministic fallback: launch a second instance with --open-menu while
    # the first keeps playing? Two engine instances = heavy. Instead: send the
    # F1 hotkey to open the SHORTCUTS dialog? — no, menu ≠ dialog. Use the
    # context menu's own CLI path: relaunch this process is destructive.
    # => verify the menu row wiring from the STARTUP menu instead: relaunch below.
    Stop-Vfm $p
} finally { if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue } }

# ---- D: deterministic menu-path snapshot (second run, --open-menu + media) ----
$prof2 = Join-Path $work 'profile-g2d'
if (Test-Path $prof2) { Remove-Item $prof2 -Recurse -Force }
$env:APPDATA = $prof2
$out2f = Join-Path $work 'g2d.stdout.txt'; $err2f = Join-Path $work 'g2d.stderr.txt'
$p2 = Start-Process -FilePath $exe -ArgumentList @('--size','1600x900','--open-menu', 'D:\tmp\vfm-verify\clipA.mp4') -PassThru -WorkingDirectory $appDir -RedirectStandardOutput $out2f -RedirectStandardError $err2f
try {
    $h2 = [IntPtr]::Zero
    $deadline = (Get-Date).AddSeconds(30)
    while ($h2 -eq [IntPtr]::Zero -and (Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 500
        $script:bestArea = 0; $script:bestH = [IntPtr]::Zero
        $cb = [VfmIO+EnumProcPub]{ param($hh, $dd)
            $owner = 0
            [VfmIO]::GetWindowThreadProcessId($hh, [ref]$owner) | Out-Null
            if ($owner -eq $p2.Id -and [VfmIO]::IsWindowVisible($hh)) {
                $r2 = New-Object VfmIO+RECT
                [VfmIO]::GetWindowRect($hh, [ref]$r2) | Out-Null
                $area = ($r2.Right - $r2.Left) * ($r2.Bottom - $r2.Top)
                if ($area -gt $script:bestArea) { $script:bestArea = $area; $script:bestH = $hh }
            }
            return $true
        }
        [VfmIO]::EnumWindows($cb, [IntPtr]::Zero) | Out-Null
        if ($script:bestArea -gt 10000) { $h2 = $script:bestH }
    }
    if ($h2 -eq [IntPtr]::Zero) { throw 'second window never appeared' }
    Start-Sleep -Seconds 9   # media loading + menu open
    Shot $p2 'g2-d-menu.png'
    # menu at logical (40,40); Take Snapshot row 7 center: y = 40+4+6*48+24 = 356 ; x = 40+146
    $snap2 = C2S 186 356
    [VfmIO]::Click($snap2.X, $snap2.Y) | Out-Null
    Start-Sleep -Seconds 4
    $snaps2 = Get-ChildItem "$env:USERPROFILE\Pictures\vfm_snapshot_*" -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending
    if ($snaps2) {
        $n = $snaps2 | Select-Object -First 1
        Write-Output ("G2-D: SNAPSHOT OK -> {0} ({1} bytes, {2})" -f $n.FullName, $n.Length, $n.LastWriteTime)
    } else {
        Write-Output "G2-D: FAIL — no snapshot after menu-row click"
    }
    Shot $p2 'g2-d-after.png'
    Stop-Vfm $p2
} finally { if (-not $p2.HasExited) { Stop-Process -Id $p2.Id -Force -ErrorAction SilentlyContinue } }

'=== dispatcher trace (g2c) ==='
Get-Content $err -ErrorAction SilentlyContinue | Where-Object { $_ -match 'vfm: hotkey-pressed' }
'=== dispatcher trace (g2d) ==='
Get-Content $err2f -ErrorAction SilentlyContinue | Where-Object { $_ -match 'vfm: hotkey-pressed' }
'=== stderr g2d tail (non-decode) ==='
Get-Content $err2f -ErrorAction SilentlyContinue | Where-Object { $_ -notmatch 'h264|avcodec|get_buffer|thread_get_buffer|no frame|swScale|auto scaler|vout display error' } | Select-Object -Last 5
'=== pixel checks ==='
$py = 'C:\Users\M.S.I\.dsh\dsh-runtimes\dsh-primary-runtime\dependencies\python\python.exe'
& $py -c @"
from PIL import Image
import os
def px(path, lx, ly, w=1600):
    if not os.path.exists(path): return None
    im = Image.open(path).convert('RGB')
    sc = im.size[0] / w
    return im.getpixel((int(lx*sc), int(ly*sc)))
base = px(r'D:\tmp\vfm-verify\g2-0-baseline.png', 1372, 35)
after = px(r'D:\tmp\vfm-verify\g2-a-field.png', 1372, 35)
print('field_area_baseline', base, 'field_area_after_typing', after)
menu = px(r'D:\tmp\vfm-verify\g2-d-menu.png', 186, 356)
print('menu_row7_area', menu)
menuopen = px(r'D:\tmp\vfm-verify\g2-d-menu.png', 100, 100)
print('menu_surface_at_100_100', menuopen)
"@