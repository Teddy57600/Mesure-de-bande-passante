using System.Collections.Concurrent;
using System.Diagnostics;
using System.Runtime.InteropServices;

namespace MiniDebit;

public sealed class HistorySettings
{
    public bool Enabled { get; set; } = true;
    public int RetentionDays { get; set; } = 7;
    public void Normalize() => RetentionDays = Math.Clamp(RetentionDays, 1, 90);
    public static string DatabasePath => Path.Combine(Path.GetDirectoryName(Settings.FilePath)!, "traffic.sqlite");
}

public readonly record struct UsageTotal(double Received, double Sent, double PeakDown, double PeakUp, double Seconds, long Samples);
public sealed record HistoryRow(Sample Sample, string AdapterId, string AdapterName, int IntervalMs);

// UI writes only to a bounded queue. All database calls belong to a single worker.
public sealed class HistoryRecorder : IDisposable
{
    private readonly string path;
    private readonly string session = Guid.NewGuid().ToString("N");
    private readonly int flushMilliseconds;
    private readonly BlockingCollection<HistoryRow> pending = new(256);
    private Task? worker;
    private bool enabled;
    private int retentionDays = 7;
    private string? error;
    private long stored;
    private long dropped;
    private bool stopped;
    public string? Error => Volatile.Read(ref error);
    public long Stored => Interlocked.Read(ref stored);
    public long Dropped => Interlocked.Read(ref dropped);
    public int Pending => pending.Count;
    public string Status => Error is not null ? $"Enregistrement arrêté : {Error}"
        : !enabled ? "Historique désactivé" : $"{Stored:N0} mesures enregistrées • {Dropped:N0} perdues";

    public string DatabasePath => path;
    public HistoryRecorder(string? path = null, int flushMilliseconds = 30000)
    { this.path = path ?? HistorySettings.DatabasePath; this.flushMilliseconds = flushMilliseconds; }

    public void Configure(HistorySettings settings)
    {
        enabled = settings.Enabled;
        Volatile.Write(ref retentionDays, settings.RetentionDays);
        if (enabled && worker is null)
            worker = Task.Factory.StartNew(WriteLoop, CancellationToken.None, TaskCreationOptions.LongRunning, TaskScheduler.Default);
    }

    public void Record(Sample sample, string adapterId, string adapterName, int intervalMs)
    {
        if (!enabled || stopped || sample.ElapsedSeconds <= 0) return;
        if (Error is not null) { Interlocked.Increment(ref dropped); return; }
        try
        {
            if (!pending.TryAdd(new HistoryRow(sample, adapterId, adapterName, intervalMs))) Interlocked.Increment(ref dropped);
        }
        catch (InvalidOperationException) { Interlocked.Increment(ref dropped); }
    }

    private void WriteLoop()
    {
        var batch = new List<HistoryRow>(128);
        try
        {
            using var database = new TrafficDatabase(path);
            var lastFlush = Stopwatch.StartNew();
            var lastPrune = DateTime.MinValue;
            int previousRetention = 0;
            while (!pending.IsCompleted)
            {
                int wait = batch.Count == 0 ? Timeout.Infinite : Math.Max(1, flushMilliseconds - (int)lastFlush.ElapsedMilliseconds);
                if (pending.TryTake(out var row, wait))
                {
                    if (batch.Count == 0) lastFlush.Restart();
                    batch.Add(row);
                }
                if (batch.Count >= 128 || (batch.Count > 0 && lastFlush.ElapsedMilliseconds >= flushMilliseconds)) Flush();
            }
            Flush();

            void Flush()
            {
                if (batch.Count == 0) return;
                int days = Volatile.Read(ref retentionDays);
                if (lastPrune != DateTime.UtcNow.Date || days != previousRetention)
                {
                    database.Prune(DateTimeOffset.UtcNow.AddDays(-days).ToUnixTimeMilliseconds());
                    lastPrune = DateTime.UtcNow.Date; previousRetention = days;
                }
                database.Insert(batch, session);
                Interlocked.Add(ref stored, batch.Count);
                batch.Clear(); lastFlush.Restart();
            }
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException or InvalidOperationException or DllNotFoundException or EntryPointNotFoundException or BadImageFormatException)
        {
            Volatile.Write(ref error, ex.Message);
            pending.CompleteAdding();
            Interlocked.Add(ref dropped, batch.Count);
            while (pending.TryTake(out _)) Interlocked.Increment(ref dropped);
        }
    }

