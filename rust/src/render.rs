//! Dessin du widget, en pixels logiques (la surface applique l'échelle de l'écran).
//! Reprend à l'identique la mise en page de la version C#.

use crate::gdip::{self, ALIGN_CENTER, ALIGN_FAR, ALIGN_NEAR, Font, Format, Graphics, Path, Pen, PointF, RectF, point, rect};
use crate::monitor::{Sample, TrafficAverage, TrafficPeak};
use crate::settings::{GraphAppearance, Rgb, Settings, resolve};
use crate::units;

/// Rayon des angles de la fenêtre, en pixels logiques.
pub const CORNER_RADIUS: f32 = 16.0;

pub struct Fonts {
    title: Font,
    small: Font,
    rate: Font,
    label: Font,
    arrow: Font,
    statistic: Font,
}

impl Fonts {
    pub fn new(settings: &Settings) -> Fonts {
        let rates = &settings.rates;
        let text = &settings.graph.maximum_text;
        Fonts {
            title: Font::new("Segoe UI", 12.0, gdip::STYLE_BOLD, gdip::STYLE_BOLD),
            small: Font::new("Segoe UI", 10.0, gdip::STYLE_REGULAR, gdip::STYLE_REGULAR),
            rate: Font::new(&rates.font_family, rates.font_size_pixels.clamp(8.0, 24.0) as f32, rates.style, gdip::STYLE_BOLD),
            label: Font::new(&rates.font_family, (rates.font_size_pixels * 0.5).clamp(7.0, 12.0) as f32, rates.style, gdip::STYLE_BOLD),
            arrow: Font::new("Segoe UI", 18.0, gdip::STYLE_BOLD, gdip::STYLE_BOLD),
            statistic: Font::new(&text.font_family, text.font_size_pixels.clamp(8.0, 24.0) as f32, text.style, gdip::STYLE_REGULAR),
        }
    }
}

/// Tout ce que le dessin d'une image du widget doit connaître.
pub struct Scene<'a> {
    pub settings: &'a Settings,
    pub samples: &'a [Sample],
    pub current: Sample,
    pub displayed_down: f64,
    pub displayed_up: f64,
    pub scale: f64,
    pub peak: TrafficPeak,
    pub average: TrafficAverage,
    pub header: bool,
    /// Affichage réduit : seul le bandeau des débits est dessiné, sur toute la fenêtre.
    pub reduced: bool,
    /// Bouton survolé du bandeau : 0 paramètres, 1 masquer, 2 quitter ; -1 aucun.
    pub hover: i32,
    pub caption: &'a str,
    pub width: f32,
    pub height: f32,
}

pub struct Palette {
    pub foreground: Rgb,
    pub muted: Rgb,
    grid: Rgb,
}

impl Palette {
    pub fn new(dark: bool) -> Palette {
        if dark {
            Palette { foreground: Rgb::new(233, 240, 250), muted: Rgb::new(145, 161, 184), grid: Rgb::new(42, 53, 70) }
        } else {
            Palette { foreground: Rgb::new(27, 42, 61), muted: Rgb::new(94, 115, 141), grid: Rgb::new(215, 226, 239) }
        }
    }
}

fn right(r: &RectF) -> f32 {
    r.X + r.Width
}

fn bottom(r: &RectF) -> f32 {
    r.Y + r.Height
}

/// Style de trait des réglages : 0 continu, 1 pointillé, 2 tirets.
pub fn dash(style: i32) -> i32 {
    match style {
        1 => gdip::DASH_DOT,
        2 => gdip::DASH_DASH,
        _ => gdip::DASH_SOLID,
    }
}

