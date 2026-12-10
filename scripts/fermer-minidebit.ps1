# Closes a running MiniDebit the normal way (WM_CLOSE on its widget window), so it writes its
# last measurements and settings. Never kills the process. Needed before build.ps1 when
# MiniDebit runs from dist, because the executable is then locked.
$ErrorActionPreference = 'Stop'
$running = @(Get-Process MiniDebit -ErrorAction SilentlyContinue)
if ($running.Count -eq 0) { 'MiniDebit is not running.'; return }
Add-Type -Namespace MiniDebitClose -Name Native -MemberDefinition @'
public delegate bool EnumProc(IntPtr h, IntPtr l);
[DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc f, IntPtr l);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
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
$failed = $false
foreach ($process in $running) {
    $window = [MiniDebitClose.Native]::Find($process.Id)
    if ($window -eq [IntPtr]::Zero) { "PID $($process.Id): widget window not found, left running."; $failed = $true; continue }
    [MiniDebitClose.Native]::PostMessage($window, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
    if ($process.WaitForExit(10000)) { "PID $($process.Id): closed normally." } else { "PID $($process.Id): still running after 10 s."; $failed = $true }
}
if ($failed) { throw 'MiniDebit could not be closed.' }
