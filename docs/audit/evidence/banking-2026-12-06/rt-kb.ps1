# KB probe — measures produced text for Ctrl+B/I/P and punctuation on the
# ACTIVE layout via SendInput scancodes. The app must be foreground: raise it
# HWND_TOPMOST (our own test instance), verify WindowFromPoint, click once.
. D:\tmp\vfm-verify\interactive-lib.ps1
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class KB {
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, UIntPtr e);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(POINT p);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll", SetLastError=true)] public static extern uint SendInput(uint n, INPUT[] inputs, int size);
    [DllImport("user32.dll")] public static extern IntPtr GetKeyboardLayout(uint tid);
    [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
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
    public static void Scan(ushort scan, bool down) {
        INPUT[] inp = new INPUT[1];
        inp[0].type = 1; inp[0].u.ki.wVk = 0; inp[0].u.ki.wScan = scan;
        inp[0].u.ki.dwFlags = 0x0008 | (uint)(down ? 0 : 2);
        SendInput(1, inp, Marshal.SizeOf(typeof(INPUT)));
    }
    public static void Tap(ushort scan) { Scan(scan, true); System.Threading.Thread.Sleep(70); Scan(scan, false); }
    public static void CtrlTap(ushort scan) { Scan(0x1D, true); System.Threading.Thread.Sleep(70); Tap(scan); System.Threading.Thread.Sleep(70); Scan(0x1D, false); }
    public static void LClick(IntPtr h, int cx, int cy) {
        POINT p; p.X = 0; p.Y = 0; ClientToScreen(h, ref p);
        SetCursorPos(p.X + cx, p.Y + cy); System.Threading.Thread.Sleep(150);
        SetForegroundWindow(h); System.Threading.Thread.Sleep(250);
        mouse_event(0x0002,0,0,0,UIntPtr.Zero); System.Threading.Thread.Sleep(60); mouse_event(0x0004,0,0,0,UIntPtr.Zero);
    }
}
'@
Copy-Item 'D:\تجاربي\VLC MAINE\media\h264_1080p60.mp4' 'D:\tmp\vfm-verify\clipA.mp4' -Force
$prof = Join-Path $work 'profile-kb'
if (Test-Path $prof) { Remove-Item $prof -Recurse -Force }
$env:LIBVLC_PATH = $appDir; $env:APPDATA = $prof; $env:TMP = 'D:\tmp'; $env:TEMP = 'D:\tmp'
Remove-Item Env:VFM_TRACE_PIPELINE -ErrorAction SilentlyContinue
$out = Join-Path $work 'kb.stdout.txt'; $err = Join-Path $work 'kb.stderr.txt'
$p = Start-Process -FilePath $exe -ArgumentList @('--size','1200x700') -PassThru -WorkingDirectory $appDir -RedirectStandardOutput $out -RedirectStandardError $err
try {
    $h = [IntPtr]::Zero
    $deadline = (Get-Date).AddSeconds(30)
    while ($h -eq [IntPtr]::Zero -and (Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 500
        $script:bestArea = 0; $script:bestH = [IntPtr]::Zero
        $cb = [KB+EnumProcPub]{ param($hh, $dd)
            $owner = 0
            [KB]::GetWindowThreadProcessId($hh, [ref]$owner) | Out-Null
            if ($owner -eq $p.Id -and [KB]::IsWindowVisible($hh)) {
                $r2 = New-Object KB+RECT
                [KB]::GetWindowRect($hh, [ref]$r2) | Out-Null
                $area = ($r2.Right - $r2.Left) * ($r2.Bottom - $r2.Top)
                if ($area -gt $script:bestArea) { $script:bestArea = $area; $script:bestH = $hh }
            }
            return $true
        }
        [KB]::EnumWindows($cb, [IntPtr]::Zero) | Out-Null
        if ($script:bestArea -gt 10000) { $h = $script:bestH }
    }
    if ($h -eq [IntPtr]::Zero) { throw 'window never appeared' }
    # raise OUR test instance above everything (it is ours; temporary)
    [KB]::SetWindowPos($h, [IntPtr](-1), 60, 60, 0, 0, 0x0001 -bor 0x0002) | Out-Null   # HWND_TOPMOST, SWP_NOSIZE|SWP_NOMOVE
    Start-Sleep -Milliseconds 400
    $cr = New-Object KB+RECT
    [KB]::GetClientRect($h, [ref]$cr) | Out-Null
    Write-Output ("CLIENT={0}x{1}" -f $cr.Right, $cr.Bottom)
    $pt = New-Object KB+POINT; $pt.X = 0; $pt.Y = 0
    [KB]::ClientToScreen($h, [ref]$pt) | Out-Null
    $probe = New-Object KB+POINT; $probe.X = $pt.X + 400; $probe.Y = $pt.Y + 350
    $top = [KB]::WindowFromPoint($probe)
    Write-Output ("TOPMOST_CHECK: windowFromPoint==app -> {0}" -f ($top -eq $h))
    if ($top -ne $h) { throw 'app still covered after TOPMOST — environment cannot deliver keys' }
    [KB]::LClick($h, 600, 350)   # activate the app
    Start-Sleep -Milliseconds 600
    $hkl = [KB]::GetKeyboardLayout([KB]::GetCurrentThreadId())
    Write-Output ("ACTIVE_HKL=0x{0:X8}" -f $hkl.ToInt64())

    Send-Keys $p '{ESC}' | Out-Null; Start-Sleep -Milliseconds 300

    # the measurement sequence (scancodes; 500ms gaps so traces stay ordered)
    Write-Output "SEND: ctrl+b"
    [KB]::CtrlTap(0x30) | Out-Null; Start-Sleep -Milliseconds 500
    Write-Output "SEND: ctrl+i"
    [KB]::CtrlTap(0x17) | Out-Null; Start-Sleep -Milliseconds 500
    Write-Output "SEND: ctrl+p"
    [KB]::CtrlTap(0x19) | Out-Null; Start-Sleep -Milliseconds 500
    Write-Output "SEND: ]"
    [KB]::Tap(0x1B) | Out-Null; Start-Sleep -Milliseconds 500
    Write-Output "SEND: ["
    [KB]::Tap(0x1A) | Out-Null; Start-Sleep -Milliseconds 500
    Write-Output "SEND: ="
    [KB]::Tap(0x0D) | Out-Null; Start-Sleep -Milliseconds 500
    Write-Output "SEND: ,"
    [KB]::Tap(0x33) | Out-Null; Start-Sleep -Milliseconds 500
    Write-Output "SEND: ctrl+,"
    [KB]::CtrlTap(0x33) | Out-Null; Start-Sleep -Milliseconds 500
    Write-Output "SEND: s (plain, control)"
    [KB]::Tap(0x1F) | Out-Null; Start-Sleep -Milliseconds 500

    Stop-Vfm $p
} finally { if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue } }
'=== dispatcher trace (kb) ==='
Get-Content $err -ErrorAction SilentlyContinue | Where-Object { $_ -match 'vfm: hotkey-pressed' }