pub fn paint(g: &Graphics, fonts: &Fonts, scene: &Scene) {
    let settings = scene.settings;
    let (graph, dark) = (&settings.graph, settings.dark);
    let palette = Palette::new(dark);
    let (w, h) = (scene.width, scene.height);
    g.fill_rect(graph.background(dark).opaque(), rect(0.0, 0.0, w, h));
    if scene.reduced {
        // Ni en-tête, ni graphique : le bandeau des débits occupe la fenêtre, cadre compris.
        let inset = settings.frame.inset();
        let layout = RateLayout::measure(fonts, settings.rates.compact);
        let band = rect(inset, inset, w - 2.0 * inset, h - 2.0 * inset);
        g.fill_rect(settings.rates.background(graph, dark).opaque(), band);
        rates(
            g,
            rect(inset, ((h - layout.height) / 2.0).max(inset), w - 2.0 * inset, layout.height),
            &units::rate(scene.displayed_down, settings.bits),
            &units::rate(scene.displayed_up, settings.bits),
            settings,
            fonts,
            &layout,
        );
        if scene.header {
            // Poignée de redimensionnement en largeur, au survol.
            g.draw_line(&Pen::new(palette.muted.opaque(), 1.0), w - 12.0, h - 7.0, w - 7.0, h - 12.0);
        }
        frame(g, rect(0.0, 0.0, w, h), settings);
        return;
    }
    if scene.header {
        g.fill_ellipse(graph.reception().opaque(), rect(13.0, 14.0, 6.0, 6.0));
        header_text(g, "MINIDÉBIT", &fonts.title, palette.foreground, rect(25.0, 8.0, 105.0, 20.0), ALIGN_NEAR);
        header_text(g, scene.caption, &fonts.small, palette.muted, rect(13.0, 30.0, w - 26.0, 16.0), ALIGN_NEAR);
        for (index, glyph) in ["⚙", "−", "×"].into_iter().enumerate() {
            let x = w - 81.0 + index as f32 * 26.0;
            if scene.hover == index as i32 {
                let highlight = if index == 2 { Rgb::new(175, 58, 74) } else { palette.grid };
                g.fill_rect(highlight.opaque(), rect(x, 7.0, 24.0, 22.0));
            }
            header_text(g, glyph, &fonts.title, palette.muted, rect(x, 6.0, 24.0, 22.0), ALIGN_CENTER);
        }
    }
    let inset = settings.frame.inset();
    let graph_margin = graph.margin_pixels as f32;
    let margin = graph_margin + inset + 10.0;
    let rate_layout = RateLayout::measure(fonts, settings.rates.compact);
    let rate_height = rate_layout.height;
    let header_height = if scene.header { 48.0 } else { 0.0 };
    // Dans un petit widget à grandes polices, la marge verticale cède la place au graphique.
    let vertical_margin = graph_margin.min(((h - header_height - rate_height - 16.0 - 2.0 * inset) / 2.0).max(0.0));
    let statistics_height =
        if graph.show_maximum || graph.show_average { (fonts.statistic.height() + 10.0).max(24.0) } else { 0.0 };
    statistics(
        g,
        rect(margin + 24.0, header_height + inset + 8.0, w - 2.0 * margin - 24.0, statistics_height),
        graph,
        dark,
        &fonts.statistic,
        scene.peak,
        scene.average,
        settings.bits,
    );
    let chart_top = header_height + inset + statistics_height + 16.0;
    let chart_left = inset + graph_margin + 3.0 + axis_width(g, scene.scale, settings.bits, &fonts.small);
    let chart = rect(
        chart_left,
        chart_top,
        w - margin - chart_left,
        (h - chart_top - rate_height - inset - 12.0 - vertical_margin).max(1.0),
    );
    backdrop(g, chart, graph, dark);
    series(g, chart, scene, false, graph.sending());
    series(g, chart, scene, true, graph.reception());
    guides(g, chart, graph, scene.peak, scene.average, scene.scale);
    axes(g, chart, scene.scale, settings.bits, palette.muted, &fonts.small);
    rates(
        g,
        rect(inset, h - rate_height - inset, w - 2.0 * inset, rate_height),
        &units::rate(scene.displayed_down, settings.bits),
        &units::rate(scene.displayed_up, settings.bits),
        settings,
        fonts,
        &rate_layout,
    );
    if scene.header {
        // Poignée de redimensionnement, dans le coin inférieur droit.
        g.draw_line(&Pen::new(palette.muted.opaque(), 1.0), w - 12.0, h - 7.0, w - 7.0, h - 12.0);
    }
    frame(g, rect(0.0, 0.0, w, h), settings);
}

