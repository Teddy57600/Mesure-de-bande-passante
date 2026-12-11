//! Fenêtre des paramètres : six onglets de contrôles Windows standards et des aperçus dessinés
//! comme le widget. Même disposition que la version C# (`SettingsForm.cs`).

use crate::startup::Registration;
use crate::gdip::wide;
use crate::placement::{self, Bounds};
use crate::render::{self, Fonts};
use crate::screen::{dpi_scale, window_bounds, working_area, working_areas};
use crate::settings::{FrameAppearance, GraphAppearance, MaximumTextAppearance, RateAppearance, Rgb, Settings, resolve};
use crate::surface::Surface;
use crate::units;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, CreateSolidBrush, DEFAULT_CHARSET, DT_CENTER, DT_SINGLELINE,
    DT_VCENTER, DeleteObject, DrawTextW, EndPaint, FillRect, FrameRect, HDC, HFONT, InvalidateRect, LOGFONTW, OUT_DEFAULT_PRECIS,
    PAINTSTRUCT, RDW_ALLCHILDREN, RDW_ERASE, RDW_INVALIDATE, RDW_UPDATENOW, RedrawWindow, ScreenToClient, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::Dialogs::{
    CC_FULLOPEN, CC_RGBINIT, CF_EFFECTS, CF_ENABLEHOOK, CF_FORCEFONTEXIST, CF_INITTOLOGFONTSTRUCT, CF_LIMITSIZE, CF_SCREENFONTS,
    CHOOSECOLORW, CHOOSEFONTW, ChooseColorW, ChooseFontW,
};
use windows::Win32::UI::Controls::{
    DRAWITEMSTRUCT, NMHDR, NMUPDOWN, ODS_DISABLED, ODS_SELECTED, TCIF_TEXT, TCITEMW, TCM_GETCURSEL, TCM_INSERTITEMW, TCM_SETCURSEL,
    TCN_SELCHANGE, UDM_SETBUDDY, UDM_SETPOS32, UDM_SETRANGE32, UDN_DELTAPOS, UDS_ALIGNRIGHT, UDS_ARROWKEYS, UPDOWN_CLASSW, WC_TABCONTROLW,
};
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

/// Origine des pages d'onglet et largeur de la zone cliente, en pixels logiques. La hauteur de la
/// fenêtre n'est pas fixée : elle suit l'onglet le plus haut (`Ui::end`, `client_height`).
const PAGE: (i32, i32) = (28, 109);
const CLIENT_WIDTH: i32 = 560;
/// Onglets, dans l'ordre : les options de capture de `main.rs` suivent le même ordre.
const TABS: [&str; 7] = ["Général", "Affichage", "Graphique", "Débits", "Historique", "Cadre", "Texte Max"];
/// Hauteur logique maximale de la fenêtre, barre de titre comprise : elle doit tenir sur un écran
/// de 1080 px de haut, barre des tâches déduite. Au-delà, répartir les réglages sur un onglet de plus.
pub const TALLEST_WINDOW: i32 = 1032;

/// Bas du cadre de la page d'onglet, pour un contenu de cette hauteur.
fn page_bottom(content: i32) -> i32 {
    PAGE.1 + content + 4
}

/// Hauteur de la zone cliente : pages, puis boutons du bas.
fn client_height(content: i32) -> i32 {
    page_bottom(content) + 16 + 34 + 17
}
/// Page des contrôles toujours visibles (titre, onglets, boutons du bas).
const COMMON: usize = usize::MAX;
/// Les textes d'aide, grisés, reçoivent un identifiant à partir de celui-ci.
const FIRST_HINT: i32 = 5000;

const BACKGROUND: Rgb = Rgb::new(246, 249, 253);
const TEXT: Rgb = Rgb::new(27, 42, 61);
const MUTED: Rgb = Rgb::new(94, 115, 141);
const ACCENT: Rgb = Rgb::new(21, 110, 137);

const SS_NOPREFIX: u32 = 0x80;
const SS_CENTERIMAGE: u32 = 0x200;
const SS_OWNERDRAW: u32 = 0x0D;

// Indices des champs de couleur.
const DOWN: usize = 0;
const UP: usize = 1;
const GRAPH_BACKGROUND: usize = 2;
const GRID: usize = 3;
const RATE_BACKGROUND: usize = 4;
const RATE_TEXT: usize = 5;
const FRAME: usize = 6;
const MAXIMUM: usize = 7;

// Indices des aperçus ; le premier (0) est celui du graphique.
const PREVIEW_RATES: usize = 1;
const PREVIEW_FRAME: usize = 2;
const PREVIEW_MAXIMUM: usize = 3;

const TIMER_CAPTURE: usize = 1;

#[derive(Clone, Copy)]
enum Act {
    Color(usize),
    Font { maximum: bool },
    ResetGraph,
    ResetRates,
    ResetFrame,
    ResetMaximum,
}

fn colorref(color: Rgb) -> COLORREF {
    COLORREF(color.r as u32 | (color.g as u32) << 8 | (color.b as u32) << 16)
}

fn hex(color: Rgb) -> String {
    format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b)
}

fn send(hwnd: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    unsafe { SendMessageW(hwnd, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))).0 }
}

fn window_text(hwnd: HWND) -> String {
    let mut buffer = [0u16; 256];
    let length = unsafe { GetWindowTextW(hwnd, &mut buffer) }.max(0) as usize;
    String::from_utf16_lossy(&buffer[..length])
}

fn set_text(hwnd: HWND, text: &str) {
    if window_text(hwnd) != text {
        let text = wide(text);
        unsafe {
            let _ = SetWindowTextW(hwnd, PCWSTR(text.as_ptr()));
        }
    }
}

fn checked(hwnd: HWND) -> bool {
    send(hwnd, BM_GETCHECK, 0, 0) == 1
}

fn set_check(hwnd: HWND, on: bool) {
    send(hwnd, BM_SETCHECK, on as usize, 0);
}

fn combo_index(hwnd: HWND) -> i32 {
    send(hwnd, CB_GETCURSEL, 0, 0) as i32
}

fn set_combo(hwnd: HWND, index: i32) {
    send(hwnd, CB_SETCURSEL, index.max(0) as usize, 0);
}

fn enable(hwnd: HWND, on: bool) {
    unsafe {
        let _ = EnableWindow(hwnd, on);
    }
}