    public void Dispose()
    {
        if (stopped) return;
        stopped = true; pending.CompleteAdding();
        // Only shutdown waits for the final partial batch; never the measurement timer.
        if (worker is null || worker.Wait(TimeSpan.FromSeconds(2))) pending.Dispose();
    }
}

public static class HistoryReader
{
    // What the graph shows again after a restart: empty when there is no history or it cannot be read.
    public static List<Sample> Recent(string path, string adapterId, DateTimeOffset from, int limit)
    {
        try
        {
            if (adapterId.Length == 0 || !File.Exists(path)) return [];
            using var database = TrafficDatabase.OpenReadOnly(path);
            return database.Samples(from.ToUnixTimeMilliseconds(), adapterId, limit);
        }
        catch (Exception ex) when (ex is InvalidOperationException or IOException or UnauthorizedAccessException or DllNotFoundException
            or EntryPointNotFoundException or BadImageFormatException)
        { return []; }
    }
}

public sealed class TrafficDatabase : IDisposable
{
    // Version 2: session and adapter texts are stored once in "sources" instead of on every row,
    // byte counts are integers and rates are computed. The "measurements" view keeps the
    // version 1 column names for existing queries.
    private const string Tables = """
        CREATE TABLE IF NOT EXISTS sources (id INTEGER PRIMARY KEY, session_id TEXT NOT NULL, adapter_id TEXT NOT NULL,
            adapter_name TEXT NOT NULL, interval_ms INTEGER NOT NULL, UNIQUE(session_id, adapter_id, adapter_name, interval_ms));
        CREATE TABLE IF NOT EXISTS samples (id INTEGER PRIMARY KEY, timestamp_utc_ms INTEGER NOT NULL, source_id INTEGER NOT NULL,
            elapsed_seconds REAL NOT NULL, received_bytes INTEGER NOT NULL, sent_bytes INTEGER NOT NULL);
        """;
    private const string MigrateVersion1 = """
        INSERT INTO sources(session_id, adapter_id, adapter_name, interval_ms)
            SELECT DISTINCT session_id, adapter_id, adapter_name, interval_ms FROM measurements;
        INSERT INTO samples(id, timestamp_utc_ms, source_id, elapsed_seconds, received_bytes, sent_bytes)
            SELECT m.id, m.timestamp_utc_ms, s.id, m.elapsed_seconds, CAST(round(m.received_bytes) AS INTEGER), CAST(round(m.sent_bytes) AS INTEGER)
            FROM measurements m JOIN sources s ON s.session_id = m.session_id AND s.adapter_id = m.adapter_id
                AND s.adapter_name = m.adapter_name AND s.interval_ms = m.interval_ms ORDER BY m.id;
        DROP TABLE measurements;
        """;
    private const string IndexAndView = """
        CREATE INDEX IF NOT EXISTS samples_time ON samples(timestamp_utc_ms);
        CREATE VIEW IF NOT EXISTS measurements AS SELECT m.id, m.timestamp_utc_ms, s.session_id, s.adapter_id, s.adapter_name, s.interval_ms,
            m.elapsed_seconds, CAST(m.received_bytes AS REAL) AS received_bytes, CAST(m.sent_bytes AS REAL) AS sent_bytes,
            m.received_bytes / m.elapsed_seconds AS down_bytes_per_second, m.sent_bytes / m.elapsed_seconds AS up_bytes_per_second
            FROM samples m JOIN sources s ON s.id = m.source_id;
        PRAGMA user_version=2;
        """;
    private readonly Dictionary<(string Session, string AdapterId, string AdapterName, int IntervalMs), long> sources = new();
    private nint handle;
    private nint insert;
    private nint addSource;
    private nint findSource;
    private nint usage;
    public TrafficDatabase(string path) : this(path, false) { }