fn header_text(g: &Graphics, value: &str, font: &Font, color: Rgb, bounds: RectF, align: i32) {
    let format = Format::new().align(align, ALIGN_CENTER).single_line_ellipsis();
    g.draw_text(value, font, color.opaque(), bounds, &format);
}

/// Pastilles « Max » et « Moyenne », dans une bande au-dessus des courbes.
#[allow(clippy::too_many_arguments)]
fn statistics(g: &Graphics, bounds: RectF, graph: &GraphAppearance, dark: bool, font: &Font, peak: TrafficPeak, average: TrafficAverage, bits: bool) {
    let count = graph.show_maximum as i32 + graph.show_average as i32;
    if count == 0 {
        return;
    }
    let gap = 6.0;
    let width = ((bounds.Width - gap * (count - 1) as f32) / count as f32).min(220.0);
    let mut left = bounds.X + (bounds.Width - width * count as f32 - gap * (count - 1) as f32) / 2.0;
    let badge = |rectangle: RectF, caption: &str, value: &str, color: Rgb| {
        g.fill_path(color.argb(if dark { 35 } else { 16 }), &Path::round(rectangle, rectangle.Height / 2.0));
        let format = Format::typographic().single_line_with_trailing_spaces();
        let caption_width = g.measure(caption, font, Some(&format)).0;
        let total = caption_width + g.measure(value, font, Some(&format)).0;
        let state = g.save();
        g.clip(rectangle);
        // Le texte se réduit s'il ne tient pas dans la pastille.
        let fit = ((rectangle.Width - 12.0) / total.max(1.0)).min(1.0);
        g.translate(rectangle.X + (rectangle.Width - total * fit) / 2.0, rectangle.Y + (rectangle.Height - font.height() * fit) / 2.0);
        g.scale(fit);
        let muted = if dark { Rgb::new(165, 181, 202) } else { Rgb::new(94, 115, 145) };
        g.draw_text_at(caption, font, muted.opaque(), 0.0, 0.0, &format);
        g.draw_text_at(value, font, color.opaque(), caption_width, 0.0, &format);
        g.restore(state);
    };
    if graph.show_maximum {
        let curve = if peak.reception { graph.reception() } else { graph.sending() };
        badge(
            rect(left, bounds.Y, width, bounds.Height),
            "Max : ",
            &units::rate(peak.rate, bits),
            resolve(&graph.maximum_text.color_hex, curve),
        );
        left += width + gap;
    }
    if graph.show_average {
        badge(
            rect(left, bounds.Y, width, bounds.Height),
            if bounds.Width < 360.0 { "Moy. : " } else { "Moyenne : " },
            &units::rate(average.down + average.up, bits),
            graph.reception(),
        );
    }
}

/// Place nécessaire aux graduations : toutes sont mesurées, car une valeur intermédiaire
/// à décimale peut être plus large que celle du haut.
fn axis_width(g: &Graphics, scale: f64, bits: bool, font: &Font) -> f32 {
    let format = Format::typographic();
    let widest = units::axis_labels(scale, bits, 4, units::decimal_separator())
        .iter()
        .map(|label| g.measure(label, font, Some(&format)).0)
        .fold(0.0f32, f32::max);
    widest.ceil() + 3.0
}

