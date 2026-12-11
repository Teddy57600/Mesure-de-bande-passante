//! Historique SQLite (`traffic.sqlite`), au même format que la version C# (`SqliteHistory.cs`).
//! Lecture : connexion en lecture seule, pour la reprise du graphique et la fenêtre Consommation.
//! Écriture : un fil dédié reçoit les mesures par une file bornée et les écrit par lots ; le
//! minuteur du widget n'attend jamais la base.
//!
//! SQLite est celui de Windows (`winsqlite3.dll`), comme pour la version C# : rien n'est embarqué.

use crate::monitor::Sample;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[link(name = "winsqlite3", kind = "raw-dylib")]
unsafe extern "C" {
    fn sqlite3_open_v2(path: *const c_char, db: *mut *mut c_void, flags: c_int, vfs: *const c_char) -> c_int;
    fn sqlite3_close_v2(db: *mut c_void) -> c_int;
    fn sqlite3_busy_timeout(db: *mut c_void, milliseconds: c_int) -> c_int;
    fn sqlite3_exec(db: *mut c_void, sql: *const c_char, callback: *const c_void, context: *mut c_void, error: *mut *mut c_char) -> c_int;
    fn sqlite3_prepare_v2(db: *mut c_void, sql: *const c_char, length: c_int, statement: *mut *mut c_void, tail: *mut *const c_char) -> c_int;
    fn sqlite3_bind_int64(statement: *mut c_void, index: c_int, value: i64) -> c_int;
    fn sqlite3_bind_double(statement: *mut c_void, index: c_int, value: f64) -> c_int;
    fn sqlite3_bind_text(statement: *mut c_void, index: c_int, value: *const c_char, length: c_int, destructor: isize) -> c_int;
    fn sqlite3_step(statement: *mut c_void) -> c_int;
    fn sqlite3_finalize(statement: *mut c_void) -> c_int;
    fn sqlite3_reset(statement: *mut c_void) -> c_int;
    fn sqlite3_errmsg(db: *mut c_void) -> *const c_char;
    fn sqlite3_column_double(statement: *mut c_void, index: c_int) -> f64;
    fn sqlite3_column_int64(statement: *mut c_void, index: c_int) -> i64;
}

const OPEN_READONLY: c_int = 0x1;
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

impl Total {
    /// Ajoute une autre période : les volumes s'additionnent, le pic est le plus haut des deux.
    pub fn add(&mut self, other: &Total) {
        self.received += other.received;
        self.sent += other.sent;
        self.peak_down = self.peak_down.max(other.peak_down);
        self.peak_up = self.peak_up.max(other.peak_up);
        self.seconds += other.seconds;
        self.samples += other.samples;
    }
}

const HOUR_MS: i64 = 3_600_000;

/// Requête de totaux sur une période `[début, fin[` : six colonnes, dans l'ordre de `Total`.
struct Statement<'a> {
    database: &'a Database,
    handle: *mut c_void,
}

impl Statement<'_> {
    fn total(&self, from: i64, to: i64) -> Result<Total, String> {
        let (database, statement) = (self.database, self.handle);
        unsafe {
            database.check(sqlite3_bind_int64(statement, 1, from))?;
            database.check(sqlite3_bind_int64(statement, 2, to))?;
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
                database.check(result)?;
            }
            Ok(total)
        }
    }
}

impl Drop for Statement<'_> {
    fn drop(&mut self) {
        unsafe { sqlite3_finalize(self.handle) };
    }
}

