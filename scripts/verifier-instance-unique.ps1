# Checks the published executable: it starts, and a second launch re-shows the
# running widget instead of starting another process. Uses the real user settings.
# Without -DataDir it runs on the real user data: only do that knowingly.
# -DataDir <folder>: trial data folder (settings and history there, separate single-instance names);
# required to check an executable without touching the real user data.
param([string]$Exe = (Join-Path $PSScriptRoot '..\dist\MiniDebit.exe'), [string]$DataDir)
$launch = @{ FilePath = $Exe; PassThru = $true }
if ($DataDir) {
    New-Item -ItemType Directory -Path $DataDir -Force | Out-Null
    $launch.ArgumentList = @('--data-dir', "`"$((Resolve-Path $DataDir).Path)`"")
}
$ErrorActionPreference = 'Stop'
$name = [IO.Path]::GetFileNameWithoutExtension($Exe)
if (Get-Process $name -ErrorAction SilentlyContinue) { throw "$name is already running: close it first." }
Add-Type -Namespace MiniDebitCheck -Name Native -MemberDefinition @'
public delegate bool EnumProc(IntPtr h, IntPtr l);
[DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc f, IntPtr l);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
public static IntPtr Find(uint pid) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => {
        uint p; GetWindowThreadProcessId(h, out p);
        var s = new System.Text.StringBuilder(64); GetWindowText(h, s, 64);
        if (p == pid && s.Length == 9 && s.ToString().StartsWith("MiniD")) { found = h; return false; }
        return true;
    }, IntPtr.Zero);
    return found;
}
'@
$native = [MiniDebitCheck.Native]
$first = Start-Process @launch
Start-Sleep 6
if ($first.HasExited) { throw "The executable exited at startup (code $($first.ExitCode))." }
$window = $native::Find($first.Id)
if ($window -eq [IntPtr]::Zero) { $first.Kill(); throw 'Widget window not found.' }
$failed = $false
try {
    "Started: yes; widget visible at startup: $($native::IsWindowVisible($window))"
    $native::ShowWindow($window, 0) | Out-Null
    Start-Sleep 1
    $second = Start-Process @launch
    Start-Sleep 4
    $count = @(Get-Process $name).Count
    $visible = $native::IsWindowVisible($window)
    "Second launch exited: $($second.HasExited); processes: $count; widget visible again: $visible"
    $failed = -not $second.HasExited -or $count -ne 1 -or -not $visible
}
finally {
    $native::PostMessage($window, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
    if (-not $first.WaitForExit(8000)) { $first.Kill(); 'Forced close.'; $failed = $true } else { "Closed normally (code $($first.ExitCode))." }
}
if ($failed) { throw 'Single-instance check FAILED.' }
'Single-instance check passed.'