fn axes(g: &Graphics, chart: RectF, scale: f64, bits: bool, muted: Rgb, font: &Font) {
    let format = Format::typographic().align(ALIGN_FAR, ALIGN_CENTER);
    let ticks = if chart.Height < 65.0 { 2 } else { 4 };
    for (i, label) in units::axis_labels(scale, bits, ticks, units::decimal_separator()).iter().enumerate() {
        let y = chart.Y + chart.Height * i as f32 / ticks as f32 - 8.0;
        g.draw_text(label, font, muted.opaque(), rect(0.0, y, chart.X - 3.0, 16.0), &format);
    }
    let axis = Pen::new(muted.argb(110), 0.7);
    g.draw_line(&axis, chart.X, chart.Y, chart.X, bottom(&chart));
    g.draw_line(&axis, chart.X, bottom(&chart), right(&chart), bottom(&chart));
}

fn backdrop(g: &Graphics, chart: RectF, graph: &GraphAppearance, dark: bool) {
    g.fill_rect(graph.background(dark).opaque(), chart);
    if !graph.show_grid {
        return;
    }
    let grid = Pen::new(graph.grid(dark).opaque(), 0.6).dash(dash(graph.grid_style));
    for i in 0..=4 {
        let y = chart.Y + chart.Height * i as f32 / 4.0;
        g.draw_line(&grid, chart.X, y, right(&chart), y);
    }
    for i in 0..=8 {
        let x = chart.X + chart.Width * i as f32 / 8.0;
        g.draw_line(&grid, x, chart.Y, x, bottom(&chart));
    }
}

fn series(g: &Graphics, chart: RectF, scene: &Scene, download: bool, color: Rgb) {
    if scene.samples.len() < 2 {
        return;
    }
    let period = scene.settings.history_seconds as f64;
    let mut points: Vec<PointF> = Vec::with_capacity(scene.samples.len());
    let mut previous: Option<&Sample> = None;
    for sample in scene.samples {
        // La courbe est coupée là où rien n'a été mesuré, au lieu de relier les deux côtés.
        if previous.is_some_and(|before| sample.follows_gap(before)) {
            curve(g, chart, &points, color, &scene.settings.graph);
            points.clear();
        }
        let x = right(&chart) - ((scene.current.time - sample.time) / period * chart.Width as f64) as f32;
        let rate = if download { sample.down } else { sample.up };
        let y = bottom(&chart) - (rate / scene.scale).clamp(0.0, 1.0) as f32 * chart.Height;
        points.push(point(x.clamp(chart.X, right(&chart)), y));
        previous = Some(sample);
    }
    curve(g, chart, &points, color, &scene.settings.graph);
}

fn curve(g: &Graphics, chart: RectF, points: &[PointF], color: Rgb, graph: &GraphAppearance) {
    let (Some(first), Some(last)) = (points.first(), points.last()) else { return };
    if points.len() < 2 {
        return;
    }
    let state = g.save();
    // Un trait épais reste dans le graphique, même pour un pic au maximum.
    g.clip(chart);
    if graph.fill_area && graph.fill_opacity_percent > 0 {
        let path = Path::new();
        path.add_lines(points);
        path.add_line(*last, point(last.X, bottom(&chart)));
        path.add_line(point(last.X, bottom(&chart)), point(first.X, bottom(&chart)));
        path.close();
        g.fill_path(color.argb((graph.fill_opacity_percent as f64 * 2.55).round() as u8), &path);
    }
    let line = Pen::new(color.opaque(), graph.line_width as f32).dash(dash(graph.line_style)).round_join();
    g.draw_lines(&line, points);
    g.restore(state);
}

/// Repères horizontaux du maximum et de la moyenne ; masqués s'ils sortent de l'échelle.
fn guides(g: &Graphics, chart: RectF, graph: &GraphAppearance, peak: TrafficPeak, average: TrafficAverage, scale: f64) {
    if scale <= 0.0 {
        return;
    }
    let line = |value: f64, color: Rgb| {
        if value > scale {
            return;
        }
        let y = bottom(&chart) - (value / scale).clamp(0.0, 1.0) as f32 * chart.Height;
        g.draw_line(&Pen::new(color.argb(180), 1.0).dash_pattern(&[5.0, 4.0]), chart.X, y, right(&chart), y);
    };
    if graph.show_maximum {
        line(peak.rate, if peak.reception { graph.reception() } else { graph.sending() });
    }
    if graph.show_average && average.seconds > 0.0 {
        line(average.down + average.up, graph.reception());
    }
}

