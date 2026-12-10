//! Mise en forme des débits, volumes et durées (unités décimales : 1 Ko = 1 000 octets).

use std::sync::OnceLock;

/// Séparateur décimal de l'utilisateur Windows, comme le fait .NET avec la culture courante.
pub fn decimal_separator() -> char {
    static SEPARATOR: OnceLock<char> = OnceLock::new();
    *SEPARATOR.get_or_init(|| {
        use windows::Win32::Globalization::{GetLocaleInfoEx, LOCALE_SDECIMAL};
        let mut buffer = [0u16; 8];
        // Nom de paramètres régionaux nul : ceux de l'utilisateur.
        let length = unsafe { GetLocaleInfoEx(windows::core::PCWSTR::null(), LOCALE_SDECIMAL, Some(&mut buffer)) };
        if length > 1 { char::from_u32(buffer[0] as u32).unwrap_or(',') } else { ',' }
    })
}

/// Arrondi au plus proche, la moitié s'éloignant de zéro, comme les formats numériques de .NET
/// (0,25 donne « 0,3 » et non « 0,2 »).
fn fixed(value: f64, decimals: usize) -> String {
    let power = 10f64.powi(decimals as i32);
    let rounded = (value * power).round() / power;
    format!("{:.decimals$}", if rounded.is_finite() { rounded } else { value })
}

fn localized(text: String, separator: char) -> String {
    if separator == '.' { text } else { text.replace('.', &separator.to_string()) }
}

/// Nombre à décimales fixes, avec le séparateur décimal de l'utilisateur.
pub fn number(value: f64, decimals: usize) -> String {
    localized(fixed(value, decimals), decimal_separator())
}

pub fn rate_with(bytes_per_second: f64, bits: bool, separator: char) -> String {
    let mut value = bytes_per_second.max(0.0) * if bits { 8.0 } else { 1.0 };
    let units: [&str; 5] =
        if bits { ["bit/s", "kbit/s", "Mbit/s", "Gbit/s", "Tbit/s"] } else { ["o/s", "Ko/s", "Mo/s", "Go/s", "To/s"] };
    let mut index = 0;
    while value >= 1000.0 && index < units.len() - 1 {
        value /= 1000.0;
        index += 1;
    }
    format!("{} {}", localized(fixed(value, 1), separator), units[index])
}

pub fn rate(bytes_per_second: f64, bits: bool) -> String {
    rate_with(bytes_per_second, bits, decimal_separator())
}

pub fn volume_with(bytes: f64, separator: char) -> String {
    let units = ["o", "Ko", "Mo", "Go", "To"];
    let (mut value, mut index) = (bytes.max(0.0), 0);
    while value >= 1000.0 && index < units.len() - 1 {
        value /= 1000.0;
        index += 1;
    }
    format!("{} {}", localized(fixed(value, 1), separator), units[index])
}

/// Volume sans décimale à partir de 100 (« 128 Go »), pour les cartes de la fenêtre Consommation.
pub fn volume_compact_with(bytes: f64, separator: char) -> String {
    let units = ["o", "Ko", "Mo", "Go", "To"];
    let (mut value, mut index) = (bytes.max(0.0), 0);
    while value >= 1000.0 && index < units.len() - 1 {
        value /= 1000.0;
        index += 1;
    }
    format!("{} {}", localized(fixed(value, if value >= 99.95 { 0 } else { 1 }), separator), units[index])
}

pub fn volume_compact(bytes: f64) -> String {
    volume_compact_with(bytes, decimal_separator())
}

pub fn volume(bytes: f64) -> String {
    volume_with(bytes, decimal_separator())
}

/// Au plus `decimals` décimales, sans zéros de fin (formats .NET « 0.# » et « 0.## »).
pub fn trimmed(value: f64, decimals: usize, separator: char) -> String {
    let mut text = fixed(value, decimals);
    if text.contains('.') {
        text = text.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    localized(text, separator)
}

pub fn duration_with(seconds: i32, separator: char) -> String {
    if seconds < 60 {
        format!("{seconds} s")
    } else if seconds < 3600 {
        format!("{} min", trimmed(seconds as f64 / 60.0, 2, separator))
    } else {
        format!("{} h", trimmed(seconds as f64 / 3600.0, 2, separator))
    }
}

pub fn duration(seconds: i32) -> String {
    duration_with(seconds, decimal_separator())
}

/// Graduations de l'axe vertical, de la plus haute à zéro.
pub fn axis_labels(scale: f64, bits: bool, ticks: usize, separator: char) -> Vec<String> {
    let mut maximum = scale * if bits { 8.0 } else { 1.0 };
    let mut unit = 0;
    while maximum >= 1000.0 && unit < 4 {
        maximum /= 1000.0;
        unit += 1;
    }
    (0..=ticks).map(|i| trimmed(maximum * (ticks - i) as f64 / ticks as f64, 1, separator)).collect()
}

/// Plafond « rond » de l'échelle automatique : 1, 2, 5 ou 10 fois une puissance de dix.
pub fn nice_ceiling(value: f64) -> f64 {
    let power = 10f64.powf(value.max(1.0).log10().floor());
    let ratio = value / power;
    (if ratio <= 1.0 {
        1.0
    } else if ratio <= 2.0 {
        2.0
    } else if ratio <= 5.0 {
        5.0
    } else {
        10.0
    }) * power
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debits() {
        assert_eq!(rate_with(0.0, false, ','), "0,0 o/s");
        assert_eq!(rate_with(-5.0, false, ','), "0,0 o/s");
        assert_eq!(rate_with(999.0, false, ','), "999,0 o/s");
        assert_eq!(rate_with(22_100.0, false, ','), "22,1 Ko/s");
        assert_eq!(rate_with(1_000_000.0, false, ','), "1,0 Mo/s");
        assert_eq!(rate_with(1_000_000.0, true, ','), "8,0 Mbit/s");
        assert_eq!(rate_with(125_000_000.0, true, '.'), "1.0 Gbit/s");
        assert_eq!(rate_with(5e15, false, ','), "5000,0 To/s");
    }

    #[test]
    fn volumes_et_durees() {
        assert_eq!(volume_with(1_500.0, ','), "1,5 Ko");
        assert_eq!(volume_with(2_340_000_000.0, ','), "2,3 Go");
        assert_eq!(duration_with(15, ','), "15 s");
        assert_eq!(duration_with(180, ','), "3 min");
        assert_eq!(duration_with(90, ','), "1,5 min");
        assert_eq!(duration_with(3600, ','), "1 h");
    }

    #[test]
    fn graduations() {
        assert_eq!(axis_labels(500_000.0, false, 4, ','), ["500", "375", "250", "125", "0"]);
        assert_eq!(axis_labels(1_000.0, false, 4, ','), ["1", "0,8", "0,5", "0,3", "0"]);
        assert_eq!(axis_labels(125_000.0, true, 2, '.'), ["1", "0.5", "0"]);
    }

    #[test]
    fn plafond_rond() {
        assert_eq!(nice_ceiling(1_120.0), 2_000.0);
        assert_eq!(nice_ceiling(1_000.0), 1_000.0);
        assert_eq!(nice_ceiling(4_200.0), 5_000.0);
        assert_eq!(nice_ceiling(51_000.0), 100_000.0);
        assert_eq!(nice_ceiling(0.0), 1.0, "jamais d'échelle nulle");
    }
}
