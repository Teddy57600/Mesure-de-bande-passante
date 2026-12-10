using System.Drawing.Drawing2D;
using System.Runtime.InteropServices;
using System.Text;

namespace MiniDebit;

// Volumes per hour or per day, drawn with the widget's own theme, colors, fonts and shapes.
public sealed class UsageForm : Form
{
    private const float LogicalWidth = 640, LogicalHeight = 452;
    private static readonly UsageView[] Views = [UsageView.Day, UsageView.Week, UsageView.Month, UsageView.Quarter];
    private readonly Settings settings;
    private readonly Func<UsageView, DateTimeOffset, UsageReport> provider;
    private readonly System.Windows.Forms.Timer refresh = new() { Interval = 30000 };
    private readonly Font titleFont = new("Segoe UI", 12, FontStyle.Bold, GraphicsUnit.Pixel);
    private readonly Font smallFont = new("Segoe UI", 10, FontStyle.Regular, GraphicsUnit.Pixel);
    private readonly Font labelFont = new("Segoe UI", 9, FontStyle.Bold, GraphicsUnit.Pixel);
    private readonly Font valueFont = new("Segoe UI", 15, FontStyle.Bold, GraphicsUnit.Pixel);
    private readonly Font detailFont = new("Segoe UI", 11.5f, FontStyle.Regular, GraphicsUnit.Pixel);
    private readonly Font detailBold = new("Segoe UI", 11.5f, FontStyle.Bold, GraphicsUnit.Pixel);
    private UsageView view = UsageView.Week;
    private UsageReport? report;
    private bool loading;
    private int generation;
    private int hoverBar = -1, hoverPill = -1, hoverButton = -1; // Button 0 exports, 1 closes.
    private RectangleF chart;

    private float DpiScale => DeviceDpi / 96f;
    private bool Dark => settings.Dark;
    private Color Background => settings.Graph.Background(Dark);
    private Color Foreground => Dark ? Color.FromArgb(233, 240, 250) : Color.FromArgb(27, 42, 61);
    private Color Muted => Dark ? Color.FromArgb(145, 161, 184) : Color.FromArgb(94, 115, 141);
    private Color Down => settings.Graph.Reception;
    private Color Up => settings.Graph.Sending;
    // The cards keep the last totals while another period loads; the chart only shows its own period.
    private UsageReport? Current => report?.View == view ? report : null;
    private static RectangleF ClosePlace => new(LogicalWidth - 29, 7, 24, 22);
    private static RectangleF ExportPlace => new(LogicalWidth - 137, 8, 98, 20);
    private static RectangleF PillPlace(int index) => new(14 + index * 56, 130, 50, 22);

    public UsageForm(Settings settings, Icon icon, Func<UsageView, DateTimeOffset, UsageReport> provider, Rectangle? anchor = null)
    {
        this.settings = settings;
        this.provider = provider;
        Text = "MiniDébit — Consommation";
        Icon = icon;
        FormBorderStyle = FormBorderStyle.None;
        StartPosition = FormStartPosition.Manual;
        DoubleBuffered = true;
        ResizeRedraw = true;
        AutoScaleMode = AutoScaleMode.Dpi;
        AutoScaleDimensions = new SizeF(96, 96);
        ClientSize = new Size((int)LogicalWidth, (int)LogicalHeight);
        ApplySettings();
        refresh.Tick += (_, _) => Reload();
        Shown += (_, _) =>
        {
            ClientSize = new Size((int)Math.Round(LogicalWidth * DpiScale), (int)Math.Round(LogicalHeight * DpiScale));
            UpdateShape();
            var area = Screen.FromPoint(MousePosition).WorkingArea;
            Location = anchor is { } widget
                ? WindowPlacement.Beside(Size, widget, Screen.AllScreens.OrderBy(screen => screen.Bounds.IntersectsWith(widget) ? 0 : 1)
                    .Select(screen => screen.WorkingArea).ToArray(), (int)Math.Round(12 * DpiScale))
                : new Point(area.Left + Math.Max(0, (area.Width - Width) / 2), area.Top + Math.Max(0, (area.Height - Height) / 2));
            if (report is null) Reload();
            refresh.Start();
        };
    }

    public void ApplySettings()
    {
        TopMost = settings.AlwaysOnTop;
        BackColor = Background;
        Invalidate();
    }

