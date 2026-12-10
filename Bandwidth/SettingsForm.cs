namespace MiniDebit;

public sealed class SettingsForm : Form
{
    private readonly TabControl tabs = new();
    public bool MeasurementChanged { get; private set; }
    internal void SelectGraphTab() => tabs.SelectedIndex = 1;
    internal void SelectRatesTab() => tabs.SelectedIndex = 2;
    internal void SelectHistoryTab() => tabs.SelectedIndex = 3;
    internal void SelectFrameTab() => tabs.SelectedIndex = 4;
    internal void SelectMaximumTextTab() => tabs.SelectedIndex = 5;

    protected override void OnLoad(EventArgs e)
    {
        base.OnLoad(e);
        if (Owner is Widget widget && widget.Visible)
        {
            var current = Screen.FromRectangle(widget.Bounds);
            var areas = Screen.AllScreens.OrderBy(screen => screen.DeviceName == current.DeviceName ? 0 : 1)
                .Select(screen => screen.WorkingArea).ToArray();
            Location = WindowPlacement.Beside(Size, widget.Bounds, areas, (int)Math.Round(12 * DeviceDpi / 96f));
        }
    }

    // Without "startup" (documentation captures), the option is shown unchecked and never touches the registry.
    public SettingsForm(Settings settings, Icon icon, Func<string>? storageStatus = null, StartupRegistration? startup = null)
    {
        Text = $"MiniDébit {typeof(SettingsForm).Assembly.GetName().Version?.ToString(3)} — Paramètres";
        Icon = icon;
        Font = new Font("Segoe UI", 9.5f);
        AutoScaleMode = AutoScaleMode.Dpi;
        AutoScaleDimensions = new SizeF(96, 96);
        FormBorderStyle = FormBorderStyle.FixedDialog;
        StartPosition = FormStartPosition.CenterParent;
        MaximizeBox = MinimizeBox = false;
        ShowInTaskbar = false;
        ClientSize = new Size(560, 690);
        BackColor = Color.FromArgb(246, 249, 253);
        ForeColor = Color.FromArgb(27, 42, 61);
        Controls.Add(new Label { Text = "Un widget à votre mesure", Font = new Font(Font.FontFamily, 16, FontStyle.Bold), AutoSize = true, Location = new Point(24, 20) });
        Controls.Add(new Label { Text = "Enregistrez pour appliquer vos réglages au widget.", AutoSize = true, Location = new Point(25, 54) });
        tabs.Location = new Point(24, 83);
        tabs.Size = new Size(512, 540);
        var general = new TabPage("Général") { BackColor = BackColor };
        var graph = new TabPage("Graphique") { BackColor = BackColor };
        var ratePage = new TabPage("Débits") { BackColor = BackColor };
        var storagePage = new TabPage("Historique") { BackColor = BackColor };
        var framePage = new TabPage("Cadre") { BackColor = BackColor };
        var maximumPage = new TabPage("Texte Max") { BackColor = BackColor };
        tabs.TabPages.AddRange([general, graph, ratePage, storagePage, framePage, maximumPage]);
        Controls.Add(tabs);
        ComboBox Choice(params object[] values)
        {
            var combo = new ComboBox { DropDownStyle = ComboBoxStyle.DropDownList, Dock = DockStyle.Fill };
            combo.Items.AddRange(values); return combo;
        }
        NumericUpDown Number(decimal min, decimal max, decimal value, decimal step = 1) => new()
            { Minimum = min, Maximum = max, Value = value, Increment = step, Dock = DockStyle.Fill, ThousandsSeparator = true };
        TableLayoutPanel Table(TabPage page, int rows, int rowHeight)
        {
            var table = new TableLayoutPanel { Location = new Point(12, 12), Size = new Size(476, rows * rowHeight), ColumnCount = 2, RowCount = rows };
            table.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 195));
            table.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
            for (int i = 0; i < rows; i++) table.RowStyles.Add(new RowStyle(SizeType.Absolute, rowHeight));
            page.Controls.Add(table); return table;
        }
        void Row(TableLayoutPanel table, int row, string label, Control control)
        {
            table.Controls.Add(new Label { Text = label, Dock = DockStyle.Fill, TextAlign = ContentAlignment.MiddleLeft }, 0, row);
            table.Controls.Add(control, 1, row);
        }
        var table = Table(general, 12, 32);
        var adapter = Choice(new AdapterChoice("auto", "Automatique (une carte)"), new AdapterChoice("all", "Toutes les cartes (cumul)"));
        try { adapter.Items.AddRange(NetworkMonitor.Choices().Cast<object>().ToArray()); }
        catch (System.Net.NetworkInformation.NetworkInformationException) { }
        if (!adapter.Items.Cast<AdapterChoice>().Any(a => a.Id == settings.AdapterId)) adapter.Items.Add(new AdapterChoice(settings.AdapterId, "Carte sélectionnée (indisponible)"));
        adapter.SelectedIndex = adapter.Items.Cast<AdapterChoice>().ToList().FindIndex(a => a.Id == settings.AdapterId);
        Row(table, 0, "Carte réseau", adapter);
        var interval = Number(250, 5000, settings.IntervalMs, 250); Row(table, 1, "Mesure toutes les (ms)", interval);
        var history = Number(0.25m, 60, settings.HistorySeconds / 60m, 0.25m); history.DecimalPlaces = 2;
        Row(table, 2, "Période affichée (min)", history);
        var units = Choice("Octets/s : Ko/s, Mo/s", "Bits/s : Mbit/s, Gbit/s");
        units.SelectedIndex = settings.Bits ? 1 : 0; Row(table, 3, "Unités du débit", units);
        var theme = Choice("Sombre", "Clair"); theme.SelectedIndex = settings.Dark ? 0 : 1; Row(table, 4, "Apparence du widget", theme);
        var opacity = Number(35, 100, settings.OpacityPercent, 5); Row(table, 5, "Opacité du widget (%)", opacity);
        var scale = Number(0, 100000, (decimal)settings.FixedScaleMbps); scale.DecimalPlaces = 2;
        Row(table, 6, "Échelle (Mbit/s, 0 = auto)", scale);
        var onTop = new CheckBox { Text = "Garder au premier plan", Checked = settings.AlwaysOnTop, Dock = DockStyle.Fill };
        Row(table, 7, "Affichage", onTop);
        var showAtStartup = new CheckBox { Text = "Afficher le widget", Checked = !settings.StartHidden, Dock = DockStyle.Fill };
        Row(table, 8, "Au lancement", showAtStartup);
        bool startsWithWindows = startup?.Enabled == true;
        var startWithWindows = new CheckBox { Text = "Lancer MiniDébit avec Windows", Checked = startsWithWindows, Dock = DockStyle.Fill };
        Row(table, 9, "Démarrage", startWithWindows);
        var snap = new CheckBox { Text = "Accrocher aux bords de l’écran", Checked = settings.SnapToEdges, Dock = DockStyle.Fill };
        Row(table, 10, "Déplacement", snap);
        var showPublicIpv4 = new CheckBox { Text = "Afficher l’IPv4 publique", Checked = settings.ShowPublicIpv4, Dock = DockStyle.Fill };
        Row(table, 11, "Adresse externe", showPublicIpv4);
        general.Controls.Add(new Label { Location = new Point(12, 413), Size = new Size(476, 85), ForeColor = Color.FromArgb(94, 115, 141), Text = "La période affichée est indépendante du délai de mesure.\nLe cumul peut compter deux fois le trafic d’un VPN.\nIPv4 publique : recherche via ipify sur la carte sélectionnée,\ntoutes les 10 minutes. Désactiver arrête les requêtes." });

        var appearance = settings.Graph;
        var draftMaximum = new MaximumTextAppearance { FontFamily = appearance.MaximumText.FontFamily,
            FontSizePixels = appearance.MaximumText.FontSizePixels, Style = appearance.MaximumText.Style, ColorHex = appearance.MaximumText.ColorHex };
        var graphTable = Table(graph, 12, 30);
        var down = new ColorField(appearance.DownColor, appearance.Reception);
        var up = new ColorField(appearance.UpColor, appearance.Sending);
        var background = new ColorField(appearance.BackgroundColor, appearance.Background(settings.Dark), true);
        var gridColor = new ColorField(appearance.GridColor, appearance.Grid(settings.Dark), true);
        Row(graphTable, 0, "Couleur de réception", down);
        Row(graphTable, 1, "Couleur d’envoi", up);
        Row(graphTable, 2, "Fond du graphique", background);
        Row(graphTable, 3, "Couleur de la grille", gridColor);
        var thickness = Number(.5m, 6, (decimal)appearance.LineWidth, .1m); thickness.DecimalPlaces = 1;
        Row(graphTable, 4, "Épaisseur du trait (px)", thickness);
        var lineStyle = Choice("Continu", "Pointillé", "Tirets"); lineStyle.SelectedIndex = appearance.LineStyle;
        Row(graphTable, 5, "Style des courbes", lineStyle);
        var showGrid = new CheckBox { Text = "Afficher la grille", Checked = appearance.ShowGrid, Dock = DockStyle.Fill };
        Row(graphTable, 6, "Grille", showGrid);
        var gridStyle = Choice("Continu", "Pointillé", "Tirets"); gridStyle.SelectedIndex = appearance.GridStyle;
        Row(graphTable, 7, "Style de la grille", gridStyle);
        var fill = new CheckBox { Text = "Colorer sous les courbes", Checked = appearance.FillArea, Dock = DockStyle.Fill };
        Row(graphTable, 8, "Remplissage", fill);
        var fillOpacity = Number(0, 100, appearance.FillOpacityPercent, 1);
        Row(graphTable, 9, "Opacité du remplissage (%)", fillOpacity);
        var showMaximum = new CheckBox { Text = "Maximum", Checked = appearance.ShowMaximum, AutoSize = true };
        var showAverage = new CheckBox { Text = "Moyenne", Checked = appearance.ShowAverage, AutoSize = true };
        var markers = new FlowLayoutPanel { Dock = DockStyle.Fill, WrapContents = false };
        markers.Controls.AddRange([showMaximum, showAverage]);
        Row(graphTable, 10, "Repères de la période", markers);
        var margin = Number(0, 20, appearance.MarginPixels);
        Row(graphTable, 11, "Marge du graphique (px)", margin);
        GraphAppearance ReadAppearance() => new()
        {
            DownColor = down.Value, UpColor = up.Value, BackgroundColor = background.Value, GridColor = gridColor.Value,
            LineWidth = (double)thickness.Value, LineStyle = lineStyle.SelectedIndex, ShowGrid = showGrid.Checked,
            GridStyle = gridStyle.SelectedIndex, FillArea = fill.Checked, FillOpacityPercent = (int)fillOpacity.Value, ShowMaximum = showMaximum.Checked,
            MarginPixels = (int)margin.Value, ShowAverage = showAverage.Checked, MaximumText = draftMaximum
        };
        graph.Controls.Add(new Label { Text = "Aperçu · données d’exemple", Location = new Point(12, 380), AutoSize = true });
        var preview = new GraphPreview(ReadAppearance, () => theme.SelectedIndex == 0) { Location = new Point(12, 404), Size = new Size(476, 70) };
        graph.Controls.Add(preview);
        var rateTable = Table(ratePage, 5, 40);
        var rateBackground = new ColorField(settings.Rates.BackgroundColor, settings.Rates.Background(settings.Graph, settings.Dark), true, "Fond graphique");
        var rateText = new ColorField(settings.Rates.TextColor, settings.Rates.Text(settings.Graph, settings.Dark), true, "Auto (contraste)");
        var draftFont = new RateAppearance { FontFamily = settings.Rates.FontFamily, FontSizePixels = settings.Rates.FontSizePixels, Style = settings.Rates.Style };
        Row(rateTable, 0, "Fond du bandeau", rateBackground);
        Row(rateTable, 1, "Couleur du texte", rateText);
        var chooseFont = new Button { Text = "Choisir la police…", Dock = DockStyle.Fill };
        Row(rateTable, 2, "Police des débits", chooseFont);
        var compact = new CheckBox { Text = "Réduire les marges verticales", Checked = settings.Rates.Compact, Dock = DockStyle.Fill };
        Row(rateTable, 3, "Bandeau compact", compact);
        var smoothing = Choice("Désactivé", "Léger", "Modéré", "Fort");
        smoothing.SelectedIndex = settings.Rates.SmoothingLevel;
        Row(rateTable, 4, "Lissage des valeurs", smoothing);
        var fontDescription = new Label { Location = new Point(12, 227), Size = new Size(476, 30) };
        ratePage.Controls.Add(fontDescription);
        ratePage.Controls.Add(new Label { Location = new Point(12, 272), Size = new Size(476, 80), ForeColor = Color.FromArgb(94, 115, 141),
            Text = "« Fond graphique » reprend automatiquement la couleur du graphique.\nLa police s’applique aux valeurs et aux libellés Réception / Envoi.\nLissage : valeurs stables sous 1 Mo/s, plus réactives au-dessus.\nRéception et envoi séparés. Les mesures restent inchangées." });
        RateAppearance ReadRates() => new()
        {
            BackgroundColor = rateBackground.Value, TextColor = rateText.Value,
            FontFamily = draftFont.FontFamily, FontSizePixels = draftFont.FontSizePixels, Style = draftFont.Style, Compact = compact.Checked,
            SmoothingLevel = smoothing.SelectedIndex
        };
        ratePage.Controls.Add(new Label { Text = "Aperçu · données d’exemple", Location = new Point(12, 366), AutoSize = true });
        var ratePreview = new RatePreview(ReadRates, ReadAppearance, () => theme.SelectedIndex == 0)
            { Location = new Point(12, 392), Size = new Size(476, 48) };
        ratePage.Controls.Add(ratePreview);
        var frameTable = Table(framePage, 4, 40);
        var frameEnabled = new CheckBox { Text = "Afficher le cadre", Checked = settings.Frame.Enabled, Dock = DockStyle.Fill };
        var frameColor = new ColorField(settings.Frame.ColorHex, settings.Frame.Color(settings.Dark), true);
        var frameWidth = Number(.5m, 8, (decimal)settings.Frame.WidthPixels, .5m); frameWidth.DecimalPlaces = 1;
        var frameStyle = Choice("Continu", "Pointillé", "Tirets"); frameStyle.SelectedIndex = settings.Frame.Style;
        Row(frameTable, 0, "Cadre de la fenêtre", frameEnabled);
        Row(frameTable, 1, "Couleur du cadre", frameColor);
        Row(frameTable, 2, "Épaisseur du cadre (px)", frameWidth);
        Row(frameTable, 3, "Style du cadre", frameStyle);
        FrameAppearance ReadFrame() => new() { Enabled = frameEnabled.Checked, ColorHex = frameColor.Value,
            WidthPixels = (double)frameWidth.Value, Style = frameStyle.SelectedIndex };
        framePage.Controls.Add(new Label { Location = new Point(12, 192), Size = new Size(476, 70), ForeColor = Color.FromArgb(94, 115, 141),
            Text = "Le cadre entoure toute la fenêtre, même hors survol.\n« Auto (thème) » suit le thème clair ou sombre.\nL’épaisseur réserve sa place autour du graphique et des débits." });
        framePage.Controls.Add(new Label { Text = "Aperçu · données d’exemple", Location = new Point(12, 278), AutoSize = true });
        var framePreview = new FramePreview(ReadFrame, ReadAppearance, ReadRates, () => theme.SelectedIndex == 0)
            { Location = new Point(12, 307), Size = new Size(476, 160) };
        framePage.Controls.Add(framePreview);
        void RefreshFrame()
        {
            frameColor.UpdateAutomaticColor(new FrameAppearance().Color(theme.SelectedIndex == 0));
            frameColor.Enabled = frameWidth.Enabled = frameStyle.Enabled = frameEnabled.Checked;
            framePreview.Invalidate();
        }
        frameEnabled.CheckedChanged += (_, _) => RefreshFrame();
        frameColor.Changed += (_, _) => RefreshFrame();
        frameWidth.ValueChanged += (_, _) => RefreshFrame();
        frameStyle.SelectedIndexChanged += (_, _) => RefreshFrame();
        var resetFrame = new Button { Text = "Rétablir le cadre par défaut", Location = new Point(12, 482), Size = new Size(256, 28) };
        framePage.Controls.Add(resetFrame);
        resetFrame.Click += (_, _) => { frameEnabled.Checked = true; frameColor.Value = ""; frameWidth.Value = 1; frameStyle.SelectedIndex = 0; RefreshFrame(); };
        RefreshFrame();
        void RefreshRates()
        {
            var graphStyle = ReadAppearance();
            bool dark = theme.SelectedIndex == 0;
            rateBackground.UpdateAutomaticColor(graphStyle.Background(dark));
            rateText.UpdateAutomaticColor(ReadRates().Text(graphStyle, dark));
            fontDescription.Text = $"Police sélectionnée : {draftFont.FontFamily} · {draftFont.FontSizePixels * 72 / 96:0.#} pt";
            using var numbers = draftFont.CreateFont();
            using var captions = draftFont.CreateFont(true);
            using var arrows = new Font("Segoe UI", 18, FontStyle.Bold, GraphicsUnit.Pixel);
            ratePreview.Height = (int)Math.Ceiling(RateRenderer.Measure(numbers, captions, arrows, compact.Checked).Height * ratePreview.DeviceDpi / 96f);
            ratePreview.Invalidate();
            framePreview.Invalidate();
        }
        rateBackground.Changed += (_, _) => RefreshRates();
        rateText.Changed += (_, _) => RefreshRates();
        compact.CheckedChanged += (_, _) => RefreshRates();
        chooseFont.Click += (_, _) =>
        {
            using var currentFont = draftFont.CreateFont();
            using var picker = new FontDialog { Font = currentFont, MinSize = 6, MaxSize = 18, FontMustExist = true, ShowEffects = true, ShowColor = false };
            if (picker.ShowDialog(this) != DialogResult.OK) return;
            draftFont.FontFamily = picker.Font.Name;
            draftFont.FontSizePixels = picker.Font.SizeInPoints * 96 / 72;
            draftFont.Style = (int)picker.Font.Style;
            draftFont.Normalize();
            RefreshRates();
        };
        var resetRates = new Button { Text = "Rétablir le bandeau par défaut", Location = new Point(12, 470), Size = new Size(256, 30) };
        ratePage.Controls.Add(resetRates);
        resetRates.Click += (_, _) =>
        {
            draftFont = new RateAppearance();
            compact.Checked = false;
            smoothing.SelectedIndex = 1;
            rateBackground.Value = ""; rateText.Value = "";
            RefreshRates();
        };
        RefreshRates();
        void RefreshPreview()
        {
            bool dark = theme.SelectedIndex == 0;
            background.UpdateAutomaticColor(new GraphAppearance().Background(dark));
            gridColor.UpdateAutomaticColor(new GraphAppearance().Grid(dark));
            gridStyle.Enabled = gridColor.Enabled = showGrid.Checked;
            fillOpacity.Enabled = fill.Checked;
            preview.Invalidate();
            RefreshFrame();
            RefreshRates();
        }
        foreach (var color in new[] { down, up, background, gridColor }) color.Changed += (_, _) => RefreshPreview();
        thickness.ValueChanged += (_, _) => RefreshPreview();
        margin.ValueChanged += (_, _) => RefreshPreview();
        fillOpacity.ValueChanged += (_, _) => RefreshPreview();
        lineStyle.SelectedIndexChanged += (_, _) => RefreshPreview();
        gridStyle.SelectedIndexChanged += (_, _) => RefreshPreview();
        showGrid.CheckedChanged += (_, _) => RefreshPreview();
        fill.CheckedChanged += (_, _) => RefreshPreview();
        showMaximum.CheckedChanged += (_, _) => RefreshPreview();
        showAverage.CheckedChanged += (_, _) => RefreshPreview();
        theme.SelectedIndexChanged += (_, _) => RefreshPreview();
        var reset = new Button { Text = "Rétablir l’apparence par défaut", Location = new Point(12, 484), Size = new Size(256, 28) };
        graph.Controls.Add(reset);
        reset.Click += (_, _) =>
        {
            var defaults = new GraphAppearance();
            down.Value = defaults.DownColor; up.Value = defaults.UpColor;
            background.Value = defaults.BackgroundColor; gridColor.Value = defaults.GridColor;
            thickness.Value = (decimal)defaults.LineWidth; lineStyle.SelectedIndex = defaults.LineStyle;
            showGrid.Checked = defaults.ShowGrid; gridStyle.SelectedIndex = defaults.GridStyle;
            fill.Checked = defaults.FillArea; fillOpacity.Value = defaults.FillOpacityPercent;
            showMaximum.Checked = defaults.ShowMaximum;
            showAverage.Checked = defaults.ShowAverage;
            margin.Value = defaults.MarginPixels;
            RefreshPreview();
        };
        RefreshPreview();
        var maximumTable = Table(maximumPage, 2, 40);
        var maximumFont = new Button { Text = "Choisir la police…", Dock = DockStyle.Fill };
        var maximumColor = new ColorField(draftMaximum.ColorHex, appearance.Reception, true, "Couleur du pic");
        Row(maximumTable, 0, "Police du texte Max", maximumFont);
        Row(maximumTable, 1, "Couleur du texte", maximumColor);
        var maximumDescription = new Label { Location = new Point(12, 111), Size = new Size(476, 35) };
        maximumPage.Controls.Add(maximumDescription);
        maximumPage.Controls.Add(new Label { Location = new Point(12, 159), Size = new Size(476, 78), ForeColor = Color.FromArgb(94, 115, 141),
            Text = "Choisissez la famille, la taille et le style dans le sélecteur de police.\n« Couleur du pic » reprend la couleur de réception ou d’envoi.\nLe texte s’adapte à la police ; la ligne conserve la couleur du pic." });
        maximumPage.Controls.Add(new Label { Text = "Aperçu · données d’exemple", Location = new Point(12, 259), AutoSize = true });
        GraphAppearance MaximumPreviewAppearance()
        {
            var style = ReadAppearance(); style.ShowMaximum = true; return style;
        }
        var maximumPreview = new GraphPreview(MaximumPreviewAppearance, () => theme.SelectedIndex == 0)
            { Location = new Point(12, 287), Size = new Size(476, 160) };
        maximumPage.Controls.Add(maximumPreview);
        void RefreshMaximum()
        {
            maximumDescription.Text = $"Police sélectionnée : {draftMaximum.FontFamily} · {draftMaximum.FontSizePixels * 72 / 96:0.#} pt";
            maximumColor.UpdateAutomaticColor(ReadAppearance().Reception);
            maximumPreview.Invalidate(); RefreshPreview();
        }
        maximumColor.Changed += (_, _) => { draftMaximum.ColorHex = maximumColor.Value; RefreshMaximum(); };
        maximumFont.Click += (_, _) =>
        {
            using var current = draftMaximum.CreateFont();
            using var picker = new FontDialog { Font = current, MinSize = 6, MaxSize = 18, FontMustExist = true, ShowEffects = true, ShowColor = false };
            if (picker.ShowDialog(this) != DialogResult.OK) return;
            draftMaximum.FontFamily = picker.Font.Name; draftMaximum.FontSizePixels = picker.Font.SizeInPoints * 96 / 72;
            draftMaximum.Style = (int)picker.Font.Style; draftMaximum.Normalize(); RefreshMaximum();
        };
        var maximumReset = new Button { Text = "Rétablir le texte Max par défaut", Location = new Point(12, 466), Size = new Size(256, 30) };
        maximumPage.Controls.Add(maximumReset);
        maximumReset.Click += (_, _) => { draftMaximum = new MaximumTextAppearance(); maximumColor.Value = ""; RefreshMaximum(); };
        tabs.SelectedIndexChanged += (_, _) => { if (tabs.SelectedTab == maximumPage) RefreshMaximum(); };
        RefreshMaximum();
        var storageTable = Table(storagePage, 2, 40);
        var storeEnabled = new CheckBox { Text = "Conserver chaque mesure", Checked = settings.Storage.Enabled, Dock = DockStyle.Fill };
        var retention = Number(1, 90, settings.Storage.RetentionDays);
        Row(storageTable, 0, "Historique SQLite", storeEnabled);
        Row(storageTable, 1, "Conservation (jours)", retention);
        retention.Enabled = storeEnabled.Checked;
        storeEnabled.CheckedChanged += (_, _) => retention.Enabled = storeEnabled.Checked;
        storagePage.Controls.Add(new Label { Location = new Point(12, 112), Size = new Size(476, 155), ForeColor = Color.FromArgb(94, 115, 141),
            Text = "Toutes les mesures sont conservées, à la fréquence configurée.\n\nLes écritures sont regroupées toutes les 30 secondes environ,\nen arrière-plan, avec un tampon borné.\n\nDonnées : horodatage, interface, débits, volumes et durée mesurée.\nLe contenu du trafic n’est pas enregistré." });
        storagePage.Controls.Add(new Label { Text = "Base locale :", Location = new Point(12, 282), AutoSize = true });
        storagePage.Controls.Add(new TextBox { Text = HistorySettings.DatabasePath, ReadOnly = true, Location = new Point(12, 309), Size = new Size(476, 28) });
        var storageInfo = new Label { Location = new Point(12, 353), Size = new Size(476, 100), Text = storageStatus?.Invoke() ?? "État disponible dans l’application en fonctionnement." };
        storagePage.Controls.Add(storageInfo);
        tabs.SelectedIndexChanged += (_, _) => { if (tabs.SelectedTab == storagePage && storageStatus is not null) storageInfo.Text = storageStatus(); };
        var save = new Button { Text = "Enregistrer", Location = new Point(402, 639), Size = new Size(134, 34), BackColor = Color.FromArgb(21, 110, 137), ForeColor = Color.White, FlatStyle = FlatStyle.Flat };
        var cancel = new Button { Text = "Annuler", Location = new Point(288, 639), Size = new Size(104, 34), DialogResult = DialogResult.Cancel };
        Controls.AddRange([save, cancel]);
        AcceptButton = save; CancelButton = cancel;
        save.Click += (_, _) =>
        {
            var id = ((AdapterChoice)adapter.SelectedItem!).Id;
            MeasurementChanged = settings.AdapterId != id;
            settings.AdapterId = id;
            settings.IntervalMs = (int)interval.Value;
            settings.HistorySeconds = (int)Math.Round(history.Value * 60);
            settings.Bits = units.SelectedIndex == 1;
            settings.Dark = theme.SelectedIndex == 0;
            settings.OpacityPercent = (int)opacity.Value;
            settings.FixedScaleMbps = (double)scale.Value;
            settings.AlwaysOnTop = onTop.Checked;
            settings.StartHidden = !showAtStartup.Checked;
            settings.SnapToEdges = snap.Checked;
            settings.ShowPublicIpv4 = showPublicIpv4.Checked;
            settings.Graph = ReadAppearance();
            settings.Rates = ReadRates();
            settings.Frame = ReadFrame();
            settings.Storage.Enabled = storeEnabled.Checked;
            settings.Storage.RetentionDays = (int)retention.Value;
            if (startup is not null && startWithWindows.Checked != startsWithWindows)
            {
                try { startup.Set(startWithWindows.Checked); }
                catch (Exception ex) when (ex is System.Security.SecurityException or UnauthorizedAccessException or IOException)
                { MessageBox.Show(this, $"Impossible de modifier le lancement avec Windows :\n{ex.Message}", "MiniDébit", MessageBoxButtons.OK, MessageBoxIcon.Warning); }
            }
            DialogResult = DialogResult.OK;
        };
    }
}

