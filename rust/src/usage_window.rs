//! Fenêtre Consommation : volumes par heure ou par jour, dessinés avec le thème, les couleurs,
//! la grille et le cadre du widget. Sans bordure, non modale, une seule à la fois ; la base est
//! lue hors du fil d'interface. Mise en page reprise de `UsageForm.cs`.

use crate::gdip::{ALIGN_CENTER, ALIGN_FAR, ALIGN_NEAR, Font, Format, Graphics, Path, Pen, RectF, STYLE_BOLD, STYLE_REGULAR, point, rect, wide};
use crate::history::Total;
use crate::placement::{self, Bounds};
use crate::render::{self, Palette};
use crate::screen::{cursor_position, dpi_scale, window_bounds, working_area, working_areas};
use crate::settings::{Rgb, Settings};
use crate::surface::Surface;
use crate::units;
use crate::usage::{self, Report, VIEWS, View, WindowsZone, Zone};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::Dialogs::{GetSaveFileNameW, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_ESCAPE, VK_F5, VK_LEFT, VK_RIGHT};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, PWSTR, w};

const LOGICAL: (f32, f32) = (640.0, 452.0);
const TIMER_REFRESH: usize = 1;
const TIMER_CAPTURE: usize = 2;
const WM_USAGE_READ: u32 = WM_APP + 1;
const WM_MOUSELEAVE: u32 = 0x02A3;

/// D'où viennent les volumes affichés.
#[derive(Clone)]
pub enum Source {
    /// Base SQLite, toujours ouverte en lecture seule.
    Database(PathBuf),
    /// Données d'exemple des captures de documentation.
    Demo,
    /// Rien à lire : la raison est affichée.
    Unavailable(String),
}

/// Réglages de l'historique de la version C#, qui seule enregistre : ils disent ce que la base contient.
#[derive(Clone, Copy)]
pub struct Retention {
    pub enabled: bool,
    pub days: i32,
}

struct Fonts {
    title: Font,
    small: Font,
    label: Font,
    value: Font,
    detail: Font,
    detail_bold: Font,
}

struct Capture {
    path: PathBuf,
    view: View,
    waited: u32,
}

struct State {
    hwnd: HWND,
    settings: Settings,
    source: Source,
    retention: Retention,
    view: View,
    report: Option<Report>,
    loading: bool,
    /// Seule la dernière lecture demandée est affichée.
    generation: usize,
    hover_bar: i32,
    hover_pill: i32,
    /// 0 : exporter, 1 : fermer.
    hover_button: i32,
    chart: RectF,
    fonts: Fonts,
    surface: Option<Surface>,
    tracking_leave: bool,
    loaded: (Sender<(usize, Report)>, Receiver<(usize, Report)>),
    capture: Option<Capture>,
    exit_code: i32,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    static HANDLE: Cell<isize> = const { Cell::new(0) };
    /// Fenêtre ouverte seule pour une capture : sa fermeture termine le programme.
    static STANDALONE: Cell<bool> = const { Cell::new(false) };
}

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|cell| cell.try_borrow_mut().ok().and_then(|mut guard| guard.as_mut().map(f)))
}

