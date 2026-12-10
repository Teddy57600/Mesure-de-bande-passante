//! Enregistrement d'un fichier CSV choisi par l'utilisateur, et export du graphique.

use crate::gdip::wide;
use crate::monitor::Sample;
use crate::usage::{self, Zone};
use std::path::PathBuf;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Controls::Dialogs::{GetSaveFileNameW, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW};
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK, MessageBoxW};
use windows::core::{PCWSTR, PWSTR, w};

/// Date et heure locales pour un nom de fichier : `AAAAMMJJ-HHMMSS`.
pub fn stamp(now_ms: i64, zone: &dyn Zone) -> String {
    let time = zone.local(now_ms);
    format!("{:04}{:02}{:02}-{:02}{:02}{:02}", time.year, time.month, time.day, time.hour, time.minute, now_ms.rem_euclid(60_000) / 1000)
}

/// Une ligne par mesure du graphique : horodatage local ISO 8601, débits en octets par seconde.
pub fn graph_csv<'a>(samples: impl IntoIterator<Item = &'a Sample>, zone: &dyn Zone) -> String {
    let mut csv = String::from("horodatage;reception_octets_par_seconde;envoi_octets_par_seconde\r\n");
    for sample in samples {
        csv.push_str(&format!("{};{:.3};{:.3}\r\n", usage::iso((sample.time * 1000.0).round() as i64, zone), sample.down, sample.up));
    }
    csv
}

/// Contenu d'un fichier CSV : marque UTF-8 en tête, pour que les tableurs lisent les accents.
pub fn file_bytes(csv: &str) -> Vec<u8> {
    [&[0xEF, 0xBB, 0xBF][..], csv.as_bytes()].concat()
}

/// Demande où enregistrer, puis écrit le fichier ; une erreur d'écriture est signalée.
/// À appeler hors de tout accès à l'état d'une fenêtre : la boîte de dialogue traite des messages.
pub fn save_csv(owner: HWND, name: &str, csv: &str) {
    let mut file = [0u16; 520];
    for (slot, unit) in file.iter_mut().zip(name.encode_utf16().take(500)) {
        *slot = unit;
    }
    let filter: Vec<u16> = "CSV (*.csv)\0*.csv\0\0".encode_utf16().collect();
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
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
    if let Err(error) = std::fs::write(&path, file_bytes(csv)) {
        let (message, title) = (wide(&error.to_string()), wide("Export impossible"));
        unsafe { MessageBoxW(Some(owner), PCWSTR(message.as_ptr()), PCWSTR(title.as_ptr()), MB_OK | MB_ICONWARNING) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage::Civil;

    /// Fuseau d'essai : UTC+1.
    struct Winter;

    impl Zone for Winter {
        fn local(&self, utc_ms: i64) -> Civil {
            Civil::from_utc_ms(utc_ms + 3_600_000)
        }

        fn utc(&self, local: Civil) -> i64 {
            local.as_utc_ms() - 3_600_000
        }
    }

    #[test]
    fn graphique_en_csv() {
        let start = Civil { year: 2026, month: 12, day: 10, hour: 13, minute: 30 }.as_utc_ms() as f64 / 1000.0;
        let samples = [
            Sample { time: start + 5.25, down: 1_234.5678, up: 0.0, ..Sample::default() },
            Sample { time: start + 6.0, down: 0.0, up: 98_765.4321, ..Sample::default() },
        ];
        assert_eq!(
            graph_csv(&samples, &Winter),
            "horodatage;reception_octets_par_seconde;envoi_octets_par_seconde\r\n\
             2026-12-10T14:30:05.2500000+01:00;1234.568;0.000\r\n\
             2026-12-10T14:30:06.0000000+01:00;0.000;98765.432\r\n"
        );
        assert_eq!(graph_csv(&[], &Winter).lines().count(), 1);
        assert_eq!(stamp((start * 1000.0) as i64 + 7_000, &Winter), "20261210-143007");
        assert_eq!(file_bytes("a;b")[..5], [0xEF, 0xBB, 0xBF, b'a', b';']);
    }
}
