using Microsoft.Win32;
using System.Security;

namespace MiniDebit;

// "Start with Windows": one value in the current user's Run key. No administrator rights, nothing
// outside the registry, and the entry is removed again by unchecking the option.
public sealed class StartupRegistration(string runKey, string approvedKey, string name, string executable)
{
    public static StartupRegistration ForThisProgram() => new(@"Software\Microsoft\Windows\CurrentVersion\Run",
        @"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run", "MiniDebit", Environment.ProcessPath ?? "");

    private string Command => $"\"{executable}\"";

    // True only when Windows will really start this executable: an entry left by a copy stored elsewhere,
    // or switched off in the Windows startup settings, counts as disabled.
    public bool Enabled
    {
        get
        {
            try
            {
                using var run = Registry.CurrentUser.OpenSubKey(runKey);
                if (run?.GetValue(name) is not string command || !string.Equals(command.Trim(), Command, StringComparison.OrdinalIgnoreCase)) return false;
                using var approved = Registry.CurrentUser.OpenSubKey(approvedKey);
                // Windows settings and the Task Manager record their switch here: an odd first byte means "off".
                return approved?.GetValue(name) is not byte[] { Length: > 0 } state || (state[0] & 1) == 0;
            }
            catch (Exception ex) when (ex is SecurityException or UnauthorizedAccessException or IOException) { return false; }
        }
    }

    public void Set(bool enabled)
    {
        if (executable.Length == 0) throw new IOException("Chemin du programme inconnu.");
        using var run = Registry.CurrentUser.CreateSubKey(runKey, true);
        if (!enabled) { run.DeleteValue(name, false); return; }
        run.SetValue(name, Command, RegistryValueKind.String);
        // Checking the option here also cancels an earlier "off" set in the Windows startup settings.
        using var approved = Registry.CurrentUser.OpenSubKey(approvedKey, true);
        approved?.DeleteValue(name, false);
    }
}