struct RateLayout {
    height: f32,
    number_top: f32,
    number_height: f32,
    caption_top: f32,
    caption_height: f32,
}

impl RateLayout {
    fn measure(fonts: &Fonts, compact: bool) -> RateLayout {
        let number_height = fonts.rate.height().max(fonts.arrow.height()).ceil();
        let caption_height = fonts.label.height().ceil();
        if compact {
            return RateLayout {
                height: number_height + caption_height + 4.0,
                number_top: 2.0,
                number_height,
                caption_top: 2.0 + number_height,
                caption_height,
            };
        }
        let number_height = number_height.max(27.0);
        let caption_height = caption_height.max(13.0);
        let caption_top = (4.0 + fonts.rate.height()).max(28.0);
        RateLayout { height: (caption_top + caption_height + 7.0).max(48.0), number_top: 4.0, number_height, caption_top, caption_height }
    }
}

/// Bandeau inférieur : débits de réception et d'envoi.
fn rates(g: &Graphics, bounds: RectF, down: &str, up: &str, settings: &Settings, fonts: &Fonts, layout: &RateLayout) {
    let (appearance, graph, dark) = (&settings.rates, &settings.graph, settings.dark);
    g.fill_rect(appearance.background(graph, dark).opaque(), bounds);
    let text = appearance.text(graph, dark, false);
    let caption = appearance.text(graph, dark, true);
    let (x, y, w) = (bounds.X, bounds.Y, bounds.Width);
    let compact = appearance.compact;
    let divider = Pen::new(text.argb(65), 1.0);
    g.draw_line(&divider, x + w / 2.0, y + if compact { 2.0 } else { 7.0 }, x + w / 2.0, y + layout.height - if compact { 2.0 } else { 11.0 });
    let cell = |left: f32, value: &str, label: &str, color: Rgb, download: bool| {
        let diameter = (if compact { 28.0f32 } else { 38.0 }).min(layout.height - 8.0);
        let (center_x, center_y) = (left + 12.0 + diameter / 2.0, y + layout.height / 2.0);
        g.fill_ellipse(color.argb(if dark { 35 } else { 20 }), rect(center_x - diameter / 2.0, center_y - diameter / 2.0, diameter, diameter));
        let arrow = Pen::new(color.opaque(), (diameter / 16.0).max(1.5)).round_caps().round_join();
        let sign = if download { 1.0 } else { -1.0 };
        let length = diameter * 0.18;
        g.draw_line(&arrow, center_x, center_y - sign * length, center_x, center_y + sign * length);
        g.draw_lines(&arrow, &[point(center_x - length, center_y), point(center_x, center_y + sign * length), point(center_x + length, center_y)]);
        let text_x = left + diameter + 23.0;
        let text_width = (w / 2.0 - diameter - 33.0).max(1.0);
        let value_color = if appearance.text_color.is_empty() { color } else { text };
        fitted_text(g, value, &fonts.rate, value_color, rect(text_x, y + layout.number_top, text_width, layout.number_height));
        fitted_text(g, label, &fonts.label, caption, rect(text_x, y + layout.caption_top, text_width, layout.caption_height));
    };
    cell(x, down, "RÉCEPTION", graph.reception(), true);
    cell(x + w / 2.0, up, "ENVOI", graph.sending(), false);
}

/// Texte réduit en proportion s'il est plus large que la place disponible.
fn fitted_text(g: &Graphics, value: &str, font: &Font, color: Rgb, bounds: RectF) {
    let format = Format::new().align(ALIGN_NEAR, ALIGN_CENTER).single_line_ellipsis();
    let fit = (bounds.Width / g.measure(value, font, None).0.max(1.0)).min(1.0);
    let state = g.save();
    g.translate(bounds.X, bounds.Y + bounds.Height * (1.0 - fit) / 2.0);
    g.scale(fit);
    g.draw_text(value, font, color.opaque(), rect(0.0, 0.0, bounds.Width / fit, bounds.Height), &format);
    g.restore(state);
}

