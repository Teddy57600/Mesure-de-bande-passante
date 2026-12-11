//! Fenêtre du widget : sans bordure, à transparence par pixel, toujours au premier plan,
//! avec icône de notification et menu contextuel.

use crate::gdip::{self, wide};
use crate::history;
use crate::monitor::{NetworkMonitor, Sample, TrafficAverage, TrafficPeak};
use crate::placement::{self, Bounds, WindowDrag};
use crate::public_ip::PublicIpv4;
use crate::render::{self, Fonts, Scene};
use crate::screen::{cursor_position, dpi_scale, window_bounds, working_area};
use crate::settings::Settings;
use crate::smoother::RateSmoother;
use crate::surface::Surface;
use crate::units;
use crate::usage_window::{self, Retention, Source};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;
use windows::Win32::Foundation::{COLORREF, FILETIME, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WAIT_OBJECT_0, WPARAM};
use windows::Win32::Graphics::Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION, ScreenToClient};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes, INFINITE, WaitForSingleObject};
use windows::Win32::UI::Controls::{
    ICC_WIN95_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, TOOLTIPS_CLASSW, TTF_IDISHWND, TTF_SUBCLASS, TTM_ADDTOOLW,
    TTM_SETMAXTIPWIDTH, TTM_UPDATETIPTEXTW, TTS_ALWAYSTIP, TTS_NOPREFIX, TTTOOLINFOW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VIRTUAL_KEY, VK_CONTROL, VK_ESCAPE, VK_F5, VK_LEFT, VK_OEM_COMMA,
    VK_RETURN, VK_RIGHT,
};
use windows::Win32::UI::Shell::{NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_WARNING, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, PWSTR, w};

const TIMER_MEASURE: usize = 1;
const TIMER_WARMUP: usize = 2;
const TIMER_FINISH: usize = 3;

const WM_TRAY: u32 = WM_APP + 1;
const WM_OTHER_INSTANCE: u32 = WM_APP + 2;
const WM_HISTORY_READ: u32 = WM_APP + 3;
const WM_MOUSELEAVE: u32 = 0x02A3;

const MENU_TOGGLE: usize = 1;
const MENU_ON_TOP: usize = 2;
const MENU_RESET: usize = 3;
const MENU_QUIT: usize = 4;
const MENU_SETTINGS: usize = 5;
const MENU_USAGE: usize = 6;
const MENU_EXPORT: usize = 7;
const MENU_REDUCED: usize = 8;

const MINIMUM_SIZE: (f32, f32) = (270.0, 145.0);
const MAXIMUM_SIZE: (f32, f32) = (1000.0, 600.0);

const TITLE: &str = "MiniDébit";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Ce que le lancement demande au widget.
pub struct Options {
    pub settings: Settings,
    /// Fichier où mémoriser les réglages ; absent en diagnostic, qui n'écrit jamais rien.
    pub settings_path: Option<PathBuf>,
    pub diagnostic: bool,
    /// Base SQLite dont le graphique reprend les mesures, en lecture seule ; absente : pas de reprise.
    pub history_path: Option<PathBuf>,
    /// Inscription au démarrage de Windows ; absente en diagnostic et avec un dossier de données d'essai.
    pub startup: Option<crate::startup::Registration>,
    pub capture: Option<PathBuf>,
    pub capture_hover: Option<PathBuf>,
    pub report: Option<PathBuf>,
    /// Rapport d'un contrôle interne du câblage souris / clavier / accrochage.
    pub self_check: Option<PathBuf>,
    pub demo_chart: bool,
    pub long_benchmark: bool,
    /// Événement signalé par un second lancement, pour réafficher ce widget.
    pub activation: Option<HANDLE>,
}

/// Suite à donner à un message, une fois l'état de l'application relâché : ces appels
/// font rappeler la procédure de fenêtre par Windows.
enum Action {
    None,
    Hide,
    Show,
    /// Masquage et retour décidés par le widget (plein écran), sans prendre le premier plan.
    AutoHide,
    AutoShow,
    Close,
    Settings,
    Usage,
    Export,
    Drag(POINT),
    BeginResize,
    EndResize,
    Resize(i32, i32),
    Topmost(bool),
    /// Passe à l'affichage réduit (bandeau des débits seul) ou revient à l'affichage complet.
    Reduce(bool),
    Warn(String),
}

struct App {
    hwnd: HWND,
    settings: Settings,
    settings_path: Option<PathBuf>,
    options: Diagnostic,
    monitor: NetworkMonitor,
    smoother: RateSmoother,
    public_ipv4: PublicIpv4,
    /// Un diagnostic n'interroge ipify que pour le rapport `--smoke-report`.
    lookup_allowed: bool,
    displayed_adapter: String,
    /// Dernière carte réellement mesurée : celle des mesures du graphique.
    measured_adapter: String,
    history: VecDeque<Sample>,
    history_path: Option<PathBuf>,
    /// Enregistre chaque mesure dans la base ; absent sans base.
    recorder: Option<history::Recorder>,
    startup: Option<crate::startup::Registration>,
    /// Un échec d'enregistrement en cours a déjà été signalé à l'utilisateur.
    storage_alerted: bool,
    /// Le widget s'est caché de lui-même parce qu'une application est en plein écran.
    hidden_for_fullscreen: bool,
    /// Seule la dernière lecture demandée est fusionnée.
    restore_ticket: usize,
    restored_samples: usize,
    restored: (Sender<Restored>, Receiver<Restored>),
    current: Sample,
    scale: f64,
    peak: TrafficPeak,
    average: TrafficAverage,
    fonts: Fonts,
    surface: Option<Surface>,
    hover: i32,
    pointer_inside: bool,
    tracking_leave: bool,
    preview_header: Option<bool>,
    resizing: Option<(POINT, (i32, i32))>,
    drag: WindowDrag,
    tick_count: u32,
    sample_count: u64,
    icon: HICON,
    tray: bool,
    tooltip: HWND,
    tooltip_text: String,
    cpu_baseline: f64,
    watch: Instant,
    exit_code: i32,
}

/// Résultat d'une lecture de l'historique, faite hors du fil d'interface.
struct Restored {
    ticket: usize,
    adapter: String,
    samples: Vec<Sample>,
}

struct Diagnostic {
    enabled: bool,
    capture: Option<PathBuf>,
    capture_hover: Option<PathBuf>,
    report: Option<PathBuf>,
    self_check: Option<PathBuf>,
    demo_chart: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Accès à l'état, refusé (None) si un appel est déjà en cours plus haut dans la pile.
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|cell| cell.try_borrow_mut().ok().and_then(|mut guard| guard.as_mut().map(f)))
}

fn filetime_seconds(time: FILETIME) -> f64 {
    ((time.dwHighDateTime as u64) << 32 | time.dwLowDateTime as u64) as f64 / 1e7
}

/// Temps processeur consommé par le processus, en secondes.
fn process_cpu_seconds() -> f64 {
    let (mut creation, mut exit, mut kernel, mut user) = Default::default();
    unsafe {
        let _ = GetProcessTimes(GetCurrentProcess(), &mut creation, &mut exit, &mut kernel, &mut user);
    }
    filetime_seconds(kernel) + filetime_seconds(user)
}

fn unix_now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

impl App {
    fn scale_factor(&self) -> f32 {
        dpi_scale(self.hwnd)
    }

    fn client_size(&self) -> (i32, i32) {
        let bounds = window_bounds(self.hwnd);
        (bounds.width(), bounds.height())
    }

    fn visible(&self) -> bool {
        unsafe { IsWindowVisible(self.hwnd).as_bool() }
    }

    /// Taille voulue de la fenêtre, en pixels : la largeur reste celle de la fenêtre ; la hauteur
    /// est celle du bandeau des débits en affichage réduit, la hauteur mémorisée sinon.
    fn wanted_size(&self) -> (i32, i32) {
        let scale = self.scale_factor();
        let height = if self.settings.reduced { render::reduced_height(&self.fonts, &self.settings) } else { self.settings.height as f32 };
        (self.client_size().0, (height * scale).round() as i32)
    }

    fn header_visible(&self) -> bool {
        self.preview_header.unwrap_or(self.pointer_inside || self.resizing.is_some())
    }

    /// Borne mémoire : les mesures peuvent être plus denses que l'intervalle actuel.
    fn maximum_samples(&self) -> usize {
        self.settings.history_seconds as usize * 4 + 2
    }

    fn tick(&mut self) {
        self.current = self.monitor.poll(&self.settings.adapter_id);
        if self.displayed_adapter != self.monitor.active_adapter_key {
            self.smoother.reset();
            self.displayed_adapter = self.monitor.active_adapter_key.clone();
            // Une carte qui arrive après le lancement (Wi-Fi pas encore connecté à l'ouverture de
            // session) ou qui revient : le graphique reprend son historique. Pas celui d'une autre
            // carte que celle dont les mesures sont déjà affichées.
            if !self.displayed_adapter.is_empty() {
                if self.measured_adapter.is_empty() || self.measured_adapter == self.displayed_adapter {
                    self.restore_history();
                }
                self.measured_adapter = self.displayed_adapter.clone();
            }
        }
        self.smoother.update(&self.current, self.settings.rates.smoothing_level, !self.displayed_adapter.is_empty());
        self.update_public_ipv4();
        if let Some(recorder) = &self.recorder {
            recorder.record(&self.current, &self.monitor.active_adapter_key, &self.monitor.status, self.settings.interval_ms);
        }
        self.watch_storage();
        self.sample_count += 1;
        self.history.push_back(self.current);
        self.trim_history();
        self.update_statistics();
        self.tick_count += 1;
        // Filet de sécurité : une sortie de la souris non signalée ne laisse pas le bandeau affiché.
        if self.pointer_inside && self.resizing.is_none() && !self.pointer_over_window() {
            self.pointer_inside = false;
            self.hover = -1;
            self.tracking_leave = false;
        }
        if self.tick_count % 2 == 0 {
            self.update_tray_tip();
            self.refresh_tooltip();
        }
        if self.visible() {
            self.render();
        }
    }

