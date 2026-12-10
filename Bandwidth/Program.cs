using System.Diagnostics;
using System.Text.Json;

namespace MiniDebit;

internal static class Program
{
    [STAThread]
    private static int Main(string[] args)
    {
        ApplicationConfiguration.Initialize();
        var capture = Argument(args, "--capture");
        var captureHover = Argument(args, "--capture-hover");
        var captureSettings = Argument(args, "--capture-settings");
        var captureGraphSettings = Argument(args, "--capture-graph-settings");
        var captureRateSettings = Argument(args, "--capture-rate-settings");
        var captureHistorySettings = Argument(args, "--capture-history-settings");
        var captureFrameSettings = Argument(args, "--capture-frame-settings");
        var captureMaximumSettings = Argument(args, "--capture-max-settings");
        var diagnosticSettings = Argument(args, "--diagnostic-settings");
        var historyPath = Argument(args, "--history-db");
        var report = Argument(args, "--smoke-report");
        if (Argument(args, "--capture-usage") is { } captureUsage)
        {
            // Documentation capture with sample data: the real history is never read.
            var usageSettings = diagnosticSettings is null ? Settings.CreateDefaults() : Settings.Load(diagnosticSettings);
            usageSettings.AlwaysOnTop = false;
            if (historyPath is null) usageSettings.Storage.RetentionDays = 90; // The sample data fill every period.
            using var usageIcon = (Icon)SystemIcons.Application.Clone();
            // With --history-db, the capture shows that database instead (read-only) and reports the reading time.
            using var usage = new UsageForm(usageSettings, usageIcon, historyPath is null ? UsageReader.Demo
                : (view, now) =>
                {
                    var loaded = UsageReader.Load(historyPath, view, now);
                    File.WriteAllText(captureUsage + ".txt", $"{view}: {loaded.Buckets.Length} periods, {loaded.Period.Samples} samples, read in {loaded.LoadMilliseconds:0} ms, error: {loaded.Error ?? "none"}");
                    return loaded;
                });
            var names = new[] { "day", "week", "month", "quarter" };
            int selected = Array.IndexOf(names, Array.IndexOf(args, "--usage-view") is var at and >= 0 && at + 1 < args.Length ? args[at + 1] : "month");
            var wanted = (UsageView)Math.Max(0, selected);
            int waited = 0;
            using var closeUsage = new System.Windows.Forms.Timer { Interval = 250 };
            closeUsage.Tick += (_, _) =>
            {
                waited += closeUsage.Interval;
                if (usage.View != wanted) { usage.PointAt((int)wanted, 0, true); return; }
                if (!usage.Ready && waited < 8000) return;
                closeUsage.Stop();
                usage.PointAt(-1, 2, false);
                usage.SaveImage(captureUsage);
                usage.Close();
            };
            closeUsage.Start();
            Application.Run(usage);
            return 0;
        }
        if (captureSettings is not null || captureGraphSettings is not null || captureRateSettings is not null || captureHistorySettings is not null || captureFrameSettings is not null || captureMaximumSettings is not null)
        {
            var captureConfiguration = diagnosticSettings is null ? Settings.CreateDefaults() : Settings.Load(diagnosticSettings);
            if (args.Contains("--compact")) captureConfiguration.Rates.Compact = true;
            using var dialog = new SettingsForm(captureConfiguration, SystemIcons.Application);
            if (captureGraphSettings is not null) dialog.SelectGraphTab();
            if (captureRateSettings is not null) dialog.SelectRatesTab();
            if (captureHistorySettings is not null) dialog.SelectHistoryTab();
            if (captureFrameSettings is not null) dialog.SelectFrameTab();
            if (captureMaximumSettings is not null) dialog.SelectMaximumTextTab();
            var settingsCapturePath = captureMaximumSettings ?? captureFrameSettings ?? captureHistorySettings ?? captureRateSettings ?? captureGraphSettings ?? captureSettings!;
            using var close = new System.Windows.Forms.Timer { Interval = 1000 };
            close.Tick += (_, _) =>
            {
                close.Stop();
                Directory.CreateDirectory(Path.GetDirectoryName(settingsCapturePath)!);
                using var bitmap = new Bitmap(dialog.Width, dialog.Height);
                dialog.DrawToBitmap(bitmap, new Rectangle(0, 0, dialog.Width, dialog.Height));
                bitmap.Save(settingsCapturePath, System.Drawing.Imaging.ImageFormat.Png);
                dialog.Close();
            };
            close.Start();
            Application.Run(dialog);
            return 0;
        }
        bool diagnostic = capture is not null || captureHover is not null || report is not null;
        // Single instance: a second launch asks the running widget to show itself, then exits.
        // Diagnostics run beside it and never take part.
        using var mutex = diagnostic ? null : new Mutex(false, @"Local\MiniDebit.Widget");
        using var activation = diagnostic ? null : new EventWaitHandle(false, EventResetMode.AutoReset, @"Local\MiniDebit.Widget.Activate");
        if (mutex is not null)
        {
            bool first;
            try { first = mutex.WaitOne(0); }
            catch (AbandonedMutexException) { first = true; }
            if (!first)
            {
                AllowSetForegroundWindow(-1);
                activation!.Set();
                return 0;
            }
        }
        var settings = diagnostic ? diagnosticSettings is null ? Settings.CreateDefaults() : Settings.Load(diagnosticSettings) : Settings.Load();
        if (diagnostic)
        {
            settings.AlwaysOnTop = false;
            if (args.Contains("--compact")) settings.Rates.Compact = true;
            settings.Storage.Enabled = historyPath is not null;
        }
        using var window = new Widget(settings, diagnostic, diagnostic ? historyPath : null);
        if (diagnostic)
        {
            var process = Process.GetCurrentProcess();
            var startCpu = process.TotalProcessorTime;
            var watch = Stopwatch.StartNew();
            using var warmup = new System.Windows.Forms.Timer { Interval = 2000 };
            warmup.Tick += (_, _) => { warmup.Stop(); startCpu = process.TotalProcessorTime; watch.Restart(); };
            int duration = args.Contains("--long-benchmark") ? 72000 : report is not null ? 32000 : 8000;
            using var finish = new System.Windows.Forms.Timer { Interval = duration };
            finish.Tick += (_, _) =>
            {
                finish.Stop();
                try
                {
                    if (args.Contains("--demo-chart")) window.SeedPreview();
                    if (capture is not null) window.CapturePreview(capture, false);
                    if (captureHover is not null) window.CapturePreview(captureHover, true);
                    if (report is not null)
                    {
                        process.Refresh();
                        File.WriteAllText(report, JsonSerializer.Serialize(new
                        {
                            Adapter = window.MonitorStatus, window.ExternalIpv4, window.ExternalIpv4Error, window.SampleCount,
                            window.TotalDown, window.TotalUp,
                            window.StoredSamples, window.DroppedSamples, window.StorageStatus, window.RestoredSamples,
                            WorkingSetMiB = process.WorkingSet64 / 1048576.0,
                            PrivateMiB = process.PrivateMemorySize64 / 1048576.0,
                            CpuPercentOneCore = (process.TotalProcessorTime - startCpu).TotalSeconds / watch.Elapsed.TotalSeconds * 100,
                            ObservationSecondsAfterWarmup = watch.Elapsed.TotalSeconds
                        }, new JsonSerializerOptions { WriteIndented = true }));
                    }
                }
                catch (Exception ex) { File.WriteAllText(Path.Combine(AppContext.BaseDirectory, "capture-error.txt"), ex.ToString()); Environment.ExitCode = 1; }
                window.Close();
            };
            warmup.Start();
            finish.Start();
            Application.Run(window);
            return Environment.ExitCode;
        }
        RegisteredWaitHandle? listener = null;
        window.Shown += (_, _) => listener = ThreadPool.RegisterWaitForSingleObject(activation!, (_, _) =>
        {
            try { window.BeginInvoke(window.ShowFromOtherInstance); }
            catch (Exception ex) when (ex is InvalidOperationException or ObjectDisposedException) { }
        }, null, Timeout.Infinite, false);
        Application.Run(window);
        listener?.Unregister(null);
        mutex!.ReleaseMutex();
        return 0;
    }

    [System.Runtime.InteropServices.DllImport("user32.dll")]
    private static extern bool AllowSetForegroundWindow(int processId);

    private static string? Argument(string[] args, string name)
    {
        var index = Array.IndexOf(args, name);
        return index >= 0 && index + 1 < args.Length ? Path.GetFullPath(args[index + 1]) : null;
    }
}