pub fn handle() -> Option<HWND> {
    let value = HANDLE.get();
    (value != 0).then_some(HWND(value as *mut _))
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn right(r: &RectF) -> f32 {
    r.X + r.Width
}

fn bottom(r: &RectF) -> f32 {
    r.Y + r.Height
}

fn contains(r: &RectF, x: f32, y: f32) -> bool {
    x >= r.X && x < right(r) && y >= r.Y && y < bottom(r)
}

fn close_place() -> RectF {
    rect(LOGICAL.0 - 29.0, 7.0, 24.0, 22.0)
}

fn export_place() -> RectF {
    rect(LOGICAL.0 - 137.0, 8.0, 98.0, 20.0)
}

fn pill_place(index: usize) -> RectF {
    rect(14.0 + index as f32 * 56.0, 130.0, 50.0, 22.0)
}

fn text(g: &Graphics, value: &str, font: &Font, color: u32, bounds: RectF, align: i32) {
    g.draw_text(value, font, color, bounds, &Format::new().align(align, ALIGN_CENTER).single_line_ellipsis());
}

/// Morceaux de styles différents posés l'un après l'autre sur une même ligne.
fn segments(g: &Graphics, mut left: f32, top: f32, height: f32, parts: &[(&str, u32, &Font)]) {
    let format = Format::typographic().single_line_with_trailing_spaces().align(ALIGN_NEAR, ALIGN_CENTER);
    for &(value, color, font) in parts {
        let width = g.measure(value, font, Some(&format)).0;
        g.draw_text(value, font, color, rect(left, top, width + 2.0, height), &format);
        left += width;
    }
}

fn capitalize(value: &str) -> String {
    let mut letters = value.chars();
    letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
}

/// Barre d'un volume ; le haut est arrondi quand rien n'est empilé dessus.
fn bar(g: &Graphics, bounds: RectF, color: u32, rounded_top: bool) {
    if bounds.Height <= 0.0 {
        return;
    }
    let radius = 3f32.min(bounds.Width / 2.0).min(bounds.Height);
    if !rounded_top || bounds.Width < 5.0 || radius < 1.0 {
        g.fill_rect(color, bounds);
        return;
    }
    // Rectangle arrondi plus haut que la barre, dont seule la partie haute reste visible.
    let state = g.save();
    g.clip(bounds);
    g.fill_path(color, &Path::round(rect(bounds.X, bounds.Y, bounds.Width, bounds.Height + radius * 2.0), radius));
    g.restore(state);
}

impl State {
    fn scale(&self) -> f32 {
        dpi_scale(self.hwnd)
    }

    /// Les cartes gardent les derniers totaux pendant qu'une autre période se charge ; le
    /// graphique ne montre que sa propre période.
    fn current(&self) -> Option<&Report> {
        self.report.as_ref().filter(|report| report.view == self.view)
    }

    fn ready(&self) -> bool {
        !self.loading && self.current().is_some()
    }

    /// La base est lue par un autre fil ; une réponse pour une période qui n'est plus affichée est ignorée.
    fn reload(&mut self) {
        self.generation += 1;
        self.loading = true;
        self.render();
        let (ticket, view, source) = (self.generation, self.view, self.source.clone());
        let (sender, window) = (self.loaded.0.clone(), self.hwnd.0 as usize);
        std::thread::spawn(move || {
            let (now, zone) = (now_ms(), WindowsZone);
            let report = match &source {
                Source::Database(path) => usage::load(path, view, now, &zone),
                Source::Demo => usage::demo(view, now, &zone),
                Source::Unavailable(reason) => usage::unavailable(view, now, &zone, reason),
            };
            if sender.send((ticket, report)).is_ok() {
                unsafe {
                    let _ = PostMessageW(Some(HWND(window as *mut _)), WM_USAGE_READ, WPARAM(0), LPARAM(0));
                }
            }
        });
    }

    fn loaded(&mut self) {
        while let Ok((ticket, report)) = self.loaded.1.try_recv() {
            if ticket != self.generation {
                continue;
            }
            // Capture sur une base donnée : le temps de lecture est noté à côté de l'image.
            if let (Some(capture), Source::Database(_)) = (&self.capture, &self.source) {
                let note = format!(
                    "{}: {} periods, {} samples, read in {:.0} ms, error: {}",
                    report.view.title(),
                    report.buckets.len(),
                    report.period().samples,
                    report.load_milliseconds,
                    report.error.as_deref().unwrap_or("none")
                );
                let _ = std::fs::write(format!("{}.txt", capture.path.display()), note);
            }
            self.report = Some(report);
            self.loading = false;
            self.hover_bar = -1;
            self.render();
        }
    }

    fn switch_to(&mut self, index: i32) {
        let next = VIEWS[index.clamp(0, VIEWS.len() as i32 - 1) as usize];
        if next != self.view {
            self.view = next;
            self.hover_bar = -1;
            self.reload();
        }
    }

    /// Redessine la fenêtre entière et la remet à Windows.
    fn render(&mut self) {
        let bounds = window_bounds(self.hwnd);
        let (width, height) = (bounds.width(), bounds.height());
        if width <= 0 || height <= 0 {
            return;
        }
        if self.surface.as_ref().is_none_or(|s| s.width != width || s.height != height) {
            self.surface = Surface::new(width, height);
        }
        let scale = self.scale();
        let Some(mut surface) = self.surface.take() else { return };
        let mut chart = self.chart;
        surface.paint(scale, |g| chart = self.draw(g));
        self.chart = chart;
        render::round_corners(surface.bytes(), width as usize, height as usize, render::CORNER_RADIUS * scale);
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        let (size, origin) = (SIZE { cx: width, cy: height }, POINT::default());
        unsafe {
            let _ = UpdateLayeredWindow(self.hwnd, None, None, Some(&size), Some(surface.dc), Some(&origin), COLORREF(0), Some(&blend), ULW_ALPHA);
        }
        self.surface = Some(surface);
    }

    /// Dessine en pixels logiques ; renvoie la zone des barres, utile au survol.
    fn draw(&self, g: &Graphics) -> RectF {
        let (w, h) = LOGICAL;
        let (settings, fonts, zone) = (&self.settings, &self.fonts, WindowsZone);
        let (dark, palette) = (settings.dark, Palette::new(settings.dark));
        let (foreground, muted) = (palette.foreground, palette.muted);
        let (down, up) = (settings.graph.reception(), settings.graph.sending());
        let background = settings.graph.background(dark).opaque();
        g.fill_rect(background, rect(0.0, 0.0, w, h));

        g.fill_ellipse(down.opaque(), rect(13.0, 14.0, 6.0, 6.0));
        segments(g, 25.0, 8.0, 20.0, &[("MINIDÉBIT", foreground.opaque(), &fonts.title), ("  CONSOMMATION", muted.opaque(), &fonts.title)]);
        let caption = if self.retention.enabled {
            format!("Historique de la version C#, conservé {} jours · lecture seule · toutes les cartes mesurées", self.retention.days)
        } else {
            "Historique désactivé dans la version C# : aucune nouvelle mesure n’est enregistrée".to_string()
        };
        text(g, &caption, &fonts.small, muted.opaque(), rect(13.0, 30.0, w - 26.0, 16.0), ALIGN_NEAR);
        self.pill(g, export_place(), "EXPORTER CSV", self.hover_button == 0, false);
        if self.hover_button == 1 {
            g.fill_rect(Rgb::new(175, 58, 74).opaque(), close_place());
        }
        let cross = if self.hover_button == 1 { Rgb::new(255, 255, 255) } else { muted };
        text(g, "×", &fonts.title, cross.opaque(), close_place(), ALIGN_CENTER);

        let card_width = (w - 28.0 - 16.0) / 3.0;
        // Un total ne peut pas couvrir plus de jours que l'historique n'en conserve : la carte le dit.
        let last = |days: i32| {
            if self.retention.days < days { format!("{days} DERNIERS JOURS · {} J CONSERVÉS", self.retention.days) } else { format!("{days} DERNIERS JOURS") }
        };
        let report = self.report.as_ref();
        self.card(g, rect(14.0, 54.0, card_width, 64.0), "AUJOURD’HUI", report.map(|r| r.today));
        self.card(g, rect(14.0 + card_width + 8.0, 54.0, card_width, 64.0), &last(7), report.map(|r| r.week));
        self.card(g, rect(14.0 + 2.0 * (card_width + 8.0), 54.0, card_width, 64.0), &last(30), report.map(|r| r.month));

        for (index, view) in VIEWS.iter().enumerate() {
            self.pill(g, pill_place(index), &view.title().to_uppercase(), self.hover_pill == index as i32, *view == self.view);
        }
        let status = match report {
            _ if self.loading => "Chargement…".to_string(),
            None => String::new(),
            Some(report) if report.error.is_some() => "Historique illisible".to_string(),
            Some(report) => {
                let time = zone.local(report.time);
                format!("Mis à jour à {:02}:{:02}", time.hour, time.minute)
            }
        };
        text(g, &status, &fonts.small, muted.opaque(), rect(w - 214.0, 130.0, 200.0, 22.0), ALIGN_FAR);

        let data = self.current();
        let buckets = data.map_or(&[][..], |report| &report.buckets[..]);
        let highest = buckets.iter().map(|b| b.total.received + b.total.sent).fold(0.0, f64::max);
        let ceiling = usage::axis_ceiling(highest);
        let ticks: Vec<String> = (0..5).map(|i| if i == 4 { "0".to_string() } else { units::volume(ceiling * (4 - i) as f64 / 4.0) }).collect();
        let typographic = Format::typographic();
        let axis_width = ticks.iter().map(|tick| g.measure(tick, &fonts.small, Some(&typographic)).0).fold(0.0, f32::max).ceil() + 6.0;
        let chart = rect(14.0 + axis_width, 166.0, w - 28.0 - axis_width, h - 66.0 - 16.0 - 166.0);
        g.fill_rect(background, chart);
        let grid = Pen::new(settings.graph.grid(dark).opaque(), 0.6).dash(render::dash(settings.graph.grid_style));
        let far = Format::typographic().align(ALIGN_FAR, ALIGN_CENTER);
        for (i, tick) in ticks.iter().enumerate() {
            let y = chart.Y + chart.Height * i as f32 / 4.0;
            if settings.graph.show_grid {
                g.draw_line(&grid, chart.X, y, right(&chart), y);
            }
            g.draw_text(tick, &fonts.small, muted.opaque(), rect(0.0, y - 8.0, chart.X - 4.0, 16.0), &far);
        }

        if !buckets.is_empty() {
            let slot = chart.Width / buckets.len() as f32;
            let width = (slot * 0.62).clamp(1.5, 34.0);
            let step = ((buckets.len() as f32 / (chart.Width / 52.0).floor()).ceil() as usize).max(1);
            for (i, bucket) in buckets.iter().enumerate() {
                let total = &bucket.total;
                let hovered = i as i32 == self.hover_bar;
                let x = chart.X + slot * i as f32 + (slot - width) / 2.0;
                if hovered {
                    g.fill_rect(foreground.argb(if dark { 26 } else { 14 }), rect(chart.X + slot * i as f32, chart.Y, slot, chart.Height));
                }
                let mut received = (total.received / ceiling) as f32 * chart.Height;
                let mut sent = (total.sent / ceiling) as f32 * chart.Height;
                if total.received > 0.0 {
                    received = received.max(1.0);
                }
                if total.sent > 0.0 {
                    sent = sent.max(1.0);
                }
                let alpha = if self.hover_bar < 0 || hovered { 255 } else { 185 };
                // Réception en bas, envoi empilé au-dessus.
                bar(g, rect(x, bottom(&chart) - received, width, received), down.argb(alpha), sent <= 0.0);
                bar(g, rect(x, bottom(&chart) - received - sent, width, sent), up.argb(alpha), true);
                // Les noms sont comptés depuis la barre la plus récente : aujourd'hui ou l'heure en cours est toujours nommé.
                if (buckets.len() - 1 - i) % step == 0 {
                    let color = if hovered { foreground } else { muted };
                    let place = rect(chart.X + slot * i as f32 + slot / 2.0 - 30.0, bottom(&chart) + 3.0, 60.0, 14.0);
                    text(g, &usage::label(bucket, self.view, false, &zone), &fonts.small, color.opaque(), place, ALIGN_CENTER);
                }
            }
        }
        let axis = Pen::new(muted.argb(110), 0.7);
        g.draw_line(&axis, chart.X, chart.Y, chart.X, bottom(&chart));
        g.draw_line(&axis, chart.X, bottom(&chart), right(&chart), bottom(&chart));
        let period = data.map(Report::period);
        let notice = match data {
            None => self.loading.then(|| "Chargement de l’historique…".to_string()),
            Some(report) => match &report.error {
                Some(error) => Some(format!("Historique illisible : {error}")),
                None => (period.is_some_and(|total| total.samples == 0)).then(|| "Aucune mesure enregistrée sur cette période".to_string()),
            },
        };
        if let Some(notice) = notice {
            text(g, &notice, &fonts.detail, muted.opaque(), chart, ALIGN_CENTER);
        }

        let detail_top = h - 58.0;
        let (plain, strong) = (&fonts.detail, &fonts.detail_bold);
        let (soft, bright) = (muted.opaque(), foreground.opaque());
        if let Some(bucket) = data.and_then(|_| buckets.get(self.hover_bar.max(0) as usize)).filter(|_| self.hover_bar >= 0) {
            let total = &bucket.total;
            let name = capitalize(&usage::label(bucket, self.view, true, &zone));
            let (received, sent) = (units::volume(total.received), units::volume(total.sent));
            let (peak_down, peak_up) = (units::rate(total.peak_down, settings.bits), units::rate(total.peak_up, settings.bits));
            segments(
                g,
                14.0,
                detail_top,
                18.0,
                &[
                    (&name, bright, strong),
                    ("   ↓ ", soft, plain),
                    (&received, down.opaque(), strong),
                    ("   ↑ ", soft, plain),
                    (&sent, up.opaque(), strong),
                    ("   pics  ↓ ", soft, plain),
                    (&peak_down, bright, plain),
                    ("  ↑ ", soft, plain),
                    (&peak_up, bright, plain),
                ],
            );
        } else if let Some(total) = period.filter(|total| total.samples > 0) {
            let title = format!("Total sur {}", self.view.title());
            let (received, sent, both) = (units::volume(total.received), units::volume(total.sent), units::volume(total.received + total.sent));
            segments(
                g,
                14.0,
                detail_top,
                18.0,
                &[
                    (&title, bright, strong),
                    ("   ↓ ", soft, plain),
                    (&received, down.opaque(), strong),
                    ("   ↑ ", soft, plain),
                    (&sent, up.opaque(), strong),
                    ("   cumul ", soft, plain),
                    (&both, bright, plain),
                ],
            );
        }
        let help = "Survol : détail d’une barre · ← → : changer de période · F5 : actualiser · Échap : fermer";
        text(g, help, &fonts.small, soft, rect(14.0, h - 32.0, w - 28.0, 16.0), ALIGN_NEAR);
        render::frame(g, rect(0.0, 0.0, w, h), settings);
        chart
    }

    fn card(&self, g: &Graphics, bounds: RectF, caption: &str, total: Option<Total>) {
        let (dark, palette) = (self.settings.dark, Palette::new(self.settings.dark));
        g.fill_path(palette.foreground.argb(if dark { 20 } else { 9 }), &Path::round(bounds, 12.0));
        text(g, caption, &self.fonts.label, palette.muted.opaque(), rect(bounds.X + 12.0, bounds.Y + 7.0, bounds.Width - 24.0, 14.0), ALIGN_NEAR);
        let (half, middle) = ((bounds.Width - 16.0) / 2.0, bounds.Y + 41.0);
        let value = |left: f32, bytes: Option<f64>, color: Rgb, download: bool| {
            let diameter = 22.0;
            let center = left + diameter / 2.0;
            g.fill_ellipse(color.argb(if dark { 35 } else { 20 }), rect(left, middle - diameter / 2.0, diameter, diameter));
            let arrow = Pen::new(color.opaque(), 1.6).round_caps().round_join();
            let (sign, length) = (if download { 1.0 } else { -1.0 }, diameter * 0.18);
            g.draw_line(&arrow, center, middle - sign * length, center, middle + sign * length);
            g.draw_lines(&arrow, &[point(center - length, middle), point(center, middle + sign * length), point(center + length, middle)]);
            let place = rect(left + diameter + 7.0, middle - 12.0, half - diameter - 12.0, 24.0);
            let amount = bytes.map_or_else(|| "…".to_string(), units::volume_compact);
            // Réduit le texte s'il dépasse sa place.
            let fit = (place.Width / g.measure(&amount, &self.fonts.value, None).0.max(1.0)).min(1.0);
            let state = g.save();
            g.translate(place.X, place.Y + place.Height * (1.0 - fit) / 2.0);
            g.scale(fit);
            text(g, &amount, &self.fonts.value, color.opaque(), rect(0.0, 0.0, place.Width / fit, place.Height), ALIGN_NEAR);
            g.restore(state);
        };
        value(bounds.X + 10.0, total.map(|t| t.received), self.settings.graph.reception(), true);
        value(bounds.X + 10.0 + half, total.map(|t| t.sent), self.settings.graph.sending(), false);
    }

    fn pill(&self, g: &Graphics, bounds: RectF, caption: &str, hovered: bool, selected: bool) {
        let (dark, palette, down) = (self.settings.dark, Palette::new(self.settings.dark), self.settings.graph.reception());
        let fill = if selected {
            down.argb(if dark { 60 } else { 34 })
        } else if hovered {
            down.argb(if dark { 44 } else { 24 })
        } else {
            palette.foreground.argb(if dark { 20 } else { 9 })
        };
        g.fill_path(fill, &Path::round(bounds, bounds.Height / 2.0));
        let color = if selected || hovered { down } else { palette.muted };
        text(g, caption, &self.fonts.label, color.opaque(), bounds, ALIGN_CENTER);
    }

    /// Survol : bouton, période ou barre sous le pointeur (position en pixels de la fenêtre).
    fn mouse_move(&mut self, x: i32, y: i32) {
        if !self.tracking_leave {
            let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 };
            self.tracking_leave = unsafe { TrackMouseEvent(&mut track) }.is_ok();
        }
        let scale = self.scale();
        let (x, y) = (x as f32 / scale, y as f32 / scale);
        let button = if contains(&export_place(), x, y) {
            0
        } else if contains(&close_place(), x, y) {
            1
        } else {
            -1
        };
        let pill = (0..VIEWS.len()).find(|&index| contains(&pill_place(index), x, y)).map_or(-1, |index| index as i32);
        let (count, chart) = (self.current().map_or(0, |report| report.buckets.len()), self.chart);
        let over_chart = count > 0 && x >= chart.X && x < right(&chart) && y >= chart.Y && y <= bottom(&chart) + 18.0;
        let bar = if over_chart { (((x - chart.X) / (chart.Width / count as f32)) as i32).clamp(0, count as i32 - 1) } else { -1 };
        if (button, pill, bar) != (self.hover_button, self.hover_pill, self.hover_bar) {
            (self.hover_button, self.hover_pill, self.hover_bar) = (button, pill, bar);
            self.render();
        }
    }

    fn mouse_leave(&mut self) {
        self.tracking_leave = false;
        (self.hover_button, self.hover_pill, self.hover_bar) = (-1, -1, -1);
        self.render();
    }

    fn mouse_down(&mut self) -> Action {
        match (self.hover_button, self.hover_pill) {
            (1, _) => Action::Close,
            (0, _) => Action::Export,
            (_, pill) if pill >= 0 => {
                self.switch_to(pill);
                Action::None
            }
            _ => Action::Drag,
        }
    }

    fn key_down(&mut self, key: u16) -> Action {
        match key {
            key if key == VK_ESCAPE.0 => return Action::Close,
            key if key == VK_F5.0 => self.reload(),
            key if key == VK_LEFT.0 => self.switch_to(self.view.index() as i32 - 1),
            key if key == VK_RIGHT.0 => self.switch_to(self.view.index() as i32 + 1),
            _ => return Action::Unhandled,
        }
        Action::None
    }

    /// Centre, en pixels de la fenêtre, d'une pastille de période ou d'une barre comptée depuis la plus récente.
    fn target(&self, pill: Option<usize>, bar_from_newest: usize) -> (i32, i32) {
        let count = self.current().map_or(1, |report| report.buckets.len()).max(1);
        let place = match pill {
            Some(index) => pill_place(index),
            None => {
                let slot = self.chart.Width / count as f32;
                rect(self.chart.X + slot * (count - 1).saturating_sub(bar_from_newest) as f32, self.chart.Y, slot, self.chart.Height)
            }
        };
        let scale = self.scale();
        (((place.X + place.Width / 2.0) * scale) as i32, ((place.Y + place.Height / 2.0) * scale) as i32)
    }

    /// Capture de documentation : choisit la période par un clic sur sa pastille, attend la
    /// lecture, survole la troisième barre la plus récente, enregistre l'image.
    fn capture_step(&mut self) -> bool {
        let Some(capture) = self.capture.as_mut() else { return false };
        capture.waited += 250;
        let (wanted, waited, path) = (capture.view, capture.waited, capture.path.clone());
        if self.view != wanted {
            let (x, y) = self.target(Some(wanted.index()), 0);
            self.mouse_move(x, y);
            self.mouse_down();
            return false;
        }
        if !self.ready() && waited < 8000 {
            return false;
        }
        let (x, y) = self.target(None, 2);
        self.mouse_move(x, y);
        self.render();
        if !self.ready() || !self.surface.as_ref().is_some_and(|surface| surface.save_png(&path)) {
            self.exit_code = 1;
        }
        true
    }
}