pub fn frame(g: &Graphics, bounds: RectF, settings: &Settings) {
    let frame = &settings.frame;
    if !frame.enabled {
        return;
    }
    let width = frame.width_pixels as f32;
    let pen = Pen::new(frame.color(settings.dark).opaque(), width).dash(dash(frame.style));
    let shape = rect(bounds.X + width / 2.0, bounds.Y + width / 2.0, (bounds.Width - width).max(1.0), (bounds.Height - width).max(1.0));
    g.draw_path(&pen, &Path::round(shape, (CORNER_RADIUS - width / 2.0).max(1.0)));
}

/// Hauteur du widget en affichage réduit : le bandeau des débits et le cadre, en pixels logiques.
pub fn reduced_height(fonts: &Fonts, settings: &Settings) -> f32 {
    (RateLayout::measure(fonts, settings.rates.compact).height + 2.0 * settings.frame.inset()).ceil()
}

/// Hauteur du bandeau des débits pour ces réglages, en pixels logiques.
pub fn rate_band_height(fonts: &Fonts, compact: bool) -> f32 {
    RateLayout::measure(fonts, compact).height
}

fn sample_points(chart: &RectF, values: &[f32]) -> Vec<PointF> {
    let step = chart.Width / (values.len() - 1) as f32;
    values.iter().enumerate().map(|(i, value)| point(chart.X + i as f32 * step, bottom(chart) - value * chart.Height)).collect()
}

/// Aperçu du graphique (onglets Graphique et Texte Max), sur des données d'exemple.
pub fn preview_graph(g: &Graphics, fonts: &Fonts, settings: &Settings, force_maximum: bool, width: f32, height: f32) {
    let mut style = settings.graph.clone();
    style.show_maximum |= force_maximum;
    let dark = settings.dark;
    let margin = style.margin_pixels as f32 + 1.0;
    g.clear(style.background(dark).opaque());
    let badge_height = if style.show_maximum || style.show_average { 28.0 } else { 0.0 };
    let chart = rect(margin, margin + badge_height, width - 2.0 * margin, (height - 2.0 * margin - badge_height).max(1.0));
    backdrop(g, chart, &style, dark);
    let up = [0.04, 0.06, 0.08, 0.3, 0.12, 0.07, 0.1, 0.24, 0.06, 0.08, 0.16, 0.04, 0.07];
    let down = [0.07, 0.12, 0.06, 0.62, 0.24, 0.16, 0.08, 0.44, 0.18, 0.09, 0.8, 0.18, 0.1];
    curve(g, chart, &sample_points(&chart, &up), style.sending(), &style);
    curve(g, chart, &sample_points(&chart, &down), style.reception(), &style);
    let peak = TrafficPeak { rate: 80_000.0, reception: true };
    let average = TrafficAverage { down: 27_000.0, up: 11_000.0, seconds: 60.0 };
    statistics(g, rect(margin, margin, chart.Width, 24.0), &style, dark, &fonts.statistic, peak, average, false);
    guides(g, chart, &style, peak, average, 100_000.0);
}

/// Aperçu du bandeau des débits (onglet Débits).
pub fn preview_rates(g: &Graphics, fonts: &Fonts, settings: &Settings, width: f32, height: f32) {
    let layout = RateLayout::measure(fonts, settings.rates.compact);
    rates(g, rect(0.0, 0.0, width, height), &units::rate(22_100.0, false), &units::rate(7_700.0, false), settings, fonts, &layout);
}