    // A reader never creates, converts or changes the database: it can run beside the recorder.
    public static TrafficDatabase OpenReadOnly(string path) => new(path, true);

    private TrafficDatabase(string path, bool readOnly)
    {
        if (!readOnly) Directory.CreateDirectory(Path.GetDirectoryName(Path.GetFullPath(path))!);
        // READONLY, or READWRITE | CREATE; NOMUTEX: each connection is owned by one thread.
        int result = Native.Open(path, out handle, (readOnly ? 1 : 2 | 4) | 0x8000, null);
        try
        {
            Check(result);
            Native.BusyTimeout(handle, 1500);
            if (readOnly)
            {
                Execute("PRAGMA query_only=ON; PRAGMA cache_size=-2048;");
                // A database not converted yet (history disabled since the update) still has the version 1 table.
                string table = Scalar("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='samples'") > 0 ? "samples" : "measurements";
                Check(Native.Prepare(handle, "SELECT COALESCE(SUM(received_bytes),0), COALESCE(SUM(sent_bytes),0), COALESCE(MAX(received_bytes/elapsed_seconds),0), " +
                    $"COALESCE(MAX(sent_bytes/elapsed_seconds),0), COALESCE(SUM(elapsed_seconds),0), COUNT(*) FROM {table} WHERE timestamp_utc_ms >= ? AND timestamp_utc_ms < ?", -1, out usage, 0));
                return;
            }
            Execute("PRAGMA journal_mode=TRUNCATE; PRAGMA synchronous=FULL; PRAGMA cache_size=-256; PRAGMA mmap_size=0; PRAGMA journal_size_limit=0; PRAGMA temp_store=FILE;");
            // Incremental auto-vacuum lets the file shrink after a purge; it must be chosen before the first table exists.
            if (Scalar("SELECT COUNT(*) FROM sqlite_master") == 0) Execute("PRAGMA auto_vacuum=INCREMENTAL;");
            bool version1 = Scalar("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='measurements'") > 0;
            Transaction(() => Execute(Tables + (version1 ? MigrateVersion1 : "") + IndexAndView));
            // One-time rewrite after the migration: returns the space of the old table and enables auto-vacuum.
            if (version1) Execute("PRAGMA auto_vacuum=INCREMENTAL; VACUUM;");
            Check(Native.Prepare(handle, "INSERT INTO samples(timestamp_utc_ms,source_id,elapsed_seconds,received_bytes,sent_bytes) VALUES (?,?,?,?,?)", -1, out insert, 0));
            Check(Native.Prepare(handle, "INSERT OR IGNORE INTO sources(session_id,adapter_id,adapter_name,interval_ms) VALUES (?,?,?,?)", -1, out addSource, 0));
            Check(Native.Prepare(handle, "SELECT id FROM sources WHERE session_id=? AND adapter_id=? AND adapter_name=? AND interval_ms=?", -1, out findSource, 0));
        }
        catch { Dispose(); throw; }
    }

    public void Insert(IReadOnlyList<HistoryRow> rows, string session) => Transaction(() =>
    {
        foreach (var row in rows)
        {
            var sample = row.Sample;
            Check(Native.BindInt64(insert, 1, sample.Time.ToUnixTimeMilliseconds()));
            Check(Native.BindInt64(insert, 2, SourceId(session, row)));
            Check(Native.BindDouble(insert, 3, sample.ElapsedSeconds));
            Check(Native.BindInt64(insert, 4, (long)Math.Round(sample.ReceivedBytes)));
            Check(Native.BindInt64(insert, 5, (long)Math.Round(sample.SentBytes)));
            Done(insert);
        }
    });

    private long SourceId(string session, HistoryRow row)
    {
        var key = (session, row.AdapterId, row.AdapterName, row.IntervalMs);
        if (sources.TryGetValue(key, out long id)) return id;
        Bind(addSource); Done(addSource);
        Bind(findSource);
        int result = Native.Step(findSource);
        id = result == 100 ? Native.ColumnInt64(findSource, 0) : 0;
        Native.Reset(findSource); Native.ClearBindings(findSource);
        if (result != 100) { if (result != 101) Check(result); throw new InvalidOperationException("SQLite : source de mesure invalide."); }
        return sources[key] = id;

        void Bind(nint statement)
        {
            BindText(statement, 1, session); BindText(statement, 2, row.AdapterId); BindText(statement, 3, row.AdapterName);
            Check(Native.BindInt64(statement, 4, row.IntervalMs));
        }
    }