/// Suite d'un message, exécutée une fois l'état relâché : ces appels font rappeler la procédure de fenêtre.
enum Action {
    None,
    Unhandled,
    Close,
    Drag,
    Export,
}

/// « Exporter CSV » : enregistre la période affichée, une ligne par heure ou par jour.
fn export(hwnd: HWND) {
    let Some(Some((csv, name))) = with_state(|state| {
        state.current().map(|report| {
            let (now, zone) = (now_ms(), WindowsZone);
            let time = zone.local(now);
            let name = format!(
                "MiniDebit-consommation-{}-{:04}{:02}{:02}-{:02}{:02}{:02}.csv",
                state.view.title().replace(' ', ""),
                time.year,
                time.month,
                time.day,
                time.hour,
                time.minute,
                now.rem_euclid(60_000) / 1000
            );
            (usage::csv(report, &zone), name)
        })
    }) else {
        return;
    };
    let mut file = [0u16; 520];
    for (slot, unit) in file.iter_mut().zip(name.encode_utf16()) {
        *slot = unit;
    }
    let filter: Vec<u16> = "CSV (*.csv)\0*.csv\0\0".encode_utf16().collect();
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(file.as_mut_ptr()),
        nMaxFile: file.len() as u32,
        lpstrDefExt: w!("csv"),
        Flags: OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    if !unsafe { GetSaveFileNameW(&mut dialog) }.as_bool() {
        return;
    }
    let length = file.iter().position(|unit| *unit == 0).unwrap_or(file.len());
    let path = PathBuf::from(String::from_utf16_lossy(&file[..length]));
    // Marque UTF-8 en tête, pour que les tableurs lisent les accents.
    let content = [&[0xEF, 0xBB, 0xBF][..], csv.as_bytes()].concat();
    if let Err(error) = std::fs::write(&path, content) {
        let (message, title) = (wide(&error.to_string()), wide("Export impossible"));
        unsafe { MessageBoxW(Some(hwnd), PCWSTR(message.as_ptr()), PCWSTR(title.as_ptr()), MB_OK | MB_ICONWARNING) };
    }
}

