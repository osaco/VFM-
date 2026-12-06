# Harness (rebuilt after temp-dir loss on 5 Dec).
$script:work = 'D:\tmp\vfm-verify'
$script:appDir = Join-Path ([System.Environment]::GetFolderPath('Desktop')) 'Video For Me VFM'
$script:exe = Join-Path $script:appDir 'vfm.exe'
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class VfmWin {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    private delegate bool EnumProc(IntPtr h, IntPtr d);
    [DllImport("user32.dll")] private static extern bool EnumWindows(EnumProc cb, IntPtr d);
    [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    public static IntPtr MainWindow(int pid) {
        IntPtr found = IntPtr.Zero;
        EnumWindows(delegate(IntPtr h, IntPtr d) {
            uint owner; GetWindowThreadProcessId(h, out owner);
            if (owner == pid && IsWindowVisible(h)) { found = h; return false; }
            return true;
        }, IntPtr.Zero);
        return found;
    }
}
'@

function Start-Vfm {
    param([string]$Media, [string]$Tag)
    $env:VFM_TRACE_PIPELINE = '1'
    $env:LIBVLC_PATH = $script:appDir
    $env:APPDATA = Join-Path $script:work "profile-$Tag"
    $env:TMP = 'D:\tmp'; $env:TEMP = 'D:\tmp'
    New-Item -ItemType Directory -Force -Path $env:APPDATA | Out-Null
    $out = Join-Path $script:work "$Tag.stdout.txt"
    $err = Join-Path $script:work "$Tag.stderr.txt"
    $args = @('--size', '1280x720')
    if ($Media) { $args = @(('"' + $Media + '"')) + $args }
    $p = Start-Process -FilePath $script:exe -ArgumentList $args -PassThru -WorkingDirectory $script:appDir -RedirectStandardOutput $out -RedirectStandardError $err
    Start-Sleep -Seconds 5
    $p.Refresh()
    [pscustomobject]@{ Proc = $p; Out = $out; Err = $err; Tag = $Tag }
}

function Get-Hwnd { param($p) [VfmWin]::MainWindow($p.Id) }

function Send-Keys {
    param($p, [string]$Keys)
    $h = Get-Hwnd $p
    if ($h -eq [IntPtr]::Zero) { Write-Output "KEYS-ABORT: no window"; return $false }
    [VfmWin]::SetForegroundWindow($h) | Out-Null
    Start-Sleep -Milliseconds 350
    if ([VfmWin]::GetForegroundWindow() -ne $h) { Write-Output "KEYS-ABORT: lost foreground"; return $false }
    $shell = New-Object -ComObject WScript.Shell
    $shell.SendKeys($Keys)
    return $true
}

function Shot {
    param($p, [string]$Name)
    $h = Get-Hwnd $p
    if ($h -eq [IntPtr]::Zero) { Write-Output "SHOT $Name : no window"; return }
    [VfmWin]::SetForegroundWindow($h) | Out-Null
    Start-Sleep -Milliseconds 300
    $r = New-Object VfmWin+RECT
    [VfmWin]::GetWindowRect($h, [ref]$r) | Out-Null
    $bmp = New-Object System.Drawing.Bitmap(($r.Right-$r.Left), ($r.Bottom-$r.Top))
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($r.Left, $r.Top, 0, 0, $bmp.Size) | Out-Null
    $path = Join-Path $script:work $Name
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose()
    Write-Output "SHOT $Name"
}

function Stop-Vfm {
    param($p, [int]$TimeoutSec = 15)
    if ($p.HasExited) { Write-Output "CLOSE: already exited code=$($p.ExitCode)"; return }
    $h = Get-Hwnd $p
    if ($h -ne [IntPtr]::Zero) { $p.CloseMainWindow() | Out-Null }
    $deadline = (Get-Date).AddSeconds($TimeoutSec)
    while (-not $p.HasExited -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 250; $p.Refresh() }
    if ($p.HasExited) { Write-Output "CLOSE: exited code=$($p.ExitCode)" }
    else { Write-Output 'CLOSE: DID NOT EXIT (force killed)'; Stop-Process -Id $p.Id -Force }
}

function Trace-Negotiations { param($ErrFile) (Select-String -Path $ErrFile -Pattern 'vout format proposed' -AllMatches | ForEach-Object { $_.Matches.Count } | Measure-Object -Sum).Sum }
function Trace-Displays { param($ErrFile) (Select-String -Path $ErrFile -Pattern 'vout display #' -AllMatches | ForEach-Object { $_.Matches.Count } | Measure-Object -Sum).Sum }
