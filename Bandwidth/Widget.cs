using System.Drawing.Drawing2D;
using System.Globalization;
using System.Runtime.InteropServices;
using System.Text;

namespace MiniDebit;

public sealed class Widget : Form
{
    private readonly Settings settings;
    private readonly bool diagnostic;
    private readonly NetworkMonitor monitor = new();
    private readonly RateSmoother displayedRates = new();
    private string displayedAdapter = "";
    private readonly PublicIpv4 publicIpv4 = new();
    private readonly WindowDrag drag = new();
    private readonly HistoryRecorder recorder;
    private UsageForm? usage;
    private readonly bool restorable;
    private int restoreTicket;
    private readonly Queue<Sample> history = new();
    private readonly System.Windows.Forms.Timer timer = new();
    private readonly NotifyIcon tray;
    private readonly ContextMenuStrip menu = new();
    private readonly ToolTip tooltip = new();
    private readonly Font titleFont = new("Segoe UI", 12, FontStyle.Bold, GraphicsUnit.Pixel);
    private readonly Font smallFont = new("Segoe UI", 10, FontStyle.Regular, GraphicsUnit.Pixel);
    private Font rateFont = new("Segoe UI", 18, FontStyle.Bold, GraphicsUnit.Pixel);
    private Font labelFont = new("Segoe UI", 9, FontStyle.Bold, GraphicsUnit.Pixel);
    private readonly Font arrowFont = new("Segoe UI", 18, FontStyle.Bold, GraphicsUnit.Pixel);
    private Icon? ownedIcon;
    private Sample current;
    private int hover = -1;
    private bool pointerInside;
    private bool? previewHeader;
    private int tickCount;
    private bool resizing;
    private Point resizeOrigin;
    private Size resizeSize;
    private double scale = 125000;
    private TrafficPeak visiblePeak;
    private TrafficAverage visibleAverage;
    public string MonitorStatus => monitor.Status;
    public string? ExternalIpv4 => publicIpv4.Address;
    public string? ExternalIpv4Error => publicIpv4.LastError;
    private string AdapterCaption => publicIpv4.Address is { } address ? $"{monitor.Status} ({address})" : monitor.Status;
    public int SampleCount { get; private set; }
    public double TotalDown => monitor.TotalDown;
    public double TotalUp => monitor.TotalUp;
    public string StorageStatus => recorder.Status;
    public long StoredSamples => recorder.Stored;
    public long DroppedSamples => recorder.Dropped;
    private float DpiScale => DeviceDpi / 96f;
    private float LogicalWidth => ClientSize.Width / DpiScale;
    private float LogicalHeight => ClientSize.Height / DpiScale;
    private bool HeaderVisible => previewHeader ?? (pointerInside || resizing);
    private Color Background => settings.Graph.Background(settings.Dark);
    private Color Foreground => settings.Dark ? Color.FromArgb(233, 240, 250) : Color.FromArgb(27, 42, 61);
    private Color Muted => settings.Dark ? Color.FromArgb(145, 161, 184) : Color.FromArgb(94, 115, 141);
    private Color Grid => settings.Dark ? Color.FromArgb(42, 53, 70) : Color.FromArgb(215, 226, 239);
    private Color DownColor => settings.Graph.Reception;
    private Color UpColor => settings.Graph.Sending;