    /// Prévient une fois, par une notification près de l'horloge, quand l'historique cesse de
    /// s'écrire ; l'infobulle du widget le rappelle tant que l'échec dure.
    fn watch_storage(&mut self) {
        let failure = self.recorder.as_ref().and_then(history::Recorder::error);
        match (failure, self.storage_alerted) {
            (Some(error), false) => {
                self.storage_alerted = true;
                let shown = self.notify("Historique non enregistré", &format!("MiniDébit réessaie régulièrement ; les mesures attendent en mémoire. {error}"));
                crate::log::write(if shown { "Notification d'échec d'enregistrement affichée" } else { "Notification d'échec d'enregistrement non affichée" });
            }
            (None, true) => self.storage_alerted = false,
            _ => {}
        }
    }

    /// Notification Windows attachée à l'icône de la zone de notification ; faux sans icône.
    fn notify(&self, title: &str, text: &str) -> bool {
        if !self.tray {
            return false;
        }
        let mut data = self.tray_data();
        data.uFlags |= NIF_INFO;
        data.dwInfoFlags = NIIF_WARNING;
        for (slot, unit) in data.szInfoTitle.iter_mut().zip(title.encode_utf16().take(63)) {
            *slot = unit;
        }
        for (slot, unit) in data.szInfo.iter_mut().zip(text.encode_utf16().take(255)) {
            *slot = unit;
        }
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) }.as_bool()
    }

    fn configure_recorder(&mut self) {
        if let Some(recorder) = self.recorder.as_mut() {
            recorder.configure(self.settings.storage.enabled, self.settings.storage.retention_days, self.settings.storage.hourly_retention_days);
        }
    }

    fn retention(&self) -> Retention {
        Retention { enabled: self.settings.storage.enabled, days: self.settings.storage.hourly_retention_days }
    }

    fn update_public_ipv4(&mut self) {
        self.public_ipv4.update(self.monitor.public_ipv4_target.clone(), self.settings.show_public_ipv4 && self.lookup_allowed);
    }

    /// Nom de la carte mesurée, suivi de son IPv4 publique quand elle est connue.
    fn adapter_caption(&self) -> String {
        match &self.public_ipv4.address {
            Some(address) => format!("{} ({address})", self.monitor.status),
            None => self.monitor.status.clone(),
        }
    }

    fn trim_history(&mut self) {
        let (limit, period) = (self.maximum_samples(), self.settings.history_seconds as f64);
        while self.history.front().is_some_and(|oldest| self.history.len() > limit || self.current.time - oldest.time > period) {
            self.history.pop_front();
        }
    }

    fn update_statistics(&mut self) {
        let period = self.settings.history_seconds;
        self.peak = TrafficPeak::in_window(&self.history, self.current.time, period);
        self.average = TrafficAverage::in_window(&self.history, self.current.time, period);
        self.scale = if self.settings.fixed_scale_mbps > 0.0 {
            self.settings.fixed_scale_mbps * 125_000.0
        } else {
            units::nice_ceiling(self.peak.rate.max(1000.0) * 1.12)
        };
    }

    fn reset_measurements(&mut self) {
        // Une lecture de l'historique encore en cours n'est plus fusionnée : pas de reprise après une remise à zéro.
        self.restore_ticket += 1;
        self.monitor.reset();
        self.smoother.reset();
        self.history.clear();
        self.current = Sample::default();
        self.tick();
    }

    /// Remplit la période visible avec ce que l'historique contient déjà pour la carte mesurée, lu
    /// hors du fil d'interface : après un relancement, un changement de carte ou un allongement de
    /// la période, le graphique ne repart pas vide.
    fn restore_history(&mut self) {
        let Some(path) = self.history_path.clone() else { return };
        let adapter = self.monitor.active_adapter_key.clone();
        if adapter.is_empty() {
            return;
        }
        self.restore_ticket += 1;
        let (ticket, limit) = (self.restore_ticket, self.maximum_samples());
        let from = unix_now() - self.settings.history_seconds as f64;
        let (sender, window) = (self.restored.0.clone(), self.hwnd.0 as usize);
        std::thread::spawn(move || {
            let samples = history::recent(&path, &adapter, from, limit);
            if sender.send(Restored { ticket, adapter, samples }).is_ok() {
                unsafe {
                    let _ = PostMessageW(Some(HWND(window as *mut _)), WM_HISTORY_READ, WPARAM(0), LPARAM(0));
                }
            }
        });
    }

    /// Fusionne les lectures terminées : les mesures faites depuis sont toutes gardées, seules de
    /// plus anciennes viennent de l'historique.
    fn history_read(&mut self) {
        while let Ok(read) = self.restored.1.try_recv() {
            if read.ticket != self.restore_ticket || read.samples.is_empty() || read.adapter != self.monitor.active_adapter_key {
                continue;
            }
            self.restored_samples = history::merge_older(&mut self.history, &read.samples);
            self.trim_history();
            self.update_statistics();
            if self.visible() {
                self.render();
            }
        }
    }

    /// Données d'exemple pour les captures de documentation, identiques à celles de la version C#.
    fn seed_preview(&mut self) {
        self.history.clear();
        let now = unix_now();
        let step = self.settings.history_seconds as f64 / 120.0;
        for i in 0..=120 {
            let x = i as f64;
            let down = if i < 96 { 800.0 } else { 5800.0 + (x * 1.7).sin().powi(12) * 52_000.0 };
            let mut up = if i < 96 { 400.0 } else { 14_000.0 + (x * 0.8).sin().powi(16) * 88_000.0 };
            if i >= 117 {
                up = [42_000.0, 165_000.0, 285_000.0, 411_700.0][i - 117];
            }
            self.history.push_back(Sample { time: now + (x - 120.0) * step, down, up, elapsed: step, ..Sample::default() });
        }
        self.current = *self.history.back().unwrap();
        self.smoother.reset();
        self.smoother.update(&self.current, self.settings.rates.smoothing_level, true);
        self.peak = TrafficPeak::in_window(&self.history, now, self.settings.history_seconds);
        self.average = TrafficAverage::in_window(&self.history, now, self.settings.history_seconds);
        self.scale = 500_000.0;
    }

    /// Redessine la fenêtre entière et la remet à Windows avec son opacité.
    fn render(&mut self) {
        let (width, height) = self.client_size();
        if width <= 0 || height <= 0 {
            return;
        }
        if self.surface.as_ref().is_none_or(|s| s.width != width || s.height != height) {
            self.surface = Surface::new(width, height);
        }
        let scale = self.scale_factor();
        let header = self.header_visible();
        let caption = self.adapter_caption();
        let Some(surface) = self.surface.as_mut() else { return };
        {
            let Some(bitmap) = (unsafe { gdip::Bitmap::over_pixels(width, height, surface.pixels) }) else { return };
            let Some(graphics) = gdip::Graphics::on(&bitmap) else { return };
            graphics.scale(scale);
            let scene = Scene {
                settings: &self.settings,
                samples: self.history.make_contiguous(),
                current: self.current,
                displayed_down: self.smoother.down,
                displayed_up: self.smoother.up,
                scale: self.scale,
                peak: self.peak,
                average: self.average,
                header,
                reduced: self.settings.reduced,
                hover: self.hover,
                caption: &caption,
                width: width as f32 / scale,
                height: height as f32 / scale,
            };
            render::paint(&graphics, &self.fonts, &scene);
        }
        render::round_corners(surface.bytes(), width as usize, height as usize, render::CORNER_RADIUS * scale);
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: (self.settings.opacity_percent as f32 * 2.55).round() as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let size = SIZE { cx: width, cy: height };
        let origin = POINT::default();
        unsafe {
            let _ = UpdateLayeredWindow(self.hwnd, None, None, Some(&size), Some(surface.dc), Some(&origin), COLORREF(0), Some(&blend), ULW_ALPHA);
        }
    }

    fn save_png(&mut self, path: &Path) -> bool {
        if let Some(folder) = path.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let Some(surface) = self.surface.as_ref() else { return false };
        unsafe { gdip::Bitmap::over_pixels(surface.width, surface.height, surface.pixels) }.is_some_and(|bitmap| bitmap.save_png(path))
    }

    /// Capture du widget tel qu'il s'affiche, avec ou sans le bandeau du survol.
    fn capture_preview(&mut self, path: &Path, hovered: bool) -> bool {
        self.preview_header = Some(hovered);
        self.render();
        let saved = self.save_png(path);
        self.preview_header = None;
        self.render();
        saved
    }

    fn button_at(&self, x: i32, y: i32) -> i32 {
        // En affichage réduit, il n'y a pas d'en-tête, donc pas de boutons.
        if !self.header_visible() || self.settings.reduced {
            return -1;
        }
        let scale = self.scale_factor();
        let (x, y) = (x as f32 / scale, y as f32 / scale);
        if !(6.0..=30.0).contains(&y) {
            return -1;
        }
        let logical_width = self.client_size().0 as f32 / scale;
        (0..3).find(|&i| (0.0..=24.0).contains(&(x - (logical_width - 81.0 + i as f32 * 26.0)))).unwrap_or(-1)
    }

    fn in_resize_corner(&self, x: i32, y: i32) -> bool {
        let (width, height) = self.client_size();
        let grip = 15.0 * self.scale_factor();
        x as f32 > width as f32 - grip && y as f32 > height as f32 - grip
    }

    fn pointer_over_window(&self) -> bool {
        let point = cursor_position();
        let bounds = window_bounds(self.hwnd);
        self.visible() && point.x >= bounds.left && point.x < bounds.right && point.y >= bounds.top && point.y < bounds.bottom
    }

    fn mouse_move(&mut self, x: i32, y: i32) -> Action {
        let mut redraw = false;
        if !self.pointer_inside {
            self.pointer_inside = true;
            redraw = true;
        }
        if !self.tracking_leave {
            let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 };
            self.tracking_leave = unsafe { TrackMouseEvent(&mut track) }.is_ok();
        }
        if let Some((origin, (width, height))) = self.resizing {
            let (position, scale) = (cursor_position(), self.scale_factor());
            let clamp = |value: i32, low: f32, high: f32| value.clamp((low * scale).round() as i32, (high * scale).round() as i32);
            // En affichage réduit, seule la largeur se règle : la hauteur est celle du bandeau.
            let new_height = if self.settings.reduced { height } else { clamp(height + position.y - origin.y, MINIMUM_SIZE.1, MAXIMUM_SIZE.1) };
            return Action::Resize(clamp(width + position.x - origin.x, MINIMUM_SIZE.0, MAXIMUM_SIZE.0), new_height);
        }
        let next = self.button_at(x, y);
        if next != self.hover {
            self.hover = next;
            redraw = true;
        }
        if redraw {
            self.render();
        }
        Action::None
    }

    fn mouse_leave(&mut self) {
        self.tracking_leave = false;
        if self.resizing.is_some() {
            return;
        }
        self.pointer_inside = false;
        self.hover = -1;
        self.refresh_tooltip();
        self.render();
    }

    fn mouse_down(&mut self, x: i32, y: i32, double_click: bool) -> Action {
        match self.button_at(x, y) {
            0 => Action::Settings,
            1 => Action::Hide,
            2 => Action::Close,
            _ if double_click => Action::Settings,
            _ if self.in_resize_corner(x, y) => {
                self.resizing = Some((cursor_position(), self.client_size()));
                Action::BeginResize
            }
            _ => {
                let pointer = cursor_position();
                self.drag.begin((pointer.x, pointer.y), window_bounds(self.hwnd));
                Action::Drag(pointer)
            }
        }
    }

    /// Pendant le déplacement : garde le widget dans la zone utilisable et l'accroche aux bords.
    fn moving(&mut self, proposed: &mut RECT) -> bool {
        if !self.settings.snap_to_edges {
            return false;
        }
        // La zone est celle de l'écran sous le pointeur : passer sur un autre écran reste possible.
        let pointer = cursor_position();
        let area = working_area(Some(pointer));
        let bounds = self.drag.bounds_at(
            (pointer.x, pointer.y),
            Bounds { left: proposed.left, top: proposed.top, right: proposed.right, bottom: proposed.bottom },
        );
        let snapped = placement::snap(bounds, area, (8.0 * self.scale_factor()).round() as i32);
        *proposed = RECT { left: snapped.left, top: snapped.top, right: snapped.right, bottom: snapped.bottom };
        true
    }

    /// Nouveaux réglages venus de la fenêtre des paramètres ; position et taille restent celles
    /// de la fenêtre. Renvoie ce que l'appelant doit régler hors de l'état : premier plan, délai.
    fn apply(&mut self, mut new: Settings) -> (bool, u32) {
        let measurement_changed = new.adapter_id != self.settings.adapter_id;
        let longer = new.history_seconds > self.settings.history_seconds;
        (new.x, new.y, new.width, new.height) = (self.settings.x, self.settings.y, self.settings.width, self.settings.height);
        if new.reduced && !self.settings.reduced {
            // Passage à l'affichage réduit : la hauteur de l'affichage complet est mémorisée pour le retour.
            new.height = (self.client_size().1 as f32 / self.scale_factor()).round() as i32;
        }
        new.dark = crate::theme::effective(new.follow_system_theme, new.dark);
        new.normalize();
        self.settings = new;
        self.fonts = Fonts::new(&self.settings);
        self.update_public_ipv4();
        self.configure_recorder();
        if measurement_changed {
            // Autre carte : volumes de session et graphique repartent de zéro.
            self.monitor.reset();
            self.smoother.reset();
            self.history.clear();
            self.current = Sample::default();
            self.tick();
        }
        let level = self.settings.rates.smoothing_level;
        if self.smoother.level() != Some(level) {
            self.smoother.update(&self.current, level, !self.displayed_adapter.is_empty());
        }
        self.trim_history();
        self.update_statistics();
        if measurement_changed || longer {
            self.restore_history();
        }
        (self.settings.always_on_top, self.settings.interval_ms as u32)
    }

    /// Windows a changé un réglage : si le thème suit Windows et qu'il vient de changer, le
    /// widget se redessine ; les réglages renvoyés sont alors à donner à la fenêtre Consommation.
    fn system_theme_changed(&mut self) -> Option<Settings> {
        let dark = crate::theme::effective(self.settings.follow_system_theme, self.settings.dark);
        if dark == self.settings.dark {
            return None;
        }
        self.settings.dark = dark;
        if self.visible() {
            self.render();
        }
        Some(self.settings.clone())
    }

    /// Masquage en plein écran, si le réglage est coché : le widget se cache tant qu'une autre
    /// application occupe tout son écran, puis revient. Un widget masqué par l'utilisateur
    /// lui-même n'est jamais réaffiché ainsi.
    fn fullscreen_action(&mut self) -> Action {
        if !self.settings.hide_in_fullscreen || self.options.enabled {
            return if std::mem::take(&mut self.hidden_for_fullscreen) { Action::AutoShow } else { Action::None };
        }
        let fullscreen = crate::screen::fullscreen_over(self.hwnd);
        if fullscreen && !self.hidden_for_fullscreen && self.visible() {
            self.hidden_for_fullscreen = true;
            Action::AutoHide
        } else if !fullscreen && self.hidden_for_fullscreen {
            self.hidden_for_fullscreen = false;
            Action::AutoShow
        } else {
            Action::None
        }
    }

    fn visibility_changed(&mut self) {
        self.pointer_inside = self.pointer_over_window();
        self.hover = -1;
    }

    /// Après un déplacement, un redimensionnement ou un menu, Windows peut avoir cessé de
    /// signaler la sortie de la souris : l'état du survol est relu sur la position réelle.
    fn refresh_pointer(&mut self) {
        self.tracking_leave = false;
        let inside = self.pointer_over_window();
        if inside != self.pointer_inside || (!inside && self.hover != -1) {
            self.pointer_inside = inside;
            self.hover = -1;
            self.render();
        }
    }

    /// Mémorise position, taille et réglages ; renvoie le message d'erreur éventuel.
    fn save_settings(&mut self) -> Option<String> {
        let path = self.settings_path.clone()?;
        let (bounds, scale) = (window_bounds(self.hwnd), self.scale_factor());
        self.settings.x = Some(bounds.left);
        self.settings.y = Some(bounds.top);
        self.settings.width = (bounds.width() as f32 / scale).round() as i32;
        // En affichage réduit, la hauteur mémorisée reste celle de l'affichage complet.
        if !self.settings.reduced {
            self.settings.height = (bounds.height() as f32 / scale).round() as i32;
        }
        self.settings.save(&path).err().map(|error| format!("Impossible d’enregistrer les paramètres :\n{error}"))
    }

    fn tray_data(&self) -> NOTIFYICONDATAW {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_TRAY,
            hIcon: self.icon,
            ..Default::default()
        };
        let tip = if self.sample_count == 0 {
            TITLE.to_string()
        } else {
            let bits = self.settings.bits;
            format!("{TITLE} · ↓ {} · ↑ {}", units::rate(self.current.down, bits), units::rate(self.current.up, bits))
        };
        for (slot, unit) in data.szTip.iter_mut().zip(tip.encode_utf16().take(127)) {
            *slot = unit;
        }
        data
    }

    fn add_tray_icon(&mut self) {
        if self.options.enabled {
            return;
        }
        self.tray = unsafe { Shell_NotifyIconW(NIM_ADD, &self.tray_data()) }.as_bool();
    }

    fn update_tray_tip(&mut self) {
        if self.tray {
            unsafe {
                let _ = Shell_NotifyIconW(NIM_MODIFY, &self.tray_data());
            }
        }
    }

    fn remove_tray_icon(&mut self) {
        if std::mem::take(&mut self.tray) {
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &self.tray_data());
            }
        }
    }

    fn tooltip_info(&self, text: &mut Vec<u16>) -> TTTOOLINFOW {
        TTTOOLINFOW {
            cbSize: size_of::<TTTOOLINFOW>() as u32,
            uFlags: TTF_IDISHWND | TTF_SUBCLASS,
            hwnd: self.hwnd,
            uId: self.hwnd.0 as usize,
            lpszText: PWSTR(text.as_mut_ptr()),
            ..Default::default()
        }
    }

    /// Infobulle : carte, volumes de la session, moyennes, échelle et période.
    fn refresh_tooltip(&mut self) {
        if self.tooltip.is_invalid() {
            return;
        }
        let bits = self.settings.bits;
        let average = if self.settings.graph.show_average && self.average.seconds > 0.0 {
            format!(
                "Moyenne totale : {}\nMoyennes : ↓ {} · ↑ {}\n",
                units::rate(self.average.down + self.average.up, bits),
                units::rate(self.average.down, bits),
                units::rate(self.average.up, bits)
            )
        } else {
            String::new()
        };
        let alert = if self.storage_alerted { "⚠ Historique non enregistré : nouveaux essais en cours\n" } else { "" };
        let text = format!(
            "{alert}{}\nSession : ↓ {}   ↑ {}\n{average}Échelle : {} • Période : {}\nGlisser pour déplacer • coin inférieur droit pour redimensionner",
            self.adapter_caption(),
            units::volume(self.monitor.total_down()),
            units::volume(self.monitor.total_up()),
            units::rate(self.scale, bits),
            units::duration(self.settings.history_seconds),
        );
        if text == self.tooltip_text {
            return;
        }
        let mut buffer = wide(&text);
        let info = self.tooltip_info(&mut buffer);
        unsafe { SendMessageW(self.tooltip, TTM_UPDATETIPTEXTW, None, Some(LPARAM(&info as *const _ as isize))) };
        self.tooltip_text = text;
    }

    fn create_tooltip(&mut self, instance: HINSTANCE) {
        let style = WINDOW_STYLE(WS_POPUP.0 | TTS_NOPREFIX | TTS_ALWAYSTIP);
        let created = unsafe {
            CreateWindowExW(WS_EX_TOPMOST, TOOLTIPS_CLASSW, PCWSTR::null(), style, 0, 0, 0, 0, Some(self.hwnd), None, Some(instance), None)
        };
        let Ok(tooltip) = created else { return };
        self.tooltip = tooltip;
        let mut buffer = wide("Glisser pour déplacer • coin inférieur droit pour redimensionner");
        let info = self.tooltip_info(&mut buffer);
        unsafe {
            // Une largeur maximale autorise les infobulles sur plusieurs lignes.
            SendMessageW(tooltip, TTM_SETMAXTIPWIDTH, None, Some(LPARAM(480)));
            SendMessageW(tooltip, TTM_ADDTOOLW, None, Some(LPARAM(&info as *const _ as isize)));
        }
    }

    fn write_report(&self, path: &Path) -> bool {
        let mut memory = PROCESS_MEMORY_COUNTERS_EX { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32, ..Default::default() };
        unsafe {
            let _ = GetProcessMemoryInfo(GetCurrentProcess(), &mut memory as *mut _ as *mut PROCESS_MEMORY_COUNTERS, memory.cb);
        }
        let observed = self.watch.elapsed().as_secs_f64();
        let report = serde_json::json!({
            "Version": VERSION,
            "Adapter": self.monitor.status,
            "SampleCount": self.sample_count,
            "TotalDown": self.monitor.total_down(),
            "TotalUp": self.monitor.total_up(),
            "ExternalIpv4": self.public_ipv4.address,
            "ExternalIpv4Error": self.public_ipv4.last_error,
            "StoredSamples": self.recorder.as_ref().map_or(0, history::Recorder::stored),
            "DroppedSamples": self.recorder.as_ref().map_or(0, history::Recorder::dropped),
            "StorageStatus": self.recorder.as_ref().map_or_else(|| "Historique désactivé".to_string(), history::Recorder::status),
            "HistoryRead": self.history_path.is_some(),
            "RestoredSamples": self.restored_samples,
            "DpiScale": self.scale_factor(),
            "WorkingSetMiB": memory.WorkingSetSize as f64 / 1_048_576.0,
            "PrivateMiB": memory.PrivateUsage as f64 / 1_048_576.0,
            "CpuPercentOneCore": (process_cpu_seconds() - self.cpu_baseline) / observed.max(0.001) * 100.0,
            "ObservationSecondsAfterWarmup": observed,
        });
        if let Some(folder) = path.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        serde_json::to_string_pretty(&report).is_ok_and(|json| std::fs::write(path, json).is_ok())
    }

    /// Fin du diagnostic : captures, rapport, puis fermeture.
    fn finish_diagnostic(&mut self) {
        let mut succeeded = true;
        if self.options.demo_chart {
            self.seed_preview();
        }
        if let Some(path) = self.options.capture.clone() {
            succeeded &= self.capture_preview(&path, false);
        }
        if let Some(path) = self.options.capture_hover.clone() {
            succeeded &= self.capture_preview(&path, true);
        }
        if let Some(path) = self.options.report.clone() {
            succeeded &= self.write_report(&path);
        }
        if !succeeded {
            self.exit_code = 1;
        }
    }
}

