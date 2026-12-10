//! Historique SQLite de la version C# (`traffic.sqlite`, formats 1 et 2) : lecture seule, pour
//! reprendre le graphique. Tant que la version Rust ne remplace pas la version C#, elle n'écrit
//! jamais dans ce fichier : la connexion est ouverte en lecture seule, et le code qui crée ou
//! remplit une base n'est compilé que pour les tests, sur des bases jetables.
//!
//! SQLite est celui de Windows (`winsqlite3.dll`), comme pour la version C# : rien n'est embarqué.

use crate::monitor::Sample;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::Path;

#[link(name = "winsqlite3", kind = "raw-dylib")]
unsafe extern "C" {
    fn sqlite3_open_v2(path: *const c_char, db: *mut *mut c_void, flags: c_int, vfs: *const c_char) -> c_int;
    fn sqlite3_close_v2(db: *mut c_void) -> c_int;
    fn sqlite3_busy_timeout(db: *mut c_void, milliseconds: c_int) -> c_int;
    fn sqlite3_exec(db: *mut c_void, sql: *const c_char, callback: *const c_void, context: *mut c_void, error: *mut *mut c_char) -> c_int;
    fn sqlite3_prepare_v2(db: *mut c_void, sql: *const c_char, length: c_int, statement: *mut *mut c_void, tail: *mut *const c_char) -> c_int;
    fn sqlite3_bind_int64(statement: *mut c_void, index: c_int, value: i64) -> c_int;
    fn sqlite3_bind_text(statement: *mut c_void, index: c_int, value: *const c_char, length: c_int, destructor: isize) -> c_int;
    fn sqlite3_step(statement: *mut c_void) -> c_int;
    fn sqlite3_finalize(statement: *mut c_void) -> c_int;
    fn sqlite3_reset(statement: *mut c_void) -> c_int;
    fn sqlite3_errmsg(db: *mut c_void) -> *const c_char;
    fn sqlite3_column_double(statement: *mut c_void, index: c_int) -> f64;
    fn sqlite3_column_int64(statement: *mut c_void, index: c_int) -> i64;
}

const OPEN_READONLY: c_int = 0x1;
#[cfg(test)]
const OPEN_READWRITE_CREATE: c_int = 0x2 | 0x4;
/// Chaque connexion appartient à un seul fil.
const OPEN_NOMUTEX: c_int = 0x8000;
const ROW: c_int = 100;
const DONE: c_int = 101;
/// SQLite copie le texte lié avant de rendre la main.
const TRANSIENT: isize = -1;
/// Attente maximale quand l'enregistreur de la version C# tient le fichier, comme ses propres lecteurs.
const BUSY_TIMEOUT_MS: c_int = 1500;

/// Totaux d'une période : volumes en octets, pics en octets par seconde, durée mesurée, nombre de mesures.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Total {
    pub received: f64,
    pub sent: f64,
    pub peak_down: f64,
    pub peak_up: f64,
    pub seconds: f64,
    pub samples: i64,
}

pub struct Database {
    handle: *mut c_void,
}

impl Database {
    /// Ne crée, ne convertit et ne modifie jamais la base : peut tourner à côté de l'enregistreur C#.
    pub fn open_read_only(path: &Path) -> Result<Database, String> {
        let database = Self::open(path, OPEN_READONLY)?;
        database.execute("PRAGMA query_only=ON; PRAGMA cache_size=-2048;")?;
        Ok(database)
    }

    fn open(path: &Path, flags: c_int) -> Result<Database, String> {
        let text = path.to_str().ok_or("chemin illisible")?;
        let text = CString::new(text).map_err(|_| "chemin illisible")?;
        let mut handle = std::ptr::null_mut();
        let result = unsafe { sqlite3_open_v2(text.as_ptr(), &mut handle, flags | OPEN_NOMUTEX, std::ptr::null()) };
        // Même en échec, SQLite peut rendre une connexion, qu'il faut fermer.
        let database = Database { handle };
        database.check(result)?;
        unsafe { sqlite3_busy_timeout(handle, BUSY_TIMEOUT_MS) };
        Ok(database)
    }

    fn check(&self, result: c_int) -> Result<(), String> {
        if result == 0 {
            return Ok(());
        }
        let message = if self.handle.is_null() {
            String::new()
        } else {
            unsafe { CStr::from_ptr(sqlite3_errmsg(self.handle)) }.to_string_lossy().into_owned()
        };
        Err(format!("SQLite ({result}) : {message}"))
    }