    public Widget(Settings settings, bool diagnostic = false, string? historyPath = null)
    {
        this.settings = settings;
        this.diagnostic = diagnostic;
        recorder = new HistoryRecorder(historyPath);
        // A diagnostic never reads the user's own history: only a database given for the test.
        restorable = !diagnostic || historyPath is not null;
        Text = "MiniDébit";
        FormBorderStyle = FormBorderStyle.None;
        StartPosition = FormStartPosition.Manual;
        ShowInTaskbar = false;
        DoubleBuffered = true;
        ResizeRedraw = true;
        AutoScaleMode = AutoScaleMode.Dpi;
        AutoScaleDimensions = new SizeF(96, 96);
        ClientSize = new Size(settings.Width, settings.Height);
        MinimumSize = new Size(270, 145);
        MaximumSize = new Size(1000, 600);
        ownedIcon = MakeIcon();
        Icon = ownedIcon;
        menu.Items.Add("Afficher / masquer", null, (_, _) => ToggleVisibility());
        menu.Items.Add("Paramètres…", null, (_, _) => OpenSettings());
        menu.Items.Add("Consommation…", null, (_, _) => OpenUsage());
        var onTop = (ToolStripMenuItem)menu.Items.Add("Toujours au premier plan", null, (_, _) =>
        { settings.AlwaysOnTop = !settings.AlwaysOnTop; ApplySettings(); SaveSettings(); });
        menu.Items.Add("Remettre les compteurs à zéro", null, (_, _) => ResetMeasurements());
        menu.Items.Add("Exporter le graphique en CSV…", null, (_, _) => ExportCsv());
        menu.Items.Add(new ToolStripSeparator());
        menu.Items.Add("Quitter", null, (_, _) => Close());
        menu.Opening += (_, _) => onTop.Checked = settings.AlwaysOnTop;
        ContextMenuStrip = menu;
        tray = new NotifyIcon { Icon = Icon, Text = "MiniDébit", ContextMenuStrip = menu, Visible = !diagnostic };
        tray.DoubleClick += (_, _) => { Show(); Activate(); };
        tooltip.SetToolTip(this, "Glisser pour déplacer • coin inférieur droit pour redimensionner\nClic droit : paramètres, consommation • double-clic : paramètres");
        ApplySettings();
        timer.Tick += (_, _) => Tick();
        Shown += (_, _) =>
        {
            ClientSize = new Size((int)Math.Round(settings.Width * DpiScale), (int)Math.Round(settings.Height * DpiScale));
            UpdateShape();
            PlaceWindow();
            Tick();
            timer.Start();
            RestoreHistory();
            if (settings.StartHidden && !diagnostic) Hide();
        };
        MouseDoubleClick += (_, e) => { if (e.Button == MouseButtons.Left) OpenSettings(); };
    }

    private void PlaceWindow()
    {
        var area = Screen.PrimaryScreen!.WorkingArea;
        var point = settings.X.HasValue && settings.Y.HasValue
            ? new Point(settings.X.Value, settings.Y.Value)
            : new Point(area.Right - Width - 24, area.Bottom - Height - 24);
        area = Screen.FromPoint(point).WorkingArea;
        Location = new Point(Math.Clamp(point.X, area.Left, Math.Max(area.Left, area.Right - Width)),
            Math.Clamp(point.Y, area.Top, Math.Max(area.Top, area.Bottom - Height)));
    }

    private void ApplySettings()
    {
        settings.Normalize();
        if (displayedRates.Level != settings.Rates.SmoothingLevel)
            displayedRates.Update(current, settings.Rates.SmoothingLevel, monitor.ActiveAdapterKey.Length > 0);
        publicIpv4.Update(monitor.PublicIpv4Target, settings.ShowPublicIpv4);
        recorder.Configure(settings.Storage);
        var numbers = settings.Rates.CreateFont();
        var captions = settings.Rates.CreateFont(true);
        rateFont.Dispose(); labelFont.Dispose();
        rateFont = numbers; labelFont = captions;
        TopMost = settings.AlwaysOnTop;
        Opacity = settings.OpacityPercent / 100.0;
        timer.Interval = settings.IntervalMs;
        BackColor = Background;
        UpdateShape();
        Invalidate();
        if (usage is { IsDisposed: false }) usage.ApplySettings();
    }

    private void Tick()
    {
        current = monitor.Poll(settings.AdapterId);
        if (displayedAdapter != monitor.ActiveAdapterKey) displayedRates.Reset();
        displayedAdapter = monitor.ActiveAdapterKey;
        displayedRates.Update(current, settings.Rates.SmoothingLevel, displayedAdapter.Length > 0);
        publicIpv4.Update(monitor.PublicIpv4Target, settings.ShowPublicIpv4);
        recorder.Record(current, monitor.ActiveAdapterKey, monitor.Status, settings.IntervalMs);
        SampleCount++;
        history.Enqueue(current);
        TrimHistory();
        UpdateStatistics();
        if (++tickCount % 2 == 0)
        {
            var text = $"MiniDébit · ↓ {Units.Rate(current.Down, settings.Bits)} · ↑ {Units.Rate(current.Up, settings.Bits)}";
            tray.Text = text.Length > 63 ? text[..63] : text;
            RefreshTooltip();
        }
        if (Visible) Invalidate();
    }