impl Database {
    fn prepare(&self, sql: &str) -> Result<Statement<'_>, String> {
        let sql = CString::new(sql).map_err(|_| "requête illisible")?;
        let mut handle = std::ptr::null_mut();
        self.check(unsafe { sqlite3_prepare_v2(self.handle, sql.as_ptr(), -1, &mut handle, std::ptr::null_mut()) })?;
        Ok(Statement { database: self, handle })
    }

    /// Totaux de chaque période `[début, fin[` (millisecondes UTC), toutes cartes confondues.
    /// Des requêtes indexées courtes : l'enregistreur n'est jamais bloqué longtemps.
    ///
    /// Avec la table `hourly` (à partir de la version 2.2.0), les heures UTC entières passées
    /// viennent des totaux par heure, qui vivent plus longtemps que les mesures ; l'heure en cours
    /// et les morceaux d'heure au bord d'une période (fuseau décalé de 30 ou 45 minutes) viennent
    /// des mesures. Sans cette table, tout vient des mesures, comme avant.
    pub fn usage(&self, ranges: &[(i64, i64)], now_ms: i64) -> Result<Vec<Total>, String> {
        let exists = |name: &CStr| self.count(name).map(|count| count > 0);
        // Une base pas encore convertie garde la table unique du format 1.
        let table = if exists(c"SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='samples'")? { "samples" } else { "measurements" };
        let raw = self.prepare(&format!(
            "SELECT COALESCE(SUM(received_bytes),0), COALESCE(SUM(sent_bytes),0), COALESCE(MAX(received_bytes/elapsed_seconds),0), \
             COALESCE(MAX(sent_bytes/elapsed_seconds),0), COALESCE(SUM(elapsed_seconds),0), COUNT(*) FROM {table} \
             WHERE timestamp_utc_ms >= ? AND timestamp_utc_ms < ?"
        ))?;
        let hourly = if table == "samples" && exists(c"SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='hourly'")? {
            // Les totaux par heure servent jusqu'à leur dernière heure, et jamais pour l'heure en
            // cours : ce qu'une version antérieure aurait écrit depuis sans les tenir à jour est
            // lu dans les mesures.
            let after_last = self.count(c"SELECT COALESCE(MAX(hour_utc_ms) + 3600000, 0) FROM hourly")?;
            let statement = self.prepare(
                "SELECT COALESCE(SUM(received_bytes),0), COALESCE(SUM(sent_bytes),0), COALESCE(MAX(peak_down_bytes_per_second),0), \
                 COALESCE(MAX(peak_up_bytes_per_second),0), COALESCE(SUM(elapsed_seconds),0), COALESCE(SUM(samples),0) FROM hourly \
                 WHERE hour_utc_ms >= ? AND hour_utc_ms < ?",
            )?;
            Some((statement, after_last.min(now_ms - now_ms.rem_euclid(HOUR_MS))))
        } else {
            None
        };
        let mut totals = Vec::with_capacity(ranges.len());
        for &(from, to) in ranges {
            let total = match &hourly {
                Some((statement, raw_from)) => {
                    // Heures entières de la période : de `first` à `last`.
                    let (first, last) = (from + (-from).rem_euclid(HOUR_MS), (to - to.rem_euclid(HOUR_MS)).min(*raw_from));
                    if first < last {
                        let mut total = statement.total(first, last)?;
                        if from < first {
                            total.add(&raw.total(from, first)?);
                        }
                        if last < to {
                            total.add(&raw.total(last, to)?);
                        }
                        total
                    } else {
                        raw.total(from, to)?
                    }
                }
                None => raw.total(from, to)?,
            };
            totals.push(total);
        }
        Ok(totals)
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

/// Valeur liée à un paramètre d'une requête.
enum Bind<'a> {
    Integer(i64),
    Real(f64),
    Text(&'a str),
}

impl Database {
    /// Exécute une requête à paramètres ; renvoie l'entier de la première ligne, s'il y en a une.
    fn run(&self, sql: &CStr, binds: &[Bind]) -> Result<Option<i64>, String> {
        let mut statement = std::ptr::null_mut();
        self.check(unsafe { sqlite3_prepare_v2(self.handle, sql.as_ptr(), -1, &mut statement, std::ptr::null_mut()) })?;
        let result = (|| unsafe {
            for (index, bind) in binds.iter().enumerate() {
                let index = index as c_int + 1;
                self.check(match bind {
                    Bind::Integer(value) => sqlite3_bind_int64(statement, index, *value),
                    Bind::Real(value) => sqlite3_bind_double(statement, index, *value),
                    Bind::Text(value) => {
                        let text = CString::new(*value).map_err(|_| "texte illisible")?;
                        sqlite3_bind_text(statement, index, text.as_ptr(), -1, TRANSIENT)
                    }
                })?;
            }
            match sqlite3_step(statement) {
                ROW => Ok(Some(sqlite3_column_int64(statement, 0))),
                DONE => Ok(None),
                error => self.check(error).map(|_| None),
            }
        })();
        unsafe { sqlite3_finalize(statement) };
        result
    }
}

// Format 2 : les textes de session et de carte sont rangés une fois dans « sources » au lieu de
// chaque ligne, les octets sont entiers et les débits calculés. La vue « measurements » garde les
// noms de colonnes du format 1 pour les requêtes existantes.
const TABLES: &str = "
    CREATE TABLE IF NOT EXISTS sources (id INTEGER PRIMARY KEY, session_id TEXT NOT NULL, adapter_id TEXT NOT NULL,
        adapter_name TEXT NOT NULL, interval_ms INTEGER NOT NULL, UNIQUE(session_id, adapter_id, adapter_name, interval_ms));
    CREATE TABLE IF NOT EXISTS samples (id INTEGER PRIMARY KEY, timestamp_utc_ms INTEGER NOT NULL, source_id INTEGER NOT NULL,
        elapsed_seconds REAL NOT NULL, received_bytes INTEGER NOT NULL, sent_bytes INTEGER NOT NULL);
    CREATE TABLE IF NOT EXISTS hourly (hour_utc_ms INTEGER NOT NULL, adapter_id TEXT NOT NULL, received_bytes INTEGER NOT NULL,
        sent_bytes INTEGER NOT NULL, peak_down_bytes_per_second REAL NOT NULL, peak_up_bytes_per_second REAL NOT NULL,
        elapsed_seconds REAL NOT NULL, samples INTEGER NOT NULL, PRIMARY KEY (hour_utc_ms, adapter_id)) WITHOUT ROWID;";
// Totaux par heure UTC et par carte (version 2.2.0), gardés plus longtemps que les mesures pour la
// fenêtre Consommation. Ajout pur : `samples`, `sources` et la vue `measurements` ne changent pas,
// une version antérieure lit et écrit la base sans voir cette table. La carte y est en texte, car
// la purge retire de `sources` les cartes qui n'ont plus de mesure.
//
// Pas de double comptage : un total n'est jamais augmenté d'un lot. Chaque heure touchée est
// recalculée en entier à partir de ses mesures, et la ligne garde, colonne par colonne, la plus
// grande des deux valeurs. Recalculer deux fois la même heure donne donc le même résultat ; une
// heure dont la purge a déjà retiré une partie des mesures garde son total complet ; et les
// mesures qu'une version antérieure a écrites sans tenir les totaux sont rattrapées à l'ouverture.
const AGGREGATE: &CStr = c"INSERT INTO hourly(hour_utc_ms, adapter_id, received_bytes, sent_bytes, peak_down_bytes_per_second,
        peak_up_bytes_per_second, elapsed_seconds, samples)
    SELECT m.timestamp_utc_ms - m.timestamp_utc_ms % 3600000, s.adapter_id, SUM(m.received_bytes), SUM(m.sent_bytes),
        COALESCE(MAX(m.received_bytes / m.elapsed_seconds), 0), COALESCE(MAX(m.sent_bytes / m.elapsed_seconds), 0),
        SUM(m.elapsed_seconds), COUNT(*)
    FROM samples m JOIN sources s ON s.id = m.source_id WHERE m.timestamp_utc_ms >= ? GROUP BY 1, 2
    ON CONFLICT(hour_utc_ms, adapter_id) DO UPDATE SET
        received_bytes = max(received_bytes, excluded.received_bytes), sent_bytes = max(sent_bytes, excluded.sent_bytes),
        peak_down_bytes_per_second = max(peak_down_bytes_per_second, excluded.peak_down_bytes_per_second),
        peak_up_bytes_per_second = max(peak_up_bytes_per_second, excluded.peak_up_bytes_per_second),
        elapsed_seconds = max(elapsed_seconds, excluded.elapsed_seconds), samples = max(samples, excluded.samples)";
const MIGRATE_VERSION_1: &str = "
    INSERT INTO sources(session_id, adapter_id, adapter_name, interval_ms)
        SELECT DISTINCT session_id, adapter_id, adapter_name, interval_ms FROM measurements;
    INSERT INTO samples(id, timestamp_utc_ms, source_id, elapsed_seconds, received_bytes, sent_bytes)
        SELECT m.id, m.timestamp_utc_ms, s.id, m.elapsed_seconds, CAST(round(m.received_bytes) AS INTEGER), CAST(round(m.sent_bytes) AS INTEGER)
        FROM measurements m JOIN sources s ON s.session_id = m.session_id AND s.adapter_id = m.adapter_id
            AND s.adapter_name = m.adapter_name AND s.interval_ms = m.interval_ms ORDER BY m.id;
    DROP TABLE measurements;";
const INDEX_AND_VIEW: &str = "
    CREATE INDEX IF NOT EXISTS samples_time ON samples(timestamp_utc_ms);
    CREATE VIEW IF NOT EXISTS measurements AS SELECT m.id, m.timestamp_utc_ms, s.session_id, s.adapter_id, s.adapter_name, s.interval_ms,
        m.elapsed_seconds, CAST(m.received_bytes AS REAL) AS received_bytes, CAST(m.sent_bytes AS REAL) AS sent_bytes,
        m.received_bytes / m.elapsed_seconds AS down_bytes_per_second, m.sent_bytes / m.elapsed_seconds AS up_bytes_per_second
        FROM samples m JOIN sources s ON s.id = m.source_id;
    PRAGMA user_version=2;";