    fn execute(&self, sql: &str) -> Result<(), String> {
        let sql = CString::new(sql).map_err(|_| "requête illisible")?;
        self.check(unsafe { sqlite3_exec(self.handle, sql.as_ptr(), std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut()) })
    }

    /// Mesures les plus récentes d'une carte depuis un instant donné, la plus ancienne d'abord.
    /// La vue `measurements` du format 2 porte les noms de colonnes de la table du format 1.
    pub fn samples(&self, from_utc_ms: i64, adapter_id: &str, limit: usize) -> Result<Vec<Sample>, String> {
        let sql = c"SELECT timestamp_utc_ms, elapsed_seconds, received_bytes, sent_bytes FROM measurements \
                    WHERE timestamp_utc_ms >= ? AND adapter_id = ? AND elapsed_seconds > 0 ORDER BY timestamp_utc_ms DESC LIMIT ?";
        let adapter = CString::new(adapter_id).map_err(|_| "carte illisible")?;
        let mut statement = std::ptr::null_mut();
        self.check(unsafe { sqlite3_prepare_v2(self.handle, sql.as_ptr(), -1, &mut statement, std::ptr::null_mut()) })?;
        let read = (|| unsafe {
            self.check(sqlite3_bind_int64(statement, 1, from_utc_ms))?;
            self.check(sqlite3_bind_text(statement, 2, adapter.as_ptr(), -1, TRANSIENT))?;
            self.check(sqlite3_bind_int64(statement, 3, limit as i64))?;
            let mut rows = Vec::new();
            loop {
                match sqlite3_step(statement) {
                    ROW => {
                        let (seconds, received, sent) =
                            (sqlite3_column_double(statement, 1), sqlite3_column_double(statement, 2), sqlite3_column_double(statement, 3));
                        rows.push(Sample {
                            time: sqlite3_column_int64(statement, 0) as f64 / 1000.0,
                            down: received / seconds,
                            up: sent / seconds,
                            elapsed: seconds,
                            received,
                            sent,
                        });
                    }
                    DONE => break,
                    error => self.check(error)?,
                }
            }
            rows.reverse();
            Ok(rows)
        })();
        unsafe { sqlite3_finalize(statement) };
        read
    }
}

impl Database {
    /// Totaux de chaque période `[début, fin[` (millisecondes UTC), toutes cartes confondues.
    /// Une requête indexée courte par période : l'enregistreur C# n'est jamais bloqué longtemps.
    pub fn usage(&self, ranges: &[(i64, i64)]) -> Result<Vec<Total>, String> {
        // Une base pas encore convertie garde la table unique du format 1.
        let table = if self.count(c"SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='samples'")? > 0 { "samples" } else { "measurements" };
        let sql = format!(
            "SELECT COALESCE(SUM(received_bytes),0), COALESCE(SUM(sent_bytes),0), COALESCE(MAX(received_bytes/elapsed_seconds),0), \
             COALESCE(MAX(sent_bytes/elapsed_seconds),0), COALESCE(SUM(elapsed_seconds),0), COUNT(*) FROM {table} \
             WHERE timestamp_utc_ms >= ? AND timestamp_utc_ms < ?"
        );
        let sql = CString::new(sql).map_err(|_| "requête illisible")?;
        let mut statement = std::ptr::null_mut();
        self.check(unsafe { sqlite3_prepare_v2(self.handle, sql.as_ptr(), -1, &mut statement, std::ptr::null_mut()) })?;
        let read = (|| unsafe {
            let mut totals = Vec::with_capacity(ranges.len());
            for &(from, to) in ranges {
                self.check(sqlite3_bind_int64(statement, 1, from))?;
                self.check(sqlite3_bind_int64(statement, 2, to))?;
                let result = sqlite3_step(statement);
                let total = if result == ROW {
                    Total {
                        received: sqlite3_column_double(statement, 0),
                        sent: sqlite3_column_double(statement, 1),
                        peak_down: sqlite3_column_double(statement, 2),
                        peak_up: sqlite3_column_double(statement, 3),
                        seconds: sqlite3_column_double(statement, 4),
                        samples: sqlite3_column_int64(statement, 5),
                    }
                } else {
                    Total::default()
                };
                sqlite3_reset(statement);
                if result != ROW && result != DONE {
                    self.check(result)?;
                }
                totals.push(total);
            }
            Ok(totals)
        })();
        unsafe { sqlite3_finalize(statement) };
        read
    }

