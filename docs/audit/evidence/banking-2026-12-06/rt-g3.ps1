# G3 probe — deterministic menu-path snapshot with the corrected row index.
# Menu (from --open-menu): logical (40,40), rows start y+4, 48px each:
# 1 play, 2 stop, 3 prev, 4 next, 5 info, [1px sep], 6 SNAPSHOT, 7 hide, ...
# snapshot row center y = 40+4+5*48+24 = 308 ; x = 40+146 = 186.
. D:\tmp\vfm-verify\interactive-lib.ps1
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class VfmIO2 {
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, UIntPtr e);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
    public delegate bool EnumProcPub(IntPtr h, IntPtr d);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProcPub cb, IntPtr d);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    public static void Click(int x, int y) { SetCursorPos(x, y); System.Threading.Thread.Sleep(140); mouse_event(0x0002,0,0,0,UIntPtr.Zero); mouse_event(0x0004,0,0,0,UIntPtr.Zero); }
}
'@
Copy-Item 'D:\تجاربي\VLC MAINE\media\h264_1080p60.mp4' 'D:\tmp\vfm-verify\clipA.mp4' -Force
$prof = Join-Path $work 'profile-g3'
if (Test-Path $prof) { Remove-Item $prof -Recurse -Force }
$env:LIBVLC_PATH = $appDir; $env:APPDATA = $prof; $env:TMP = 'D:\tmp'; $env:TEMP = 'D:\tmp'
Remove-Item Env:VFM_TRACE_PIPELINE -ErrorAction SilentlyContinue
$out = Join-Path $work 'g3.stdout.txt'; $err = Join-Path $work 'g3.stderr.txt'
$p = Start-Process -FilePath $exe -ArgumentList @('--size','1600x900','--open-menu','D:\tmp\vfm-verify\clipA.mp4') -PassThru -WorkingDirectory $appDir -RedirectStandardOutput $out -RedirectStandardError $err
try {
    $h = [IntPtr]::Zero
    $deadline = (Get-Date).AddSeconds(30)
    while ($h -eq [IntPtr]::Zero -and (Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 500
        $script:bestArea = 0; $script:bestH = [IntPtr]::Zero
        $cb = [VfmIO2+EnumProcPub]{ param($hh, $dd)
            $owner = 0
            [VfmIO2]::GetWindowThreadProcessId($hh, [ref]$owner) | Out-Null
            if ($owner -eq $p.Id -and [VfmIO2]::IsWindowVisible($hh)) {
                $r2 = New-Object VfmIO2+RECT
                [VfmIO2]::GetWindowRect($hh, [ref]$r2) | Out-Null
                $area = ($r2.Right - $r2.Left) * ($r2.Bottom - $r2.Top)
                if ($area -gt $script:bestArea) { $script:bestArea = $area; $script:bestH = $hh }
            }
            return $true
        }
        [VfmIO2]::EnumWindows($cb, [IntPtr]::Zero) | Out-Null
        if ($script:bestArea -gt 10000) { $h = $script:bestH }
    }
    if ($h -eq [IntPtr]::Zero) { throw 'window never appeared' }
    Start-Sleep -Seconds 10   # menu open + media loading
    $cr = New-Object VfmIO2+RECT
    [VfmIO2]::GetClientRect($h, [ref]$cr) | Out-Null
    if ($cr.Right -lt 100) { throw 'client rect tiny' }
    $scale = $cr.Right / 1600.0
    function C2S([double]$lx, [double]$ly) {
        $pt = New-Object VfmIO2+POINT
        $pt.X = [int][Math]::Round($lx * $script:scale); $pt.Y = [int][Math]::Round($ly * $script:scale)
        [VfmIO2]::ClientToScreen($h, [ref]$pt) | Out-Null
        return $pt
    }
    Shot $p 'g3-menu-before.png'
    $pt = C2S 186 308
    [VfmIO2]::Click($pt.X, $pt.Y) | Out-Null
    Start-Sleep -Seconds 4
    $snaps = Get-ChildItem "$env:USERPROFILE\Pictures\vfm_snapshot_*" -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending
    if ($snaps) {
        $n = $snaps | Select-Object -First 1
        Write-Output ("G3: SNAPSHOT OK -> {0} ({1} bytes, {2})" -f $n.FullName, $n.Length, $n.LastWriteTime)
    } else {
        Write-Output "G3: FAIL — no snapshot after snapshot-row click"
    }
    Shot $p 'g3-after.png'
    Stop-Vfm $p
} finally { if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue } }
'=== dispatcher trace (g3) ==='
Get-Content $err -ErrorAction SilentlyContinue | Where-Object { $_ -match 'vfm: hotkey-pressed|snapshot' }
'=== pixel verify ==='
$py = 'C:\Users\M.S.I\.dsh\dsh-runtimes\dsh-primary-runtime\dependencies\python\python.exe'
& $py -c @"
from PIL import Image
import os
p = r'D:\tmp\vfm-verify\g3-menu-before.png'
if os.path.exists(p):
    im = Image.open(p).convert('RGB')
    sc = im.size[0] / 1600.0
    print('menu_surface(100,100)', im.getpixel((int(100*sc), int(100*sc))))
    print('row6_strip(120,308)', im.getpixel((int(120*sc), int(308*sc))))
    print('outside_menu(1300,500)', im.getpixel((int(1300*sc), int(500*sc))))
else:
    print('missing', p)
"@