fn perform(hwnd: HWND, action: Action) {
    match action {
        Action::None | Action::Unhandled => {}
        Action::Close => unsafe {
            let _ = DestroyWindow(hwnd);
        },
        Action::Drag => unsafe {
            // Windows prend en charge le déplacement, comme pour une barre de titre.
            let pointer = cursor_position();
            let _ = ReleaseCapture();
            let position = (pointer.x as u16 as u32 | (pointer.y as u16 as u32) << 16) as isize;
            SendMessageW(hwnd, WM_NCLBUTTONDOWN, Some(WPARAM(HTCAPTION as usize)), Some(LPARAM(position)));
            with_state(|state| state.tracking_leave = false);
        },
        Action::Export => export(hwnd),
    }
}

extern "system" fn window_procedure(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let (x, y) = ((lparam.0 & 0xFFFF) as i16 as i32, ((lparam.0 >> 16) & 0xFFFF) as i16 as i32);
    let action = match message {
        WM_MOUSEMOVE => with_state(|state| state.mouse_move(x, y)).map(|_| Action::None),
        WM_MOUSELEAVE => with_state(State::mouse_leave).map(|_| Action::None),
        WM_LBUTTONDOWN => with_state(|state| {
            state.mouse_move(x, y);
            state.mouse_down()
        }),
        WM_KEYDOWN => with_state(|state| state.key_down(wparam.0 as u16)),
        WM_USAGE_READ => with_state(State::loaded).map(|_| Action::None),
        WM_TIMER if wparam.0 == TIMER_REFRESH => with_state(State::reload).map(|_| Action::None),
        WM_TIMER if wparam.0 == TIMER_CAPTURE => with_state(State::capture_step).map(|done| if done { Action::Close } else { Action::None }),
        WM_SETCURSOR if (lparam.0 & 0xFFFF) as u32 == HTCLIENT => {
            let hand = with_state(|state| state.hover_button >= 0 || state.hover_pill >= 0).unwrap_or(false);
            unsafe { SetCursor(LoadCursorW(None, if hand { IDC_HAND } else { IDC_ARROW }).ok()) };
            return LRESULT(1);
        }
        WM_DESTROY => {
            let code = STATE.with(|cell| cell.try_borrow_mut().ok().and_then(|mut guard| guard.take())).map_or(0, |state| state.exit_code);
            HANDLE.set(0);
            if STANDALONE.get() {
                unsafe { PostQuitMessage(code) };
            }
            return LRESULT(0);
        }
        _ => None,
    };
    match action {
        Some(Action::Unhandled) | None => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
        Some(action) => {
            perform(hwnd, action);
            LRESULT(0)
        }
    }
}