fn low_word(value: isize) -> i32 {
    (value & 0xFFFF) as i16 as i32
}

fn high_word(value: isize) -> i32 {
    ((value >> 16) & 0xFFFF) as i16 as i32
}

fn message_box(hwnd: HWND, text: &str, style: MESSAGEBOX_STYLE) {
    let (text, title) = (wide(text), wide(TITLE));
    unsafe { MessageBoxW(Some(hwnd), PCWSTR(text.as_ptr()), PCWSTR(title.as_ptr()), style) };
}

fn show_menu(hwnd: HWND, at: POINT) {
    let Some((visible, on_top, reduced)) = with_app(|app| (app.visible(), app.settings.always_on_top, app.settings.reduced)) else { return };
    let Ok(menu) = (unsafe { CreatePopupMenu() }) else { return };
    let add = |flags: MENU_ITEM_FLAGS, id: usize, text: &str| {
        let text = wide(text);
        unsafe {
            let _ = AppendMenuW(menu, flags, id, PCWSTR(text.as_ptr()));
        }
    };
    add(MF_STRING | MF_GRAYED, 0, &format!("{TITLE} {VERSION}"));
    add(MF_SEPARATOR, 0, "");
    add(MF_STRING, MENU_TOGGLE, if visible { "Masquer" } else { "Afficher" });
    add(MF_STRING, MENU_SETTINGS, "Paramètres…");
    add(MF_STRING, MENU_USAGE, "Consommation…");
    add(MF_STRING | if reduced { MF_CHECKED } else { MF_UNCHECKED }, MENU_REDUCED, "Affichage réduit (débits seuls)");
    add(MF_STRING | if on_top { MF_CHECKED } else { MF_UNCHECKED }, MENU_ON_TOP, "Toujours au premier plan");
    add(MF_STRING, MENU_RESET, "Remettre les compteurs à zéro");
    add(MF_STRING, MENU_EXPORT, "Exporter le graphique en CSV…");
    add(MF_SEPARATOR, 0, "");
    add(MF_STRING, MENU_QUIT, "Quitter");
    let command = unsafe {
        // Sans fenêtre au premier plan, le menu d'une icône de notification ne se referme pas.
        let _ = SetForegroundWindow(hwnd);
        let command = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, at.x, at.y, None, hwnd, None).0 as usize;
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        command
    };
    with_app(App::refresh_pointer);
    let action = match command {
        MENU_TOGGLE => {
            if visible {
                Action::Hide
            } else {
                Action::Show
            }
        }
        MENU_ON_TOP => with_app(|app| {
            app.settings.always_on_top = !app.settings.always_on_top;
            Action::Topmost(app.settings.always_on_top)
        })
        .unwrap_or(Action::None),
        MENU_RESET => {
            with_app(App::reset_measurements);
            Action::None
        }
        MENU_QUIT => Action::Close,
        MENU_REDUCED => Action::Reduce(!reduced),
        MENU_SETTINGS => Action::Settings,
        MENU_USAGE => Action::Usage,
        MENU_EXPORT => Action::Export,
        _ => Action::None,
    };
    perform(hwnd, action);
}

