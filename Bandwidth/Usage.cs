using System.Globalization;
using System.Text;

namespace MiniDebit;

public enum UsageView { Day, Week, Month, Quarter }

public readonly record struct UsageBucket(DateTimeOffset Start, DateTimeOffset End, UsageTotal Total);

public sealed record UsageReport(UsageView View, DateTimeOffset Time, UsageBucket[] Buckets,
    UsageTotal Today, UsageTotal Week, UsageTotal Month, string? Error = null)
{
    public double LoadMilliseconds { get; init; }
    public UsageTotal Period => new(Buckets.Sum(b => b.Total.Received), Buckets.Sum(b => b.Total.Sent),
        Buckets.Length == 0 ? 0 : Buckets.Max(b => b.Total.PeakDown), Buckets.Length == 0 ? 0 : Buckets.Max(b => b.Total.PeakUp),
        Buckets.Sum(b => b.Total.Seconds), Buckets.Sum(b => b.Total.Samples));
}

// Reads volumes per period from the history database, on the caller's (background) thread.
public static class UsageReader
{
    public static int Count(UsageView view) => view switch { UsageView.Day => 24, UsageView.Week => 7, UsageView.Month => 30, _ => 90 };
    public static string Title(UsageView view) => view switch { UsageView.Day => "24 h", UsageView.Week => "7 j", UsageView.Month => "30 j", _ => "90 j" };

    // Top of the volume axis: a round value whose quarters are round too (6 → 1,5 / 3 / 4,5).
    public static double AxisCeiling(double value)
    {
        value = Math.Max(1000, value) * 1.05;
        double power = Math.Pow(10, Math.Floor(Math.Log10(value)));
        foreach (double step in (double[])[1, 1.2, 1.6, 2, 2.4, 3, 4, 5, 6, 8, 10])
            if (step * power >= value) return step * power;
        return 10 * power;
    }

    private static DateTimeOffset Local(DateTime local) => new(DateTime.SpecifyKind(local, DateTimeKind.Local));

    // Hours or local calendar days, oldest first; the last one contains "now".
    public static (DateTimeOffset Start, DateTimeOffset End)[] Ranges(UsageView view, DateTimeOffset now)
    {
        var local = now.LocalDateTime;
        int count = Count(view);
        var ranges = new (DateTimeOffset, DateTimeOffset)[count];
        if (view == UsageView.Day)
        {
            // Step in elapsed hours from the current local hour: a daylight-saving change never merges or skips a bar.
            var hour = Local(new DateTime(local.Year, local.Month, local.Day, local.Hour, 0, 0));
            for (int i = 0; i < count; i++) ranges[i] = (hour.AddHours(i - count + 1).ToLocalTime(), hour.AddHours(i - count + 2).ToLocalTime());
        }
        else
            for (int i = 0; i < count; i++) ranges[i] = (Local(local.Date.AddDays(i - count + 1)), Local(local.Date.AddDays(i - count + 2)));
        return ranges;
    }

    public static UsageReport Load(string path, UsageView view, DateTimeOffset now)
    {
        try
        {
            if (!File.Exists(path)) return Empty(view, now);
            using var database = TrafficDatabase.OpenReadOnly(path);
            var watch = System.Diagnostics.Stopwatch.StartNew();
            UsageTotal Total(DateTimeOffset start, DateTimeOffset end) => database.Usage(start.ToUnixTimeMilliseconds(), end.ToUnixTimeMilliseconds());
            var tomorrow = Local(now.LocalDateTime.Date.AddDays(1));
            UsageTotal Last(int days) => Total(Local(now.LocalDateTime.Date.AddDays(1 - days)), tomorrow);
            return new UsageReport(view, now, Ranges(view, now).Select(r => new UsageBucket(r.Start, r.End, Total(r.Start, r.End))).ToArray(),
                Last(1), Last(7), Last(30)) { LoadMilliseconds = watch.Elapsed.TotalMilliseconds };
        }
        catch (Exception ex) when (ex is InvalidOperationException or IOException or UnauthorizedAccessException or DllNotFoundException
            or EntryPointNotFoundException or BadImageFormatException)
        { return Empty(view, now) with { Error = ex.Message }; }
    }

    public static UsageReport Unavailable(UsageView view, DateTimeOffset now, string error) => Empty(view, now) with { Error = error };

    private static UsageReport Empty(UsageView view, DateTimeOffset now) => new(view, now,
        Ranges(view, now).Select(r => new UsageBucket(r.Start, r.End, default)).ToArray(), default, default, default);

    // Repeatable sample data for the documentation captures; never mixed with real measurements.
    public static UsageReport Demo(UsageView view, DateTimeOffset now)
    {
        double hours = view == UsageView.Day ? 1 : 24;
        var buckets = Ranges(view, now).Select((r, i) =>
        {
            double wave = .35 + .65 * Math.Pow(Math.Sin(i * 1.37 + (int)view) * .5 + .5, 2);
            double received = wave * hours * 190e6, sent = received * (.08 + .1 * (Math.Sin(i * 2.1) * .5 + .5));
            return new UsageBucket(r.Start, r.End, new UsageTotal(received, sent, 2.5e6 + wave * 9e6, 3e5 + wave * 9e5, hours * 3600, (long)(hours * 3600)));
        }).ToArray();
        UsageTotal Scale(double days) => new(days * 2.9e9, days * .33e9, 11.4e6, 1.2e6, days * 86400, (long)(days * 86400));
        return new UsageReport(view, now, buckets, Scale(.6), Scale(6.6), Scale(29.6));
    }

    public static string Label(UsageBucket bucket, UsageView view, bool full = false)
    {
        var culture = CultureInfo.CurrentCulture;
        var start = bucket.Start.LocalDateTime;
        if (view == UsageView.Day) return full ? $"{start.ToString("dddd d MMMM", culture)}, {start:HH} h – {bucket.End.LocalDateTime:HH} h" : $"{start:HH} h";
        return full ? start.ToString("dddd d MMMM yyyy", culture) : view == UsageView.Week ? start.ToString("ddd dd", culture) : start.ToString("dd/MM", culture);
    }

    public static string Csv(UsageReport report)
    {
        var csv = new StringBuilder("debut;fin;reception_octets;envoi_octets;pic_reception_octets_par_seconde;pic_envoi_octets_par_seconde;duree_mesuree_secondes;mesures\r\n");
        string Number(double value, string format) => value.ToString(format, CultureInfo.InvariantCulture);
        foreach (var bucket in report.Buckets)
            csv.Append($"{bucket.Start:O};{bucket.End:O};{Number(bucket.Total.Received, "F0")};{Number(bucket.Total.Sent, "F0")};")
                .Append($"{Number(bucket.Total.PeakDown, "F3")};{Number(bucket.Total.PeakUp, "F3")};{Number(bucket.Total.Seconds, "F3")};{bucket.Total.Samples}\r\n");
        return csv.ToString();
    }
}