fn invalidate(hwnd: HWND) {
    unsafe {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

/// Lit un nombre saisi : virgule ou point, espaces de milliers ignorés.
pub fn parse_number(text: &str) -> Option<f64> {
    let cleaned: String = text.chars().filter(|c| !c.is_whitespace() && *c != '\u{a0}' && *c != '\u{202f}').map(|c| if c == ',' { '.' } else { c }).collect();
    cleaned.parse::<f64>().ok().filter(|value| value.is_finite())
}

/// Champ numérique : zone de saisie et ses deux flèches.
struct Number {
    edit: HWND,
    spin: HWND,
    min: f64,
    max: f64,
    step: f64,
    decimals: usize,
    /// Dernière valeur valide : une saisie illisible ne la remplace pas.
    last: Cell<f64>,
}

impl Number {
    fn value(&self) -> f64 {
        if let Some(value) = parse_number(&window_text(self.edit)) {
            self.last.set(value.clamp(self.min, self.max));
        }
        self.last.get()
    }

    fn set(&self, value: f64) {
        let value = value.clamp(self.min, self.max);
        self.last.set(value);
        set_text(self.edit, &units::number(value, self.decimals));
    }

    /// Remet en forme la saisie (bornes, décimales).
    fn tidy(&self) {
        self.set(self.value());
    }

    fn step_by(&self, direction: f64) {
        self.set(self.value() + direction * self.step);
    }

    fn enable(&self, on: bool) {
        enable(self.edit, on);
        enable(self.spin, on);
    }
}

/// Champ de couleur : pastille cliquable et, selon le cas, case « automatique ».
struct ColorField {
    button: HWND,
    automatic: Option<HWND>,
    hex: String,
}

impl ColorField {
    fn is_automatic(&self) -> bool {
        self.automatic.is_some_and(checked)
    }

    /// Valeur à enregistrer : vide quand la couleur est automatique.
    fn value(&self) -> String {
        if self.is_automatic() { String::new() } else { self.hex.clone() }
    }

    fn set(&mut self, value: &str) {
        if !value.is_empty() {
            self.hex = value.to_string();
        }
        if let Some(automatic) = self.automatic {
            set_check(automatic, value.is_empty());
        }
        invalidate(self.button);
    }

    /// Une couleur automatique montre ce qu'elle vaudra avec les réglages en cours.
    fn update_automatic(&mut self, color: Rgb) {
        if self.is_automatic() && self.hex != hex(color) {
            self.hex = hex(color);
            invalidate(self.button);
        }
    }

    fn enable(&self, on: bool) {
        enable(self.button, on);
        if let Some(automatic) = self.automatic {
            enable(automatic, on);
        }
    }
}

/// Création des contrôles, en pixels logiques mis à l'échelle de l'écran.
struct Ui {
    parent: HWND,
    instance: HINSTANCE,
    font: HFONT,
    scale: f32,
    next_id: i32,
    next_hint: i32,
    page: usize,
    pages: Vec<(HWND, usize)>,
    /// Mise en page calculée : prochaine position libre de la page en cours, de haut en bas.
    cursor: i32,
    /// Hauteur du contenu de la page la plus haute.
    content: i32,
}

impl Ui {
    /// Commence une page d'onglet : ses éléments s'empilent ensuite dans l'ordre de leur création.
    fn begin(&mut self, page: usize) {
        (self.page, self.cursor) = (page, 12);
    }

    /// Termine la page : la fenêtre prendra la hauteur de la page la plus haute.
    fn end(&mut self) {
        self.content = self.content.max(self.cursor);
        self.page = COMMON;
    }

    fn space(&mut self, height: i32) {
        self.cursor += height;
    }

    /// Réserve une bande de cette hauteur sur toute la largeur de la page ; renvoie son haut.
    fn band(&mut self, height: i32) -> i32 {
        let top = self.cursor;
        self.cursor += height;
        top
    }

    fn px(&self, value: i32) -> i32 {
        (value as f32 * self.scale).round() as i32
    }

    fn id(&mut self) -> i32 {
        self.next_id += 1;
        self.next_id
    }

    #[allow(clippy::too_many_arguments)]
    fn create(&mut self, class: PCWSTR, text: &str, style: u32, edge: bool, x: i32, y: i32, width: i32, height: i32, id: i32) -> HWND {
        let text = wide(text);
        let visible = if self.page == COMMON || self.page == 0 { WS_VISIBLE.0 } else { 0 };
        let extended = if edge { WS_EX_CLIENTEDGE } else { WINDOW_EX_STYLE(0) };
        let hwnd = unsafe {
            CreateWindowExW(
                extended,
                class,
                PCWSTR(text.as_ptr()),
                WINDOW_STYLE(style | WS_CHILD.0 | visible),
                self.px(x),
                self.px(y),
                self.px(width),
                self.px(height),
                Some(self.parent),
                Some(HMENU(id as usize as *mut _)),
                Some(self.instance),
                None,
            )
        }
        .unwrap_or_default();
        send(hwnd, WM_SETFONT, self.font.0 as usize, 1);
        self.pages.push((hwnd, self.page));
        hwnd
    }

    /// Texte sur toute la largeur de la page.
    fn label(&mut self, text: &str, height: i32) -> HWND {
        let (id, y) = (self.id(), self.band(height));
        self.create(w!("STATIC"), text, SS_NOPREFIX, false, PAGE.0 + 12, PAGE.1 + y, 476, height, id)
    }

    /// Texte d'aide grisé ; sa hauteur suit son nombre de lignes.
    fn hint(&mut self, text: &str) -> HWND {
        self.next_hint += 1;
        let (id, height) = (self.next_hint, text.lines().count() as i32 * 20 + 6);
        let y = self.band(height);
        self.create(w!("STATIC"), text, SS_NOPREFIX, false, PAGE.0 + 12, PAGE.1 + y, 476, height, id)
    }

    /// Ligne suivante du tableau : pose son libellé et renvoie la cellule du contrôle (x, y, largeur, hauteur).
    fn row(&mut self, height: i32, text: &str) -> (i32, i32, i32, i32) {
        let y = self.band(height);
        let id = self.id();
        self.create(w!("STATIC"), text, SS_NOPREFIX | SS_CENTERIMAGE, false, PAGE.0 + 15, PAGE.1 + y + 3, 189, height - 6, id);
        (PAGE.0 + 210, PAGE.1 + y + 3, 275, height - 6)
    }

    fn combo(&mut self, cell: (i32, i32, i32, i32), items: &[&str], selected: i32) -> HWND {
        let id = self.id();
        let style = CBS_DROPDOWNLIST as u32 | WS_VSCROLL.0 | WS_TABSTOP.0;
        let combo = self.create(w!("COMBOBOX"), "", style, false, cell.0, cell.1, cell.2, 320, id);
        for item in items {
            let item = wide(item);
            send(combo, CB_ADDSTRING, 0, item.as_ptr() as isize);
        }
        set_combo(combo, selected);
        combo
    }

    fn check(&mut self, cell: (i32, i32, i32, i32), text: &str, on: bool) -> HWND {
        let id = self.id();
        let check = self.create(w!("BUTTON"), text, BS_AUTOCHECKBOX as u32 | WS_TABSTOP.0, false, cell.0, cell.1, cell.2, cell.3, id);
        set_check(check, on);
        check
    }

    fn number(&mut self, cell: (i32, i32, i32, i32), min: f64, max: f64, value: f64, step: f64, decimals: usize) -> Number {
        let id = self.id();
        let edit = self.create(w!("EDIT"), "", ES_AUTOHSCROLL as u32 | WS_TABSTOP.0, true, cell.0, cell.1, cell.2, 24, id);
        let id = self.id();
        let spin = self.create(UPDOWN_CLASSW, "", UDS_ALIGNRIGHT | UDS_ARROWKEYS, false, 0, 0, 0, 0, id);
        send(spin, UDM_SETBUDDY, edit.0 as usize, 0);
        // Plage fictive : seul le sens du clic sert, la valeur est tenue dans la zone de saisie.
        send(spin, UDM_SETRANGE32, 0, 1000);
        send(spin, UDM_SETPOS32, 0, 500);
        let number = Number { edit, spin, min, max, step, decimals, last: Cell::new(value.clamp(min, max)) };
        number.set(value);
        number
    }

    fn color(&mut self, cell: (i32, i32, i32, i32), value: &str, fallback: Rgb, automatic: Option<&str>) -> (ColorField, i32) {
        let id = self.id();
        let width = if automatic.is_some() { cell.2 - 134 } else { cell.2 };
        let button = self.create(w!("BUTTON"), "", BS_OWNERDRAW as u32 | WS_TABSTOP.0, false, cell.0, cell.1, width, cell.3, id);
        let automatic =
            automatic.map(|label| self.check((cell.0 + width + 4, cell.1, 130, cell.3), label, value.is_empty()));
        (ColorField { button, automatic, hex: if value.is_empty() { hex(fallback) } else { value.to_string() } }, id)
    }

    /// Bouton au bord gauche de la page.
    fn button(&mut self, text: &str, height: i32) -> i32 {
        let (id, y) = (self.id(), self.band(height));
        self.create(w!("BUTTON"), text, WS_TABSTOP.0, false, PAGE.0 + 12, PAGE.1 + y, 256, height, id);
        id
    }

    /// Zone d'aperçu, dessinée par la fenêtre, précédée de son titre. `reserved` : place gardée
    /// pour un aperçu dont la hauteur change avec les réglages.
    fn preview(&mut self, height: i32, reserved: i32) -> HWND {
        self.label("Aperçu · données d’exemple", 24);
        let (id, y) = (self.id(), self.band(reserved.max(height)));
        self.create(w!("STATIC"), "", SS_OWNERDRAW, false, PAGE.0 + 12, PAGE.1 + y, 476, height, id)
    }
}

struct State {
    hwnd: HWND,
    owner: Option<HWND>,
    scale: f32,
    fonts: [HFONT; 2],
    /// Réglages en cours d'édition ; les polices choisies n'existent que là.
    draft: Settings,
    pages: Vec<(HWND, usize)>,
    /// Hauteur du contenu de la page la plus haute, en pixels logiques.
    content: i32,
    tabs: HWND,
    actions: HashMap<i32, Act>,
    adapter: HWND,
    adapter_ids: Vec<String>,
    interval: Number,
    history: Number,
    units: HWND,
    theme: HWND,
    opacity: Number,
    fixed_scale: Number,
    on_top: HWND,
    hide_in_fullscreen: HWND,
    reduced: HWND,
    show_at_startup: HWND,
    start_with_windows: HWND,
    show_public_ipv4: HWND,
    /// Absent en diagnostic et en capture : la case reste décochée, le registre n'est jamais touché.
    startup: Option<Registration>,
    starts_with_windows: bool,
    snap: HWND,
    colors: [ColorField; 8],
    thickness: Number,
    line_style: HWND,
    show_grid: HWND,
    grid_style: HWND,
    fill: HWND,
    fill_opacity: Number,
    show_maximum: HWND,
    show_average: HWND,
    margin: Number,
    compact: HWND,
    smoothing: HWND,
    font_description: HWND,
    store_enabled: HWND,
    retention: Number,
    hourly_retention: Number,
    frame_enabled: HWND,
    frame_width: Number,
    frame_style: HWND,
    maximum_description: HWND,
    previews: [HWND; 4],
    capture: Option<PathBuf>,
    capture_repainted: bool,
    exit_code: i32,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    static HANDLE: Cell<isize> = const { Cell::new(0) };
    /// Hauteur du contenu de la page la plus haute : lue par le dessin, même pendant un accès à l'état.
    static CONTENT: Cell<i32> = const { Cell::new(0) };
    static BRUSH: Cell<isize> = const { Cell::new(0) };
    static CUSTOM_COLORS: Cell<[COLORREF; 16]> = const { Cell::new([COLORREF(0x00FF_FFFF); 16]) };
}

/// Accès à l'état, refusé (None) si un appel est déjà en cours plus haut dans la pile :
/// c'est le cas des notifications que provoque une modification faite par le programme.
fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|cell| cell.try_borrow_mut().ok().and_then(|mut guard| guard.as_mut().map(f)))
}