/// Exécute la suite d'un message, hors de tout accès à l'état de l'application.
fn perform(hwnd: HWND, action: Action) {
    match action {
        Action::None => {}
        Action::Hide => unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
            with_app(|app| {
                // Masqué par l'utilisateur : la fin d'un plein écran ne le réaffichera pas.
                app.hidden_for_fullscreen = false;
                app.visibility_changed();
            });
        },
        Action::AutoHide => unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
            with_app(App::visibility_changed);
        },
        Action::AutoShow => unsafe {
            with_app(App::render);
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            with_app(|app| {
                app.visibility_changed();
                app.render();
            });
        },
        Action::Show => unsafe {
            with_app(|app| app.hidden_for_fullscreen = false);
            // L'image n'est pas tenue à jour pendant que le widget est masqué.
            with_app(App::render);
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
            with_app(|app| {
                app.visibility_changed();
                app.render();
            });
        },
        Action::Close => unsafe {
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        },
        Action::Settings => {
            // À côté du widget s'il est visible ; un diagnostic ne prend pas le focus.
            let request = with_app(|app| {
                let status = app.recorder.as_ref().map_or_else(|| "Historique désactivé".to_string(), history::Recorder::status);
                (app.settings.clone(), app.visible().then(|| window_bounds(hwnd)), !app.options.enabled, app.history_path.clone(), status, app.startup.clone())
            });
            if let Some((settings, beside, activate, history, status, startup)) = request {
                let history = history.map_or_else(|| "(aucune : diagnostic sans --history-db)".to_string(), |path| path.display().to_string());
                crate::settings_window::open(Some(hwnd), &settings, beside, activate, &history, &status, startup);
            }
        }
        Action::Export => {
            // La boîte de dialogue traite des messages : le contenu est préparé avant, hors de l'état.
            let zone = crate::usage::WindowsZone;
            if let Some(csv) = with_app(|app| crate::export::graph_csv(app.history.iter(), &zone)) {
                let now = (unix_now() * 1000.0) as i64;
                crate::export::save_csv(hwnd, &format!("MiniDebit-{}.csv", crate::export::stamp(now, &zone)), &csv);
            }
        }
        Action::Usage => {
            // À côté du widget s'il est visible ; un diagnostic ne prend pas le focus et ne lit que la base donnée.
            let request = with_app(|app| {
                let source = app.history_path.clone().map_or_else(|| Source::Unavailable("aucune base (diagnostic sans --history-db)".into()), Source::Database);
                (app.settings.clone(), source, app.retention(), app.visible().then(|| window_bounds(hwnd)), !app.options.enabled)
            });
            if let Some((settings, source, retention, beside, activate)) = request {
                usage_window::open(&settings, source, retention, beside, activate);
            }
        }
        Action::Drag(pointer) => unsafe {
            // Windows prend en charge le déplacement, comme pour une barre de titre.
            let _ = ReleaseCapture();
            let position = (pointer.x as u16 as u32 | (pointer.y as u16 as u32) << 16) as isize;
            SendMessageW(hwnd, WM_NCLBUTTONDOWN, Some(WPARAM(HTCAPTION as usize)), Some(LPARAM(position)));
            with_app(|app| {
                app.drag.end();
                app.refresh_pointer();
            });
        },
        Action::BeginResize => unsafe {
            SetCapture(hwnd);
        },
        Action::EndResize => unsafe {
            let _ = ReleaseCapture();
        },
        Action::Resize(width, height) => unsafe {
            let _ = SetWindowPos(hwnd, None, 0, 0, width, height, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
        },
        Action::Topmost(on_top) => unsafe {
            let after = if on_top { HWND_TOPMOST } else { HWND_NOTOPMOST };
            let _ = SetWindowPos(hwnd, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            if let Some(Some(error)) = with_app(App::save_settings) {
                message_box(hwnd, &error, MB_OK | MB_ICONWARNING);
            }
        },
        Action::Reduce(reduced) => {
            with_app(|app| {
                if reduced && !app.settings.reduced {
                    // La hauteur de l'affichage complet est mémorisée pour le retour.
                    app.settings.height = (app.client_size().1 as f32 / app.scale_factor()).round() as i32;
                }
                app.settings.reduced = reduced;
                app.hover = -1;
            });
            fit_window(hwnd);
            // Une fenêtre des paramètres ouverte montre le nouvel état de la case.
            crate::settings_window::set_reduced(reduced);
            if let Some(Some(error)) = with_app(App::save_settings) {
                message_box(hwnd, &error, MB_OK | MB_ICONWARNING);
            }
        }
        Action::Warn(text) => message_box(hwnd, &text, MB_OK | MB_ICONWARNING),
    }
}