    // The bound uses the fastest sampling rate: samples restored from the history may be denser than the current interval.
    private int MaximumSamples => settings.HistorySeconds * 4 + 2;

    private void TrimHistory()
    {
        while (history.Count > MaximumSamples || (history.Count > 0 && (current.Time - history.Peek().Time).TotalSeconds > settings.HistorySeconds))
            history.Dequeue();
    }

    private void UpdateStatistics()
    {
        visiblePeak = TrafficPeak.InWindow(history, current.Time, settings.HistorySeconds);
        visibleAverage = TrafficAverage.InWindow(history, current.Time, settings.HistorySeconds);
        scale = settings.FixedScaleMbps > 0 ? settings.FixedScaleMbps * 125000 : NiceCeiling(Math.Max(1000, visiblePeak.Rate) * 1.12);
    }

    // Fills the visible period with what the history already holds for the measured adapter, read in the
    // background: after a restart, a change of adapter or a longer period, the graph does not start empty.
    private void RestoreHistory()
    {
        string adapter = monitor.ActiveAdapterKey, path = recorder.DatabasePath;
        if (!restorable || adapter.Length == 0) return;
        int ticket = ++restoreTicket, limit = MaximumSamples;
        var from = DateTimeOffset.Now.AddSeconds(-settings.HistorySeconds);
        Task.Run(() => HistoryReader.Recent(path, adapter, from, limit)).ContinueWith(task =>
        {
            try
            {
                BeginInvoke(() =>
                {
                    if (ticket != restoreTicket || IsDisposed || task.Result.Count == 0 || adapter != monitor.ActiveAdapterKey) return;
                    // Keep every sample measured since: only older ones come from the history.
                    var oldest = history.Count > 0 ? history.Peek().Time : DateTimeOffset.MaxValue;
                    var older = task.Result.Where(sample => sample.Time < oldest).ToList();
                    var measured = history.ToList();
                    history.Clear();
                    foreach (var sample in older.Concat(measured)) history.Enqueue(sample);
                    RestoredSamples = older.Count;
                    TrimHistory();
                    UpdateStatistics();
                    Invalidate();
                });
            }
            catch (InvalidOperationException) { } // Widget closed meanwhile.
        }, TaskScheduler.Default);
    }

    public int RestoredSamples { get; private set; }

    internal static double NiceCeiling(double value)
    {
        var power = Math.Pow(10, Math.Floor(Math.Log10(Math.Max(1, value))));
        var ratio = value / power;
        return (ratio <= 1 ? 1 : ratio <= 2 ? 2 : ratio <= 5 ? 5 : 10) * power;
    }

    internal void CapturePreview(string path, bool hovered)
    {
        bool previous = pointerInside;
        try
        {
            previewHeader = hovered;
            if (hovered) OnMouseEnter(EventArgs.Empty); else OnMouseLeave(EventArgs.Empty);
            Directory.CreateDirectory(Path.GetDirectoryName(Path.GetFullPath(path))!);
            using var bitmap = new Bitmap(ClientSize.Width, ClientSize.Height);
            DrawToBitmap(bitmap, ClientRectangle);
            bitmap.Save(path, System.Drawing.Imaging.ImageFormat.Png);
        }
        finally
        {
            previewHeader = null;
            if (previous) OnMouseEnter(EventArgs.Empty); else OnMouseLeave(EventArgs.Empty);
        }
    }