/// Fenêtre des paramètres ouverte, s'il y en a une.
pub fn handle() -> Option<HWND> {
    let raw = HANDLE.get();
    (raw != 0).then_some(HWND(raw as *mut _))
}

impl State {
    fn numbers(&self) -> [&Number; 10] {
        [
            &self.interval,
            &self.history,
            &self.opacity,
            &self.fixed_scale,
            &self.thickness,
            &self.fill_opacity,
            &self.margin,
            &self.retention,
            &self.hourly_retention,
            &self.frame_width,
        ]
    }

    /// Reporte l'état des contrôles dans les réglages en cours d'édition.
    fn read(&mut self) {
        let draft = &mut self.draft;
        if let Some(id) = self.adapter_ids.get(combo_index(self.adapter).max(0) as usize) {
            draft.adapter_id = id.clone();
        }
        draft.interval_ms = self.interval.value().round() as i32;
        draft.history_seconds = (self.history.value() * 60.0).round() as i32;
        draft.bits = combo_index(self.units) == 1;
        // 0 sombre, 1 clair, 2 suivre Windows : les aperçus montrent alors le thème de Windows.
        let theme = combo_index(self.theme);
        draft.follow_system_theme = theme == 2;
        draft.dark = if theme == 2 { crate::theme::effective(true, draft.dark) } else { theme == 0 };
        draft.hide_in_fullscreen = checked(self.hide_in_fullscreen);
        draft.reduced = checked(self.reduced);
        draft.opacity_percent = self.opacity.value().round() as i32;
        draft.fixed_scale_mbps = self.fixed_scale.value();
        draft.always_on_top = checked(self.on_top);
        draft.start_hidden = !checked(self.show_at_startup);
        draft.show_public_ipv4 = checked(self.show_public_ipv4);
        draft.snap_to_edges = checked(self.snap);
        let graph = &mut draft.graph;
        graph.down_color = self.colors[DOWN].value();
        graph.up_color = self.colors[UP].value();
        graph.background_color = self.colors[GRAPH_BACKGROUND].value();
        graph.grid_color = self.colors[GRID].value();
        graph.line_width = self.thickness.value();
        graph.line_style = combo_index(self.line_style);
        graph.show_grid = checked(self.show_grid);
        graph.grid_style = combo_index(self.grid_style);
        graph.fill_area = checked(self.fill);
        graph.fill_opacity_percent = self.fill_opacity.value().round() as i32;
        graph.show_maximum = checked(self.show_maximum);
        graph.show_average = checked(self.show_average);
        graph.margin_pixels = self.margin.value().round() as i32;
        graph.maximum_text.color_hex = self.colors[MAXIMUM].value();
        draft.rates.background_color = self.colors[RATE_BACKGROUND].value();
        draft.rates.text_color = self.colors[RATE_TEXT].value();
        draft.rates.compact = checked(self.compact);
        draft.rates.smoothing_level = combo_index(self.smoothing);
        draft.frame.enabled = checked(self.frame_enabled);
        draft.frame.color_hex = self.colors[FRAME].value();
        draft.frame.width_pixels = self.frame_width.value();
        draft.frame.style = combo_index(self.frame_style);
        draft.storage.enabled = checked(self.store_enabled);
        draft.storage.retention_days = self.retention.value().round() as i32;
        draft.storage.hourly_retention_days = self.hourly_retention.value().round() as i32;
    }

    /// Après tout changement : couleurs automatiques, contrôles grisés, descriptions et aperçus.
    fn refresh(&mut self) {
        self.read();
        let dark = self.draft.dark;
        let graph_background = self.draft.graph.background(dark);
        let rate_text = self.draft.rates.text(&self.draft.graph, dark, false);
        let reception = self.draft.graph.reception();
        self.colors[GRAPH_BACKGROUND].update_automatic(GraphAppearance::default().background(dark));
        self.colors[GRID].update_automatic(GraphAppearance::default().grid(dark));
        self.colors[FRAME].update_automatic(FrameAppearance::default().color(dark));
        self.colors[RATE_BACKGROUND].update_automatic(graph_background);
        self.colors[RATE_TEXT].update_automatic(rate_text);
        self.colors[MAXIMUM].update_automatic(reception);

        let grid = checked(self.show_grid);
        enable(self.grid_style, grid);
        self.colors[GRID].enable(grid);
        self.fill_opacity.enable(checked(self.fill));
        let frame = checked(self.frame_enabled);
        self.colors[FRAME].enable(frame);
        self.frame_width.enable(frame);
        enable(self.frame_style, frame);
        self.retention.enable(checked(self.store_enabled));
        self.hourly_retention.enable(checked(self.store_enabled));

        let describe = |family: &str, pixels: f64| {
            format!("Police sélectionnée : {family} · {} pt", units::trimmed(pixels * 72.0 / 96.0, 1, units::decimal_separator()))
        };
        set_text(self.font_description, &describe(&self.draft.rates.font_family, self.draft.rates.font_size_pixels));
        let text = &self.draft.graph.maximum_text;
        set_text(self.maximum_description, &describe(&text.font_family, text.font_size_pixels));

        // L'aperçu du bandeau prend la hauteur que lui donne la police choisie.
        let band = render::rate_band_height(&Fonts::new(&self.draft), self.draft.rates.compact);
        let preview = self.previews[PREVIEW_RATES];
        let bounds = window_bounds(preview);
        let height = (band * self.scale).ceil() as i32;
        if height != bounds.height() {
            let mut corner = POINT { x: bounds.left, y: bounds.top };
            unsafe {
                let _ = ScreenToClient(self.hwnd, &mut corner);
                let _ = MoveWindow(preview, corner.x, corner.y, bounds.width(), height, true);
            }
        }
        for preview in self.previews {
            invalidate(preview);
        }
    }