/// Donne à la fenêtre la taille de son mode d'affichage. Le bord bas ne bouge pas : le bandeau des
/// débits reste où il est, le graphique apparaît ou disparaît au-dessus. Hors de tout accès à l'état.
fn fit_window(hwnd: HWND) {
    let Some((width, height)) = with_app(|app| app.wanted_size()) else { return };
    let bounds = window_bounds(hwnd);
    if bounds.height() != height {
        let wanted = Bounds::new(bounds.left, bounds.bottom - height, width, height);
        let placed = placement::clamp_into(wanted, working_area(Some(POINT { x: bounds.left, y: bounds.bottom - 1 })));
        unsafe {
            let _ = SetWindowPos(hwnd, None, placed.left, placed.top, width, height, SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
    with_app(|app| {
        app.refresh_pointer();
        app.render();
    });
}

/// Contrôle interne, en diagnostic : envoie à la fenêtre les messages qu'émettraient la souris
/// et le clavier, puis vérifie l'état obtenu. Il vérifie le câblage, pas un geste réel.
fn self_check(hwnd: HWND, path: &Path) -> bool {
    let send = |message: u32, wparam: usize, lparam: isize| unsafe { SendMessageW(hwnd, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))).0 };
    let pack = |x: i32, y: i32| ((y as u16 as u32) << 16 | x as u16 as u32) as isize;
    let state = || with_app(|app| (app.header_visible(), app.hover, app.visible())).unwrap_or((false, -9, false));
    let Some(((width, height), scale)) = with_app(|app| (app.client_size(), app.scale_factor())) else { return false };
    let button = |index: i32| pack(width - ((81 - index * 26 - 12) as f32 * scale) as i32, (18.0 * scale) as i32);

    let header_hidden_before = !state().0;
    send(WM_MOUSEMOVE, 0, pack(width / 3, height / 2));
    let header_on_hover = state() == (true, -1, true);
    send(WM_MOUSEMOVE, 0, button(0));
    let settings_button = state().1 == 0;
    send(WM_MOUSEMOVE, 0, button(1));
    let hide_button = state().1 == 1;
    send(WM_MOUSEMOVE, 0, button(2));
    let quit_button = state().1 == 2;
    send(WM_MOUSELEAVE, 0, 0);
    let header_hidden_after = state() == (false, -1, true);

    // Accrochage : la zone est celle de l'écran sous le pointeur, comme pendant un vrai déplacement.
    let area = working_area(Some(cursor_position()));
    let distance = (8.0 * scale).round() as i32;
    let moved = |left: i32, top: i32| {
        let mut rect = RECT { left, top, right: left + width, bottom: top + height };
        let handled = send(WM_MOVING, 0, &mut rect as *mut RECT as isize) == 1;
        (handled, rect.left, rect.top)
    };
    let middle = area.top + (area.bottom - area.top - height) / 2;
    let snap_left = moved(area.left + distance - 1, middle) == (true, area.left, middle);
    let snap_right = moved(area.right - width - distance + 1, middle) == (true, area.right - width, middle);
    let snap_top = moved(area.left + 300, area.top + 2) == (true, area.left + 300, area.top);
    let snap_bottom = moved(area.left + 300, area.bottom - height - 2) == (true, area.left + 300, area.bottom - height);
    let free = moved(area.left + 300, middle) == (true, area.left + 300, middle);
    let kept_inside = moved(area.left - 500, area.bottom + 500) == (true, area.left, area.bottom - height);

    // Avant le contrôle des paramètres, qui change de carte.
    let restore_checks = restore_check();
    let usage_checks = usage_check(hwnd);
    let settings_checks = settings_check(hwnd, path);

    // Affichage réduit : seul le bandeau des débits reste, le bord bas ne bouge pas, puis retour à la taille d'avant.
    let place = || {
        let bounds = window_bounds(hwnd);
        (bounds.left, bounds.bottom, bounds.width(), bounds.height())
    };
    let full = place();
    perform(hwnd, Action::Reduce(true));
    let (band, reduced) = (with_app(|app| app.wanted_size().1).unwrap_or(0), place());
    let reduced_to_rates = band > 0 && band < full.3 / 2 && reduced == (full.0, full.1, full.2, band);
    send(WM_MOUSEMOVE, 0, pack(full.2 - (69.0 * scale) as i32, (18.0 * scale) as i32));
    let reduced_without_buttons = state().1 == -1;
    send(WM_MOUSELEAVE, 0, 0);
    perform(hwnd, Action::Reduce(false));
    let reduced_restores = place() == full;

    send(WM_KEYDOWN, VK_ESCAPE.0 as usize, 0);
    let escape_hides = !state().2;

    let mut checks = vec![
        ("HeaderHiddenWithoutPointer", header_hidden_before),
        ("HeaderShownOnHover", header_on_hover),
        ("SettingsButtonHover", settings_button),
        ("HideButtonHover", hide_button),
        ("QuitButtonHover", quit_button),
        ("HeaderHiddenAfterLeave", header_hidden_after),
        ("SnapLeft", snap_left),
        ("SnapRight", snap_right),
        ("SnapTop", snap_top),
        ("SnapBottom", snap_bottom),
        ("FreeAwayFromEdges", free),
        ("KeptInsideWorkingArea", kept_inside),
        ("ReducedShowsOnlyRates", reduced_to_rates),
        ("ReducedHasNoHeaderButtons", reduced_without_buttons),
        ("ReducedRestoresFullSize", reduced_restores),
        ("EscapeHides", escape_hides),
    ];
    checks.extend(restore_checks);
    checks.extend(usage_checks);
    checks.extend(settings_checks);
    let passed = checks.iter().all(|(_, ok)| *ok);
    let report: serde_json::Map<String, serde_json::Value> =
        checks.iter().map(|(name, ok)| (name.to_string(), serde_json::Value::Bool(*ok))).chain([("AllPassed".to_string(), passed.into())]).collect();
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    serde_json::to_string_pretty(&report).is_ok_and(|json| std::fs::write(path, json).is_ok()) && passed
}

/// Contrôle interne de la fenêtre Consommation : ouverte comme par le menu, pilotée par les
/// messages qu'émettraient la souris et le clavier. Sans `--history-db`, elle n'a rien à lire.
fn usage_check(hwnd: HWND) -> Vec<(&'static str, bool)> {
    use crate::usage::View;
    let send = |window: HWND, message: u32, wparam: usize, lparam: isize| unsafe { SendMessageW(window, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))) };
    let pack = |(x, y): (i32, i32)| ((y as u16 as u32) << 16 | x as u16 as u32) as isize;
    let state = |wait: u32| usage_window::probe(wait).map(|probe| (probe.ready, probe.view, probe.bars));
    perform(hwnd, Action::Usage);
    let Some(window) = usage_window::handle() else { return vec![("UsageOpen", false)] };
    let mut checks = vec![("UsageOpen", unsafe { IsWindowVisible(window) }.as_bool())];
    let (placed, widget) = (window_bounds(window), window_bounds(hwnd));
    let inside = crate::screen::working_areas(widget).iter().any(|area| area.contains(&placed));
    checks.push(("UsageBesideWidget", inside && placed.overlap(&widget) == 0));
    perform(hwnd, Action::Usage);
    checks.push(("UsageSingleWindow", usage_window::handle() == Some(window)));
    checks.push(("UsageOpensOnSevenDays", state(3000) == Some((true, View::Week, 7))));
    let has_history = with_app(|app| app.history_path.is_some()).unwrap_or(false);
    let read = usage_window::probe(0).is_some_and(|probe| if has_history { probe.samples > 0 && !probe.failed } else { probe.samples == 0 && probe.failed });
    checks.push((if has_history { "UsageReadsHistory" } else { "UsageNothingReadWithoutDatabase" }, read));
    send(window, WM_KEYDOWN, VK_RIGHT.0 as usize, 0);
    checks.push(("UsageRightArrowNextPeriod", state(3000) == Some((true, View::Month, 30))));
    send(window, WM_KEYDOWN, VK_LEFT.0 as usize, 0);
    checks.push(("UsageLeftArrowPreviousPeriod", state(3000) == Some((true, View::Week, 7))));
    if let Some(pill) = usage_window::target(Some(0), 0) {
        send(window, WM_LBUTTONDOWN, 1, pack(pill));
    }
    checks.push(("UsagePeriodClick", state(3000) == Some((true, View::Day, 24))));
    if let Some(bar) = usage_window::target(None, 2) {
        send(window, WM_MOUSEMOVE, 0, pack(bar));
    }
    checks.push(("UsageBarHover", usage_window::probe(0).is_some_and(|probe| probe.hover_bar == 21)));
    send(window, WM_MOUSELEAVE, 0, 0);
    checks.push(("UsageHoverClearedOnLeave", usage_window::probe(0).is_some_and(|probe| probe.hover_bar == -1)));
    send(window, WM_KEYDOWN, VK_F5.0 as usize, 0);
    checks.push(("UsageRefreshKey", state(3000) == Some((true, View::Day, 24))));
    send(window, WM_KEYDOWN, VK_ESCAPE.0 as usize, 0);
    checks.push(("UsageEscapeCloses", usage_window::handle().is_none()));
    checks
}