/// Aperçu du cadre autour du graphique et du bandeau (onglet Cadre).
pub fn preview_frame(g: &Graphics, fonts: &Fonts, settings: &Settings, width: f32, height: f32) {
    let (style, dark) = (&settings.graph, settings.dark);
    g.clear(if dark { Rgb::new(20, 26, 36) } else { Rgb::new(246, 249, 253) }.opaque());
    let inset = settings.frame.inset();
    let layout = RateLayout::measure(fonts, settings.rates.compact);
    let margin = inset + style.margin_pixels as f32;
    let chart = rect(margin, margin, width - 2.0 * margin, (height - 2.0 * margin - layout.height).max(1.0));
    backdrop(g, chart, style, dark);
    curve(g, chart, &sample_points(&chart, &[0.05, 0.12, 0.08, 0.35, 0.15, 0.06, 0.25, 0.09]), style.sending(), style);
    curve(g, chart, &sample_points(&chart, &[0.08, 0.3, 0.1, 0.65, 0.24, 0.4, 0.12, 0.2]), style.reception(), style);
    if style.show_average && chart.Height >= 6.0 && chart.Width >= 12.0 {
        // Petits triangles de moyenne sur les bords, comme dans l'aperçu de la version C#.
        for (rate, color, reception) in [(18_000.0f32, style.reception(), true), (9_000.0, style.sending(), false)] {
            let y = (bottom(&chart) - (rate / 100_000.0).clamp(0.0, 1.0) * chart.Height).clamp(chart.Y + 3.0, bottom(&chart) - 3.0);
            let (tip, edge) = if reception { (chart.X + 6.0, chart.X + 0.5) } else { (right(&chart) - 6.0, right(&chart) - 0.5) };
            let marker = Path::new();
            marker.add_lines(&[point(edge, y - 3.0), point(tip, y), point(edge, y + 3.0)]);
            marker.close();
            g.fill_path(color.opaque(), &marker);
        }
    }
    let band = rect(inset, height - inset - layout.height, width - 2.0 * inset, layout.height);
    rates(g, band, &units::rate(22_100.0, false), &units::rate(7_700.0, false), settings, fonts, &layout);
    frame(g, rect(0.0, 0.0, width, height), settings);
}

/// Arrondit les angles d'une image à alpha prémultiplié, avec un bord lissé : la fenêtre
/// à transparence par pixel n'a ainsi pas les angles crénelés d'une région Windows.
pub fn round_corners(pixels: &mut [u8], width: usize, height: usize, radius: f32) {
    let reach = (radius.ceil() as usize).min(width / 2).min(height / 2);
    for y in 0..reach {
        for x in 0..reach {
            let (dx, dy) = (radius - (x as f32 + 0.5), radius - (y as f32 + 0.5));
            let coverage = (radius + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
            if coverage >= 1.0 {
                continue;
            }
            for (px, py) in [(x, y), (width - 1 - x, y), (x, height - 1 - y), (width - 1 - x, height - 1 - y)] {
                let at = (py * width + px) * 4;
                for channel in &mut pixels[at..at + 4] {
                    *channel = (*channel as f32 * coverage).round() as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles_arrondis() {
        let (width, height) = (60usize, 40usize);
        let mut pixels = vec![255u8; width * height * 4];
        round_corners(&mut pixels, width, height, 16.0);
        let alpha = |x: usize, y: usize| pixels[(y * width + x) * 4 + 3];
        for (x, y) in [(0, 0), (width - 1, 0), (0, height - 1), (width - 1, height - 1)] {
            assert_eq!(alpha(x, y), 0, "les quatre angles sont transparents");
        }
        assert_eq!(alpha(30, 20), 255);
        assert_eq!(alpha(16, 0), 255, "le bord droit du haut reste plein");
        assert_eq!(alpha(0, 16), 255);
        let edge = alpha(4, 4);
        assert!(edge > 0 && edge < 255, "le bord de l'arrondi est lissé ({edge})");
        assert_eq!(alpha(4, 4), alpha(width - 5, height - 5), "arrondi symétrique");
    }

    #[test]
    fn styles_de_trait() {
        assert_eq!((dash(0), dash(1), dash(2), dash(7)), (gdip::DASH_SOLID, gdip::DASH_DOT, gdip::DASH_DASH, gdip::DASH_SOLID));
    }
}