    fn show_page(&mut self, index: usize) {
        send(self.tabs, TCM_SETCURSEL, index, 0);
        for &(hwnd, page) in &self.pages {
            if page != COMMON {
                unsafe {
                    let _ = ShowWindow(hwnd, if page == index { SW_SHOW } else { SW_HIDE });
                }
            }
        }
        self.refresh();
    }

    fn act(&mut self, act: Act) {
        match act {
            Act::ResetGraph => {
                let defaults = GraphAppearance::default();
                self.colors[DOWN].set(&defaults.down_color);
                self.colors[UP].set(&defaults.up_color);
                self.colors[GRAPH_BACKGROUND].set("");
                self.colors[GRID].set("");
                self.thickness.set(defaults.line_width);
                set_combo(self.line_style, defaults.line_style);
                set_check(self.show_grid, defaults.show_grid);
                set_combo(self.grid_style, defaults.grid_style);
                set_check(self.fill, defaults.fill_area);
                self.fill_opacity.set(defaults.fill_opacity_percent as f64);
                set_check(self.show_maximum, defaults.show_maximum);
                set_check(self.show_average, defaults.show_average);
                self.margin.set(defaults.margin_pixels as f64);
            }
            Act::ResetRates => {
                let defaults = RateAppearance::default();
                self.draft.rates.font_family = defaults.font_family;
                self.draft.rates.font_size_pixels = defaults.font_size_pixels;
                self.draft.rates.style = defaults.style;
                set_check(self.compact, false);
                set_combo(self.smoothing, 1);
                self.colors[RATE_BACKGROUND].set("");
                self.colors[RATE_TEXT].set("");
            }
            Act::ResetFrame => {
                set_check(self.frame_enabled, true);
                self.colors[FRAME].set("");
                self.frame_width.set(1.0);
                set_combo(self.frame_style, 0);
            }
            Act::ResetMaximum => {
                self.draft.graph.maximum_text = MaximumTextAppearance::default();
                self.colors[MAXIMUM].set("");
            }
            Act::Color(_) | Act::Font { .. } => {}
        }
        self.refresh();
    }

    /// Réglages à appliquer à l'enregistrement.
    fn collect(&mut self) -> Settings {
        for number in self.numbers() {
            number.tidy();
        }
        self.read();
        let mut settings = self.draft.clone();
        settings.normalize();
        settings
    }

    fn draw(&mut self, item: &DRAWITEMSTRUCT) {
        let bounds = item.rcItem;
        let (width, height) = (bounds.right - bounds.left, bounds.bottom - bounds.top);
        if let Some(index) = self.previews.iter().position(|preview| *preview == item.hwndItem) {
            let Some(mut surface) = Surface::new(width.max(1), height.max(1)) else { return };
            let fonts = Fonts::new(&self.draft);
            let (logical_width, logical_height) = (width as f32 / self.scale, height as f32 / self.scale);
            surface.paint(self.scale, |g| match index {
                PREVIEW_RATES => render::preview_rates(g, &fonts, &self.draft, logical_width, logical_height),
                PREVIEW_FRAME => render::preview_frame(g, &fonts, &self.draft, logical_width, logical_height),
                _ => render::preview_graph(g, &fonts, &self.draft, index == PREVIEW_MAXIMUM, logical_width, logical_height),
            });
            surface.blit(item.hDC, bounds.left, bounds.top);
            return;
        }
        let disabled = item.itemState.0 & ODS_DISABLED.0 != 0;
        let (fill, text, label) = if item.CtlID == IDOK.0 as u32 {
            let pressed = item.itemState.0 & ODS_SELECTED.0 != 0;
            (if pressed { Rgb::new(15, 84, 105) } else { ACCENT }, Rgb::new(255, 255, 255), "Enregistrer".to_string())
        } else if let Some(field) = self.colors.iter().find(|field| field.button == item.hwndItem) {
            let color = resolve(&field.hex, Rgb::new(0, 0, 0));
            let text = if disabled {
                Rgb::new(150, 150, 150)
            } else if color.brightness() > 0.55 {
                Rgb::new(0, 0, 0)
            } else {
                Rgb::new(255, 255, 255)
            };
            (color, text, field.hex.clone())
        } else {
            return;
        };
        unsafe {
            let brush = CreateSolidBrush(colorref(fill));
            FillRect(item.hDC, &bounds, brush);
            let _ = DeleteObject(brush.into());
            if item.CtlID != IDOK.0 as u32 {
                let border = CreateSolidBrush(colorref(if disabled { Rgb::new(190, 190, 190) } else { Rgb::new(0, 0, 0) }));
                FrameRect(item.hDC, &bounds, border);
                let _ = DeleteObject(border.into());
            }
            SetBkMode(item.hDC, TRANSPARENT);
            SetTextColor(item.hDC, colorref(text));
            let mut label = wide(&label);
            label.pop();
            let mut bounds = bounds;
            DrawTextW(item.hDC, &mut label, &mut bounds, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        }
    }
}

/// Copie d'écran de la fenêtre entière, cadre compris.
fn capture(hwnd: HWND, path: &Path) -> bool {
    let bounds = window_bounds(hwnd);
    let Some(mut surface) = Surface::new(bounds.width(), bounds.height()) else { return false };
    // Partie visible de la fenêtre : son rectangle comprend des bords invisibles.
    let mut visible = RECT { left: bounds.left, top: bounds.top, right: bounds.right, bottom: bounds.bottom };
    unsafe {
        let _ = PrintWindow(hwnd, surface.dc, PRINT_WINDOW_FLAGS(0));
        let _ = DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut visible as *mut RECT as *mut _, size_of::<RECT>() as u32);
    }
    surface.make_opaque();
    let Some(cropped) = Surface::new(visible.right - visible.left, visible.bottom - visible.top) else { return false };
    surface.blit(cropped.dc, bounds.left - visible.left, bounds.top - visible.top);
    cropped.save_png(path)
}

/// Sélecteur de couleur de Windows ; appelé hors de tout accès à l'état, car il traite des messages.
fn pick_color(hwnd: HWND, index: usize) {
    let Some(current) = with_state(|state| resolve(&state.colors[index].hex, Rgb::new(0, 0, 0))) else { return };
    let mut custom = CUSTOM_COLORS.get();
    let mut dialog = CHOOSECOLORW {
        lStructSize: size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: hwnd,
        rgbResult: colorref(current),
        lpCustColors: custom.as_mut_ptr(),
        Flags: CC_RGBINIT | CC_FULLOPEN,
        ..Default::default()
    };
    if !unsafe { ChooseColorW(&mut dialog) }.as_bool() {
        return;
    }
    CUSTOM_COLORS.set(custom);
    let chosen = dialog.rgbResult.0;
    let color = Rgb::new(chosen as u8, (chosen >> 8) as u8, (chosen >> 16) as u8);
    with_state(|state| {
        state.colors[index].set(&hex(color));
        state.refresh();
    });
}