/// Contrôle interne de la reprise du graphique, seulement avec une base donnée par `--history-db` :
/// le graphique est vidé, puis chaque cas doit le remplir de nouveau depuis l'historique, ou non.
fn restore_check() -> Vec<(&'static str, bool)> {
    if with_app(|app| app.history_path.is_none()).unwrap_or(true) {
        return Vec::new();
    }
    // Ne garde que la dernière mesure, comme si rien n'avait encore été repris.
    let empty = || {
        with_app(|app| {
            app.restored_samples = 0;
            let last = app.history.back().copied();
            app.history.clear();
            app.history.extend(last);
        });
    };
    // Laisse à la lecture en arrière-plan le temps d'arriver ; renvoie le nombre de mesures reprises.
    let restored = |wait_milliseconds: u32| {
        let mut count = 0;
        for _ in 0..wait_milliseconds / 10 {
            count = with_app(|app| {
                app.history_read();
                app.restored_samples
            })
            .unwrap_or(0);
            if count > 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        count
    };
    let change = |edit: &dyn Fn(&mut Settings, &App)| {
        with_app(|app| {
            let mut settings = app.settings.clone();
            edit(&mut settings, app);
            app.apply(settings);
        });
    };
    let at_startup = with_app(|app| app.restored_samples).unwrap_or(0) > 0;
    empty();
    change(&|_, _| {});
    let unchanged = restored(300) == 0;
    change(&|settings, _| settings.history_seconds += 60);
    let longer = restored(3000) > 0;
    empty();
    change(&|settings, _| settings.history_seconds -= 30);
    let shorter = restored(300) == 0;
    // La carte choisie automatiquement, désignée cette fois par son identifiant : même historique.
    change(&|settings, app| settings.adapter_id = app.monitor.active_adapter_key.clone());
    let adapter = restored(3000) > 0;
    // Les mesures reprises précèdent celles en mémoire, dans l'ordre du temps, sous la borne.
    let ordered = with_app(|app| {
        app.history.len() <= app.maximum_samples() && app.history.iter().zip(app.history.iter().skip(1)).all(|(before, after)| before.time <= after.time)
    })
    .unwrap_or(false);
    empty();
    with_app(App::reset_measurements);
    let reset = restored(300) == 0 && with_app(|app| app.history.len()) == Some(1);
    vec![
        ("RestoredAtStartup", at_startup),
        ("NoRestoreWithoutChange", unchanged),
        ("RestoredOnLongerPeriod", longer),
        ("NoRestoreOnShorterPeriod", shorter),
        ("RestoredOnAdapterChange", adapter),
        ("RestoredSamplesOrderedAndBounded", ordered),
        ("NoRestoreAfterReset", reset),
    ]
}

/// Contrôle interne de la fenêtre des paramètres : l'ouvre comme le fait la roue dentée, y fait
/// des choix par les messages qu'émettraient les contrôles, puis vérifie que « Enregistrer »
/// les applique au widget et qu'« Annuler » ne change rien. En diagnostic, rien n'est écrit.
/// Une capture du widget après l'enregistrement est déposée à côté du rapport.
fn settings_check(hwnd: HWND, report: &Path) -> Vec<(&'static str, bool)> {
    use crate::settings_window::{self, TestControls};
    let message = |window: HWND, message: u32, wparam: usize, lparam: isize| unsafe {
        SendMessageW(window, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))).0
    };
    // Notification d'un contrôle à la fenêtre des paramètres, comme après un vrai choix.
    let notify = |controls: &TestControls, control: HWND, code: u32| {
        let id = unsafe { GetDlgCtrlID(control) } as usize;
        message(controls.window, WM_COMMAND, (code as usize) << 16 | id, control.0 as isize);
    };
    let choose = |controls: &TestControls, combo: HWND, index: usize| {
        message(combo, CB_SETCURSEL, index, 0);
        notify(controls, combo, CBN_SELCHANGE);
    };
    let check = |controls: &TestControls, box_: HWND, on: bool| {
        message(box_, BM_SETCHECK, on as usize, 0);
        notify(controls, box_, BN_CLICKED);
    };
    // La saisie prévient d'elle-même la fenêtre (EN_CHANGE).
    let type_text = |edit: HWND, text: &str| unsafe {
        let text = wide(text);
        let _ = SetWindowTextW(edit, PCWSTR(text.as_ptr()));
    };
    let text_of = |window: HWND| {
        let mut buffer = [0u16; 64];
        let length = unsafe { GetWindowTextW(window, &mut buffer) }.max(0) as usize;
        String::from_utf16_lossy(&buffer[..length])
    };
    let open = || {
        perform(hwnd, Action::Settings);
        settings_window::test_controls()
    };
    let button = |controls: &TestControls, id: MESSAGEBOX_RESULT| {
        message(controls.window, WM_COMMAND, id.0 as usize, 0);
    };
    // Réglages du widget que ce contrôle modifie : thème sombre, opacité, cadre, carte.
    let applied = || {
        with_app(|app| (app.settings.dark, app.settings.opacity_percent, app.settings.frame.enabled, app.settings.adapter_id.clone(), app.settings.show_public_ipv4))
    };
    let closed = || settings_window::handle().is_none();
    let mut checks = Vec::new();

    let before = applied();
    let Some(controls) = open() else { return vec![("SettingsOpen", false)] };
    let window = controls.window;
    checks.push(("SettingsOpen", settings_window::handle() == Some(window) && unsafe { IsWindowVisible(window) }.as_bool()));
    // La hauteur suit l'onglet le plus haut : elle doit rester sous celle d'un écran de 1080 px, barre des tâches déduite.
    let logical_height = window_bounds(window).height() as f32 / dpi_scale(window);
    checks.push(("SettingsFitA1080Screen", logical_height > 400.0 && logical_height <= settings_window::TALLEST_WINDOW as f32));
    // Placée à côté du widget : dans une zone utilisable, sans le recouvrir.
    let (placed, widget) = (window_bounds(window), window_bounds(hwnd));
    let inside = crate::screen::working_areas(widget).iter().any(|area| area.contains(&placed));
    checks.push(("SettingsBesideWidget", inside && placed.overlap(&widget) == 0));
    // Une seconde demande ramène la même fenêtre.
    checks.push(("SettingsSingleWindow", open().is_some_and(|again| again.window == window)));

    choose(&controls, controls.theme, 0);
    type_text(controls.opacity, "60");
    check(&controls, controls.frame_enabled, false);
    choose(&controls, controls.adapter, 1);
    check(&controls, controls.show_public_ipv4, false);
    // En diagnostic, cocher « Lancer avec Windows » ne touche pas au registre.
    let registered = crate::startup::Registration::for_this_program().enabled();
    check(&controls, controls.start_with_windows, !registered);
    checks.push(("SettingsNotAppliedBeforeSave", applied() == before));
    button(&controls, IDOK);
    checks.push(("SettingsSavedToWidget", applied() == Some((true, 60, false, "all".to_string(), false))));
    checks.push(("StartupUntouchedInDiagnostic", crate::startup::Registration::for_this_program().enabled() == registered));
    checks.push(("SettingsClosedAfterSave", closed()));
    let captured = with_app(|app| {
        if app.options.demo_chart {
            // Le changement de carte a vidé le graphique.
            app.seed_preview();
        }
        app.capture_preview(&report.with_file_name("widget-apres-parametres.png"), false)
    });
    checks.push(("WidgetRenderedAfterSave", captured == Some(true)));

    // À la réouverture, la fenêtre montre les réglages enregistrés ; Annuler ne change rien.
    let Some(controls) = open() else { return checks.into_iter().chain([("SettingsReopen", false)]).collect() };
    let shown = message(controls.theme, CB_GETCURSEL, 0, 0) == 0
        && text_of(controls.opacity) == "60"
        && message(controls.frame_enabled, BM_GETCHECK, 0, 0) == 0
        && message(controls.adapter, CB_GETCURSEL, 0, 0) == 1
        && message(controls.show_public_ipv4, BM_GETCHECK, 0, 0) == 0
        && message(controls.start_with_windows, BM_GETCHECK, 0, 0) == 0;
    checks.push(("SettingsReopenedWithSavedValues", shown));
    let saved = applied();
    choose(&controls, controls.theme, 1);
    type_text(controls.opacity, "45");
    check(&controls, controls.frame_enabled, true);
    choose(&controls, controls.adapter, 0);
    check(&controls, controls.show_public_ipv4, true);
    button(&controls, IDCANCEL);
    checks.push(("CancelChangesNothing", applied() == saved));
    checks.push(("SettingsClosedAfterCancel", closed()));

    // « Rétablir le cadre par défaut » recoche le cadre, que l'enregistrement précédent a retiré.
    let reset = open().is_some_and(|controls| {
        notify(&controls, controls.reset_frame, BN_CLICKED);
        let restored = message(controls.frame_enabled, BM_GETCHECK, 0, 0) == 1;
        button(&controls, IDCANCEL);
        !controls.reset_frame.is_invalid() && restored
    });
    checks.push(("ResetFrameRestoresDefault", reset));

    // Clavier : la touche passe par le même traitement que dans la boucle de messages.
    // Entrée enregistre, Échap annule.
    let opacity_after_key = |entry: &str, key: VIRTUAL_KEY| {
        let controls = open()?;
        type_text(controls.opacity, entry);
        let pressed = MSG { hwnd: controls.opacity, message: WM_KEYDOWN, wParam: WPARAM(key.0 as usize), ..Default::default() };
        let handled = unsafe { IsDialogMessageW(controls.window, &pressed) }.as_bool();
        applied().map(|(_, opacity, _, _, _)| (handled, opacity, closed()))
    };
    checks.push(("EnterSaves", opacity_after_key("70", VK_RETURN) == Some((true, 70, true))));
    checks.push(("EscapeCancels", opacity_after_key("50", VK_ESCAPE) == Some((true, 70, true))));

    // Saisie illisible : la dernière valeur valide est gardée. Saisie hors limites : ramenée à la borne.
    let opacity_after = |entry: &str| {
        let controls = open()?;
        type_text(controls.opacity, entry);
        button(&controls, IDOK);
        applied().map(|(_, opacity, _, _, _)| opacity)
    };
    checks.push(("UnreadableEntryKeepsValue", opacity_after("abc") == Some(70)));
    checks.push(("OutOfRangeEntryClamped", opacity_after("5") == Some(35) && closed()));

    // Case « Affichage réduit » : enregistrée, elle réduit le widget au bandeau des débits ; décochée, elle rend sa taille.
    let shape = || {
        let bounds = window_bounds(hwnd);
        with_app(|app| (app.settings.reduced, bounds.bottom, bounds.height(), app.wanted_size().1))
    };
    let reduced_by_box = |on: bool| {
        let controls = open()?;
        let shown = unsafe { SendMessageW(controls.reduced, BM_GETCHECK, None, None) }.0 == 1;
        check(&controls, controls.reduced, on);
        button(&controls, IDOK);
        shape().map(|shape| (shown, shape))
    };
    let full = shape();
    let reduced = reduced_by_box(true);
    checks.push(("ReducedBoxReduces", matches!((full, reduced), (Some((false, bottom, height, _)), Some((false, (true, low, band, wanted)))) if low == bottom && band == wanted && band < height / 2)));
    // Le menu du widget et la case d'une fenêtre ouverte restent d'accord.
    let follows = open().is_some_and(|controls| {
        perform(hwnd, Action::Reduce(false));
        let unchecked = unsafe { SendMessageW(controls.reduced, BM_GETCHECK, None, None) }.0 == 0;
        perform(hwnd, Action::Reduce(true));
        let rechecked = unsafe { SendMessageW(controls.reduced, BM_GETCHECK, None, None) }.0 == 1;
        button(&controls, IDCANCEL);
        unchecked && rechecked
    });
    checks.push(("ReducedBoxFollowsMenu", follows));
    checks.push(("ReducedBoxRestores", reduced_by_box(false).map(|(shown, shape)| (shown, Some(shape))) == Some((true, full))));
    checks
}