internal sealed class ColorField : UserControl
{
    private readonly Button button = new() { Dock = DockStyle.Fill, FlatStyle = FlatStyle.Flat };
    private readonly CheckBox? automatic;
    private string hex;
    public event EventHandler? Changed;
    [System.ComponentModel.DesignerSerializationVisibility(System.ComponentModel.DesignerSerializationVisibility.Hidden)]
    public string Value
    {
        get => automatic?.Checked == true ? "" : hex;
        set
        {
            if (!string.IsNullOrEmpty(value)) hex = value;
            if (automatic is not null) automatic.Checked = string.IsNullOrEmpty(value);
            UpdateSwatch(); Changed?.Invoke(this, EventArgs.Empty);
        }
    }
    public ColorField(string value, Color fallback, bool allowAutomatic = false, string automaticLabel = "Auto (thème)")
    {
        Dock = DockStyle.Fill;
        hex = string.IsNullOrEmpty(value) ? $"#{fallback.R:X2}{fallback.G:X2}{fallback.B:X2}" : value;
        Controls.Add(button);
        if (allowAutomatic)
        {
            automatic = new CheckBox { Text = automaticLabel, Dock = DockStyle.Right, Width = 134, Checked = string.IsNullOrEmpty(value) };
            automatic.CheckedChanged += (_, _) => { UpdateSwatch(); Changed?.Invoke(this, EventArgs.Empty); };
            Controls.Add(automatic);
        }
        button.Click += (_, _) =>
        {
            using var dialog = new ColorDialog { Color = GraphAppearance.Resolve(hex, fallback), FullOpen = true };
            if (dialog.ShowDialog(this) != DialogResult.OK) return;
            Value = $"#{dialog.Color.R:X2}{dialog.Color.G:X2}{dialog.Color.B:X2}";
        };
        UpdateSwatch();
    }
    public void UpdateAutomaticColor(Color color)
    {
        if (automatic?.Checked != true) return;
        hex = $"#{color.R:X2}{color.G:X2}{color.B:X2}";
        UpdateSwatch();
    }
    private void UpdateSwatch()
    {
        var color = GraphAppearance.Resolve(hex, Color.Black);
        button.BackColor = color;
        button.ForeColor = color.GetBrightness() > .55 ? Color.Black : Color.White;
        button.Text = hex;
    }
}
