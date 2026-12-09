# probe-quit.ps1 - F9 gate: closing the player must end the process.
#
# Launches the built player with an isolated profile, waits for the player window,
# posts WM_CLOSE to it (the same message the title-bar X, Alt+F4 and the taskbar's
# "Close window" send), and requires the process to exit on its own.
#
# Exit codes: 0 = the process exited; 1 = it survived (F9 regression); 2 = the
# player window never appeared (launch failure, not a quit failure).
#
# Usage:
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/probe-quit.ps1
#   ... -Exe C:\path\VFM.exe -TimeoutSeconds 30 -KeepProfile

param(
    [string]$Exe,
    [string]$Media,
    [int]$SettleSeconds = 0,
    [int]$TimeoutSeconds = 30,
    [int]$LaunchTimeoutSeconds = 60,
    [switch]$KeepProfile
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot

if (-not $Exe) {
    # .cargo/config.toml owns the target dir on this host; do not set CARGO_TARGET_DIR.
    $targetDir = (Select-String -Path (Join-Path $root ".cargo\config.toml") -Pattern '^\s*target-dir\s*=\s*"([^"]+)"' |
        Select-Object -First 1).Matches[0].Groups[1].Value
    if (-not $targetDir) { throw "no target-dir in .cargo/config.toml and no -Exe given" }
    $Exe = Join-Path ($targetDir -replace '/', '\') "release\VFM.exe"
}
if (-not (Test-Path -LiteralPath $Exe)) { throw "player not built: $Exe" }
if ($Media -and -not (Test-Path -LiteralPath $Media)) { throw "media not found: $Media" }

$libvlc = Join-Path $root "vendor\libvlc"
if (-not (Test-Path -LiteralPath (Join-Path $libvlc "libvlc.dll"))) {
    throw "libVLC missing at $libvlc (run tools/provision-vlc.ps1)"
}

$profileDir = Join-Path $env:TEMP "vfm-quit-probe"
if (Test-Path -LiteralPath $profileDir) { Remove-Item -LiteralPath $profileDir -Recurse -Force }
New-Item -ItemType Directory -Force -Path $profileDir | Out-Null
$stdoutLog = Join-Path $profileDir "stdout.log"
$stderrLog = Join-Path $profileDir "stderr.log"

Add-Type @"
using System;
using System.Text;
using System.Collections.Generic;
using System.Runtime.InteropServices;

public class VfmWindows {
    public delegate bool EnumProc(IntPtr hwnd, IntPtr lparam);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr lparam);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr hwnd, StringBuilder text, int max);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr hwnd, StringBuilder text, int max);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32.dll")] public static extern IntPtr PostMessage(IntPtr hwnd, uint msg, IntPtr wparam, IntPtr lparam);
    [DllImport("kernel32.dll", SetLastError = true)] public static extern IntPtr OpenProcess(uint access, bool inheritHandle, uint processId);
    [DllImport("kernel32.dll", SetLastError = true)] public static extern bool GetExitCodeProcess(IntPtr process, out uint exitCode);
    [DllImport("kernel32.dll", SetLastError = true)] public static extern bool CloseHandle(IntPtr handle);

    public struct Rect { public int Left, Top, Right, Bottom; }

    public class Info {
        public IntPtr Handle;
        public bool Visible;
        public string Title;
        public string ClassName;
        public int Width;
        public int Height;
        public override string ToString() {
            return string.Format("{0}|visible={1}|{2}x{3}|class={4}|title={5}",
                Handle, Visible, Width, Height, ClassName, Title);
        }
    }

    public static List<Info> List(uint pid) {
        var found = new List<Info>();
        EnumWindows((hwnd, lparam) => {
            uint owner;
            GetWindowThreadProcessId(hwnd, out owner);
            if (owner == pid) {
                var title = new StringBuilder(512);
                GetWindowText(hwnd, title, title.Capacity);
                var cls = new StringBuilder(256);
                GetClassName(hwnd, cls, cls.Capacity);
                Rect rect;
                GetWindowRect(hwnd, out rect);
                found.Add(new Info {
                    Handle = hwnd,
                    Visible = IsWindowVisible(hwnd),
                    Title = title.ToString(),
                    ClassName = cls.ToString(),
                    Width = rect.Right - rect.Left,
                    Height = rect.Bottom - rect.Top
                });
            }
            return true;
        }, IntPtr.Zero);
        return found;
    }

    public static IntPtr FindPlayer(uint pid, int minWidth) {
        foreach (var info in List(pid)) {
            if (info.Visible && info.Width >= minWidth) { return info.Handle; }
        }
        return IntPtr.Zero;
    }
}
"@