    fn count(&self, sql: &CStr) -> Result<i64, String> {
        let mut statement = std::ptr::null_mut();
        self.check(unsafe { sqlite3_prepare_v2(self.handle, sql.as_ptr(), -1, &mut statement, std::ptr::null_mut()) })?;
        let result = unsafe { sqlite3_step(statement) };
        let value = if result == ROW { unsafe { sqlite3_column_int64(statement, 0) } } else { 0 };
        unsafe { sqlite3_finalize(statement) };
        if result != ROW && result != DONE {
            self.check(result)?;
        }
        Ok(value)
    }
}

impl Drop for Database {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe { sqlite3_close_v2(self.handle) };
        }
    }
}

/// Ce que le graphique montre de nouveau après un relancement : vide s'il n'y a pas d'historique
/// ou s'il est illisible. `from` : secondes depuis l'époque Unix.
pub fn recent(path: &Path, adapter_id: &str, from: f64, limit: usize) -> Vec<Sample> {
    // Un fichier absent n'est jamais créé : la connexion en lecture seule échouerait de toute façon.
    if adapter_id.is_empty() || !path.is_file() {
        return Vec::new();
    }
    Database::open_read_only(path).and_then(|database| database.samples((from * 1000.0).floor() as i64, adapter_id, limit)).unwrap_or_default()
}

