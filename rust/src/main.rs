//! MiniDébit, version Rust : widget Windows de suivi du trafic réseau.
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod export;
mod gdip;
mod history;
mod log;
mod monitor;
mod placement;
mod public_ip;
mod render;
mod screen;
mod settings;
mod settings_window;
mod smoother;
mod startup;
mod surface;
mod theme;
mod units;
mod usage;
mod usage_window;
mod widget;

use settings::Settings;
use std::path::PathBuf;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateEventW, CreateMutexW, ReleaseMutex, SetEvent, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow, MB_ICONWARNING, MB_OK, MessageBoxW};
use windows::core::{PCWSTR, w};

/// Chemin complet qui suit une option de la ligne de commande.
fn argument(arguments: &[String], name: &str) -> Option<PathBuf> {
    let index = arguments.iter().position(|a| a == name)?;
    let value = PathBuf::from(arguments.get(index + 1)?);
    Some(std::path::absolute(&value).unwrap_or(value))
}

/// Instance unique : `None` si un autre MiniDébit tourne déjà ; il est alors prié de se réafficher.
/// Les noms sont ceux de la version C#, que cette version remplace : les deux ne tournent pas
/// ensemble sur les mêmes données. `trial` (dossier de données d'essai) : noms à part.
fn single_instance(trial: bool) -> Option<(HANDLE, HANDLE)> {
    unsafe {
        let (mutex, activation) =
            if trial { (w!("Local\\MiniDebit.Essai.Widget"), w!("Local\\MiniDebit.Essai.Widget.Activate")) } else { (w!("Local\\MiniDebit.Widget"), w!("Local\\MiniDebit.Widget.Activate")) };
        let mutex = CreateMutexW(None, false, mutex).ok()?;
        let activation = CreateEventW(None, false, false, activation).ok()?;
        let wait = WaitForSingleObject(mutex, 0);
        if wait == WAIT_OBJECT_0 || wait == WAIT_ABANDONED {
            return Some((mutex, activation));
        }
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let _ = SetEvent(activation);
        let _ = CloseHandle(activation);
        let _ = CloseHandle(mutex);
        None
    }
}

fn retention(settings: &Settings) -> usage_window::Retention {
    usage_window::Retention { enabled: settings.storage.enabled, days: settings.storage.retention_days }
}

fn run() -> i32 {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| arguments.iter().any(|a| a == name);
    let capture = argument(&arguments, "--capture");
    let capture_hover = argument(&arguments, "--capture-hover");
    let report = argument(&arguments, "--smoke-report");
    // Un diagnostic tourne à côté du widget de l'utilisateur, sans instance unique,
    // sans icône de notification et sans rien écrire dans ses réglages.
    let self_check = argument(&arguments, "--self-check");
    let diagnostic = capture.is_some() || capture_hover.is_some() || report.is_some() || self_check.is_some();

    // Captures de la fenêtre des paramètres, seule, pour la documentation : une option par onglet.
    let tabs = ["--capture-settings", "--capture-graph-settings", "--capture-rate-settings", "--capture-history-settings", "--capture-frame-settings", "--capture-max-settings"];
    if let Some((tab, path)) = tabs.iter().enumerate().rev().find_map(|(tab, name)| Some((tab, argument(&arguments, name)?))) {
        let mut settings = argument(&arguments, "--diagnostic-settings").map_or_else(Settings::create_defaults, |path| Settings::load(&path));
        if has("--compact") {
            settings.rates.compact = true;
        }
        let Some(_graphics) = gdip::Session::start() else { return 1 };
        // Chemin non développé : la capture de documentation ne montre pas le nom de la session Windows.
        return settings_window::run_capture(&settings, tab, path, r"%LOCALAPPDATA%\MiniDebit\traffic.sqlite", None);
    }

    // Capture de la fenêtre Consommation, seule : données d'exemple, ou la base donnée par --history-db.
    if let Some(path) = argument(&arguments, "--capture-usage") {
        let settings = argument(&arguments, "--diagnostic-settings").map_or_else(Settings::create_defaults, |path| Settings::load(&path));
        let (source, retention) = match argument(&arguments, "--history-db") {
            Some(database) => (usage_window::Source::Database(database), retention(&settings)),
            // Les données d'exemple remplissent toutes les périodes.
            None => (usage_window::Source::Demo, usage_window::Retention { enabled: true, days: 90 }),
        };
        let named = arguments.iter().position(|a| a == "--usage-view").and_then(|at| arguments.get(at + 1));
        let view = named.and_then(|name| usage::View::named(name)).unwrap_or(usage::View::Month);
        let Some(_graphics) = gdip::Session::start() else { return 1 };
        return usage_window::run_capture(&settings, source, retention, view, path);
    }

    // Dossier de données d'essai : réglages et historique à part, instance unique à part, et
    // aucune inscription au démarrage de Windows. Sans cette option, ce sont les données réelles.
    let trial_folder = argument(&arguments, "--data-dir");
    let folder = trial_folder.clone().unwrap_or_else(settings::data_folder);
    let instance = if diagnostic { None } else { Some(single_instance(trial_folder.is_some())) };
    let handles = match instance {
        Some(None) => return 0,
        Some(Some(handles)) => Some(handles),
        None => None,
    };

    let (mut settings, settings_path) = if diagnostic {
        (argument(&arguments, "--diagnostic-settings").map_or_else(Settings::create_defaults, |path| Settings::load(&path)), None)
    } else {
        let path = settings::settings_path(&folder);
        // Le journal n'existe qu'en usage normal, dans le dossier des données (réelles ou d'essai).
        log::start(folder.join("minidebit.log"));
        log::write(&format!("Démarrage de MiniDébit {}", widget::VERSION));
        let (mut settings, warning) = Settings::load_or_recover(&path);
        // Seul l'usage normal lit le thème de Windows : diagnostics et captures n'en dépendent pas.
        theme::follow_windows();
        settings.dark = theme::effective(settings.follow_system_theme, settings.dark);
        if let Some(warning) = warning {
            log::write(&warning);
            let (text, title) = (gdip::wide(&warning), gdip::wide("MiniDébit"));
            unsafe { MessageBoxW(None, PCWSTR(text.as_ptr()), PCWSTR(title.as_ptr()), MB_OK | MB_ICONWARNING) };
        }
        (settings, Some(path))
    };
    if diagnostic {
        settings.always_on_top = false;
        if has("--compact") {
            settings.rates.compact = true;
        }
        // Un diagnostic n'enregistre que dans la base donnée pour l'essai.
        settings.storage.enabled = argument(&arguments, "--history-db").is_some();
    }

    let code = {
        let Some(_graphics) = gdip::Session::start() else { return 1 };
        widget::run(widget::Options {
            settings,
            settings_path,
            diagnostic,
            // Un diagnostic ne lit ni n'écrit jamais l'historique de l'utilisateur : seulement une base donnée pour l'essai.
            history_path: if diagnostic { argument(&arguments, "--history-db") } else { Some(settings::history_path(&folder)) },
            startup: (!diagnostic && trial_folder.is_none()).then(startup::Registration::for_this_program),
            capture,
            capture_hover,
            report,
            self_check,
            demo_chart: has("--demo-chart"),
            long_benchmark: has("--long-benchmark"),
            activation: handles.map(|(_, activation)| activation),
        })
    };
    log::write(&format!("Arrêt normal (code {code})"));
    if let Some((mutex, _)) = handles {
        unsafe {
            let _ = ReleaseMutex(mutex);
        }
    }
    code
}

fn main() {
    std::process::exit(run());
}