function Show-Inventory([uint32]$ProcessId, [string]$Label) {
    Write-Output "windows ($Label):"
    foreach ($info in [VfmWindows]::List($ProcessId)) { Write-Output "  $info" }
}

$env:APPDATA = $profileDir
$env:LOCALAPPDATA = $profileDir
$env:LIBVLC_PATH = $libvlc

Write-Output "exe: $Exe"
Write-Output "profile: $profileDir"
$arguments = @()
if ($Media) {
    Write-Output "media: $Media"
    $arguments += ('"' + $Media + '"')
}
$startedAt = Get-Date
$startParams = @{
    FilePath = $Exe
    PassThru = $true
    RedirectStandardOutput = $stdoutLog
    RedirectStandardError = $stderrLog
}
if ($arguments.Count -gt 0) { $startParams.ArgumentList = $arguments }
$process = Start-Process @startParams
Write-Output "pid: $($process.Id)"

$pid32 = [uint32]$process.Id
# Start-Process -PassThru on Windows PowerShell 5.1 leaves .ExitCode null (measured:
# a child that exits 7 reports null). Keep a kernel handle and ask it directly.
$PROCESS_QUERY_LIMITED_INFORMATION = 0x1000
$processHandle = [VfmWindows]::OpenProcess($PROCESS_QUERY_LIMITED_INFORMATION, $false, $pid32)
if ($processHandle -eq [IntPtr]::Zero) {
    Write-Output "WARN: could not open the process handle; the exit code will be unknown"
}
$player = [IntPtr]::Zero
$deadline = (Get-Date).AddSeconds($LaunchTimeoutSeconds)
while ((Get-Date) -lt $deadline) {
    if ($process.HasExited) { throw "player exited during launch: code=$($process.ExitCode)" }
    $player = [VfmWindows]::FindPlayer($pid32, 600)
    if ($player -ne [IntPtr]::Zero) { break }
    Start-Sleep -Milliseconds 500
}
if ($player -eq [IntPtr]::Zero) {
    Show-Inventory $pid32 "at launch timeout"
    if (-not $process.HasExited) { Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue }
    Write-Output "RESULT: player window never appeared after $LaunchTimeoutSeconds s"
    exit 2
}

$launchMs = [int]((Get-Date) - $startedAt).TotalMilliseconds
Write-Output "player: $player (appeared after $launchMs ms)"
if ($SettleSeconds -gt 0) { Start-Sleep -Seconds $SettleSeconds }
Show-Inventory $pid32 "before close"

$posted = [VfmWindows]::PostMessage($player, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
Write-Output "WM_CLOSE posted: $posted"
$closedAt = Get-Date
$exited = $process.WaitForExit($TimeoutSeconds * 1000)
$closeMs = [int]((Get-Date) - $closedAt).TotalMilliseconds

if (-not $exited) {
    Write-Output "RESULT: FAIL - still running $closeMs ms after WM_CLOSE"
    Show-Inventory $pid32 "after close"
    Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
    Write-Output "stdout: $stdoutLog"
    Write-Output "stderr: $stderrLog"
    if (-not $KeepProfile) { Remove-Item -LiteralPath $profileDir -Recurse -Force -ErrorAction SilentlyContinue }
    exit 1
}

$exitCode = $null
if ($processHandle -ne [IntPtr]::Zero) {
    $code = [uint32]0
    if ([VfmWindows]::GetExitCodeProcess($processHandle, [ref]$code)) { $exitCode = [int]$code }
    [void][VfmWindows]::CloseHandle($processHandle)
}

$exitText = if ($null -eq $exitCode) { "unknown" } else { "$exitCode" }
Write-Output "RESULT: $($(if ($null -eq $exitCode -or $exitCode -eq 0) { 'PASS' } else { 'FAIL' })) - exit_code=$exitText after $closeMs ms"
Write-Output "lifecycle:"
Get-Content -LiteralPath $stdoutLog | ForEach-Object { Write-Output "  $_" }
if ((Get-Item -LiteralPath $stderrLog).Length -gt 0) {
    Write-Output "stderr:"
    Get-Content -LiteralPath $stderrLog | ForEach-Object { Write-Output "  $_" }
} else {
    Write-Output "stderr: empty"
}
if (-not $KeepProfile) { Remove-Item -LiteralPath $profileDir -Recurse -Force -ErrorAction SilentlyContinue }
if ($null -ne $exitCode -and $exitCode -ne 0) { exit 1 }
exit 0