/// Ouvre la fenêtre, ou la ramène au premier plan si elle est déjà ouverte.
/// `beside` : rectangle du widget à côté duquel se placer ; sinon au centre de l'écran du pointeur.
pub fn open(settings: &Settings, source: Source, retention: Retention, beside: Option<Bounds>, activate: bool) -> Option<HWND> {
    if let Some(existing) = handle() {
        unsafe {
            let _ = ShowWindow(existing, if activate { SW_SHOW } else { SW_SHOWNOACTIVATE });
            if activate {
                let _ = SetForegroundWindow(existing);
            }
        }
        return Some(existing);
    }
    unsafe {
        let instance = HINSTANCE(GetModuleHandleW(None).ok()?.0);
        let class_name = w!("MiniDebitRust.Usage");
        static REGISTER: std::sync::Once = std::sync::Once::new();
        REGISTER.call_once(|| {
            let icon = |size: i32| {
                LoadImageW(Some(instance), PCWSTR(1 as *const u16), IMAGE_ICON, size, size, LR_DEFAULTCOLOR).map(|handle| HICON(handle.0)).unwrap_or_default()
            };
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(window_procedure),
                hInstance: instance,
                hIcon: icon(GetSystemMetrics(SM_CXICON)),
                hIconSm: icon(GetSystemMetrics(SM_CXSMICON)),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: class_name,
                ..Default::default()
            };
            RegisterClassExW(&class);
        });

        let area = working_area(Some(cursor_position()));
        let anchor = beside.map_or((area.left, area.top), |widget| (widget.left, widget.top));
        let mut style = WS_EX_LAYERED;
        if settings.always_on_top {
            style |= WS_EX_TOPMOST;
        }
        let title = wide("MiniDébit — Consommation");
        let hwnd = CreateWindowExW(style, class_name, PCWSTR(title.as_ptr()), WS_POPUP, anchor.0, anchor.1, 1, 1, None, None, Some(instance), None).ok()?;
        // L'échelle est celle de l'écran où la fenêtre vient d'être créée.
        let scale = dpi_scale(hwnd);
        let (width, height) = ((LOGICAL.0 * scale).round() as i32, (LOGICAL.1 * scale).round() as i32);
        let (x, y) = match beside {
            Some(widget) => placement::beside((width, height), widget, &working_areas(widget), (12.0 * scale).round() as i32),
            None => (area.left + ((area.width() - width) / 2).max(0), area.top + ((area.height() - height) / 2).max(0)),
        };
        let _ = SetWindowPos(hwnd, None, x, y, width, height, SWP_NOZORDER | SWP_NOACTIVATE);

        let font = |size: f32, style: i32| Font::new("Segoe UI", size, style, style);
        let state = State {
            hwnd,
            settings: settings.clone(),
            source,
            retention,
            view: View::Week,
            report: None,
            loading: false,
            generation: 0,
            hover_bar: -1,
            hover_pill: -1,
            hover_button: -1,
            chart: rect(0.0, 0.0, 0.0, 0.0),
            fonts: Fonts {
                title: font(12.0, STYLE_BOLD),
                small: font(10.0, STYLE_REGULAR),
                label: font(9.0, STYLE_BOLD),
                value: font(15.0, STYLE_BOLD),
                detail: font(11.5, STYLE_REGULAR),
                detail_bold: font(11.5, STYLE_BOLD),
            },
            surface: None,
            tracking_leave: false,
            loaded: channel(),
            capture: None,
            exit_code: 0,
        };
        STATE.with(|cell| *cell.borrow_mut() = Some(state));
        HANDLE.set(hwnd.0 as isize);
        with_state(State::reload);
        SetTimer(Some(hwnd), TIMER_REFRESH, 30_000, None);
        let _ = ShowWindow(hwnd, if activate { SW_SHOW } else { SW_SHOWNOACTIVATE });
        Some(hwnd)
    }
}