    internal void SeedPreview()
    {
        if (!diagnostic) throw new InvalidOperationException("Aperçu réservé au diagnostic.");
        history.Clear();
        var now = DateTimeOffset.Now;
        for (int i = 0; i <= 120; i++)
        {
            double down = i < 96 ? 800 : 5800 + Math.Pow(Math.Sin(i * 1.7), 12) * 52000;
            double up = i < 96 ? 400 : 14000 + Math.Pow(Math.Sin(i * .8), 16) * 88000;
            if (i >= 117) up = new double[] { 42000, 165000, 285000, 411700 }[i - 117];
            history.Enqueue(new Sample(now.AddSeconds((i - 120) * settings.HistorySeconds / 120.0), down, up, settings.HistorySeconds / 120.0));
        }
        current = history.Last();
        displayedRates.Reset();
        displayedRates.Update(current, settings.Rates.SmoothingLevel, true);
        visiblePeak = TrafficPeak.InWindow(history, now, settings.HistorySeconds);
        visibleAverage = TrafficAverage.InWindow(history, now, settings.HistorySeconds);
        scale = 500000;
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        base.OnPaint(e);
        var g = e.Graphics;
        g.ScaleTransform(DpiScale, DpiScale);
        g.SmoothingMode = SmoothingMode.AntiAlias;
        float w = LogicalWidth, h = LogicalHeight;
        using var back = new SolidBrush(Background);
        g.FillRectangle(back, 0, 0, w, h);
        if (HeaderVisible)
        {
            using var accent = new SolidBrush(DownColor);
            g.FillEllipse(accent, 13, 14, 6, 6);
            DrawText(g, "MINIDÉBIT", titleFont, Foreground, new RectangleF(25, 8, 105, 20));
            DrawText(g, AdapterCaption, smallFont, Muted, new RectangleF(13, 30, w - 26, 16));
            DrawButton(g, 0, "⚙", w - 81);
            DrawButton(g, 1, "−", w - 55);
            DrawButton(g, 2, "×", w - 29);
        }
        float inset = settings.Frame.Inset;
        float margin = settings.Graph.MarginPixels + inset + 10;
        float rateHeight = RateRenderer.Measure(rateFont, labelFont, arrowFont, settings.Rates.Compact).Height;
        float headerHeight = HeaderVisible ? 48 : 0;
        // Preserve room for the graph in small widgets with large fonts and margins.
        float verticalMargin = Math.Min(settings.Graph.MarginPixels, Math.Max(0, (h - headerHeight - rateHeight - 16 - 2 * inset) / 2));
        using var statisticFont = settings.Graph.MaximumText.CreateFont();
        float statisticsHeight = settings.Graph.ShowMaximum || settings.Graph.ShowAverage ? Math.Max(24, statisticFont.GetHeight(96) + 10) : 0;
        DashboardRenderer.Statistics(g, new RectangleF(margin + 24, headerHeight + inset + 8, w - 2 * margin - 24, statisticsHeight),
            settings.Graph, settings.Dark, visiblePeak, visibleAverage, settings.Bits);
        float chartTop = headerHeight + inset + statisticsHeight + 16;
        float chartLeft = inset + settings.Graph.MarginPixels + 3 + DashboardRenderer.AxisWidth(g, scale, settings.Bits, smallFont);
        var chart = new RectangleF(chartLeft, chartTop, w - margin - chartLeft,
            Math.Max(1, h - chartTop - rateHeight - inset - 12 - verticalMargin));
        GraphRenderer.Backdrop(g, chart, settings.Graph, settings.Dark);
        DrawSeries(g, chart, false, UpColor);
        DrawSeries(g, chart, true, DownColor);
        DashboardRenderer.Guides(g, chart, settings.Graph, visiblePeak, visibleAverage, scale);
        DashboardRenderer.Axes(g, chart, scale, settings.Bits, Muted, smallFont);
        RateRenderer.Draw(g, new RectangleF(inset, h - rateHeight - inset, w - 2 * inset, rateHeight), Units.Rate(displayedRates.Down, settings.Bits),
            Units.Rate(displayedRates.Up, settings.Bits), settings.Rates, settings.Graph, settings.Dark, rateFont, labelFont, arrowFont);
        if (HeaderVisible)
        {
            using var grip = new Pen(Muted, 1);
            g.DrawLine(grip, w - 12, h - 7, w - 7, h - 12);
        }
        FrameRenderer.Draw(g, new RectangleF(0, 0, w, h), settings.Frame, settings.Dark);
    }