/// Masque le choix de couleur du sélecteur de police : la couleur a son propre champ.
unsafe extern "system" fn font_hook(dialog: HWND, message: u32, _: WPARAM, _: LPARAM) -> usize {
    if message == WM_INITDIALOG {
        for id in [0x473, 0x443] {
            if let Ok(control) = unsafe { GetDlgItem(Some(dialog), id) } {
                unsafe {
                    let _ = ShowWindow(control, SW_HIDE);
                }
            }
        }
    }
    0
}

/// Sélecteur de police de Windows ; mêmes limites que la version C# (6 à 18 points).
fn pick_font(hwnd: HWND, maximum: bool) {
    let current = with_state(|state| {
        let dpi = unsafe { GetDpiForWindow(hwnd) } as f64;
        if maximum {
            let text = &state.draft.graph.maximum_text;
            (text.font_family.clone(), text.font_size_pixels, text.style, dpi)
        } else {
            let rates = &state.draft.rates;
            (rates.font_family.clone(), rates.font_size_pixels, rates.style, dpi)
        }
    });
    let Some((family, pixels, style, dpi)) = current else { return };
    let mut font = LOGFONTW {
        lfHeight: -((pixels * dpi / 96.0).round() as i32),
        lfWeight: if style & 1 != 0 { 700 } else { 400 },
        lfItalic: (style & 2 != 0) as u8,
        lfUnderline: (style & 4 != 0) as u8,
        lfStrikeOut: (style & 8 != 0) as u8,
        ..Default::default()
    };
    for (slot, unit) in font.lfFaceName.iter_mut().zip(family.encode_utf16().take(31)) {
        *slot = unit;
    }
    let mut dialog = CHOOSEFONTW {
        lStructSize: size_of::<CHOOSEFONTW>() as u32,
        hwndOwner: hwnd,
        lpLogFont: &mut font,
        Flags: CF_SCREENFONTS | CF_INITTOLOGFONTSTRUCT | CF_EFFECTS | CF_LIMITSIZE | CF_FORCEFONTEXIST | CF_ENABLEHOOK,
        lpfnHook: Some(font_hook),
        nSizeMin: 6,
        nSizeMax: 18,
        ..Default::default()
    };
    if !unsafe { ChooseFontW(&mut dialog) }.as_bool() {
        return;
    }
    let length = font.lfFaceName.iter().position(|unit| *unit == 0).unwrap_or(font.lfFaceName.len());
    let family = String::from_utf16_lossy(&font.lfFaceName[..length]);
    // La taille choisie est en dixièmes de point ; les réglages la gardent en pixels logiques.
    let pixels = (dialog.iPointSize as f64 / 10.0 * 96.0 / 72.0).clamp(8.0, 24.0);
    let style = (font.lfWeight >= 600) as i32 | (font.lfItalic != 0) as i32 * 2 | (font.lfUnderline != 0) as i32 * 4 | (font.lfStrikeOut != 0) as i32 * 8;
    with_state(|state| {
        if family.trim().is_empty() {
            return;
        }
        if maximum {
            let text = &mut state.draft.graph.maximum_text;
            (text.font_family, text.font_size_pixels, text.style) = (family.trim().to_string(), pixels, style);
        } else {
            let rates = &mut state.draft.rates;
            (rates.font_family, rates.font_size_pixels, rates.style) = (family.trim().to_string(), pixels, style);
        }
        state.refresh();
    });
}

/// Enregistrement : les réglages sont appliqués au widget, puis la fenêtre se ferme.
fn save(hwnd: HWND) {
    let Some((settings, owned, startup)) = with_state(|state| {
        // L'inscription n'est modifiée que si la case a changé.
        let wanted = checked(state.start_with_windows);
        let startup = state.startup.clone().filter(|_| wanted != state.starts_with_windows).map(|registration| (registration, wanted));
        (state.collect(), state.owner.is_some(), startup)
    }) else {
        return;
    };
    if let Some(Err(error)) = startup.map(|(registration, wanted)| registration.set(wanted)) {
        let (message, title) = (wide(&format!("Impossible de modifier le lancement avec Windows :\n{error}")), wide("MiniDébit"));
        unsafe { MessageBoxW(Some(hwnd), PCWSTR(message.as_ptr()), PCWSTR(title.as_ptr()), MB_OK | MB_ICONWARNING) };
    }
    if owned {
        crate::widget::apply_settings(settings);
    }
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
}