    public void Prune(long cutoff)
    {
        Check(Native.Prepare(handle, "DELETE FROM samples WHERE timestamp_utc_ms < ?", -1, out var statement, 0));
        try { Check(Native.BindInt64(statement, 1, cutoff)); int result = Native.Step(statement); if (result != 101) Check(result); }
        finally { Native.Finalize(statement); }
        // Forget sources left without samples, then give the freed pages back to the file system.
        sources.Clear();
        Execute("DELETE FROM sources WHERE id NOT IN (SELECT source_id FROM samples); PRAGMA incremental_vacuum;");
    }

    // Totals of one period. Short indexed queries: the recorder is never blocked for long.
    public UsageTotal Usage(long fromUtcMs, long toUtcMs)
    {
        if (usage == 0) throw new InvalidOperationException("Lecture réservée à une base ouverte en lecture seule.");
        Check(Native.BindInt64(usage, 1, fromUtcMs)); Check(Native.BindInt64(usage, 2, toUtcMs));
        int result = Native.Step(usage);
        var total = result != 100 ? default : new UsageTotal(Native.ColumnDouble(usage, 0), Native.ColumnDouble(usage, 1),
            Native.ColumnDouble(usage, 2), Native.ColumnDouble(usage, 3), Native.ColumnDouble(usage, 4), Native.ColumnInt64(usage, 5));
        Native.Reset(usage); Native.ClearBindings(usage);
        if (result != 100) Check(result);
        return total;
    }

    // Most recent samples of one adapter since a given time, oldest first. Works on both database formats.
    public List<Sample> Samples(long fromUtcMs, string adapterId, int limit)
    {
        Check(Native.Prepare(handle, "SELECT timestamp_utc_ms, elapsed_seconds, received_bytes, sent_bytes FROM measurements " +
            "WHERE timestamp_utc_ms >= ? AND adapter_id = ? AND elapsed_seconds > 0 ORDER BY timestamp_utc_ms DESC LIMIT ?", -1, out var statement, 0));
        try
        {
            Check(Native.BindInt64(statement, 1, fromUtcMs)); BindText(statement, 2, adapterId); Check(Native.BindInt64(statement, 3, limit));
            var rows = new List<Sample>();
            int result;
            while ((result = Native.Step(statement)) == 100)
            {
                double seconds = Native.ColumnDouble(statement, 1), received = Native.ColumnDouble(statement, 2), sent = Native.ColumnDouble(statement, 3);
                rows.Add(new Sample(DateTimeOffset.FromUnixTimeMilliseconds(Native.ColumnInt64(statement, 0)).ToLocalTime(),
                    received / seconds, sent / seconds, seconds, received, sent));
            }
            if (result != 101) Check(result);
            rows.Reverse();
            return rows;
        }
        finally { Native.Finalize(statement); }
    }

    public double Scalar(string sql)
    {
        Check(Native.Prepare(handle, sql, -1, out var statement, 0));
        try { int result = Native.Step(statement); if (result == 100) return Native.ColumnDouble(statement, 0); if (result != 101) Check(result); return 0; }
        finally { Native.Finalize(statement); }
    }

    public string ScalarText(string sql)
    {
        Check(Native.Prepare(handle, sql, -1, out var statement, 0));
        try { int result = Native.Step(statement); if (result == 100) return Marshal.PtrToStringUTF8(Native.ColumnText(statement, 0)) ?? ""; if (result != 101) Check(result); return ""; }
        finally { Native.Finalize(statement); }
    }

    private void Transaction(Action work)
    {
        Execute("BEGIN IMMEDIATE;");
        try { work(); Execute("COMMIT;"); }
        // Source ids read inside a cancelled transaction may no longer exist.
        catch { sources.Clear(); try { Execute("ROLLBACK;"); } catch (InvalidOperationException) { } throw; }
    }