    // Diagnostic captures drive the window through its real mouse handlers and background loading.
    internal UsageView View => view;
    internal bool Ready => !loading && Current is not null;
    internal void PointAt(int pill, int barFromNewest, bool click)
    {
        Refresh();
        int count = Math.Max(1, Current?.Buckets.Length ?? 1);
        var place = pill >= 0 ? PillPlace(pill) : new RectangleF(chart.Left + chart.Width / count * (count - 1 - barFromNewest), chart.Top, chart.Width / count, chart.Height);
        var pointer = new MouseEventArgs(click ? MouseButtons.Left : MouseButtons.None, click ? 1 : 0,
            (int)((place.Left + place.Width / 2) * DpiScale), (int)((place.Top + place.Height / 2) * DpiScale), 0);
        OnMouseMove(pointer);
        if (click) OnMouseDown(pointer);
        Refresh();
    }

    internal void SaveImage(string path)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(Path.GetFullPath(path))!);
        using var bitmap = new Bitmap(ClientSize.Width, ClientSize.Height);
        DrawToBitmap(bitmap, ClientRectangle);
        bitmap.Save(path, System.Drawing.Imaging.ImageFormat.Png);
    }

    // The database is read on a background thread; an answer for a period no longer shown is dropped.
    private void Reload()
    {
        int ticket = ++generation;
        var requested = view;
        loading = true;
        Invalidate();
        Task.Run(() =>
        {
            try { return provider(requested, DateTimeOffset.Now); }
            catch (Exception ex) { return UsageReader.Unavailable(requested, DateTimeOffset.Now, ex.Message); }
        }).ContinueWith(task =>
        {
            try
            {
                BeginInvoke(() =>
                {
                    if (ticket != generation || IsDisposed) return;
                    report = task.Result; loading = false; hoverBar = -1;
                    Invalidate();
                });
            }
            catch (InvalidOperationException) { } // Window closed meanwhile.
        }, TaskScheduler.Default);
    }

    private void SwitchTo(int index)
    {
        var next = Views[Math.Clamp(index, 0, Views.Length - 1)];
        if (next == view) return;
        view = next; hoverBar = -1;
        Reload();
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        base.OnPaint(e);
        var g = e.Graphics;
        g.ScaleTransform(DpiScale, DpiScale);
        g.SmoothingMode = SmoothingMode.AntiAlias;
        float w = LogicalWidth, h = LogicalHeight;
        using (var back = new SolidBrush(Background)) g.FillRectangle(back, 0, 0, w, h);

        using (var accent = new SolidBrush(Down)) g.FillEllipse(accent, 13, 14, 6, 6);
        Segments(g, 25, 8, 20, ("MINIDÉBIT", Foreground, titleFont), ("  CONSOMMATION", Muted, titleFont));
        DrawText(g, settings.Storage.Enabled
            ? $"Historique conservé {settings.Storage.RetentionDays} jours · volumes de toutes les cartes mesurées"
            : "Historique désactivé : aucune nouvelle mesure n’est enregistrée (Paramètres → Historique)", smallFont, Muted, new RectangleF(13, 30, w - 26, 16));
        Pill(g, ExportPlace, "EXPORTER CSV", hoverButton == 0, false);
        if (hoverButton == 1)
        {
            using var danger = new SolidBrush(Color.FromArgb(175, 58, 74));
            g.FillRectangle(danger, ClosePlace);
        }
        DrawText(g, "×", titleFont, hoverButton == 1 ? Color.White : Muted, ClosePlace, StringAlignment.Center);

        float cardWidth = (w - 28 - 16) / 3;
        Card(g, new RectangleF(14, 54, cardWidth, 64), "AUJOURD’HUI", report?.Today);
        // A total cannot cover more days than the history keeps: say so on the card.
        string Last(int days) => settings.Storage.RetentionDays < days ? $"{days} DERNIERS JOURS · {settings.Storage.RetentionDays} J CONSERVÉS" : $"{days} DERNIERS JOURS";
        Card(g, new RectangleF(14 + cardWidth + 8, 54, cardWidth, 64), Last(7), report?.Week);
        Card(g, new RectangleF(14 + 2 * (cardWidth + 8), 54, cardWidth, 64), Last(30), report?.Month);

        for (int i = 0; i < Views.Length; i++) Pill(g, PillPlace(i), UsageReader.Title(Views[i]).ToUpperInvariant(), hoverPill == i, Views[i] == view);
        string status = loading ? "Chargement…" : report is null ? "" : report.Error is not null ? "Historique illisible"
            : $"Mis à jour à {report.Time.LocalDateTime:HH:mm}";
        DrawText(g, status, smallFont, Muted, new RectangleF(w - 214, 130, 200, 22), StringAlignment.Far);

        var data = Current;
        var buckets = data?.Buckets ?? [];
        double highest = buckets.Length == 0 ? 0 : buckets.Max(b => b.Total.Received + b.Total.Sent);
        double scale = UsageReader.AxisCeiling(highest);
        string[] ticks = Enumerable.Range(0, 5).Select(i => i == 4 ? "0" : Units.Volume(scale * (4 - i) / 4)).ToArray();
        using var typographic = new StringFormat(StringFormat.GenericTypographic);
        float axisWidth = (float)Math.Ceiling(ticks.Max(tick => g.MeasureString(tick, smallFont, int.MaxValue, typographic).Width)) + 6;
        chart = new RectangleF(14 + axisWidth, 166, w - 28 - axisWidth, h - 66 - 16 - 166);
        using (var plot = new SolidBrush(Background)) g.FillRectangle(plot, chart);
        using (var grid = new Pen(settings.Graph.Grid(Dark), .6f) { DashStyle = GraphAppearance.Dash(settings.Graph.GridStyle) })
        using (var far = new StringFormat(StringFormat.GenericTypographic) { Alignment = StringAlignment.Far, LineAlignment = StringAlignment.Center })
        using (var muted = new SolidBrush(Muted))
            for (int i = 0; i <= 4; i++)
            {
                float y = chart.Top + chart.Height * i / 4;
                if (settings.Graph.ShowGrid) g.DrawLine(grid, chart.Left, y, chart.Right, y);
                g.DrawString(ticks[i], smallFont, muted, new RectangleF(0, y - 8, chart.Left - 4, 16), far);
            }

        if (buckets.Length > 0)
        {
            float slot = chart.Width / buckets.Length, bar = Math.Clamp(slot * .62f, 1.5f, 34);
            int step = Math.Max(1, (int)Math.Ceiling(buckets.Length / Math.Floor(chart.Width / 52)));
            for (int i = 0; i < buckets.Length; i++)
            {
                var total = buckets[i].Total;
                float x = chart.Left + slot * i + (slot - bar) / 2;
                if (i == hoverBar)
                {
                    using var column = new SolidBrush(Color.FromArgb(Dark ? 26 : 14, Foreground));
                    g.FillRectangle(column, chart.Left + slot * i, chart.Top, slot, chart.Height);
                }
                float received = (float)(total.Received / scale) * chart.Height, sent = (float)(total.Sent / scale) * chart.Height;
                if (total.Received > 0) received = Math.Max(1, received);
                if (total.Sent > 0) sent = Math.Max(1, sent);
                int alpha = hoverBar < 0 || i == hoverBar ? 255 : 185;
                Bar(g, new RectangleF(x, chart.Bottom - received, bar, received), Color.FromArgb(alpha, Down), sent <= 0);
                Bar(g, new RectangleF(x, chart.Bottom - received - sent, bar, sent), Color.FromArgb(alpha, Up), true);
                // Labels are counted from the newest bar, so "today" or the current hour is always named.
                if ((buckets.Length - 1 - i) % step == 0)
                    DrawText(g, UsageReader.Label(buckets[i], view), smallFont, i == hoverBar ? Foreground : Muted,
                        new RectangleF(chart.Left + slot * i + slot / 2 - 30, chart.Bottom + 3, 60, 14), StringAlignment.Center);
            }
        }
        using (var axis = new Pen(Color.FromArgb(110, Muted), .7f))
        {
            g.DrawLine(axis, chart.Left, chart.Top, chart.Left, chart.Bottom);
            g.DrawLine(axis, chart.Left, chart.Bottom, chart.Right, chart.Bottom);
        }
        string? notice = data is null ? (loading ? "Chargement de l’historique…" : null)
            : data.Error is not null ? $"Historique illisible : {data.Error}"
            : data.Period.Samples == 0 ? "Aucune mesure enregistrée sur cette période" : null;
        if (notice is not null) DrawText(g, notice, detailFont, Muted, chart, StringAlignment.Center);

        float detailTop = h - 58;
        if (data is not null && hoverBar >= 0 && hoverBar < buckets.Length)
        {
            var total = buckets[hoverBar].Total;
            Segments(g, 14, detailTop, 18, (Capitalize(UsageReader.Label(buckets[hoverBar], view, true)), Foreground, detailBold),
                ("   ↓ ", Muted, detailFont), (Units.Volume(total.Received), Down, detailBold), ("   ↑ ", Muted, detailFont), (Units.Volume(total.Sent), Up, detailBold),
                ("   pics  ↓ ", Muted, detailFont), (Units.Rate(total.PeakDown, settings.Bits), Foreground, detailFont),
                ("  ↑ ", Muted, detailFont), (Units.Rate(total.PeakUp, settings.Bits), Foreground, detailFont));
        }
        else if (data is not null && data.Period.Samples > 0)
        {
            var period = data.Period;
            Segments(g, 14, detailTop, 18, ($"Total sur {UsageReader.Title(view)}", Foreground, detailBold),
                ("   ↓ ", Muted, detailFont), (Units.Volume(period.Received), Down, detailBold), ("   ↑ ", Muted, detailFont), (Units.Volume(period.Sent), Up, detailBold),
                ("   cumul ", Muted, detailFont), (Units.Volume(period.Received + period.Sent), Foreground, detailFont));
        }
        DrawText(g, "Survol : détail d’une barre · ← → : changer de période · F5 : actualiser · Échap : fermer", smallFont, Muted,
            new RectangleF(14, h - 32, w - 28, 16));
        FrameRenderer.Draw(g, new RectangleF(0, 0, w, h), settings.Frame, Dark);
    }

    private void Card(Graphics g, RectangleF bounds, string caption, UsageTotal? total)
    {
        using var shape = DashboardRenderer.Round(bounds, 12);
        using var fill = new SolidBrush(Color.FromArgb(Dark ? 20 : 9, Foreground));
        g.FillPath(fill, shape);
        DrawText(g, caption, labelFont, Muted, new RectangleF(bounds.Left + 12, bounds.Top + 7, bounds.Width - 24, 14));
        float half = (bounds.Width - 16) / 2, middle = bounds.Top + 41;
        Value(bounds.Left + 10, total?.Received, Down, true);
        Value(bounds.Left + 10 + half, total?.Sent, Up, false);

        void Value(float left, double? bytes, Color color, bool download)
        {
            const float diameter = 22;
            float centerX = left + diameter / 2;
            using var bubble = new SolidBrush(Color.FromArgb(Dark ? 35 : 20, color));
            g.FillEllipse(bubble, left, middle - diameter / 2, diameter, diameter);
            using var arrow = new Pen(color, 1.6f) { StartCap = LineCap.Round, EndCap = LineCap.Round, LineJoin = LineJoin.Round };
            float sign = download ? 1 : -1, length = diameter * .18f;
            g.DrawLine(arrow, centerX, middle - sign * length, centerX, middle + sign * length);
            g.DrawLines(arrow, [new PointF(centerX - length, middle), new PointF(centerX, middle + sign * length), new PointF(centerX + length, middle)]);
            var place = new RectangleF(left + diameter + 7, middle - 12, half - diameter - 12, 24);
            string value = bytes is { } amount ? Units.Volume(amount, true) : "…";
            float fit = Math.Min(1, place.Width / Math.Max(1, g.MeasureString(value, valueFont).Width));
            var state = g.Save();
            g.TranslateTransform(place.Left, place.Top + place.Height * (1 - fit) / 2);
            g.ScaleTransform(fit, fit);
            DrawText(g, value, valueFont, color, new RectangleF(0, 0, place.Width / fit, place.Height));
            g.Restore(state);
        }
    }

    private void Pill(Graphics g, RectangleF bounds, string caption, bool hovered, bool selected)
    {
        using var shape = DashboardRenderer.Round(bounds, bounds.Height / 2);
        using var fill = new SolidBrush(selected ? Color.FromArgb(Dark ? 60 : 34, Down)
            : Color.FromArgb(hovered ? (Dark ? 44 : 24) : (Dark ? 20 : 9), hovered ? Down : Foreground));
        g.FillPath(fill, shape);
        DrawText(g, caption, labelFont, selected || hovered ? Down : Muted, bounds, StringAlignment.Center);
    }

    private static void Bar(Graphics g, RectangleF bounds, Color color, bool roundedTop)
    {
        if (bounds.Height <= 0) return;
        using var brush = new SolidBrush(color);
        float radius = Math.Min(3, Math.Min(bounds.Width / 2, bounds.Height));
        if (!roundedTop || bounds.Width < 5 || radius < 1) { g.FillRectangle(brush, bounds); return; }
        using var path = new GraphicsPath();
        path.AddArc(bounds.Left, bounds.Top, radius * 2, radius * 2, 180, 90);
        path.AddArc(bounds.Right - radius * 2, bounds.Top, radius * 2, radius * 2, 270, 90);
        path.AddLine(bounds.Right, bounds.Bottom, bounds.Left, bounds.Bottom);
        path.CloseFigure();
        g.FillPath(brush, path);
    }

    private static string Capitalize(string text) => text.Length == 0 ? text : char.ToUpper(text[0]) + text[1..];

    // Draws differently styled pieces one after the other on a common baseline; returns the right edge.
    private static float Segments(Graphics g, float left, float top, float height, params (string Text, Color Color, Font Font)[] parts)
    {
        using var format = new StringFormat(StringFormat.GenericTypographic)
        { FormatFlags = StringFormatFlags.NoWrap | StringFormatFlags.MeasureTrailingSpaces, LineAlignment = StringAlignment.Center };
        foreach (var part in parts)
        {
            using var brush = new SolidBrush(part.Color);
            float width = g.MeasureString(part.Text, part.Font, int.MaxValue, format).Width;
            g.DrawString(part.Text, part.Font, brush, new RectangleF(left, top, width + 2, height), format);
            left += width;
        }
        return left;
    }

    private static void DrawText(Graphics g, string value, Font font, Color color, RectangleF bounds, StringAlignment align = StringAlignment.Near)
    {
        using var brush = new SolidBrush(color);
        using var format = new StringFormat { Alignment = align, LineAlignment = StringAlignment.Center,
            Trimming = StringTrimming.EllipsisCharacter, FormatFlags = StringFormatFlags.NoWrap };
        g.DrawString(value, font, brush, bounds, format);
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

    protected override void OnMouseMove(MouseEventArgs e)
    {
        base.OnMouseMove(e);
        var point = new PointF(e.X / DpiScale, e.Y / DpiScale);
        int button = ExportPlace.Contains(point) ? 0 : ClosePlace.Contains(point) ? 1 : -1;
        int pill = -1;
        for (int i = 0; i < Views.Length; i++) if (PillPlace(i).Contains(point)) pill = i;
        int count = Current?.Buckets.Length ?? 0, bar = -1;
        if (count > 0 && point.X >= chart.Left && point.X < chart.Right && point.Y >= chart.Top && point.Y <= chart.Bottom + 18)
            bar = Math.Clamp((int)((point.X - chart.Left) / (chart.Width / count)), 0, count - 1);
        if (button != hoverButton || pill != hoverPill || bar != hoverBar)
        {
            hoverButton = button; hoverPill = pill; hoverBar = bar;
            Invalidate();
        }
        Cursor = button >= 0 || pill >= 0 ? Cursors.Hand : Cursors.Default;
    }

    protected override void OnMouseLeave(EventArgs e)
    {
        base.OnMouseLeave(e);
        hoverButton = hoverPill = hoverBar = -1;
        Invalidate();
    }

    protected override void OnMouseDown(MouseEventArgs e)
    {
        base.OnMouseDown(e);
        if (e.Button != MouseButtons.Left) return;
        if (hoverButton == 1) Close();
        else if (hoverButton == 0) Export();
        else if (hoverPill >= 0) SwitchTo(hoverPill);
        else
        {
            var pointer = MousePosition;
            ReleaseCapture();
            SendMessage(Handle, 0xA1, 2, new nint(unchecked((int)((uint)(ushort)pointer.X | ((uint)(ushort)pointer.Y << 16))))); // WM_NCLBUTTONDOWN / HTCAPTION
        }
    }

    protected override bool ProcessCmdKey(ref Message msg, Keys keyData)
    {
        switch (keyData)
        {
            case Keys.Escape: Close(); return true;
            case Keys.F5: Reload(); return true;
            case Keys.Left: SwitchTo(Array.IndexOf(Views, view) - 1); return true;
            case Keys.Right: SwitchTo(Array.IndexOf(Views, view) + 1); return true;
            default: return base.ProcessCmdKey(ref msg, keyData);
        }
    }

    private void Export()
    {
        if (Current is not { } data) return;
        using var dialog = new SaveFileDialog { Filter = "CSV (*.csv)|*.csv",
            FileName = $"MiniDebit-consommation-{UsageReader.Title(view).Replace(" ", "")}-{DateTime.Now:yyyyMMdd-HHmmss}.csv" };
        if (dialog.ShowDialog(this) != DialogResult.OK) return;
        try { File.WriteAllText(dialog.FileName, UsageReader.Csv(data), new UTF8Encoding(true)); }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        { MessageBox.Show(this, ex.Message, "Export impossible", MessageBoxButtons.OK, MessageBoxIcon.Warning); }
    }

    protected override void Dispose(bool disposing)
    {
        if (disposing)
        {
            generation++;
            refresh.Dispose();
            titleFont.Dispose(); smallFont.Dispose(); labelFont.Dispose(); valueFont.Dispose(); detailFont.Dispose(); detailBold.Dispose();
        }
        base.Dispose(disposing);
    }

    [DllImport("user32.dll")] private static extern bool ReleaseCapture();
    [DllImport("user32.dll")] private static extern nint SendMessage(nint hwnd, uint msg, nint wParam, nint lParam);
}