/// Applique au widget les réglages enregistrés dans la fenêtre des paramètres, puis les mémorise.
pub fn apply_settings(settings: Settings) {
    let Some((hwnd, (on_top, interval))) = with_app(|app| (app.hwnd, app.apply(settings))) else { return };
    unsafe {
        let after = if on_top { HWND_TOPMOST } else { HWND_NOTOPMOST };
        let _ = SetWindowPos(hwnd, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        SetTimer(Some(hwnd), TIMER_MEASURE, interval, None);
    }
    if let Some(settings) = with_app(|app| app.settings.clone()) {
        usage_window::apply_settings(&settings);
    }
    // En affichage réduit, la hauteur suit la police, le bandeau compact et le cadre.
    fit_window(hwnd);
    let error = with_app(|app| {
        app.update_tray_tip();
        app.refresh_tooltip();
        app.render();
        app.save_settings()
    });
    if let Some(Some(error)) = error {
        message_box(hwnd, &error, MB_OK | MB_ICONWARNING);
    }
}

fn taskbar_created() -> u32 {
    static MESSAGE: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}

extern "system" fn window_procedure(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let (x, y) = (low_word(lparam.0), high_word(lparam.0));
    let action = match message {
        WM_TIMER => {
            match wparam.0 {
                TIMER_MEASURE => {
                    let action = with_app(|app| {
                        app.tick();
                        app.fullscreen_action()
                    });
                    perform(hwnd, action.unwrap_or(Action::None));
                }
                TIMER_WARMUP => unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER_WARMUP);
                    with_app(|app| {
                        app.cpu_baseline = process_cpu_seconds();
                        app.watch = Instant::now();
                    });
                },
                TIMER_FINISH => unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER_FINISH);
                    with_app(App::finish_diagnostic);
                    if let Some(Some(path)) = with_app(|app| app.options.self_check.clone()) {
                        if !self_check(hwnd, &path) {
                            with_app(|app| app.exit_code = 1);
                        }
                    }
                    let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                },
                _ => {}
            }
            return LRESULT(0);
        }
        WM_MOUSEMOVE => with_app(|app| app.mouse_move(x, y)),
        WM_MOUSELEAVE => with_app(|app| {
            app.mouse_leave();
            Action::None
        }),
        WM_LBUTTONDOWN => with_app(|app| app.mouse_down(x, y, false)),
        WM_LBUTTONDBLCLK => with_app(|app| app.mouse_down(x, y, true)),
        WM_LBUTTONUP => with_app(|app| if app.resizing.is_some() { Action::EndResize } else { Action::None }),
        WM_CAPTURECHANGED => with_app(|app| {
            // Fin du redimensionnement, y compris s'il est interrompu par Windows.
            if app.resizing.take().is_none() {
                return Action::None;
            }
            app.pointer_inside = app.pointer_over_window();
            app.tracking_leave = false;
            app.render();
            app.save_settings().map_or(Action::None, Action::Warn)
        }),
        WM_SETCURSOR if low_word(lparam.0) as u32 == HTCLIENT => {
            let mut point = cursor_position();
            let cursor = with_app(|app| {
                unsafe {
                    let _ = ScreenToClient(hwnd, &mut point);
                }
                if app.resizing.is_some() || app.in_resize_corner(point.x, point.y) {
                    IDC_SIZENWSE
                } else if app.button_at(point.x, point.y) >= 0 {
                    IDC_HAND
                } else {
                    IDC_ARROW
                }
            });
            if let Some(cursor) = cursor {
                unsafe { SetCursor(LoadCursorW(None, cursor).ok()) };
                return LRESULT(1);
            }
            None
        }
        WM_CONTEXTMENU => {
            // Coordonnées (-1, -1) : menu demandé au clavier.
            let at = if (x, y) == (-1, -1) { cursor_position() } else { POINT { x, y } };
            show_menu(hwnd, at);
            return LRESULT(0);
        }
        WM_KEYDOWN if wparam.0 == VK_ESCAPE.0 as usize => Some(Action::Hide),
        // Ctrl+H ouvre la fenêtre Consommation.
        WM_KEYDOWN if wparam.0 == 'H' as usize && unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0 => Some(Action::Usage),
        // Ctrl+, ouvre les paramètres.
        WM_KEYDOWN if wparam.0 == VK_OEM_COMMA.0 as usize && unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0 => Some(Action::Settings),
        WM_MOVING => {
            let handled = with_app(|app| app.moving(unsafe { &mut *(lparam.0 as *mut RECT) })).unwrap_or(false);
            if handled {
                return LRESULT(1);
            }
            None
        }
        WM_EXITSIZEMOVE => with_app(|app| {
            app.drag.end();
            app.save_settings().map_or(Action::None, Action::Warn)
        }),
        WM_SIZE => with_app(|app| {
            app.render();
            Action::None
        }),
        WM_DPICHANGED => {
            // La taille logique est conservée ; Windows propose la nouvelle position.
            let suggested = unsafe { *(lparam.0 as *const RECT) };
            let scale = high_word(wparam.0 as isize) as f32 / 96.0;
            let logical = with_app(|app| {
                let height = if app.settings.reduced { render::reduced_height(&app.fonts, &app.settings) } else { app.settings.height as f32 };
                (app.settings.width as f32, height)
            });
            if let Some((width, height)) = logical {
                unsafe {
                    let (width, height) = ((width * scale).round() as i32, (height * scale).round() as i32);
                    let _ = SetWindowPos(hwnd, None, suggested.left, suggested.top, width, height, SWP_NOZORDER | SWP_NOACTIVATE);
                }
            }
            return LRESULT(0);
        }
        WM_TRAY => {
            match lparam.0 as u32 {
                WM_LBUTTONDBLCLK => perform(hwnd, Action::Show),
                WM_RBUTTONUP => show_menu(hwnd, cursor_position()),
                _ => {}
            }
            return LRESULT(0);
        }
        WM_SETTINGCHANGE => {
            // Passage de Windows en clair ou en sombre, quand le thème le suit.
            if let Some(Some(settings)) = with_app(App::system_theme_changed) {
                usage_window::apply_settings(&settings);
            }
            None
        }
        WM_OTHER_INSTANCE => Some(Action::Show),
        WM_HISTORY_READ => {
            with_app(App::history_read);
            return LRESULT(0);
        }
        WM_ENDSESSION => {
            if wparam.0 != 0 {
                // Windows s'arrête ou la session se ferme : le dernier lot de mesures est écrit
                // (attente bornée), puis les réglages ; WM_CLOSE n'arrivera pas.
                crate::log::write("Fermeture de session Windows");
                with_app(|app| {
                    if let Some(recorder) = app.recorder.as_mut() {
                        recorder.close();
                    }
                    app.save_settings()
                });
            }
            return LRESULT(0);
        }
        WM_CLOSE => {
            usage_window::close();
            let error = with_app(|app| {
                unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER_MEASURE);
                }
                app.remove_tray_icon();
                // Le dernier lot de mesures est écrit avant la fermeture ; l'attente est bornée.
                if let Some(recorder) = app.recorder.as_mut() {
                    recorder.close();
                }
                app.save_settings()
            });
            if let Some(Some(error)) = error {
                message_box(hwnd, &error, MB_OK | MB_ICONWARNING);
            }
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            return LRESULT(0);
        }
        WM_DESTROY => {
            let code = with_app(|app| {
                app.remove_tray_icon();
                app.exit_code
            });
            unsafe { PostQuitMessage(code.unwrap_or(0)) };
            return LRESULT(0);
        }
        _ if message == taskbar_created() => {
            // L'Explorateur a redémarré : l'icône de notification doit être recréée.
            with_app(App::add_tray_icon);
            return LRESULT(0);
        }
        _ => None,
    };
    match action {
        Some(action) => {
            perform(hwnd, action);
            LRESULT(0)
        }
        None => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

/// Ouvre le widget et traite ses messages jusqu'à sa fermeture ; renvoie le code de sortie.
pub fn run(options: Options) -> i32 {
    let Options { mut settings, settings_path, diagnostic, history_path, startup, capture, capture_hover, report, self_check, demo_chart, long_benchmark, activation } =
        options;
    settings.normalize();
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else { return 1 };
        let instance = HINSTANCE(module.0);
        let controls = INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_WIN95_CLASSES };
        let _ = InitCommonControlsEx(&controls);

        // L'icône est la ressource n° 1 de l'exécutable (voir build.rs).
        let load_icon = |size: i32| {
            LoadImageW(Some(instance), PCWSTR(1 as *const u16), IMAGE_ICON, size, size, LR_DEFAULTCOLOR).map(|handle| HICON(handle.0)).unwrap_or_default()
        };
        let small_icon = load_icon(GetSystemMetrics(SM_CXSMICON));
        let class_name = w!("MiniDebit.Widget");
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(window_procedure),
            hInstance: instance,
            hIcon: load_icon(GetSystemMetrics(SM_CXICON)),
            hIconSm: small_icon,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: class_name,
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            return 1;
        }

        // Position mémorisée, ou coin inférieur droit de l'écran principal au premier lancement.
        let saved = settings.x.zip(settings.y);
        let anchor = saved.map(|(x, y)| POINT { x, y });
        let start = anchor.unwrap_or_else(|| {
            let area = working_area(None);
            POINT { x: area.left, y: area.top }
        });
        let mut style = WS_EX_LAYERED | WS_EX_TOOLWINDOW;
        if settings.always_on_top {
            style |= WS_EX_TOPMOST;
        }
        let title = wide(TITLE);
        let Ok(hwnd) =
            CreateWindowExW(style, class_name, PCWSTR(title.as_ptr()), WS_POPUP, start.x, start.y, 1, 1, None, None, Some(instance), None)
        else {
            return 1;
        };
        // La taille mémorisée est en pixels logiques : l'échelle est celle de l'écran d'arrivée.
        let scale = dpi_scale(hwnd);
        let logical_height = if settings.reduced { render::reduced_height(&Fonts::new(&settings), &settings) } else { settings.height as f32 };
        let (width, height) = ((settings.width as f32 * scale).round() as i32, (logical_height * scale).round() as i32);
        let wanted = match saved {
            Some((x, y)) => Bounds::new(x, y, width, height),
            None => {
                let area = working_area(None);
                Bounds::new(area.right - width - (24.0 * scale).round() as i32, area.bottom - height - (24.0 * scale).round() as i32, width, height)
            }
        };
        let placed = placement::clamp_into(wanted, working_area(Some(POINT { x: wanted.left, y: wanted.top })));
        let _ = SetWindowPos(hwnd, None, placed.left, placed.top, width, height, SWP_NOZORDER | SWP_NOACTIVATE);

        let mut app = App {
            hwnd,
            fonts: Fonts::new(&settings),
            settings,
            settings_path,
            options: Diagnostic { enabled: diagnostic, capture, capture_hover, report: report.clone(), self_check, demo_chart },
            monitor: NetworkMonitor::default(),
            smoother: RateSmoother::default(),
            public_ipv4: PublicIpv4::default(),
            lookup_allowed: !diagnostic || report.is_some(),
            displayed_adapter: String::new(),
            measured_adapter: String::new(),
            history: VecDeque::new(),
            recorder: history_path.clone().map(|path| history::Recorder::new(path, std::time::Duration::from_secs(30))),
            history_path,
            startup,
            storage_alerted: false,
            hidden_for_fullscreen: false,
            restore_ticket: 0,
            restored_samples: 0,
            restored: channel(),
            current: Sample::default(),
            scale: 125_000.0,
            peak: TrafficPeak::default(),
            average: TrafficAverage::default(),
            surface: None,
            hover: -1,
            pointer_inside: false,
            tracking_leave: false,
            preview_header: None,
            resizing: None,
            drag: WindowDrag::default(),
            tick_count: 0,
            sample_count: 0,
            icon: small_icon,
            tray: false,
            tooltip: HWND::default(),
            tooltip_text: String::new(),
            cpu_baseline: process_cpu_seconds(),
            watch: Instant::now(),
            exit_code: 0,
        };
        app.create_tooltip(instance);
        app.configure_recorder();
        app.add_tray_icon();
        // La première mesure demande aussi la reprise du graphique, dès qu'une carte est mesurée.
        app.tick();
        app.render();
        let (interval, hidden) = (app.settings.interval_ms as u32, app.settings.start_hidden && !diagnostic);
        APP.with(|cell| *cell.borrow_mut() = Some(app));

        SetTimer(Some(hwnd), TIMER_MEASURE, interval, None);
        if diagnostic {
            // Deux secondes de démarrage, puis la mesure du coût ; durées de la version C#.
            let duration = if long_benchmark { 72_000 } else if report.is_some() { 32_000 } else { 8_000 };
            SetTimer(Some(hwnd), TIMER_WARMUP, 2_000, None);
            SetTimer(Some(hwnd), TIMER_FINISH, duration, None);
        }
        if !hidden {
            // Un diagnostic ne prend jamais le focus de l'utilisateur.
            let _ = ShowWindow(hwnd, if diagnostic { SW_SHOWNOACTIVATE } else { SW_SHOW });
        }

        if let Some(event) = activation {
            // Un second lancement signale cet événement : le widget se réaffiche.
            let (event, window) = (event.0 as usize, hwnd.0 as usize);
            std::thread::spawn(move || {
                while WaitForSingleObject(HANDLE(event as *mut _), INFINITE) == WAIT_OBJECT_0 {
                    let _ = PostMessageW(Some(HWND(window as *mut _)), WM_OTHER_INSTANCE, WPARAM(0), LPARAM(0));
                }
            });
        }

        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            // Tabulation, Entrée et Échap dans la fenêtre des paramètres.
            if crate::settings_window::handle().is_some_and(|window| IsDialogMessageW(window, &message).as_bool()) {
                continue;
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        // L'état (polices, image) est libéré avant l'arrêt de GDI+ par l'appelant.
        APP.with(|cell| cell.borrow_mut().take());
        message.wParam.0 as i32
    }
}