    private void Done(nint statement)
    {
        int result = Native.Step(statement);
        Native.Reset(statement); Native.ClearBindings(statement);
        if (result != 101) Check(result);
    }

    private void Execute(string sql) => Check(Native.Exec(handle, sql, 0, 0, 0));
    private void BindText(nint statement, int index, string value) => Check(Native.BindText(statement, index, value, -1, new nint(-1)));
    private void Check(int result)
    {
        if (result != 0) throw new InvalidOperationException($"SQLite ({result}) : {Marshal.PtrToStringUTF8(Native.Error(handle))}");
    }
    public void Dispose()
    {
        foreach (var statement in new[] { insert, addSource, findSource, usage }) if (statement != 0) Native.Finalize(statement);
        insert = addSource = findSource = usage = 0;
        if (handle != 0) { Native.Close(handle); handle = 0; }
    }

    private static class Native
    {
        private const string Library = "winsqlite3.dll";
        [DllImport(Library, EntryPoint = "sqlite3_open_v2", CallingConvention = CallingConvention.Cdecl)] internal static extern int Open([MarshalAs(UnmanagedType.LPUTF8Str)] string path, out nint db, int flags, [MarshalAs(UnmanagedType.LPUTF8Str)] string? vfs);
        [DllImport(Library, EntryPoint = "sqlite3_close_v2", CallingConvention = CallingConvention.Cdecl)] internal static extern int Close(nint db);
        [DllImport(Library, EntryPoint = "sqlite3_busy_timeout", CallingConvention = CallingConvention.Cdecl)] internal static extern int BusyTimeout(nint db, int ms);
        [DllImport(Library, EntryPoint = "sqlite3_exec", CallingConvention = CallingConvention.Cdecl)] internal static extern int Exec(nint db, [MarshalAs(UnmanagedType.LPUTF8Str)] string sql, nint callback, nint context, nint error);
        [DllImport(Library, EntryPoint = "sqlite3_prepare_v2", CallingConvention = CallingConvention.Cdecl)] internal static extern int Prepare(nint db, [MarshalAs(UnmanagedType.LPUTF8Str)] string sql, int length, out nint statement, nint tail);
        [DllImport(Library, EntryPoint = "sqlite3_bind_int64", CallingConvention = CallingConvention.Cdecl)] internal static extern int BindInt64(nint statement, int index, long value);
        [DllImport(Library, EntryPoint = "sqlite3_bind_double", CallingConvention = CallingConvention.Cdecl)] internal static extern int BindDouble(nint statement, int index, double value);
        [DllImport(Library, EntryPoint = "sqlite3_bind_text", CallingConvention = CallingConvention.Cdecl)] internal static extern int BindText(nint statement, int index, [MarshalAs(UnmanagedType.LPUTF8Str)] string value, int length, nint destructor);
        [DllImport(Library, EntryPoint = "sqlite3_step", CallingConvention = CallingConvention.Cdecl)] internal static extern int Step(nint statement);
        [DllImport(Library, EntryPoint = "sqlite3_reset", CallingConvention = CallingConvention.Cdecl)] internal static extern int Reset(nint statement);
        [DllImport(Library, EntryPoint = "sqlite3_clear_bindings", CallingConvention = CallingConvention.Cdecl)] internal static extern int ClearBindings(nint statement);
        [DllImport(Library, EntryPoint = "sqlite3_finalize", CallingConvention = CallingConvention.Cdecl)] internal static extern int Finalize(nint statement);
        [DllImport(Library, EntryPoint = "sqlite3_errmsg", CallingConvention = CallingConvention.Cdecl)] internal static extern nint Error(nint db);
        [DllImport(Library, EntryPoint = "sqlite3_column_double", CallingConvention = CallingConvention.Cdecl)] internal static extern double ColumnDouble(nint statement, int index);
        [DllImport(Library, EntryPoint = "sqlite3_column_int64", CallingConvention = CallingConvention.Cdecl)] internal static extern long ColumnInt64(nint statement, int index);
        [DllImport(Library, EntryPoint = "sqlite3_column_text", CallingConvention = CallingConvention.Cdecl)] internal static extern nint ColumnText(nint statement, int index);
    }
}