extern "system" fn window_procedure(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_COMMAND => {
            let (id, code) = ((wparam.0 & 0xFFFF) as i32, ((wparam.0 >> 16) & 0xFFFF) as u32);
            let control = HWND(lparam.0 as *mut _);
            if id == IDOK.0 {
                save(hwnd);
            } else if id == IDCANCEL.0 {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
            } else if code == EN_KILLFOCUS {
                with_state(|state| {
                    if let Some(number) = state.numbers().into_iter().find(|number| number.edit == control) {
                        number.tidy();
                    }
                    state.refresh();
                });
            } else if code == BN_CLICKED || code == CBN_SELCHANGE || code == EN_CHANGE {
                match with_state(|state| state.actions.get(&id).copied()).flatten() {
                    Some(Act::Color(index)) if code == BN_CLICKED => pick_color(hwnd, index),
                    Some(Act::Font { maximum }) if code == BN_CLICKED => pick_font(hwnd, maximum),
                    Some(act) if code == BN_CLICKED => {
                        with_state(|state| state.act(act));
                    }
                    _ => {
                        with_state(State::refresh);
                    }
                }
            }
            LRESULT(0)
        }
        WM_NOTIFY => {
            let header = unsafe { &*(lparam.0 as *const NMHDR) };
            if header.code == TCN_SELCHANGE {
                with_state(|state| {
                    let index = send(state.tabs, TCM_GETCURSEL, 0, 0).max(0) as usize;
                    state.show_page(index);
                });
            } else if header.code == UDN_DELTAPOS {
                let delta = unsafe { &*(lparam.0 as *const NMUPDOWN) }.iDelta;
                with_state(|state| {
                    if let Some(number) = state.numbers().into_iter().find(|number| number.spin == header.hwndFrom) {
                        number.step_by(if delta > 0 { 1.0 } else { -1.0 });
                    }
                    state.refresh();
                });
                // La position des flèches ne bouge pas : la valeur est dans la zone de saisie.
                return LRESULT(1);
            }
            LRESULT(0)
        }
        WM_DRAWITEM => {
            let item = unsafe { &*(lparam.0 as *const DRAWITEMSTRUCT) };
            with_state(|state| state.draw(item));
            LRESULT(1)
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            let hdc = HDC(wparam.0 as *mut _);
            let hint = unsafe { GetDlgCtrlID(HWND(lparam.0 as *mut _)) } >= FIRST_HINT;
            unsafe {
                SetBkMode(hdc, TRANSPARENT);
                SetTextColor(hdc, colorref(if hint { MUTED } else { TEXT }));
            }
            LRESULT(BRUSH.get())
        }
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            unsafe {
                let hdc = BeginPaint(hwnd, &mut paint);
                // Cadre de la page d'onglet.
                let scale = dpi_scale(hwnd);
                let px = |value: i32| (value as f32 * scale).round() as i32;
                let content = CONTENT.get();
                let page = RECT { left: px(24), top: px(107), right: px(536), bottom: px(page_bottom(content)) };
                let border = CreateSolidBrush(colorref(Rgb::new(217, 222, 230)));
                FrameRect(hdc, &page, border);
                let _ = DeleteObject(border.into());
                let _ = EndPaint(hwnd, &paint);
            }
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_CAPTURE => {
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_CAPTURE);
            }
            // Premier passage : tout est repeint. Second passage, une demi-seconde plus tard : la
            // copie, une fois l'image parvenue au compositeur de Windows (sinon elle est incomplète).
            if with_state(|state| !std::mem::replace(&mut state.capture_repainted, true)) == Some(true) {
                unsafe {
                    let _ = RedrawWindow(Some(hwnd), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_UPDATENOW | RDW_ALLCHILDREN);
                    SetTimer(Some(hwnd), TIMER_CAPTURE, 500, None);
                }
                return LRESULT(0);
            }
            if let Some(Some(path)) = with_state(|state| state.capture.take()) {
                let saved = capture(hwnd, &path);
                with_state(|state| state.exit_code = if saved { 0 } else { 1 });
            }
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            HANDLE.set(0);
            let state = STATE.with(|cell| cell.try_borrow_mut().ok().and_then(|mut guard| guard.take()));
            if let Some(state) = state {
                unsafe {
                    for font in state.fonts {
                        let _ = DeleteObject(font.into());
                    }
                    if state.owner.is_none() {
                        // Fenêtre ouverte seule, pour une capture : sa fermeture termine le programme.
                        PostQuitMessage(state.exit_code);
                    }
                }
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

fn create_font(scale: f32, points: f32, bold: bool) -> HFONT {
    let height = -((points * 96.0 / 72.0 * scale).round() as i32);
    unsafe {
        CreateFontW(
            height,
            0,
            0,
            0,
            if bold { 700 } else { 400 },
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            w!("Segoe UI"),
        )
    }
}

/// Ouvre la fenêtre des paramètres, ou la ramène au premier plan si elle est déjà ouverte.
/// `beside` : rectangle du widget à côté duquel se placer ; sinon au centre de l'écran principal.
/// `history` : chemin affiché de la base ; `storage_status` : état de l'enregistrement.
#[allow(clippy::too_many_arguments)]
pub fn open(
    owner: Option<HWND>,
    settings: &Settings,
    beside: Option<Bounds>,
    activate: bool,
    history: &str,
    storage_status: &str,
    startup: Option<Registration>,
) -> Option<HWND> {
    if let Some(existing) = handle() {
        unsafe {
            let _ = ShowWindow(existing, SW_SHOW);
            let _ = SetForegroundWindow(existing);
        }
        return Some(existing);
    }
    unsafe {
        let instance = HINSTANCE(GetModuleHandleW(None).ok()?.0);
        let class_name = w!("MiniDebit.Settings");
        static REGISTER: std::sync::Once = std::sync::Once::new();
        REGISTER.call_once(|| {
            let brush = CreateSolidBrush(colorref(BACKGROUND));
            BRUSH.set(brush.0 as isize);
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
                hbrBackground: brush,
                lpszClassName: class_name,
                ..Default::default()
            };
            RegisterClassExW(&class);
        });

        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU;
        let extended = WS_EX_CONTROLPARENT;
        let primary = working_area(None);
        let anchor = beside.map_or((primary.left, primary.top), |bounds| (bounds.left, bounds.top));
        let title = wide(&format!("MiniDébit {} — Paramètres", crate::widget::VERSION));
        let hwnd =
            CreateWindowExW(extended, class_name, PCWSTR(title.as_ptr()), style, anchor.0, anchor.1, 100, 100, owner, None, Some(instance), None)
                .ok()?;
        // L'échelle est celle de l'écran où la fenêtre vient d'être créée. Les contrôles sont créés
        // d'abord : la hauteur de la fenêtre est celle de l'onglet le plus haut.
        let scale = dpi_scale(hwnd);
        let state = build(hwnd, instance, owner, scale, settings, history, storage_status, startup);
        CONTENT.set(state.content);
        let client = (CLIENT_WIDTH, client_height(state.content));
        let mut frame =
            RECT { left: 0, top: 0, right: (client.0 as f32 * scale).round() as i32, bottom: (client.1 as f32 * scale).round() as i32 };
        let _ = AdjustWindowRectExForDpi(&mut frame, style, false, extended, GetDpiForWindow(hwnd));
        let (width, height) = (frame.right - frame.left, frame.bottom - frame.top);
        let (x, y) = match beside {
            Some(widget) => placement::beside((width, height), widget, &working_areas(widget), (12.0 * scale).round() as i32),
            None => (primary.left + (primary.width() - width) / 2, primary.top + ((primary.height() - height) / 2).max(0)),
        };
        let _ = SetWindowPos(hwnd, None, x, y, width, height, SWP_NOZORDER | SWP_NOACTIVATE);

        STATE.with(|cell| *cell.borrow_mut() = Some(state));
        HANDLE.set(hwnd.0 as isize);
        with_state(State::refresh);
        let _ = ShowWindow(hwnd, if activate { SW_SHOW } else { SW_SHOWNOACTIVATE });
        Some(hwnd)
    }
}

/// Ligne « libellé + champ de couleur » ; un clic sur la pastille ouvre le sélecteur de couleur.
#[allow(clippy::too_many_arguments)]
fn color_row(
    ui: &mut Ui,
    actions: &mut HashMap<i32, Act>,
    height: i32,
    label: &str,
    value: &str,
    fallback: Rgb,
    automatic: Option<&str>,
    index: usize,
) -> ColorField {
    let cell = ui.row(height, label);
    let (field, id) = ui.color(cell, value, fallback, automatic);
    actions.insert(id, Act::Color(index));
    field
}