    protected override void OnResize(EventArgs e)
    {
        base.OnResize(e);
        UpdateShape();
    }

    private void UpdateShape()
    {
        if (!IsHandleCreated || ClientSize.Width <= 0 || ClientSize.Height <= 0) return;
        using var path = DashboardRenderer.Round(new RectangleF(0, 0, ClientSize.Width, ClientSize.Height), 16 * DpiScale);
        var previous = Region;
        Region = new Region(path);
        previous?.Dispose();
    }

    private static void DrawText(Graphics g, string value, Font font, Color color, RectangleF bounds, StringAlignment align = StringAlignment.Near)
    {
        using var brush = new SolidBrush(color);
        using var format = new StringFormat { Alignment = align, LineAlignment = StringAlignment.Center,
            Trimming = StringTrimming.EllipsisCharacter, FormatFlags = StringFormatFlags.NoWrap };
        g.DrawString(value, font, brush, bounds, format);
    }

    private void DrawButton(Graphics g, int index, string glyph, float x)
    {
        if (hover == index)
        {
            using var brush = new SolidBrush(index == 2 ? Color.FromArgb(175, 58, 74) : Grid);
            g.FillRectangle(brush, x, 7, 24, 22);
        }
        DrawText(g, glyph, titleFont, Muted, new RectangleF(x, 6, 24, 22), StringAlignment.Center);
    }

    private void DrawSeries(Graphics g, RectangleF chart, bool download, Color color)
    {
        if (history.Count < 2) return;
        // The curve is cut wherever nothing was measured, instead of joining both sides with a false slope.
        var points = new List<PointF>(history.Count);
        Sample? previous = null;
        foreach (var sample in history)
        {
            if (previous is { } before && sample.FollowsGap(before)) Flush();
            float x = chart.Right - (float)((current.Time - sample.Time).TotalSeconds / settings.HistorySeconds * chart.Width);
            double rate = download ? sample.Down : sample.Up;
            float y = chart.Bottom - (float)Math.Clamp(rate / scale, 0, 1) * chart.Height;
            points.Add(new PointF(Math.Clamp(x, chart.Left, chart.Right), y));
            previous = sample;
        }
        Flush();

        void Flush()
        {
            if (points.Count >= 2) GraphRenderer.Curve(g, chart, points.ToArray(), color, settings.Graph);
            points.Clear();
        }
    }

    private int ButtonAt(Point point)
    {
        if (!HeaderVisible) return -1;
        var x = point.X / DpiScale;
        var y = point.Y / DpiScale;
        if (y < 6 || y > 30) return -1;
        for (int i = 0; i < 3; i++)
        {
            var left = LogicalWidth - 81 + i * 26;
            if (x >= left && x <= left + 24) return i;
        }
        return -1;
    }

    protected override void OnMouseMove(MouseEventArgs e)
    {
        base.OnMouseMove(e);
        if (!pointerInside) { pointerInside = true; Invalidate(); }
        if (resizing)
        {
            var position = MousePosition;
            Size = new Size(Math.Clamp(resizeSize.Width + position.X - resizeOrigin.X, MinimumSize.Width, MaximumSize.Width),
                Math.Clamp(resizeSize.Height + position.Y - resizeOrigin.Y, MinimumSize.Height, MaximumSize.Height));
            return;
        }
        var next = ButtonAt(e.Location);
        if (next != hover) { hover = next; Invalidate(); }
        Cursor = e.X > Width - 15 * DpiScale && e.Y > Height - 15 * DpiScale ? Cursors.SizeNWSE : next >= 0 ? Cursors.Hand : Cursors.Default;
    }

    protected override void OnMouseEnter(EventArgs e)
    {
        base.OnMouseEnter(e);
        pointerInside = true;
        Invalidate();
    }

    protected override void OnMouseLeave(EventArgs e)
    {
        base.OnMouseLeave(e);
        pointerInside = false;
        hover = -1;
        RefreshTooltip();
        Invalidate();
    }