/// Fusion de la reprise : seules les mesures plus anciennes que la première mesure en mémoire
/// viennent de l'historique. Renvoie le nombre de mesures reprises.
pub fn merge_older(history: &mut std::collections::VecDeque<Sample>, restored: &[Sample]) -> usize {
    let oldest = history.front().map_or(f64::INFINITY, |sample| sample.time);
    let older = restored.iter().filter(|sample| sample.time < oldest);
    let count = older.clone().count();
    for sample in older.rev() {
        history.push_front(*sample);
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::path::PathBuf;

    // Schéma de la version C# (`TrafficDatabase`) : le format 2, puis la table unique du format 1.
    const FORMAT_2: &str = "
        CREATE TABLE sources (id INTEGER PRIMARY KEY, session_id TEXT NOT NULL, adapter_id TEXT NOT NULL,
            adapter_name TEXT NOT NULL, interval_ms INTEGER NOT NULL, UNIQUE(session_id, adapter_id, adapter_name, interval_ms));
        CREATE TABLE samples (id INTEGER PRIMARY KEY, timestamp_utc_ms INTEGER NOT NULL, source_id INTEGER NOT NULL,
            elapsed_seconds REAL NOT NULL, received_bytes INTEGER NOT NULL, sent_bytes INTEGER NOT NULL);
        CREATE INDEX samples_time ON samples(timestamp_utc_ms);
        CREATE VIEW measurements AS SELECT m.id, m.timestamp_utc_ms, s.session_id, s.adapter_id, s.adapter_name, s.interval_ms,
            m.elapsed_seconds, CAST(m.received_bytes AS REAL) AS received_bytes, CAST(m.sent_bytes AS REAL) AS sent_bytes,
            m.received_bytes / m.elapsed_seconds AS down_bytes_per_second, m.sent_bytes / m.elapsed_seconds AS up_bytes_per_second
            FROM samples m JOIN sources s ON s.id = m.source_id;
        PRAGMA user_version=2;";
    const FORMAT_1: &str = "
        CREATE TABLE measurements (id INTEGER PRIMARY KEY, timestamp_utc_ms INTEGER NOT NULL, session_id TEXT NOT NULL,
            adapter_id TEXT NOT NULL, adapter_name TEXT NOT NULL, interval_ms INTEGER NOT NULL, elapsed_seconds REAL NOT NULL,
            received_bytes REAL NOT NULL, sent_bytes REAL NOT NULL, down_bytes_per_second REAL NOT NULL, up_bytes_per_second REAL NOT NULL);";

    /// Dossier jetable, supprimé à la fin du test.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let path = std::env::temp_dir().join(format!("minidebit-rust-test-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Folder(path)
        }

        fn files(&self) -> Vec<String> {
            let mut names: Vec<String> = std::fs::read_dir(&self.0).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
            names.sort();
            names
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Une mesure d'essai : (horodatage en ms, carte, durée, octets reçus, octets envoyés).
    type Row<'a> = (i64, &'a str, f64, i64, i64);

    fn create(path: &Path, format: u8, rows: &[Row]) {
        let database = Database::open(path, OPEN_READWRITE_CREATE).unwrap();
        database.execute("PRAGMA journal_mode=TRUNCATE;").unwrap();
        database.execute(if format == 2 { FORMAT_2 } else { FORMAT_1 }).unwrap();
        for &(time, adapter, seconds, received, sent) in rows {
            let sql = if format == 2 {
                format!(
                    "INSERT OR IGNORE INTO sources(session_id, adapter_id, adapter_name, interval_ms) VALUES ('s', '{adapter}', 'Carte', 1000);
                     INSERT INTO samples(timestamp_utc_ms, source_id, elapsed_seconds, received_bytes, sent_bytes)
                        SELECT {time}, id, {seconds}, {received}, {sent} FROM sources WHERE adapter_id = '{adapter}';"
                )
            } else {
                let rate = |bytes: i64| if seconds > 0.0 { bytes as f64 / seconds } else { 0.0 };
                format!(
                    "INSERT INTO measurements(timestamp_utc_ms, session_id, adapter_id, adapter_name, interval_ms, elapsed_seconds,
                        received_bytes, sent_bytes, down_bytes_per_second, up_bytes_per_second)
                     VALUES ({time}, 's', '{adapter}', 'Carte', 1000, {seconds}, {received}, {sent}, {}, {});",
                    rate(received),
                    rate(sent)
                )
            };
            database.execute(&sql).unwrap();
        }
    }

    const ROWS: [Row; 6] = [
        (1_000_000, "{a}", 1.0, 1_000, 100),
        (1_001_000, "{a}", 1.0, 2_000, 200),
        (1_002_000, "{b}", 1.0, 9_000_000, 9_000_000),
        (1_003_000, "{a}", 2.0, 8_000, 400),
        (1_004_000, "{a}", 0.0, 5_000, 5_000),
        (1_005_000, "{a}", 0.5, 3_000, 50),
    ];

    #[test]
    fn lecture_des_deux_formats() {
        let folder = Folder::new("formats");
        for format in [2, 1] {
            let path = folder.0.join(format!("format{format}.sqlite"));
            create(&path, format, &ROWS);
            let database = Database::open_read_only(&path).unwrap();
            // Carte {a} seulement, mesures sans durée écartées, de la plus ancienne à la plus récente.
            let samples = database.samples(1_001_000, "{a}", 100).unwrap();
            assert_eq!(samples.iter().map(|s| s.time).collect::<Vec<_>>(), [1001.0, 1003.0, 1005.0], "format {format}");
            assert_eq!((samples[1].down, samples[1].up, samples[1].elapsed, samples[1].received, samples[1].sent), (4_000.0, 200.0, 2.0, 8_000.0, 400.0));
            assert_eq!((samples[2].down, samples[2].up), (6_000.0, 100.0));
            // La limite garde les mesures les plus récentes.
            let latest = database.samples(0, "{a}", 2).unwrap();
            assert_eq!(latest.iter().map(|s| s.time).collect::<Vec<_>>(), [1003.0, 1005.0]);
            assert!(database.samples(0, "{inconnue}", 100).unwrap().is_empty());
            assert_eq!(recent(&path, "{a}", 1003.0, 100).len(), 2);
            assert!(recent(&path, "", 0.0, 100).is_empty(), "sans carte mesurée, rien n'est lu");
        }
    }

    #[test]
    fn totaux_par_periode_dans_les_deux_formats() {
        let folder = Folder::new("totaux");
        for format in [2, 1] {
            let path = folder.0.join(format!("format{format}.sqlite"));
            create(&path, format, &ROWS);
            let database = Database::open_read_only(&path).unwrap();
            // Toutes cartes confondues ; la fin de période est exclue ; la mesure sans durée ne fausse pas les pics.
            let totals = database.usage(&[(1_000_000, 1_002_000), (1_002_000, 1_006_000), (2_000_000, 3_000_000)]).unwrap();
            assert_eq!(totals[0], Total { received: 3_000.0, sent: 300.0, peak_down: 2_000.0, peak_up: 200.0, seconds: 2.0, samples: 2 }, "format {format}");
            assert_eq!((totals[1].received, totals[1].sent, totals[1].seconds, totals[1].samples), (9_016_000.0, 9_005_450.0, 3.5, 4));
            assert_eq!((totals[1].peak_down, totals[1].peak_up), (9_000_000.0, 9_000_000.0));
            assert_eq!(totals[2], Total::default());
        }
    }

    #[test]
    fn la_lecture_ne_modifie_rien() {
        let folder = Folder::new("lecture-seule");
        let path = folder.0.join("traffic.sqlite");
        create(&path, 2, &ROWS);
        let before = std::fs::read(&path).unwrap();
        // L'écriture qui a créé la base laisse son journal vide à côté, comme l'enregistreur C#.
        let files = folder.files();
        let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
        {
            let database = Database::open_read_only(&path).unwrap();
            assert_eq!(database.samples(0, "{a}", 100).unwrap().len(), 4);
            assert_eq!(database.usage(&[(0, i64::MAX)]).unwrap()[0].samples, 6);
            // Toute écriture est refusée par la connexion elle-même.
            for sql in [
                "INSERT INTO samples(timestamp_utc_ms, source_id, elapsed_seconds, received_bytes, sent_bytes) VALUES (1, 1, 1, 1, 1)",
                "DELETE FROM samples",
                "CREATE TABLE autre (x)",
                "PRAGMA user_version=3",
                "VACUUM",
            ] {
                assert!(database.execute(sql).is_err(), "écriture acceptée : {sql}");
            }
            // Même sans `query_only`, la connexion reste en lecture seule.
            database.execute("PRAGMA query_only=OFF").unwrap();
            assert!(database.execute("DELETE FROM samples").is_err());
        }
        assert_eq!(std::fs::read(&path).unwrap(), before, "contenu du fichier modifié");
        assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), modified, "date du fichier modifiée");
        assert_eq!(folder.files(), files, "fichier créé à côté de la base");
    }

    #[test]
    fn base_absente_ou_illisible() {
        let folder = Folder::new("absente");
        let missing = folder.0.join("absente.sqlite");
        assert!(recent(&missing, "{a}", 0.0, 100).is_empty());
        assert!(Database::open_read_only(&missing).is_err());
        assert!(folder.files().is_empty(), "une base absente ne doit pas être créée");

        let garbage = folder.0.join("illisible.sqlite");
        std::fs::write(&garbage, "ceci n'est pas une base SQLite, mais un simple texte assez long pour un en-tête.").unwrap();
        assert!(recent(&garbage, "{a}", 0.0, 100).is_empty());
        let empty = folder.0.join("vide.sqlite");
        std::fs::write(&empty, "").unwrap();
        assert!(recent(&empty, "{a}", 0.0, 100).is_empty(), "base sans table");
        assert!(recent(&folder.0, "{a}", 0.0, 100).is_empty(), "un dossier n'est pas une base");
        assert_eq!(folder.files(), ["illisible.sqlite", "vide.sqlite"]);
        assert_eq!(std::fs::metadata(&empty).unwrap().len(), 0);
    }

    #[test]
    fn lecture_pendant_une_ecriture_en_cours() {
        let folder = Folder::new("concurrence");
        let path = folder.0.join("traffic.sqlite");
        create(&path, 2, &ROWS);
        // L'enregistreur C# écrit dans une transaction : une lecture simultanée voit l'état validé.
        let writer = Database::open(&path, OPEN_READWRITE_CREATE).unwrap();
        writer.execute("BEGIN IMMEDIATE; INSERT INTO samples(timestamp_utc_ms, source_id, elapsed_seconds, received_bytes, sent_bytes) VALUES (1006000, 1, 1, 1, 1);").unwrap();
        assert_eq!(recent(&path, "{a}", 0.0, 100).len(), 4);
        writer.execute("COMMIT;").unwrap();
        assert_eq!(recent(&path, "{a}", 0.0, 100).len(), 5);
    }

    #[test]
    fn fusion_des_seules_mesures_plus_anciennes() {
        let sample = |time: f64| Sample { time, elapsed: 1.0, ..Sample::default() };
        let restored = [sample(10.0), sample(11.0), sample(12.0), sample(20.0), sample(21.0)];
        let mut history: VecDeque<Sample> = [sample(20.0), sample(21.5)].into();
        assert_eq!(merge_older(&mut history, &restored), 3);
        assert_eq!(history.iter().map(|s| s.time).collect::<Vec<_>>(), [10.0, 11.0, 12.0, 20.0, 21.5]);
        // Entre la dernière mesure reprise et la première mesurée, la courbe est coupée.
        assert!(history[3].follows_gap(&history[2]) && !history[2].follows_gap(&history[1]));
        // Sans mesure en mémoire, tout est repris ; sans historique, rien ne change.
        let mut empty = VecDeque::new();
        assert_eq!(merge_older(&mut empty, &restored), 5);
        assert_eq!(merge_older(&mut history, &[]), 0);
        assert_eq!(history.len(), 5);
    }
}