/// Une mesure à enregistrer, avec la carte et le délai de mesure du moment.
pub struct HistoryRow {
    pub sample: Sample,
    pub adapter_id: String,
    pub adapter_name: String,
    pub interval_ms: i32,
}

/// Connexion d'écriture : crée la base, convertit une base au format 1, insère et purge.
pub struct Writer {
    database: Database,
    session: String,
    /// Identifiants déjà lus dans « sources » : (carte, nom, délai) → id.
    sources: HashMap<(String, String, i32), i64>,
}

impl Writer {
    pub fn open(path: &Path, session: &str) -> Result<Writer, String> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
        }
        let database = Database::open(path, OPEN_READWRITE_CREATE)?;
        database.execute("PRAGMA journal_mode=TRUNCATE; PRAGMA synchronous=FULL; PRAGMA cache_size=-256; PRAGMA mmap_size=0; PRAGMA journal_size_limit=0; PRAGMA temp_store=FILE;")?;
        // Le vidage incrémental laisse le fichier rétrécir après une purge ; il se choisit avant la première table.
        if database.count(c"SELECT COUNT(*) FROM sqlite_master")? == 0 {
            database.execute("PRAGMA auto_vacuum=INCREMENTAL;")?;
        }
        let version1 = database.count(c"SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='measurements'")? > 0;
        let mut writer = Writer { database, session: session.to_string(), sources: HashMap::new() };
        let schema = format!("{TABLES}{}{INDEX_AND_VIEW}", if version1 { MIGRATE_VERSION_1 } else { "" });
        writer.transaction(|writer| writer.database.execute(&schema))?;
        // Réécriture unique après la conversion : rend la place de l'ancienne table et active le vidage incrémental.
        if version1 {
            writer.database.execute("PRAGMA auto_vacuum=INCREMENTAL; VACUUM;")?;
        }
        // Totaux par heure : au premier lancement, reconstruits à partir de toutes les mesures
        // présentes ; ensuite, rattrapage depuis leur dernière heure (mesures écrites entre-temps
        // par une version antérieure). Voir `AGGREGATE` : relancé, ce calcul ne change rien.
        let from = writer.database.count(c"SELECT COALESCE(MAX(hour_utc_ms), 0) FROM hourly")?;
        writer.transaction(|writer| writer.aggregate(from))?;
        Ok(writer)
    }

    /// Recalcule les totaux des heures qui ont des mesures depuis `from_ms` (début d'une heure UTC).
    fn aggregate(&mut self, from_ms: i64) -> Result<(), String> {
        self.database.run(AGGREGATE, &[Bind::Integer(from_ms)]).map(|_| ())
    }

    fn transaction(&mut self, work: impl FnOnce(&mut Writer) -> Result<(), String>) -> Result<(), String> {
        self.database.execute("BEGIN IMMEDIATE;")?;
        let result = work(self).and_then(|_| self.database.execute("COMMIT;"));
        if result.is_err() {
            // Des identifiants de source lus dans une transaction annulée peuvent ne plus exister.
            self.sources.clear();
            let _ = self.database.execute("ROLLBACK;");
        }
        result
    }

    pub fn insert(&mut self, rows: &[HistoryRow]) -> Result<(), String> {
        self.transaction(|writer| {
            for row in rows {
                let source = writer.source_id(row)?;
                writer.database.run(
                    c"INSERT INTO samples(timestamp_utc_ms,source_id,elapsed_seconds,received_bytes,sent_bytes) VALUES (?,?,?,?,?)",
                    &[
                        Bind::Integer((row.sample.time * 1000.0).floor() as i64),
                        Bind::Integer(source),
                        Bind::Real(row.sample.elapsed),
                        Bind::Integer(row.sample.received.round() as i64),
                        Bind::Integer(row.sample.sent.round() as i64),
                    ],
                )?;
            }
            // Dans la même transaction : les totaux des heures que ce lot touche.
            match rows.iter().map(|row| (row.sample.time * 1000.0).floor() as i64).min() {
                Some(first) => writer.aggregate(first - first.rem_euclid(HOUR_MS)),
                None => Ok(()),
            }
        })
    }

    fn source_id(&mut self, row: &HistoryRow) -> Result<i64, String> {
        let key = (row.adapter_id.clone(), row.adapter_name.clone(), row.interval_ms);
        if let Some(id) = self.sources.get(&key) {
            return Ok(*id);
        }
        let binds = [Bind::Text(&self.session), Bind::Text(&row.adapter_id), Bind::Text(&row.adapter_name), Bind::Integer(row.interval_ms as i64)];
        self.database.run(c"INSERT OR IGNORE INTO sources(session_id,adapter_id,adapter_name,interval_ms) VALUES (?,?,?,?)", &binds)?;
        let id = self
            .database
            .run(c"SELECT id FROM sources WHERE session_id=? AND adapter_id=? AND adapter_name=? AND interval_ms=?", &binds)?
            .ok_or("SQLite : source de mesure invalide.")?;
        self.sources.insert(key, id);
        Ok(id)
    }

    /// Retire les mesures antérieures à `cutoff_ms`, oublie les sources restées sans mesure,
    /// retire les totaux par heure antérieurs à `hourly_cutoff_ms` (leur durée est à part),
    /// puis rend au système de fichiers les pages libérées.
    pub fn prune(&mut self, cutoff_ms: i64, hourly_cutoff_ms: i64) -> Result<(), String> {
        self.database.run(c"DELETE FROM samples WHERE timestamp_utc_ms < ?", &[Bind::Integer(cutoff_ms)])?;
        self.database.run(c"DELETE FROM hourly WHERE hour_utc_ms < ?", &[Bind::Integer(hourly_cutoff_ms)])?;
        self.sources.clear();
        self.database.execute("DELETE FROM sources WHERE id NOT IN (SELECT source_id FROM samples); PRAGMA incremental_vacuum;")
    }
}

#[derive(Default)]
struct Shared {
    stored: AtomicU64,
    dropped: AtomicU64,
    retention_days: AtomicI32,
    hourly_retention_days: AtomicI32,
    failed: AtomicBool,
    error: Mutex<Option<String>>,
}

/// Enregistreur : le fil d'interface ne fait que déposer les mesures dans une file bornée ;
/// tous les appels à la base appartiennent à un seul fil.
pub struct Recorder {
    path: PathBuf,
    flush: Duration,
    /// Délai avant le premier nouvel essai après une écriture en échec ; il double ensuite.
    retry: Duration,
    enabled: bool,
    sender: Option<SyncSender<HistoryRow>>,
    /// Signalé quand le fil d'écriture a terminé.
    done: Option<Receiver<()>>,
    shared: Arc<Shared>,
}

/// Nombre entier avec les milliers séparés par une espace fine insécable, comme « N0 » en français.
fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            text.push('\u{202F}');
        }
        text.push(digit);
    }
    text
}