/// Nouveaux réglages du widget : thème, couleurs, grille, cadre, premier plan.
pub fn apply_settings(settings: &Settings) {
    let Some(hwnd) = handle() else { return };
    with_state(|state| {
        state.settings = settings.clone();
        state.render();
    });
    unsafe {
        let after = if settings.always_on_top { HWND_TOPMOST } else { HWND_NOTOPMOST };
        let _ = SetWindowPos(hwnd, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

pub fn close() {
    if let Some(hwnd) = handle() {
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}

/// Fenêtre ouverte seule pour une capture de documentation. Renvoie le code de sortie du programme.
pub fn run_capture(settings: &Settings, source: Source, retention: Retention, view: View, path: PathBuf) -> i32 {
    STANDALONE.set(true);
    let Some(hwnd) = open(settings, source, retention, None, false) else { return 1 };
    with_state(|state| state.capture = Some(Capture { path, view, waited: 0 }));
    unsafe {
        SetTimer(Some(hwnd), TIMER_CAPTURE, 250, None);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        message.wParam.0 as i32
    }
}

/// État utile au contrôle interne (`--self-check`).
pub struct Probe {
    pub view: View,
    pub hover_bar: i32,
    pub ready: bool,
    pub bars: usize,
    pub samples: i64,
    pub failed: bool,
}

/// Laisse à la lecture en arrière-plan le temps d'arriver, puis rend l'état de la fenêtre.
pub fn probe(wait_milliseconds: u32) -> Option<Probe> {
    for _ in 0..wait_milliseconds / 10 {
        if with_state(|state| {
            state.loaded();
            state.ready()
        })? {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    with_state(|state| {
        let report = state.current();
        Probe {
            view: state.view,
            hover_bar: state.hover_bar,
            ready: state.ready(),
            bars: report.map_or(0, |report| report.buckets.len()),
            samples: report.map_or(0, |report| report.period().samples),
            failed: report.is_some_and(|report| report.error.is_some()),
        }
    })
}

/// Position, pour un message souris, d'une pastille de période ou d'une barre comptée depuis la plus récente.
pub fn target(pill: Option<usize>, bar_from_newest: usize) -> Option<(i32, i32)> {
    with_state(|state| state.target(pill, bar_from_newest))
}