fn build(hwnd: HWND, instance: HINSTANCE, owner: Option<HWND>, scale: f32, settings: &Settings, history_path: &str, storage_status: &str, startup: Option<Registration>) -> State {
    let fonts = [create_font(scale, 9.5, false), create_font(scale, 16.0, true)];
    let mut ui = Ui { parent: hwnd, instance, font: fonts[0], scale, next_id: 100, next_hint: FIRST_HINT, page: COMMON, pages: Vec::new(), cursor: 0, content: 0 };
    let mut actions = HashMap::new();
    let styles = ["Continu", "Pointillé", "Tirets"];
    let (graph, rates, frame) = (&settings.graph, &settings.rates, &settings.frame);
    let dark = settings.dark;

    // En-tête et onglets.
    let id = ui.id();
    let title = ui.create(w!("STATIC"), "Un widget à votre mesure", SS_NOPREFIX, false, 24, 16, 500, 34, id);
    send(title, WM_SETFONT, fonts[1].0 as usize, 1);
    let id = ui.id();
    ui.create(w!("STATIC"), "Enregistrez pour appliquer vos réglages au widget.", SS_NOPREFIX, false, 25, 54, 500, 22, id);
    let id = ui.id();
    let tabs = ui.create(WC_TABCONTROLW, "", WS_TABSTOP.0 | WS_CLIPSIBLINGS.0, false, 24, 83, 512, 25, id);
    for (index, name) in TABS.into_iter().enumerate() {
        let mut name = wide(name);
        let item = TCITEMW { mask: TCIF_TEXT, pszText: windows::core::PWSTR(name.as_mut_ptr()), ..Default::default() };
        send(tabs, TCM_INSERTITEMW, index, &item as *const _ as isize);
    }

    // Général : ce qui est mesuré et affiché.
    ui.begin(0);
    let mut adapter_ids = vec!["auto".to_string(), "all".to_string()];
    let mut adapter_names = vec!["Automatique (une carte)".to_string(), "Toutes les cartes (cumul)".to_string()];
    let mut cards: Vec<_> = crate::monitor::os::adapters()
        .unwrap_or_default()
        .into_iter()
        .filter(|card| card.kind != crate::monitor::IF_TYPE_LOOPBACK)
        .map(|card| (format!("{} — {}", card.name, card.description), card.id))
        .collect();
    cards.sort();
    for (name, id) in cards {
        adapter_names.push(name);
        adapter_ids.push(id);
    }
    if !adapter_ids.contains(&settings.adapter_id) {
        adapter_names.push("Carte sélectionnée (indisponible)".to_string());
        adapter_ids.push(settings.adapter_id.clone());
    }
    let selected = adapter_ids.iter().position(|id| *id == settings.adapter_id).unwrap_or(0) as i32;
    let cell = ui.row(32, "Carte réseau");
    let adapter = ui.combo(cell, &adapter_names.iter().map(String::as_str).collect::<Vec<_>>(), selected);
    let cell = ui.row(32, "Mesure toutes les (ms)");
    let interval = ui.number(cell, 250.0, 5000.0, settings.interval_ms as f64, 250.0, 0);
    let cell = ui.row(32, "Période affichée (min)");
    let history = ui.number(cell, 0.25, 60.0, settings.history_seconds as f64 / 60.0, 0.25, 2);
    let cell = ui.row(32, "Unités du débit");
    let units_combo = ui.combo(cell, &["Octets/s : Ko/s, Mo/s", "Bits/s : Mbit/s, Gbit/s"], settings.bits as i32);
    let cell = ui.row(32, "Échelle (Mbit/s, 0 = auto)");
    let fixed_scale = ui.number(cell, 0.0, 100_000.0, settings.fixed_scale_mbps, 1.0, 2);
    let cell = ui.row(32, "Adresse externe");
    let show_public_ipv4 = ui.check(cell, "Afficher l’IPv4 publique", settings.show_public_ipv4);
    ui.space(17);
    ui.hint(
        "La période affichée est indépendante du délai de mesure.\nLe cumul peut compter deux fois le trafic d’un VPN.\nIPv4 publique : recherche via ipify, toutes les 10 minutes, si la carte\nmesurée porte la route par défaut. Désactiver arrête les requêtes.",
    );
    ui.end();

    // Affichage : la fenêtre du widget et son lancement.
    ui.begin(1);
    let cell = ui.row(32, "Apparence du widget");
    let theme = ui.combo(cell, &["Sombre", "Clair", "Suivre Windows"], if settings.follow_system_theme { 2 } else if dark { 0 } else { 1 });
    let cell = ui.row(32, "Opacité du widget (%)");
    let opacity = ui.number(cell, 35.0, 100.0, settings.opacity_percent as f64, 5.0, 0);
    let cell = ui.row(32, "Fenêtre");
    let on_top = ui.check((cell.0, cell.1, 108, cell.3), "Premier plan", settings.always_on_top);
    let hide_in_fullscreen = ui.check((cell.0 + 112, cell.1, cell.2 - 112, cell.3), "Masquer en plein écran", settings.hide_in_fullscreen);
    let cell = ui.row(32, "Affichage réduit");
    let reduced = ui.check(cell, "Débits seuls, sans le graphique", settings.reduced);
    let cell = ui.row(32, "Au lancement");
    let show_at_startup = ui.check(cell, "Afficher le widget", !settings.start_hidden);
    let cell = ui.row(32, "Démarrage");
    let starts_with_windows = startup.as_ref().is_some_and(Registration::enabled);
    let start_with_windows = ui.check(cell, "Lancer MiniDébit avec Windows", starts_with_windows);
    let cell = ui.row(32, "Déplacement");
    let snap = ui.check(cell, "Accrocher aux bords de l’écran", settings.snap_to_edges);
    ui.space(17);
    ui.hint(
        "« Suivre Windows » applique le mode clair ou sombre de Windows.\nL’affichage réduit se choisit aussi par un clic droit sur le widget.\nMasqué, le widget reste accessible par son icône près de l’horloge.",
    );
    ui.end();

    // Graphique.
    ui.begin(2);
    let down = color_row(&mut ui, &mut actions, 30, "Couleur de réception", &graph.down_color, graph.reception(), None, DOWN);
    let up = color_row(&mut ui, &mut actions, 30, "Couleur d’envoi", &graph.up_color, graph.sending(), None, UP);
    let background = color_row(&mut ui, &mut actions, 30, "Fond du graphique", &graph.background_color, graph.background(dark), Some("Auto (thème)"), GRAPH_BACKGROUND);
    let grid = color_row(&mut ui, &mut actions, 30, "Couleur de la grille", &graph.grid_color, graph.grid(dark), Some("Auto (thème)"), GRID);
    let cell = ui.row(30, "Épaisseur du trait (px)");
    let thickness = ui.number(cell, 0.5, 6.0, graph.line_width, 0.1, 1);
    let cell = ui.row(30, "Style des courbes");
    let line_style = ui.combo(cell, &styles, graph.line_style);
    let cell = ui.row(30, "Grille");
    let show_grid = ui.check(cell, "Afficher la grille", graph.show_grid);
    let cell = ui.row(30, "Style de la grille");
    let grid_style = ui.combo(cell, &styles, graph.grid_style);
    let cell = ui.row(30, "Remplissage");
    let fill = ui.check(cell, "Colorer sous les courbes", graph.fill_area);
    let cell = ui.row(30, "Opacité du remplissage (%)");
    let fill_opacity = ui.number(cell, 0.0, 100.0, graph.fill_opacity_percent as f64, 1.0, 0);
    let cell = ui.row(30, "Repères de la période");
    let show_maximum = ui.check((cell.0, cell.1, 92, cell.3), "Maximum", graph.show_maximum);
    let show_average = ui.check((cell.0 + 96, cell.1, 92, cell.3), "Moyenne", graph.show_average);
    let cell = ui.row(30, "Marge du graphique (px)");
    let margin = ui.number(cell, 0.0, 20.0, graph.margin_pixels as f64, 1.0, 0);
    ui.space(8);
    let preview_graph = ui.preview(70, 0);
    ui.space(10);
    actions.insert(ui.button("Rétablir l’apparence par défaut", 28), Act::ResetGraph);
    ui.end();

    // Débits.
    ui.begin(3);
    let rate_background =
        color_row(&mut ui, &mut actions, 40, "Fond du bandeau", &rates.background_color, rates.background(graph, dark), Some("Fond graphique"), RATE_BACKGROUND);
    let rate_text = color_row(&mut ui, &mut actions, 40, "Couleur du texte", &rates.text_color, rates.text(graph, dark, false), Some("Auto (contraste)"), RATE_TEXT);
    let cell = ui.row(40, "Police des débits");
    let id = ui.id();
    ui.create(w!("BUTTON"), "Choisir la police…", WS_TABSTOP.0, false, cell.0, cell.1, cell.2, cell.3, id);
    actions.insert(id, Act::Font { maximum: false });
    let cell = ui.row(40, "Bandeau compact");
    let compact = ui.check(cell, "Réduire les marges verticales", rates.compact);
    let cell = ui.row(40, "Lissage des valeurs");
    let smoothing = ui.combo(cell, &["Désactivé", "Léger", "Modéré", "Fort"], rates.smoothing_level);
    ui.space(15);
    let font_description = ui.label("", 30);
    ui.space(15);
    ui.hint(
        "« Fond graphique » reprend automatiquement la couleur du graphique.\nLa police s’applique aux valeurs et aux libellés Réception / Envoi.\nLissage : valeurs stables sous 1 Mo/s, plus réactives au-dessus.\nRéception et envoi séparés. Les mesures restent inchangées.",
    );
    ui.space(8);
    // La hauteur de cet aperçu suit la police choisie (`State::refresh`) : sa place est réservée.
    let preview_rates = ui.preview(48, 70);
    ui.space(8);
    actions.insert(ui.button("Rétablir le bandeau par défaut", 30), Act::ResetRates);
    ui.end();

    // Historique.
    ui.begin(4);
    let cell = ui.row(40, "Historique SQLite");
    let store_enabled = ui.check(cell, "Conserver chaque mesure", settings.storage.enabled);
    let cell = ui.row(40, "Mesures (jours)");
    let retention = ui.number(cell, 1.0, 90.0, settings.storage.retention_days as f64, 1.0, 0);
    let cell = ui.row(40, "Totaux par heure (jours)");
    let hourly_retention = ui.number(cell, 90.0, 3650.0, settings.storage.hourly_retention_days as f64, 10.0, 0);
    ui.space(18);
    ui.hint(
        "Toutes les mesures sont conservées, à la fréquence configurée.\nLes totaux par heure, bien plus légers, servent à la fenêtre\nConsommation au-delà de la durée des mesures.\n\nLes écritures sont regroupées toutes les 30 secondes environ,\nen arrière-plan, avec un tampon borné.\n\nDonnées : horodatage, interface, débits, volumes et durée mesurée.\nLe contenu du trafic n’est pas enregistré.",
    );
    ui.space(10);
    ui.label("Base locale :", 25);
    let (id, y) = (ui.id(), ui.band(24));
    ui.create(w!("EDIT"), history_path, (ES_AUTOHSCROLL | ES_READONLY) as u32 | WS_TABSTOP.0, true, PAGE.0 + 12, PAGE.1 + y, 476, 24, id);
    ui.space(13);
    // État de l'enregistrement au moment de l'ouverture.
    ui.label(storage_status, 80);
    ui.end();

    // Cadre.
    ui.begin(5);
    let cell = ui.row(40, "Cadre de la fenêtre");
    let frame_enabled = ui.check(cell, "Afficher le cadre", frame.enabled);
    let frame_color = color_row(&mut ui, &mut actions, 40, "Couleur du cadre", &frame.color_hex, frame.color(dark), Some("Auto (thème)"), FRAME);
    let cell = ui.row(40, "Épaisseur du cadre (px)");
    let frame_width = ui.number(cell, 0.5, 8.0, frame.width_pixels, 0.5, 1);
    let cell = ui.row(40, "Style du cadre");
    let frame_style = ui.combo(cell, &styles, frame.style);
    ui.space(20);
    ui.hint(
        "Le cadre entoure toute la fenêtre, même hors survol.\n« Auto (thème) » suit le thème clair ou sombre.\nL’épaisseur réserve sa place autour du graphique et des débits.",
    );
    ui.space(12);
    let preview_frame = ui.preview(160, 0);
    ui.space(15);
    actions.insert(ui.button("Rétablir le cadre par défaut", 28), Act::ResetFrame);
    ui.end();

    // Texte Max.
    ui.begin(6);
    let cell = ui.row(40, "Police du texte Max");
    let id = ui.id();
    ui.create(w!("BUTTON"), "Choisir la police…", WS_TABSTOP.0, false, cell.0, cell.1, cell.2, cell.3, id);
    actions.insert(id, Act::Font { maximum: true });
    let maximum_color =
        color_row(&mut ui, &mut actions, 40, "Couleur du texte", &graph.maximum_text.color_hex, graph.reception(), Some("Couleur du pic"), MAXIMUM);
    ui.space(19);
    let maximum_description = ui.label("", 35);
    ui.space(13);
    ui.hint(
        "Choisissez la famille, la taille et le style dans le sélecteur de police.\n« Couleur du pic » reprend la couleur de réception ou d’envoi.\nLe texte s’adapte à la police ; la ligne conserve la couleur du pic.",
    );
    ui.space(18);
    let preview_maximum = ui.preview(160, 0);
    ui.space(19);
    actions.insert(ui.button("Rétablir le texte Max par défaut", 30), Act::ResetMaximum);
    ui.end();

    // Boutons du bas, sous la page la plus haute : Entrée enregistre, Échap annule.
    let buttons = page_bottom(ui.content) + 16;
    ui.create(w!("BUTTON"), "Annuler", WS_TABSTOP.0, false, 288, buttons, 104, 34, IDCANCEL.0);
    ui.create(w!("BUTTON"), "Enregistrer", BS_OWNERDRAW as u32 | WS_TABSTOP.0, false, 402, buttons, 134, 34, IDOK.0);

    State {
        hwnd,
        owner,
        scale,
        fonts,
        draft: settings.clone(),
        pages: ui.pages,
        content: ui.content,
        tabs,
        actions,
        adapter,
        adapter_ids,
        interval,
        history,
        units: units_combo,
        theme,
        opacity,
        fixed_scale,
        on_top,
        hide_in_fullscreen,
        reduced,
        show_at_startup,
        start_with_windows,
        show_public_ipv4,
        startup,
        starts_with_windows,
        snap,
        colors: [down, up, background, grid, rate_background, rate_text, frame_color, maximum_color],
        thickness,
        line_style,
        show_grid,
        grid_style,
        fill,
        fill_opacity,
        show_maximum,
        show_average,
        margin,
        compact,
        smoothing,
        font_description,
        store_enabled,
        retention,
        hourly_retention,
        frame_enabled,
        frame_width,
        frame_style,
        maximum_description,
        previews: [preview_graph, preview_rates, preview_frame, preview_maximum],
        capture: None,
        capture_repainted: false,
        exit_code: 0,
    }
}