fn unix_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

impl Recorder {
    /// `flush` : délai entre deux écritures groupées (30 secondes en usage normal).
    pub fn new(path: PathBuf, flush: Duration) -> Recorder {
        Recorder { path, flush, retry: Duration::from_secs(5), enabled: false, sender: None, done: None, shared: Arc::new(Shared::default()) }
    }

    /// Réglages de l'onglet Historique ; le fil d'écriture ne démarre qu'à la première activation.
    pub fn configure(&mut self, enabled: bool, retention_days: i32, hourly_retention_days: i32) {
        self.enabled = enabled;
        self.shared.retention_days.store(retention_days, Ordering::Relaxed);
        self.shared.hourly_retention_days.store(hourly_retention_days, Ordering::Relaxed);
        if enabled && self.sender.is_none() && self.done.is_none() {
            let (sender, receiver) = sync_channel(256);
            let (done_sender, done) = sync_channel(1);
            let (path, flush, retry, shared) = (self.path.clone(), self.flush, self.retry, self.shared.clone());
            std::thread::spawn(move || {
                write_loop(&path, flush, retry, receiver, &shared);
                let _ = done_sender.send(());
            });
            (self.sender, self.done) = (Some(sender), Some(done));
        }
    }

    pub fn record(&self, sample: &Sample, adapter_id: &str, adapter_name: &str, interval_ms: i32) {
        let Some(sender) = self.sender.as_ref().filter(|_| self.enabled && sample.elapsed > 0.0) else { return };
        if self.shared.failed.load(Ordering::Relaxed) {
            self.shared.dropped.fetch_add(1, Ordering::Relaxed);
            return;
        }
        let row = HistoryRow { sample: *sample, adapter_id: adapter_id.to_string(), adapter_name: adapter_name.to_string(), interval_ms };
        // File pleine ou fil arrêté : la mesure est perdue, jamais attendue.
        if let Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) = sender.try_send(row) {
            self.shared.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub fn stored(&self) -> u64 {
        self.shared.stored.load(Ordering::Relaxed)
    }

    pub fn dropped(&self) -> u64 {
        self.shared.dropped.load(Ordering::Relaxed)
    }

    pub fn error(&self) -> Option<String> {
        self.shared.error.lock().ok().and_then(|error| error.clone())
    }

    pub fn status(&self) -> String {
        match self.error() {
            Some(error) if self.shared.failed.load(Ordering::Relaxed) => format!("Enregistrement arrêté : {error}"),
            Some(error) => format!("Enregistrement en échec, nouveaux essais en cours : {error}"),
            None if !self.enabled => "Historique désactivé".to_string(),
            None => format!("{} mesures enregistrées • {} perdues", grouped(self.stored()), grouped(self.dropped())),
        }
    }

    /// Fermeture : le dernier lot partiel est écrit ; l'attente est bornée à deux secondes.
    pub fn close(&mut self) {
        self.sender = None;
        if let Some(done) = self.done.take() {
            let _ = done.recv_timeout(Duration::from_secs(2));
        }
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.close();
    }
}

/// Mesures gardées en attente pendant qu'une écriture échoue (environ 34 minutes à une mesure par
/// seconde) ; au-delà, les plus anciennes sont comptées perdues.
const MAX_PENDING: usize = 2048;
/// Après un échec, les essais s'espacent jusqu'à soixante fois le premier délai.
const MAX_RETRY_FACTOR: u32 = 60;

/// Ce que le fil d'écriture garde d'un lot à l'autre.
struct WriteState {
    /// Connexion ouverte au premier lot, et rouverte après une erreur.
    writer: Option<Writer>,
    last_prune_day: i64,
    /// Durées de conservation de la dernière purge : mesures, totaux par heure.
    previous_retention: (i32, i32),
}

/// Écrit un lot : ouverture de la base si besoin, purge éventuelle, insertion dans une transaction.
fn write_batch(path: &Path, session: &str, state: &mut WriteState, batch: &[HistoryRow], shared: &Shared) -> Result<(), String> {
    if state.writer.is_none() {
        state.writer = Some(Writer::open(path, session)?);
    }
    let Some(writer) = state.writer.as_mut() else { return Err("SQLite : base non ouverte.".into()) };
    // Purge une fois par jour, et dès qu'une durée de conservation change.
    let days = (shared.retention_days.load(Ordering::Relaxed), shared.hourly_retention_days.load(Ordering::Relaxed));
    let (now, today) = (unix_ms(), unix_ms().div_euclid(86_400_000));
    if state.last_prune_day != today || days != state.previous_retention {
        writer.prune(now - days.0 as i64 * 86_400_000, now - days.1 as i64 * 86_400_000)?;
        (state.last_prune_day, state.previous_retention) = (today, days);
    }
    writer.insert(batch)
}

fn write_loop(path: &Path, flush: Duration, retry: Duration, receiver: Receiver<HistoryRow>, shared: &Shared) {
    let session = match windows::core::GUID::new() {
        Ok(guid) => format!("{:032x}", guid.to_u128()),
        Err(error) => {
            // Sans identifiant de session, rien ne peut être écrit : arrêt jusqu'au prochain lancement.
            crate::log::write(&format!("Historique : enregistrement impossible ({})", error.message()));
            if let Ok(mut slot) = shared.error.lock() {
                *slot = Some(error.message());
            }
            shared.failed.store(true, Ordering::Relaxed);
            return;
        }
    };
    let mut batch: Vec<HistoryRow> = Vec::with_capacity(128);
    let mut state = WriteState { writer: None, last_prune_day: i64::MIN, previous_retention: (0, 0) };
    let mut last_flush = Instant::now();
    // Après un échec : instant du prochain essai, et délai avant le suivant.
    let (mut retry_at, mut delay): (Option<Instant>, Duration) = (None, retry);
    loop {
        // Sans lot en attente, le fil dort jusqu'à la prochaine mesure.
        let received = if batch.is_empty() {
            receiver.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            let wait = retry_at.map_or_else(|| flush.saturating_sub(last_flush.elapsed()), |at| at.saturating_duration_since(Instant::now()));
            receiver.recv_timeout(wait.max(Duration::from_millis(1)))
        };
        let closing = matches!(received, Err(RecvTimeoutError::Disconnected));
        if let Ok(row) = received {
            if batch.is_empty() {
                last_flush = Instant::now();
            }
            if batch.len() >= MAX_PENDING {
                batch.remove(0);
                shared.dropped.fetch_add(1, Ordering::Relaxed);
            }
            batch.push(row);
        }
        let due = retry_at.map_or_else(|| batch.len() >= 128 || last_flush.elapsed() >= flush, |at| Instant::now() >= at);
        if !batch.is_empty() && (closing || due) {
            match write_batch(path, &session, &mut state, &batch, shared) {
                Ok(()) => {
                    shared.stored.fetch_add(batch.len() as u64, Ordering::Relaxed);
                    if retry_at.take().is_some() {
                        crate::log::write(&format!("Historique : enregistrement repris, {} mesures en attente écrites", batch.len()));
                        if let Ok(mut slot) = shared.error.lock() {
                            *slot = None;
                        }
                        delay = retry;
                    }
                    batch.clear();
                    last_flush = Instant::now();
                }
                Err(error) => {
                    // Le lot est gardé ; la connexion sera rouverte au prochain essai. Seul le
                    // premier échec d'une série est noté dans le journal.
                    state.writer = None;
                    if retry_at.is_none() {
                        crate::log::write(&format!("Historique : échec d'écriture, nouveaux essais à venir — {error}"));
                    }
                    if let Ok(mut slot) = shared.error.lock() {
                        *slot = Some(error);
                    }
                    retry_at = Some(Instant::now() + delay);
                    delay = (delay * 2).min(retry * MAX_RETRY_FACTOR);
                }
            }
        }
        if closing {
            if !batch.is_empty() {
                crate::log::write(&format!("Historique : {} mesures non écrites à la fermeture", batch.len()));
                shared.dropped.fetch_add(batch.len() as u64, Ordering::Relaxed);
            }
            return;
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
        database.execute("BEGIN;").unwrap();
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
        database.execute("COMMIT;").unwrap();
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
            let totals = database.usage(&[(1_000_000, 1_002_000), (1_002_000, 1_006_000), (2_000_000, 3_000_000)], 0).unwrap();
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
            assert_eq!(database.usage(&[(0, i64::MAX)], 0).unwrap()[0].samples, 6);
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

    fn row(time: f64, adapter: &str, received: f64, sent: f64) -> HistoryRow {
        let sample = Sample { time, down: received, up: sent, elapsed: 1.0, received, sent };
        HistoryRow { sample, adapter_id: adapter.into(), adapter_name: format!("Carte {adapter}"), interval_ms: 1000 }
    }

    fn count(path: &Path, sql: &CStr) -> i64 {
        Database::open_read_only(path).unwrap().count(sql).unwrap()
    }

    #[test]
    fn ecriture_relue_par_la_lecture_seule() {
        let folder = Folder::new("ecriture");
        let path = folder.0.join("sous-dossier").join("traffic.sqlite");
        let mut writer = Writer::open(&path, "session-1").unwrap();
        writer.insert(&[row(1000.0, "{a}", 1_000.4, 100.6), row(1001.0, "{a}", 2_000.0, 200.0), row(1001.5, "{b}", 50.0, 5.0)]).unwrap();
        // Une seconde ouverture ne recrée rien et garde les mesures.
        drop(writer);
        let mut writer = Writer::open(&path, "session-2").unwrap();
        writer.insert(&[row(1002.0, "{a}", 3_000.0, 300.0)]).unwrap();
        drop(writer);
        assert_eq!(count(&path, c"PRAGMA user_version"), 2);
        assert_eq!(count(&path, c"PRAGMA auto_vacuum"), 2, "vidage incrémental");
        assert_eq!((count(&path, c"SELECT COUNT(*) FROM samples"), count(&path, c"SELECT COUNT(*) FROM sources")), (4, 3));
        let samples = recent(&path, "{a}", 0.0, 100);
        assert_eq!(samples.iter().map(|s| s.time).collect::<Vec<_>>(), [1000.0, 1001.0, 1002.0]);
        // Les octets sont enregistrés en entiers arrondis.
        assert_eq!((samples[0].received, samples[0].sent, samples[0].elapsed), (1_000.0, 101.0, 1.0));
        let total = Database::open_read_only(&path).unwrap().usage(&[(0, i64::MAX)], 0).unwrap()[0];
        assert_eq!((total.received, total.samples), (6_050.0, 4));
    }

    #[test]
    fn purge_et_sources_orphelines() {
        let folder = Folder::new("purge");
        let path = folder.0.join("traffic.sqlite");
        let mut writer = Writer::open(&path, "s").unwrap();
        writer.insert(&[row(100.0, "{ancienne}", 1.0, 1.0), row(200.0, "{a}", 1.0, 1.0), row(300.0, "{a}", 1.0, 1.0)]).unwrap();
        writer.prune(200_000, 0).unwrap();
        // La mesure datée exactement de la limite est gardée ; la carte sans mesure disparaît.
        writer.insert(&[row(400.0, "{ancienne}", 1.0, 1.0)]).unwrap();
        drop(writer);
        assert_eq!(count(&path, c"SELECT COUNT(*) FROM samples WHERE timestamp_utc_ms < 200000"), 0);
        assert_eq!((count(&path, c"SELECT COUNT(*) FROM samples"), count(&path, c"SELECT COUNT(*) FROM sources")), (3, 2));
        assert_eq!(recent(&path, "{ancienne}", 0.0, 10).len(), 1, "une source purgée puis revue est recréée");
    }

    #[test]
    fn conversion_du_format_1() {
        let folder = Folder::new("conversion");
        let path = folder.0.join("traffic.sqlite");
        create(&path, 1, &ROWS);
        let before = (recent(&path, "{a}", 0.0, 100), recent(&path, "{b}", 0.0, 100), Database::open_read_only(&path).unwrap().usage(&[(0, i64::MAX)], 0).unwrap());
        drop(Writer::open(&path, "s").unwrap());
        assert_eq!(count(&path, c"PRAGMA user_version"), 2);
        assert_eq!(count(&path, c"SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='measurements'"), 0);
        assert_eq!(count(&path, c"SELECT COUNT(*) FROM sqlite_master WHERE type='view' AND name='measurements'"), 1);
        assert_eq!((count(&path, c"SELECT COUNT(*) FROM samples"), count(&path, c"SELECT COUNT(*) FROM sources")), (6, 2));
        let after = (recent(&path, "{a}", 0.0, 100), recent(&path, "{b}", 0.0, 100), Database::open_read_only(&path).unwrap().usage(&[(0, i64::MAX)], 0).unwrap());
        assert_eq!(before, after, "aucune mesure perdue ni modifiée");
        // Une base déjà convertie n'est pas reconvertie.
        let mut writer = Writer::open(&path, "s2").unwrap();
        writer.insert(&[row(2000.0, "{a}", 1.0, 1.0)]).unwrap();
        drop(writer);
        assert_eq!(count(&path, c"SELECT COUNT(*) FROM samples"), 7);
    }

    #[test]
    fn enregistreur_par_lots() {
        let folder = Folder::new("enregistreur");
        let path = folder.0.join("traffic.sqlite");
        let mut recorder = Recorder::new(path.clone(), Duration::from_millis(60));
        let sample = |time: f64, elapsed: f64| Sample { time, down: 10.0, up: 1.0, elapsed, received: 10.0, sent: 1.0 };
        let now = unix_ms() as f64 / 1000.0;
        // Désactivé : rien n'est enregistré, aucun fichier n'est créé.
        recorder.configure(false, 7, 400);
        recorder.record(&sample(now, 1.0), "{a}", "Carte", 1000);
        assert_eq!(recorder.status(), "Historique désactivé");
        assert!(!path.exists());
        recorder.configure(true, 7, 400);
        recorder.record(&sample(now, 0.0), "{a}", "Carte", 1000);
        for i in 0..3 {
            recorder.record(&sample(now + i as f64, 1.0), "{a}", "Carte", 1000);
        }
        // Une mesure plus ancienne que la durée de conservation est écrite puis purgée au lot suivant du lendemain ; ici elle reste.
        for _ in 0..100 {
            if recorder.stored() == 3 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!((recorder.stored(), recorder.dropped()), (3, 0), "le lot est écrit après le délai, sans la mesure sans durée");
        assert_eq!(recorder.status(), "3 mesures enregistrées • 0 perdues");
        // À la fermeture, le lot partiel est écrit sans attendre le délai.
        recorder.record(&sample(now + 10.0, 1.0), "{a}", "Carte", 1000);
        recorder.close();
        assert_eq!(recorder.stored(), 4);
        assert_eq!(count(&path, c"SELECT COUNT(*) FROM samples"), 4);
        assert_eq!(count(&path, c"SELECT COUNT(*) FROM sources WHERE length(session_id) = 32"), 1);
        assert_eq!(grouped(1_234_567), "1\u{202F}234\u{202F}567");
    }

    #[test]
    fn purge_selon_la_conservation() {
        let folder = Folder::new("conservation");
        let path = folder.0.join("traffic.sqlite");
        let now = unix_ms() as f64 / 1000.0;
        let mut writer = Writer::open(&path, "ancienne").unwrap();
        writer.insert(&[row(now - 3.0 * 86_400.0, "{a}", 1.0, 1.0), row(now - 0.5 * 86_400.0, "{a}", 1.0, 1.0)]).unwrap();
        drop(writer);
        let mut recorder = Recorder::new(path.clone(), Duration::from_millis(20));
        recorder.configure(true, 2, 400);
        recorder.record(&Sample { time: now, elapsed: 1.0, ..Sample::default() }, "{a}", "Carte", 1000);
        recorder.close();
        assert_eq!(count(&path, c"SELECT COUNT(*) FROM samples"), 2, "la mesure de plus de deux jours est purgée");
    }

    #[test]
    fn base_inaccessible_puis_reprise_sans_perte() {
        let folder = Folder::new("inaccessible");
        // Un fichier occupe la place du dossier de la base : l'ouverture échoue.
        let obstacle = folder.0.join("bloque");
        std::fs::write(&obstacle, "").unwrap();
        let path = obstacle.join("traffic.sqlite");
        let mut recorder = Recorder::new(path.clone(), Duration::from_millis(20));
        recorder.retry = Duration::from_millis(20);
        recorder.configure(true, 7, 400);
        let now = unix_ms() as f64 / 1000.0;
        let mut sent = 0;
        for _ in 0..200 {
            recorder.record(&Sample { time: now + sent as f64, elapsed: 1.0, ..Sample::default() }, "{a}", "Carte", 1000);
            sent += 1;
            if recorder.error().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(recorder.status().starts_with("Enregistrement en échec, nouveaux essais en cours : "), "{}", recorder.status());
        assert_eq!((recorder.stored(), recorder.dropped()), (0, 0), "les mesures attendent, aucune n'est perdue");
        // L'obstacle disparaît : l'essai suivant écrit tout ce qui attendait, et l'erreur s'efface.
        std::fs::remove_file(&obstacle).unwrap();
        for _ in 0..400 {
            if recorder.stored() == sent {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!((recorder.stored(), recorder.dropped(), recorder.error()), (sent, 0, None));
        recorder.record(&Sample { time: now + 500.0, elapsed: 1.0, ..Sample::default() }, "{a}", "Carte", 1000);
        recorder.close();
        assert_eq!(count(&path, c"SELECT COUNT(*) FROM samples"), sent as i64 + 1);
    }

    #[test]
    fn base_toujours_inaccessible_mesures_comptees_perdues_a_la_fermeture() {
        let folder = Folder::new("perdues");
        // Le chemin de la base est un dossier : l'ouverture échoue toujours.
        let mut recorder = Recorder::new(folder.0.clone(), Duration::from_millis(20));
        recorder.retry = Duration::from_millis(20);
        recorder.configure(true, 7, 400);
        for i in 0..3 {
            recorder.record(&Sample { time: i as f64, elapsed: 1.0, ..Sample::default() }, "{a}", "Carte", 1000);
        }
        recorder.close();
        assert_eq!((recorder.stored(), recorder.dropped()), (0, 3));
        assert!(recorder.error().is_some());
    }

    /// Début d'une heure UTC, en secondes et en millisecondes.
    const T: f64 = 1_800_000_000.0;
    const T_MS: i64 = 1_800_000_000_000;

    /// Total d'une heure et d'une carte dans la table des totaux par heure ; nul si la ligne manque.
    fn hour(path: &Path, hour_ms: i64, adapter: &str) -> Total {
        let database = Database::open_read_only(path).unwrap();
        let statement = database
            .prepare(&format!(
                "SELECT received_bytes, sent_bytes, peak_down_bytes_per_second, peak_up_bytes_per_second, elapsed_seconds, samples \
                 FROM hourly WHERE hour_utc_ms >= ? AND hour_utc_ms <= ? AND adapter_id = '{adapter}'"
            ))
            .unwrap();
        statement.total(hour_ms, hour_ms).unwrap()
    }

    fn usage(path: &Path, ranges: &[(i64, i64)], now_ms: i64) -> Vec<Total> {
        Database::open_read_only(path).unwrap().usage(ranges, now_ms).unwrap()
    }

    /// Mêmes totaux, à l'ordre des additions près pour la durée.
    fn assert_same(left: &[Total], right: &[Total], context: &str) {
        assert_eq!(left.len(), right.len());
        for (index, (a, b)) in left.iter().zip(right).enumerate() {
            assert_eq!((a.received, a.sent, a.peak_down, a.peak_up, a.samples), (b.received, b.sent, b.peak_down, b.peak_up, b.samples), "{context}, période {index}");
            assert!((a.seconds - b.seconds).abs() < 1e-6, "{context}, période {index} : {} s et {} s", a.seconds, b.seconds);
        }
    }

    #[test]
    fn totaux_par_heure_alimentes_avec_les_mesures() {
        let folder = Folder::new("horaire");
        let path = folder.0.join("traffic.sqlite");
        let mut writer = Writer::open(&path, "s").unwrap();
        // Un lot à cheval sur deux heures, deux cartes.
        writer.insert(&[row(T + 10.0, "{a}", 1_000.0, 100.0), row(T + 20.0, "{a}", 3_000.0, 50.0), row(T + 30.0, "{b}", 7.0, 9.0), row(T + 3_600.0, "{a}", 500.0, 5.0)]).unwrap();
        assert_eq!(hour(&path, T_MS, "{a}"), Total { received: 4_000.0, sent: 150.0, peak_down: 3_000.0, peak_up: 100.0, seconds: 2.0, samples: 2 });
        assert_eq!(hour(&path, T_MS, "{b}"), Total { received: 7.0, sent: 9.0, peak_down: 7.0, peak_up: 9.0, seconds: 1.0, samples: 1 });
        assert_eq!(hour(&path, T_MS + HOUR_MS, "{a}").samples, 1);
        // Le lot suivant complète l'heure en cours, sans recompter ce qui y était déjà.
        writer.insert(&[row(T + 3_700.0, "{a}", 250.0, 20.0)]).unwrap();
        drop(writer);
        assert_eq!(hour(&path, T_MS + HOUR_MS, "{a}"), Total { received: 750.0, sent: 25.0, peak_down: 500.0, peak_up: 20.0, seconds: 2.0, samples: 2 });
        assert_eq!(hour(&path, T_MS, "{a}").samples, 2);
        assert_eq!(count(&path, c"SELECT COUNT(*) FROM hourly"), 3);
        assert_eq!(count(&path, c"SELECT SUM(samples) FROM hourly"), count(&path, c"SELECT COUNT(*) FROM samples"));
        // Rien d'autre n'a changé : une version antérieure retrouve ses tables, sa vue et son numéro de format.
        assert_eq!(count(&path, c"PRAGMA user_version"), 2);
        assert_eq!(count(&path, c"SELECT COUNT(*) FROM measurements"), 5);
    }

    #[test]
    fn reconstruction_des_totaux_sans_doublon() {
        let folder = Folder::new("reconstruction");
        let rows: [Row; 6] = [
            (T_MS, "{a}", 1.0, 1_000, 100),
            (T_MS + 1_000, "{a}", 2.0, 8_000, 400),
            (T_MS + 2_000, "{a}", 0.0, 5_000, 5_000),
            (T_MS + HOUR_MS + 5, "{b}", 1.0, 9_000_000, 9_000_000),
            (T_MS + 2 * HOUR_MS - 1, "{a}", 0.5, 3_000, 50),
            (T_MS + 2 * HOUR_MS, "{a}", 1.0, 10, 20),
        ];
        for format in [2, 1] {
            let path = folder.0.join(format!("format{format}.sqlite"));
            // Base d'une version antérieure : pas de table de totaux, lue comme avant.
            create(&path, format, &rows);
            let ranges = [(0, i64::MAX), (T_MS, T_MS + HOUR_MS), (T_MS + HOUR_MS, T_MS + 2 * HOUR_MS), (T_MS + 2 * HOUR_MS, T_MS + 3 * HOUR_MS)];
            let before = usage(&path, &ranges, T_MS + 10 * HOUR_MS);
            assert_eq!((before[0].samples, before[1].samples, before[2].samples, before[3].samples), (6, 3, 2, 1));
            // Premier lancement : les totaux sont reconstruits à partir des mesures présentes.
            drop(Writer::open(&path, "s").unwrap());
            assert_eq!(count(&path, c"SELECT COUNT(*) FROM hourly"), 4, "format {format}");
            // Mesure sans durée : comptée dans les volumes, ignorée pour les pics.
            assert_eq!(hour(&path, T_MS, "{a}"), Total { received: 14_000.0, sent: 5_500.0, peak_down: 4_000.0, peak_up: 200.0, seconds: 3.0, samples: 3 });
            let rebuilt: Vec<Total> = (0..3).flat_map(|h| ["{a}", "{b}"].map(|adapter| hour(&path, T_MS + h * HOUR_MS, adapter))).collect();
            // Relancée, avec ou sans nouvelles mesures, la reconstruction ne recompte rien.
            drop(Writer::open(&path, "s2").unwrap());
            let mut writer = Writer::open(&path, "s3").unwrap();
            writer.aggregate(0).unwrap();
            writer.insert(&[]).unwrap();
            drop(writer);
            let again: Vec<Total> = (0..3).flat_map(|h| ["{a}", "{b}"].map(|adapter| hour(&path, T_MS + h * HOUR_MS, adapter))).collect();
            assert_eq!(rebuilt, again, "format {format}");
            assert_eq!((count(&path, c"SELECT COUNT(*) FROM hourly"), count(&path, c"SELECT SUM(samples) FROM hourly")), (4, 6));
            // Lus par les totaux par heure, les volumes sont ceux de l'ancien calcul.
            assert_same(&usage(&path, &ranges, T_MS + 10 * HOUR_MS), &before, &format!("format {format}"));
        }
    }

    #[test]
    fn purge_des_totaux_separee_de_celle_des_mesures() {
        let folder = Folder::new("purge-horaire");
        let path = folder.0.join("traffic.sqlite");
        let mut writer = Writer::open(&path, "s").unwrap();
        writer.insert(&[row(T + 10.0, "{a}", 1.0, 1.0), row(T + 3_610.0, "{a}", 2.0, 2.0), row(T + 7_210.0, "{a}", 4.0, 4.0), row(T + 7_220.0, "{a}", 8.0, 8.0)]).unwrap();
        // Les mesures des deux premières heures partent ; seul le total de la première heure part.
        writer.prune(T_MS + 2 * HOUR_MS, T_MS + HOUR_MS).unwrap();
        assert_eq!((count(&path, c"SELECT COUNT(*) FROM samples"), count(&path, c"SELECT COUNT(*) FROM hourly")), (2, 2));
        assert_eq!((hour(&path, T_MS, "{a}").samples, hour(&path, T_MS + HOUR_MS, "{a}").received), (0, 2.0));
        // Une heure dont la purge a retiré une partie des mesures garde son total entier, même recalculée.
        writer.prune(T_MS + 2 * HOUR_MS + 15_000, T_MS + HOUR_MS).unwrap();
        writer.aggregate(0).unwrap();
        drop(writer);
        drop(Writer::open(&path, "s2").unwrap());
        assert_eq!(count(&path, c"SELECT COUNT(*) FROM samples"), 1);
        assert_eq!(hour(&path, T_MS + 2 * HOUR_MS, "{a}"), Total { received: 12.0, sent: 12.0, peak_down: 8.0, peak_up: 8.0, seconds: 2.0, samples: 2 });
        // La purge des totaux ne touche pas aux mesures.
        let mut writer = Writer::open(&path, "s3").unwrap();
        writer.prune(0, T_MS + 3 * HOUR_MS).unwrap();
        drop(writer);
        assert_eq!((count(&path, c"SELECT COUNT(*) FROM samples"), count(&path, c"SELECT COUNT(*) FROM hourly")), (1, 0));
    }

    #[test]
    fn lecture_des_heures_passees_et_de_l_heure_en_cours() {
        let folder = Folder::new("lecture-mixte");
        let path = folder.0.join("traffic.sqlite");
        let mut writer = Writer::open(&path, "s").unwrap();
        writer
            .insert(&[
                row(T + 10.0, "{a}", 1.0, 10.0),
                row(T + 2_000.0, "{b}", 2.0, 20.0),
                row(T + 3_610.0, "{a}", 4.0, 40.0),
                row(T + 7_210.0, "{a}", 8.0, 80.0),
                row(T + 7_800.0, "{a}", 16.0, 160.0),
            ])
            .unwrap();
        // Les mesures des heures passées sont purgées : seuls leurs totaux restent.
        writer.prune(T_MS + 2 * HOUR_MS, 0).unwrap();
        drop(writer);
        let now = T_MS + 2 * HOUR_MS + 45 * 60_000;
        let totals = usage(&path, &[(T_MS, T_MS + 3 * HOUR_MS), (T_MS, T_MS + HOUR_MS), (T_MS + 2 * HOUR_MS, T_MS + 3 * HOUR_MS), (T_MS + 5 * HOUR_MS, T_MS + 6 * HOUR_MS)], now);
        assert_eq!(totals[0], Total { received: 31.0, sent: 310.0, peak_down: 16.0, peak_up: 160.0, seconds: 5.0, samples: 5 });
        assert_eq!((totals[1].received, totals[1].samples), (3.0, 2), "heure passée, lue dans les totaux");
        assert_eq!((totals[2].received, totals[2].samples), (24.0, 2), "heure en cours, lue dans les mesures");
        assert_eq!(totals[3], Total::default());
        // L'heure en cours ne vient jamais des totaux : même faussés, ils ne changent pas la lecture.
        let database = Database::open(&path, OPEN_READWRITE_CREATE).unwrap();
        database.execute(&format!("UPDATE hourly SET received_bytes = 1000000 WHERE hour_utc_ms = {}", T_MS + 2 * HOUR_MS)).unwrap();
        assert_eq!(usage(&path, &[(T_MS, T_MS + 3 * HOUR_MS)], now)[0].received, 31.0);
        database.execute(&format!("UPDATE hourly SET received_bytes = 24 WHERE hour_utc_ms = {}", T_MS + 2 * HOUR_MS)).unwrap();
        // Période qui ne tombe pas sur des heures UTC (fuseau décalé de 30 minutes) : les heures
        // entières viennent des totaux, les bords des mesures encore présentes.
        let shifted = usage(&path, &[(T_MS + HOUR_MS / 2, T_MS + 2 * HOUR_MS + HOUR_MS / 2)], now);
        assert_eq!((shifted[0].received, shifted[0].samples), (28.0, 3), "bord gauche purgé, heure entière, bord droit");
        // Mesures écrites ensuite par une version antérieure, qui ne tient pas les totaux : lues dans les mesures.
        database
            .execute(&format!(
                "INSERT INTO samples(timestamp_utc_ms, source_id, elapsed_seconds, received_bytes, sent_bytes) VALUES ({}, 1, 1.0, 100, 0), ({}, 1, 1.0, 200, 0);",
                T_MS + 3 * HOUR_MS + 5_000,
                T_MS + 4 * HOUR_MS + 5_000
            ))
            .unwrap();
        drop(database);
        let later = T_MS + 5 * HOUR_MS + 60_000;
        assert_eq!(usage(&path, &[(T_MS, T_MS + 6 * HOUR_MS)], later)[0].received, 331.0);
        // À sa prochaine ouverture, l'enregistreur rattrape les totaux de ces heures.
        drop(Writer::open(&path, "s2").unwrap());
        assert_eq!((hour(&path, T_MS + 3 * HOUR_MS, "{a}").received, hour(&path, T_MS + 4 * HOUR_MS, "{a}").received), (100.0, 200.0));
    }

    #[test]
    fn memes_totaux_que_l_ancien_calcul() {
        let folder = Folder::new("egalite");
        // Trois jours de mesures irrégulières sur trois cartes, quelques-unes sans durée.
        let (mut seed, mut time, mut rows): (u64, i64, Vec<Row>) = (12_345, T_MS - 70 * HOUR_MS, Vec::new());
        let mut next = |modulo: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) % modulo
        };
        while time < T_MS + HOUR_MS / 2 {
            time += 20_000 + next(150_000) as i64;
            let elapsed = [1.0, 0.5, 2.0, 1.003, 0.0][next(5) as usize];
            rows.push((time, ["{a}", "{b}", "{c}"][next(3) as usize], elapsed, next(50_000_000) as i64, next(4_000_000) as i64));
        }
        let now = T_MS + HOUR_MS / 2;
        let (old, new) = (folder.0.join("ancien.sqlite"), folder.0.join("nouveau.sqlite"));
        create(&old, 2, &rows);
        create(&new, 2, &rows);
        drop(Writer::open(&new, "s").unwrap());
        assert_eq!(count(&old, c"SELECT COUNT(*) FROM sqlite_master WHERE name='hourly'"), 0);
        assert!(count(&new, c"SELECT COUNT(*) FROM hourly") > 200);
        // Jours et heures alignés sur l'heure UTC, puis décalés de 30 et 45 minutes, puis quelconques.
        let mut ranges: Vec<(i64, i64)> = Vec::new();
        for offset in [0, HOUR_MS / 2, HOUR_MS * 3 / 4] {
            ranges.extend((0..4).map(|day| (T_MS - (72 - 24 * day) * HOUR_MS + offset, T_MS - (48 - 24 * day) * HOUR_MS + offset)));
            ranges.extend((0..30).map(|hour| (T_MS - (28 - hour) * HOUR_MS + offset, T_MS - (27 - hour) * HOUR_MS + offset)));
        }
        ranges.extend([(0, i64::MAX), (T_MS - 50 * HOUR_MS + 1, T_MS - 3 * HOUR_MS - 1), (T_MS + 1, T_MS + 2), (now, now)]);
        let expected = usage(&old, &ranges, now);
        assert!(expected[0].samples > 100 && expected[ranges.len() - 4].samples == rows.len() as i64);
        assert_same(&usage(&new, &ranges, now), &expected, "mesures présentes");
        // Mesures purgées au-delà de cinq heures : les périodes alignées gardent les mêmes totaux.
        let mut writer = Writer::open(&new, "s2").unwrap();
        writer.prune(T_MS - 5 * HOUR_MS, 0).unwrap();
        drop(writer);
        assert!(count(&new, c"SELECT COUNT(*) FROM samples") < rows.len() as i64 / 5);
        assert_same(&usage(&new, &ranges[..34], now), &expected[..34], "mesures purgées");
        assert_same(&usage(&new, &[(0, i64::MAX)], now), &expected[ranges.len() - 4..ranges.len() - 3], "mesures purgées, tout l'historique");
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
