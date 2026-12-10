//! Réglages : même format JSON que la version C# (`settings.json`, clés en PascalCase).

use serde::{Deserialize, Deserializer, Serialize};
use std::path::{Path, PathBuf};

/// Profil livré, partagé avec la version C#.
const DEFAULT_PROFILE: &str = include_str!("../../Bandwidth/Assets/default-settings.json");

/// Couleur opaque ; l'opacité se choisit au moment de dessiner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn argb(self, alpha: u8) -> u32 {
        (alpha as u32) << 24 | (self.r as u32) << 16 | (self.g as u32) << 8 | self.b as u32
    }

    pub fn opaque(self) -> u32 {
        self.argb(255)
    }

    /// Luminosité TSL, comme `Color.GetBrightness` de .NET.
    pub fn brightness(self) -> f32 {
        let max = self.r.max(self.g).max(self.b) as f32;
        let min = self.r.min(self.g).min(self.b) as f32;
        (max + min) / 510.0
    }
}

fn parse_color(value: &str) -> Option<Rgb> {
    let digits = value.strip_prefix('#')?;
    if value.len() != 7 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let rgb = u32::from_str_radix(digits, 16).ok()?;
    Some(Rgb::new((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8))
}

pub fn resolve(value: &str, fallback: Rgb) -> Rgb {
    parse_color(value).unwrap_or(fallback)
}

fn normalize_color(value: &str, fallback: &str) -> String {
    if parse_color(value).is_some() { value.to_ascii_uppercase() } else { fallback.to_string() }
}

fn clamp_finite(value: f64, low: f64, high: f64, fallback: f64) -> f64 {
    if value.is_finite() { value.clamp(low, high) } else { fallback }
}

fn normalize_family(value: &str) -> String {
    if value.trim().is_empty() { "Segoe UI".to_string() } else { value.trim().to_string() }
}

/// Une valeur `null` dans le fichier vaut la valeur par défaut, comme en C#.
fn null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct MaximumTextAppearance {
    #[serde(deserialize_with = "null_default")]
    pub font_family: String,
    pub font_size_pixels: f64,
    pub style: i32,
    #[serde(deserialize_with = "null_default")]
    pub color_hex: String,
}

impl Default for MaximumTextAppearance {
    fn default() -> Self {
        Self { font_family: "Segoe UI".into(), font_size_pixels: 13.0, style: 1, color_hex: String::new() }
    }
}

impl MaximumTextAppearance {
    fn normalize(&mut self) {
        self.font_family = normalize_family(&self.font_family);
        self.font_size_pixels = clamp_finite(self.font_size_pixels, 8.0, 24.0, 9.0);
        self.style &= 15;
        self.color_hex = normalize_color(&self.color_hex, "");
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct GraphAppearance {
    #[serde(deserialize_with = "null_default")]
    pub down_color: String,
    #[serde(deserialize_with = "null_default")]
    pub up_color: String,
    /// Vide : suit le thème clair ou sombre.
    #[serde(deserialize_with = "null_default")]
    pub background_color: String,
    #[serde(deserialize_with = "null_default")]
    pub grid_color: String,
    pub line_width: f64,
    pub line_style: i32,
    pub show_grid: bool,
    pub grid_style: i32,
    pub fill_area: bool,
    pub fill_opacity_percent: i32,
    pub show_maximum: bool,
    pub show_average: bool,
    pub margin_pixels: i32,
    #[serde(deserialize_with = "null_default")]
    pub maximum_text: MaximumTextAppearance,
}

pub const DEFAULT_DOWN: &str = "#0078FF";
pub const DEFAULT_UP: &str = "#FF7909";

impl Default for GraphAppearance {
    fn default() -> Self {
        Self {
            down_color: DEFAULT_DOWN.into(),
            up_color: DEFAULT_UP.into(),
            background_color: String::new(),
            grid_color: String::new(),
            line_width: 1.4,
            line_style: 0,
            show_grid: true,
            grid_style: 1,
            fill_area: true,
            fill_opacity_percent: 14,
            show_maximum: true,
            show_average: true,
            margin_pixels: 3,
            maximum_text: MaximumTextAppearance::default(),
        }
    }
}

impl GraphAppearance {
    fn normalize(&mut self) {
        self.down_color = normalize_color(&self.down_color, DEFAULT_DOWN);
        self.up_color = normalize_color(&self.up_color, DEFAULT_UP);
        self.background_color = normalize_color(&self.background_color, "");
        self.grid_color = normalize_color(&self.grid_color, "");
        self.line_width = clamp_finite(self.line_width, 0.5, 6.0, 1.4);
        self.line_style = self.line_style.clamp(0, 2);
        self.grid_style = self.grid_style.clamp(0, 2);
        self.fill_opacity_percent = self.fill_opacity_percent.clamp(0, 100);
        self.margin_pixels = self.margin_pixels.clamp(0, 20);
        self.maximum_text.normalize();
    }

    pub fn reception(&self) -> Rgb {
        resolve(&self.down_color, Rgb::new(69, 204, 230))
    }

    pub fn sending(&self) -> Rgb {
        resolve(&self.up_color, Rgb::new(255, 174, 90))
    }

    pub fn background(&self, dark: bool) -> Rgb {
        resolve(&self.background_color, if dark { Rgb::new(20, 26, 36) } else { Rgb::new(250, 252, 255) })
    }

    pub fn grid(&self, dark: bool) -> Rgb {
        resolve(&self.grid_color, if dark { Rgb::new(42, 53, 70) } else { Rgb::new(226, 235, 246) })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct RateAppearance {
    /// Fond vide : suit le graphique. Texte vide : contraste lisible automatique.
    #[serde(deserialize_with = "null_default")]
    pub background_color: String,
    #[serde(deserialize_with = "null_default")]
    pub text_color: String,
    #[serde(deserialize_with = "null_default")]
    pub font_family: String,
    pub font_size_pixels: f64,
    pub style: i32,
    pub compact: bool,
    pub smoothing_level: i32,
}

impl Default for RateAppearance {
    fn default() -> Self {
        Self {
            background_color: String::new(),
            text_color: String::new(),
            font_family: "Segoe UI".into(),
            font_size_pixels: 18.0,
            style: 1,
            compact: false,
            smoothing_level: 1,
        }
    }
}

impl RateAppearance {
    fn normalize(&mut self) {
        self.background_color = normalize_color(&self.background_color, "");
        self.text_color = normalize_color(&self.text_color, "");
        self.font_family = normalize_family(&self.font_family);
        self.font_size_pixels = clamp_finite(self.font_size_pixels, 8.0, 24.0, 18.0);
        self.style &= 15;
        self.smoothing_level = self.smoothing_level.clamp(0, 3);
    }

    pub fn background(&self, graph: &GraphAppearance, dark: bool) -> Rgb {
        resolve(&self.background_color, graph.background(dark))
    }

    pub fn text(&self, graph: &GraphAppearance, dark: bool, caption: bool) -> Rgb {
        let light = self.background(graph, dark).brightness() > 0.5;
        let automatic = match (caption, light) {
            (true, true) => Rgb::new(94, 115, 141),
            (true, false) => Rgb::new(145, 161, 184),
            (false, true) => Rgb::new(27, 42, 61),
            (false, false) => Rgb::new(233, 240, 250),
        };
        resolve(&self.text_color, automatic)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct FrameAppearance {
    pub enabled: bool,
    #[serde(deserialize_with = "null_default")]
    pub color_hex: String,
    pub width_pixels: f64,
    pub style: i32,
}

impl Default for FrameAppearance {
    fn default() -> Self {
        Self { enabled: true, color_hex: String::new(), width_pixels: 1.0, style: 0 }
    }
}

impl FrameAppearance {
    fn normalize(&mut self) {
        self.color_hex = normalize_color(&self.color_hex, "");
        self.width_pixels = clamp_finite(self.width_pixels, 0.5, 8.0, 1.0);
        self.style = self.style.clamp(0, 2);
    }

    pub fn color(&self, dark: bool) -> Rgb {
        resolve(&self.color_hex, if dark { Rgb::new(42, 53, 70) } else { Rgb::new(215, 226, 239) })
    }

    pub fn inset(&self) -> f32 {
        if self.enabled { self.width_pixels as f32 } else { 0.0 }
    }
}

/// Conservé tel quel dans le fichier : la version Rust lit l'historique de la version C# sans
/// l'écrire, ces deux réglages n'ont donc pas encore d'effet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct HistorySettings {
    pub enabled: bool,
    pub retention_days: i32,
}

impl Default for HistorySettings {
    fn default() -> Self {
        Self { enabled: true, retention_days: 7 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Settings {
    pub configuration_version: i32,
    #[serde(deserialize_with = "null_default")]
    pub adapter_id: String,
    pub interval_ms: i32,
    pub history_seconds: i32,
    pub bits: bool,
    pub dark: bool,
    pub always_on_top: bool,
    pub start_hidden: bool,
    pub snap_to_edges: bool,
    pub show_public_ipv4: bool,
    pub opacity_percent: i32,
    pub fixed_scale_mbps: f64,
    #[serde(deserialize_with = "null_default")]
    pub graph: GraphAppearance,
    #[serde(deserialize_with = "null_default")]
    pub rates: RateAppearance,
    #[serde(deserialize_with = "null_default")]
    pub frame: FrameAppearance,
    #[serde(deserialize_with = "null_default")]
    pub storage: HistorySettings,
    pub width: i32,
    pub height: i32,
    pub x: Option<i32>,
    pub y: Option<i32>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            configuration_version: 0,
            adapter_id: "auto".into(),
            interval_ms: 1000,
            history_seconds: 300,
            bits: false,
            dark: false,
            always_on_top: true,
            start_hidden: false,
            snap_to_edges: true,
            show_public_ipv4: true,
            opacity_percent: 100,
            fixed_scale_mbps: 0.0,
            graph: GraphAppearance::default(),
            rates: RateAppearance::default(),
            frame: FrameAppearance::default(),
            storage: HistorySettings::default(),
            width: 480,
            height: 240,
            x: None,
            y: None,
        }
    }
}

/// D'où viennent les réglages chargés au lancement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Own,
    ImportedFromCSharp,
    Defaults,
}

impl Settings {
    pub fn normalize(&mut self) {
        // Ancienne valeur par défaut de 60 s : devient 5 minutes, sans toucher à un autre choix.
        if self.configuration_version < 1 && self.history_seconds == 60 {
            self.history_seconds = 300;
        }
        self.configuration_version = 1;
        if self.adapter_id.trim().is_empty() {
            self.adapter_id = "auto".into();
        }
        self.interval_ms = self.interval_ms.clamp(250, 5000);
        self.history_seconds = self.history_seconds.clamp(15, 3600);
        self.opacity_percent = self.opacity_percent.clamp(35, 100);
        self.fixed_scale_mbps = clamp_finite(self.fixed_scale_mbps, 0.0, 100_000.0, 0.0);
        self.width = self.width.clamp(270, 1000);
        self.height = self.height.clamp(145, 600);
        self.graph.normalize();
        self.rates.normalize();
        self.frame.normalize();
        self.storage.retention_days = self.storage.retention_days.clamp(1, 90);
    }

    pub fn parse(json: &str) -> Option<Settings> {
        let mut settings: Settings = serde_json::from_str(json.trim_start_matches('\u{feff}')).ok()?;
        settings.normalize();
        Some(settings)
    }

    pub fn create_defaults() -> Settings {
        Settings::parse(DEFAULT_PROFILE).unwrap_or_else(|| {
            let mut settings = Settings::default();
            settings.normalize();
            settings
        })
    }

    /// Un fichier absent ou illisible donne le profil livré.
    pub fn load(path: &Path) -> Settings {
        std::fs::read_to_string(path).ok().and_then(|json| Settings::parse(&json)).unwrap_or_else(Settings::create_defaults)
    }

    /// Premier lancement : reprend les réglages de la version C#, lus sans jamais les modifier.
    /// La position n'est pas reprise, pour ne pas ouvrir le widget exactement sur l'autre.
    pub fn load_or_import(own: &Path, csharp: &Path) -> (Settings, Origin) {
        if let Ok(json) = std::fs::read_to_string(own) {
            return match Settings::parse(&json) {
                Some(settings) => (settings, Origin::Own),
                None => (Settings::create_defaults(), Origin::Defaults),
            };
        }
        if let Some(mut settings) = std::fs::read_to_string(csharp).ok().and_then(|json| Settings::parse(&json)) {
            settings.x = None;
            settings.y = None;
            return (settings, Origin::ImportedFromCSharp);
        }
        (Settings::create_defaults(), Origin::Defaults)
    }

    pub fn save(&mut self, path: &Path) -> std::io::Result<()> {
        self.normalize();
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let json = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        let mut temporary = path.as_os_str().to_owned();
        temporary.push(".tmp");
        std::fs::write(&temporary, json)?;
        std::fs::rename(&temporary, path)
    }
}

fn local_app_data() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir)
}

/// Dossier propre à la version Rust : celui de la version C# n'est jamais écrit.
pub fn data_folder() -> PathBuf {
    local_app_data().join("MiniDebitRust")
}

pub fn settings_path() -> PathBuf {
    data_folder().join("settings.json")
}

/// Réglages de la version C#, uniquement lus pour la reprise au premier lancement.
pub fn csharp_settings_path() -> PathBuf {
    local_app_data().join("MiniDebit").join("settings.json")
}

/// Historique enregistré par la version C#, uniquement lu (reprise du graphique).
pub fn csharp_history_path() -> PathBuf {
    local_app_data().join("MiniDebit").join("traffic.sqlite")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("minidebit-rust-tests-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn profil_livre() {
        let settings = Settings::create_defaults();
        assert_eq!((settings.width, settings.height), (322, 174));
        assert_eq!(settings.history_seconds, 180);
        assert_eq!(settings.opacity_percent, 90);
        assert!(settings.rates.compact);
        assert_eq!(settings.rates.font_size_pixels, 16.0);
        assert_eq!(settings.graph.maximum_text.font_size_pixels, 11.0);
        assert_eq!(settings.frame.color_hex, "#DFE8F2");
        assert_eq!(settings.adapter_id, "auto");
        assert_eq!((settings.x, settings.y), (None, None));
    }

    #[test]
    fn limites() {
        let mut settings = Settings::default();
        settings.interval_ms = 10;
        settings.history_seconds = 100_000;
        settings.opacity_percent = 5;
        settings.fixed_scale_mbps = f64::NAN;
        settings.width = 5;
        settings.height = 5000;
        settings.adapter_id = "  ".into();
        settings.graph.line_width = 50.0;
        settings.graph.down_color = "rouge".into();
        settings.graph.background_color = "#abcdef".into();
        settings.rates.font_size_pixels = f64::INFINITY;
        settings.rates.smoothing_level = 9;
        settings.frame.width_pixels = 0.0;
        settings.storage.retention_days = 400;
        settings.normalize();
        assert_eq!(settings.interval_ms, 250);
        assert_eq!(settings.history_seconds, 3600);
        assert_eq!(settings.opacity_percent, 35);
        assert_eq!(settings.fixed_scale_mbps, 0.0);
        assert_eq!((settings.width, settings.height), (270, 600));
        assert_eq!(settings.adapter_id, "auto");
        assert_eq!(settings.graph.line_width, 6.0);
        assert_eq!(settings.graph.down_color, DEFAULT_DOWN);
        assert_eq!(settings.graph.background_color, "#ABCDEF");
        assert_eq!(settings.rates.font_size_pixels, 18.0);
        assert_eq!(settings.rates.smoothing_level, 3);
        assert_eq!(settings.frame.width_pixels, 0.5);
        assert_eq!(settings.storage.retention_days, 90);
    }

    #[test]
    fn ancienne_periode_de_60_secondes() {
        let upgraded = Settings::parse(r#"{"HistorySeconds":60}"#).unwrap();
        assert_eq!(upgraded.history_seconds, 300);
        let kept = Settings::parse(r#"{"ConfigurationVersion":1,"HistorySeconds":60}"#).unwrap();
        assert_eq!(kept.history_seconds, 60);
    }

    #[test]
    fn format_du_fichier_csharp() {
        let json = r##"{"ConfigurationVersion":1,"AdapterId":"{ABC}","IntervalMs":500,"Bits":true,"Dark":true,
            "Graph":{"DownColor":"#112233","MaximumText":null},"Rates":null,"X":-1200,"Y":35,"Inconnu":4}"##;
        let settings = Settings::parse(json).unwrap();
        assert_eq!(settings.adapter_id, "{ABC}");
        assert_eq!(settings.interval_ms, 500);
        assert!(settings.bits && settings.dark);
        assert_eq!(settings.graph.reception(), Rgb::new(0x11, 0x22, 0x33));
        assert_eq!(settings.graph.maximum_text, MaximumTextAppearance::default());
        assert_eq!(settings.rates, RateAppearance::default());
        assert_eq!((settings.x, settings.y), (Some(-1200), Some(35)));
        assert!(Settings::parse("{ pas du json").is_none());
    }

    #[test]
    fn enregistrement_et_relecture() {
        let folder = scratch("save");
        let path = folder.join("sous-dossier").join("settings.json");
        let mut settings = Settings::create_defaults();
        settings.x = Some(-40);
        settings.y = Some(12);
        settings.dark = true;
        settings.rates.font_family = "Bahnschrift".into();
        settings.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"AlwaysOnTop\": true") && text.contains("\"ShowPublicIpv4\""));
        assert!(!path.with_extension("json.tmp").exists());
        assert_eq!(Settings::load(&path), settings);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn reprise_des_reglages_csharp() {
        let folder = scratch("import");
        let own = folder.join("rust").join("settings.json");
        let csharp = folder.join("csharp").join("settings.json");
        std::fs::create_dir_all(csharp.parent().unwrap()).unwrap();
        let original = r#"{"ConfigurationVersion":1,"Dark":true,"HistorySeconds":600,"X":100,"Y":200}"#;
        std::fs::write(&csharp, original).unwrap();

        let (mut imported, origin) = Settings::load_or_import(&own, &csharp);
        assert_eq!(origin, Origin::ImportedFromCSharp);
        assert!(imported.dark);
        assert_eq!(imported.history_seconds, 600);
        assert_eq!((imported.x, imported.y), (None, None));
        imported.save(&own).unwrap();
        assert_eq!(std::fs::read_to_string(&csharp).unwrap(), original, "le fichier C# ne doit jamais être modifié");

        std::fs::write(&csharp, r#"{"Dark":false}"#).unwrap();
        let (again, origin) = Settings::load_or_import(&own, &csharp);
        assert_eq!(origin, Origin::Own);
        assert!(again.dark, "les réglages propres priment ensuite");

        let (defaults, origin) = Settings::load_or_import(&folder.join("absent.json"), &folder.join("absent2.json"));
        assert_eq!(origin, Origin::Defaults);
        assert_eq!(defaults, Settings::create_defaults());
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn couleurs() {
        assert_eq!(resolve("#0078FF", Rgb::new(1, 2, 3)), Rgb::new(0, 0x78, 0xFF));
        assert_eq!(resolve("", Rgb::new(1, 2, 3)), Rgb::new(1, 2, 3));
        assert_eq!(resolve("#12345", Rgb::new(1, 2, 3)), Rgb::new(1, 2, 3));
        assert_eq!(Rgb::new(0, 0x78, 0xFF).argb(128), 0x8000_78FF);
        assert!(Rgb::new(250, 252, 255).brightness() > 0.5);
        assert!(Rgb::new(20, 26, 36).brightness() < 0.5);
    }
}