    private void RefreshTooltip()
    {
        string average = settings.Graph.ShowAverage && visibleAverage.Seconds > 0
            ? $"Moyenne totale : {Units.Rate(visibleAverage.Down + visibleAverage.Up, settings.Bits)}\nMoyennes : ↓ {Units.Rate(visibleAverage.Down, settings.Bits)} · ↑ {Units.Rate(visibleAverage.Up, settings.Bits)}\n" : "";
        string text = $"{AdapterCaption}\nSession : ↓ {Units.Volume(monitor.TotalDown)}   ↑ {Units.Volume(monitor.TotalUp)}\n{average}Échelle : {Units.Rate(scale, settings.Bits)} • Période : {Units.Duration(settings.HistorySeconds)}\nClic droit ou double-clic : paramètres";
        if (tooltip.GetToolTip(this) != text) tooltip.SetToolTip(this, text);
    }

    protected override void OnVisibleChanged(EventArgs e)
    {
        base.OnVisibleChanged(e);
        pointerInside = Visible && ClientRectangle.Contains(PointToClient(MousePosition));
        hover = -1;
        Invalidate();
    }

    protected override void OnMouseDown(MouseEventArgs e)
    {
        base.OnMouseDown(e);
        if (e.Button != MouseButtons.Left) return;
        int button = ButtonAt(e.Location);
        if (button == 0) OpenSettings();
        else if (button == 1) Hide();
        else if (button == 2) Close();
        else if (e.Clicks == 1)
        {
            if (e.X > Width - 15 * DpiScale && e.Y > Height - 15 * DpiScale)
            {
                resizing = true; resizeOrigin = MousePosition; resizeSize = Size; Capture = true;
                return;
            }
            var pointer = MousePosition;
            drag.Begin(pointer, Bounds);
            try
            {
                ReleaseCapture();
                var position = new nint(unchecked((int)((uint)(ushort)pointer.X | ((uint)(ushort)pointer.Y << 16))));
                SendMessage(Handle, 0xA1, 2, position); // WM_NCLBUTTONDOWN / HTCAPTION, screen coordinates
            }
            finally { drag.End(); }
        }
    }

    protected override void OnMouseUp(MouseEventArgs e)
    {
        base.OnMouseUp(e);
        if (!resizing) return;
        resizing = false; Capture = false;
    }

    protected override void OnMouseCaptureChanged(EventArgs e)
    {
        base.OnMouseCaptureChanged(e);
        if (!Capture)
        {
            resizing = false;
            pointerInside = ClientRectangle.Contains(PointToClient(MousePosition));
            Invalidate();
        }
    }

