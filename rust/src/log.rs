//! Journal de MiniDébit (`minidebit.log`, à côté des réglages) : lancements, arrêts, erreurs.
//! Sans lui, un arrêt inattendu ne laisse aucune trace. Un diagnostic ne l'ouvre jamais : tant
//! que `start` n'a pas été appelé, `write` ne fait rien. Aucune mesure n'y est écrite.

use crate::usage::Civil;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use windows::Win32::System::Diagnostics::Debug::{EXCEPTION_POINTERS, SetUnhandledExceptionFilter};

static FILE: OnceLock<Mutex<PathBuf>> = OnceLock::new();

/// Au-delà, le journal devient `minidebit.log.old` (un seul ancien fichier est gardé).
const LIMIT: u64 = 256 * 1024;

/// Ouvre le journal et y fait arriver les arrêts inattendus : `panic` de Rust et exception
/// Windows non traitée (accès mémoire invalide dans un appel à l'API, par exemple).
pub fn start(path: PathBuf) {
    if FILE.set(Mutex::new(path)).is_err() {
        return;
    }
    std::panic::set_hook(Box::new(|panic| write(&format!("Arrêt inattendu : {panic}"))));
    unsafe { SetUnhandledExceptionFilter(Some(unhandled)) };
}

unsafe extern "system" fn unhandled(exception: *const EXCEPTION_POINTERS) -> i32 {
    let record = unsafe { exception.as_ref().and_then(|pointers| pointers.ExceptionRecord.as_ref()) };
    if let Some(record) = record {
        write(&format!("Arrêt inattendu : exception Windows {:#010X} à l'adresse {:p}", record.ExceptionCode.0, record.ExceptionAddress));
    }
    // Windows poursuit son traitement habituel de l'erreur.
    0
}

pub fn write(message: &str) {
    let Some(file) = FILE.get() else { return };
    // Jamais d'attente : un arrêt survenu pendant une écriture ne doit pas se bloquer ici.
    let Ok(path) = file.try_lock() else { return };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_millis() as i64);
    append(&path, message, now);
}

/// Une ligne par message : date et heure UTC, puis le texte sans retour à la ligne.
fn append(path: &Path, message: &str, now_ms: i64) {
    if std::fs::metadata(path).is_ok_and(|file| file.len() > LIMIT) {
        let mut old = path.as_os_str().to_owned();
        old.push(".old");
        let _ = std::fs::remove_file(&old);
        let _ = std::fs::rename(path, &old);
    }
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) else { return };
    let time = Civil::from_utc_ms(now_ms);
    let seconds = now_ms.rem_euclid(60_000) / 1000;
    let text = message.replace(['\r', '\n'], " ");
    let _ = writeln!(file, "{:04}-{:02}-{:02} {:02}:{:02}:{seconds:02} UTC  {text}", time.year, time.month, time.day, time.hour, time.minute);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lignes_datees_et_taille_bornee() {
        let folder = std::env::temp_dir().join(format!("minidebit-rust-tests-{}-journal", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let path = folder.join("sous-dossier").join("minidebit.log");
        let noon = Civil { year: 2026, month: 12, day: 11, hour: 12, minute: 30 }.as_utc_ms();
        append(&path, "Démarrage 2.0.2", noon + 7_000);
        append(&path, "Erreur :\nsur deux lignes", noon + 61_000);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "2026-12-11 12:30:07 UTC  Démarrage 2.0.2\n2026-12-11 12:31:01 UTC  Erreur : sur deux lignes\n"
        );
        // Trop gros : il devient l'ancien journal, et un nouveau commence.
        std::fs::write(&path, vec![b'x'; LIMIT as usize + 1]).unwrap();
        append(&path, "Suite", noon);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "2026-12-11 12:30:00 UTC  Suite\n");
        assert_eq!(std::fs::metadata(folder.join("sous-dossier").join("minidebit.log.old")).unwrap().len(), LIMIT + 1);
        // Sans appel à `start`, rien n'est écrit nulle part.
        write("ignoré");
        let _ = std::fs::remove_dir_all(folder);
    }
}