/// Fenêtre ouverte seule pour une capture de documentation : choisit l'onglet, attend que tout soit peint,
/// enregistre l'image et se ferme. Renvoie le code de sortie du programme.
pub fn run_capture(settings: &Settings, tab: usize, path: PathBuf, history: &str, startup: Option<Registration>) -> i32 {
    let Some(hwnd) = open(None, settings, None, false, history, "État disponible dans l’application en fonctionnement.", startup) else { return 1 };
    with_state(|state| {
        state.capture = Some(path);
        state.show_page(tab);
    });
    unsafe {
        SetTimer(Some(hwnd), TIMER_CAPTURE, 1000, None);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            if handle().is_some_and(|window| IsDialogMessageW(window, &message).as_bool()) {
                continue;
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        message.wParam.0 as i32
    }
}

/// Le widget a changé d'affichage par son menu : la case d'une fenêtre ouverte suit.
pub fn set_reduced(on: bool) {
    with_state(|state| set_check(state.reduced, on));
}

/// Contrôles utiles au contrôle interne (`--self-check`) : il simule des choix puis enregistre.
pub struct TestControls {
    pub window: HWND,
    pub adapter: HWND,
    pub theme: HWND,
    pub opacity: HWND,
    pub frame_enabled: HWND,
    pub reset_frame: HWND,
    pub show_public_ipv4: HWND,
    pub start_with_windows: HWND,
    pub reduced: HWND,
}

pub fn test_controls() -> Option<TestControls> {
    with_state(|state| TestControls {
        window: state.hwnd,
        adapter: state.adapter,
        theme: state.theme,
        opacity: state.opacity.edit,
        frame_enabled: state.frame_enabled,
        show_public_ipv4: state.show_public_ipv4,
        start_with_windows: state.start_with_windows,
        reduced: state.reduced,
        reset_frame: state
            .actions
            .iter()
            .find(|(_, act)| matches!(act, Act::ResetFrame))
            .and_then(|(id, _)| unsafe { GetDlgItem(Some(state.hwnd), *id) }.ok())
            .unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saisie_des_nombres() {
        assert_eq!(parse_number("1,5"), Some(1.5));
        assert_eq!(parse_number("1.5"), Some(1.5));
        assert_eq!(parse_number(" 1 000 "), Some(1000.0));
        assert_eq!(parse_number("1\u{202f}000,25"), Some(1000.25));
        assert_eq!(parse_number("-3"), Some(-3.0));
        assert_eq!(parse_number(""), None);
        assert_eq!(parse_number("abc"), None);
        assert_eq!(parse_number("inf"), None);
    }

    #[test]
    fn couleurs_des_champs() {
        assert_eq!(hex(Rgb::new(0, 120, 255)), "#0078FF");
        assert_eq!(colorref(Rgb::new(0x11, 0x22, 0x33)).0, 0x0033_2211);
    }
}