    protected override bool ProcessCmdKey(ref Message msg, Keys keyData)
    {
        if (keyData == (Keys.Control | Keys.Oemcomma)) { OpenSettings(); return true; }
        if (keyData == (Keys.Control | Keys.H)) { OpenUsage(); return true; }
        if (keyData == Keys.Escape) { Hide(); return true; }
        return base.ProcessCmdKey(ref msg, keyData);
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct NativeRectangle { public int Left, Top, Right, Bottom; }

    protected override void WndProc(ref Message message)
    {
        const int Moving = 0x0216;
        const int ExitSizeMove = 0x0232;
        if (message.Msg == Moving && message.LParam != 0 && settings.SnapToEdges)
        {
            var proposed = Marshal.PtrToStructure<NativeRectangle>(message.LParam);
            // Follow the pointer so clamping never prevents crossing to another monitor.
            var pointer = MousePosition;
            var area = Screen.FromPoint(pointer).WorkingArea;
            // Use the original grab point: snapping must never erase small pointer movements.
            var bounds = drag.BoundsAt(pointer, Rectangle.FromLTRB(proposed.Left, proposed.Top, proposed.Right, proposed.Bottom));
            var snapped = WindowPlacement.Snap(bounds, area, (int)Math.Round(8 * DpiScale));
            Marshal.StructureToPtr(new NativeRectangle { Left = snapped.Left, Top = snapped.Top,
                Right = snapped.Right, Bottom = snapped.Bottom }, message.LParam, false);
            message.Result = new nint(1);
            return;
        }
        base.WndProc(ref message);
        if (message.Msg == ExitSizeMove) { drag.End(); SaveSettings(); }
    }

    public void ShowFromOtherInstance() { Show(); Activate(); }
    private void ToggleVisibility() { if (Visible) Hide(); else { Show(); Activate(); } }
    private void ResetMeasurements() { monitor.Reset(); displayedRates.Reset(); history.Clear(); current = default; Tick(); }

    // One window at most; it reads the history through its own read-only connection.
    private void OpenUsage()
    {
        if (usage is { IsDisposed: false }) { usage.Show(); usage.Activate(); return; }
        string path = recorder.DatabasePath;
        usage = new UsageForm(settings, ownedIcon!, (view, now) => UsageReader.Load(path, view, now), Visible ? Bounds : null);
        usage.Show();
    }

    private void OpenSettings()
    {
        using var dialog = new SettingsForm(settings, ownedIcon!, () => recorder.Status, diagnostic ? null : StartupRegistration.ForThisProgram());
        if (Visible) { dialog.StartPosition = FormStartPosition.Manual; dialog.Location = Location; }
        int shownSeconds = settings.HistorySeconds;
        if (dialog.ShowDialog(this) != DialogResult.OK) return;
        if (dialog.MeasurementChanged) ResetMeasurements();
        ApplySettings();
        SaveSettings();
        if (dialog.MeasurementChanged || settings.HistorySeconds > shownSeconds) RestoreHistory();
    }

    private void SaveSettings()
    {
        if (diagnostic) return;
        settings.X = Left;
        settings.Y = Top;
        settings.Width = (int)Math.Round(LogicalWidth);
        settings.Height = (int)Math.Round(LogicalHeight);
        try { settings.Save(); }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        { MessageBox.Show(this, $"Impossible d’enregistrer les paramètres :\n{ex.Message}", "MiniDébit", MessageBoxButtons.OK, MessageBoxIcon.Warning); }
    }

    private void ExportCsv()
    {
        using var dialog = new SaveFileDialog { Filter = "CSV (*.csv)|*.csv", FileName = $"MiniDebit-{DateTime.Now:yyyyMMdd-HHmmss}.csv" };
        if (dialog.ShowDialog(this) != DialogResult.OK) return;
        var csv = new StringBuilder("horodatage;reception_octets_par_seconde;envoi_octets_par_seconde\r\n");
        foreach (var sample in history)
            csv.AppendLine($"{sample.Time:O};{sample.Down.ToString("F3", CultureInfo.InvariantCulture)};{sample.Up.ToString("F3", CultureInfo.InvariantCulture)}");
        try { File.WriteAllText(dialog.FileName, csv.ToString(), new UTF8Encoding(true)); }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        { MessageBox.Show(this, ex.Message, "Export impossible", MessageBoxButtons.OK, MessageBoxIcon.Warning); }
    }

    protected override void OnFormClosing(FormClosingEventArgs e)
    {
        timer.Stop();
        publicIpv4.Dispose();
        recorder.Dispose();
        SaveSettings();
        base.OnFormClosing(e);
    }

    protected override void Dispose(bool disposing)
    {
        if (disposing)
        {
            timer.Dispose(); tray.Dispose(); menu.Dispose(); tooltip.Dispose(); usage?.Dispose();
            recorder.Dispose();
            publicIpv4.Dispose();
            titleFont.Dispose(); smallFont.Dispose(); rateFont.Dispose(); labelFont.Dispose(); arrowFont.Dispose(); ownedIcon?.Dispose();
        }
        base.Dispose(disposing);
    }

    private static Icon MakeIcon()
    {
        using var resource = typeof(Widget).Assembly.GetManifestResourceStream("MiniDebit.AppIcon")
            ?? throw new InvalidOperationException("Icône MiniDébit introuvable.");
        return new Icon(resource, 32, 32);
    }

    [DllImport("user32.dll")] private static extern bool ReleaseCapture();
    [DllImport("user32.dll")] private static extern nint SendMessage(nint hwnd, uint msg, nint wParam, nint lParam);
}
