//! Local optimization history in SQLite.
//!
//! One row per processed file: fingerprints (BLAKE3), paths (omitted in
//! privacy mode), profile and engine revision, status, reason, metrics,
//! sizes and the validation report as JSON. Image contents are never stored.
//! The database lives next to the settings file and is separate from any
//! in-flight write state, so clearing history cannot break a running batch.
//!
//! Several processes (desktop app, CLI, MCP server) may use the same file:
//! SQLite serializes writers, WAL mode lets readers proceed, and a busy
//! timeout waits for a short lock instead of failing. History is advisory:
//! callers must keep optimizing when it is unavailable.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::functions::FunctionFlags;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use svelpix_core::{EngineInfo, ImageFormat, Profile, optimize::is_stronger_record};
use thiserror::Error;

use crate::batch::{FileResult, FileStatus};
use crate::originals::{KnownSource, KnownSources};

/// File name of the history database inside the settings folder.
pub const HISTORY_FILE_NAME: &str = "history.sqlite3";
/// Database schema version (`PRAGMA user_version`).
pub const HISTORY_SCHEMA_VERSION: i64 = 1;
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);
const SECONDS_PER_DAY: i64 = 86_400;
const PATH_MATCH: &str = "(?1 IS NULL OR instr(history_lower(source_path), ?1) > 0
                      OR instr(history_lower(output_path), ?1) > 0)";
/// A written export in another format. The other exports are resized copies.
const CONVERTED: &str =
    "status = 'exported' AND output_format IS NOT NULL AND output_format <> format";

/// Which results a search of the history returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HistoryFilter {
    #[default]
    All,
    Optimized,
    /// Copies in another format.
    Converted,
    /// Copies in the same format, from a resize or export.
    Resized,
    Skipped,
    /// Failed or cancelled.
    Failed,
}

impl HistoryFilter {
    pub const ALL: [Self; 6] = [
        Self::All,
        Self::Optimized,
        Self::Converted,
        Self::Resized,
        Self::Skipped,
        Self::Failed,
    ];

    fn condition(self) -> String {
        match self {
            Self::All => "1".into(),
            Self::Optimized => "status = 'optimized'".into(),
            Self::Converted => CONVERTED.into(),
            Self::Resized => format!("status = 'exported' AND COALESCE({CONVERTED}, 0) = 0"),
            Self::Skipped => "status = 'skipped'".into(),
            Self::Failed => "status IN ('failed', 'cancelled')".into(),
        }
    }
}

/// History preferences (part of the settings file).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HistorySettings {
    /// Record processed files and skip sources that are earlier outputs.
    pub enabled: bool,
    /// Store fingerprints and results but no file paths.
    pub privacy_mode: bool,
    /// Delete entries older than this many days; `0` keeps them forever.
    pub retention_days: u32,
}

impl Default for HistorySettings {
    fn default() -> Self {
        Self {
            enabled: true,
            privacy_mode: false,
            retention_days: 0,
        }
    }
}

#[derive(Debug, Error)]
pub enum HistoryError {
    #[error("history database: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("history folder: {0}")]
    Io(#[from] std::io::Error),
    #[error("history schema {0} is newer than supported ({HISTORY_SCHEMA_VERSION})")]
    NewerSchema(i64),
}

/// Who recorded a batch, and with which policy.
#[derive(Debug, Clone)]
pub struct RunContext {
    /// `cli`, `desktop` or `mcp`.
    pub interface: &'static str,
    pub profile: Profile,
    pub privacy_mode: bool,
}

/// Aggregate figures over the whole history.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct HistoryStats {
    pub entries: u64,
    pub optimized: u64,
    pub skipped: u64,
    pub failed: u64,
    pub cancelled: u64,
    /// Written exports by kind; not part of the `history stats` JSON contract.
    #[serde(skip)]
    pub converted: u64,
    #[serde(skip)]
    pub resized: u64,
    /// Bytes of the originals of optimized files.
    pub original_bytes: u64,
    /// Bytes of the written outputs.
    pub output_bytes: u64,
    pub saved_bytes: u64,
    /// Unix seconds of the oldest and newest entries.
    pub first_recorded: Option<i64>,
    pub last_recorded: Option<i64>,
}

/// Breakdowns of the history for the desktop Statistics page. Not part of
/// the `history stats` JSON contract.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct HistoryInsights {
    /// Optimized files by method.
    pub lossless: u64,
    pub reencoded: u64,
    /// Mean JPEG quality and SSIMULACRA2 score of re-encoded files.
    pub average_quality: Option<f64>,
    pub average_score: Option<f64>,
    /// Largest saving of a single file, in bytes.
    pub largest_saving: Option<u64>,
    /// Reason codes of skipped and failed files, most frequent first.
    pub reasons: Vec<ReasonCount>,
    /// The last `months` calendar months (UTC), oldest first, including
    /// months without entries.
    pub months: Vec<MonthSavings>,
    /// Optimized files by source format (`ImageFormat::id`), most first.
    pub formats: Vec<FormatCount>,
    pub conversions: ConversionInsights,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ConversionInsights {
    pub converted: u64,
    /// Skips and failures identifiable by a CONVERSION_* reason code.
    pub skipped: u64,
    pub failed: u64,
    pub input_bytes: u64,
    pub output_bytes: u64,
    /// Source and target format pairs, most frequent first.
    pub pairs: Vec<ConversionPair>,
    /// Counts by target format ID, most frequent first.
    pub targets: Vec<(String, u64)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConversionPair {
    pub source: String,
    pub target: String,
    pub count: u64,
    pub input_bytes: u64,
    pub output_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FormatCount {
    pub format: String,
    pub optimized: u64,
    pub saved_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReasonCount {
    pub reason: String,
    pub count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MonthSavings {
    /// `YYYY-MM`.
    pub month: String,
    pub optimized: u64,
    pub saved_bytes: u64,
}

/// `YYYY-MM` of the `months` calendar months ending with the one holding `now`.
fn month_labels(now: i64, months: usize) -> Vec<String> {
    let iso = iso_utc(now);
    let year: i64 = iso.get(..4).and_then(|y| y.parse().ok()).unwrap_or(1970);
    let month: i64 = iso.get(5..7).and_then(|m| m.parse().ok()).unwrap_or(1);
    let current = year * 12 + (month - 1);
    (0..months as i64)
        .rev()
        .map(|back| {
            let m = current - back;
            format!("{:04}-{:02}", m.div_euclid(12), m.rem_euclid(12) + 1)
        })
        .collect()
}

/// One history row, as reported back.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HistoryEntry {
    pub recorded_at: i64,
    pub interface: String,
    pub profile: String,
    pub engine: String,
    pub source_path: Option<String>,
    pub output_path: Option<String>,
    pub source_hash: Option<String>,
    pub output_hash: Option<String>,
    pub status: String,
    pub reason: Option<String>,
    pub method: Option<String>,
    pub quality: Option<u8>,
    pub score: Option<f64>,
    pub original_bytes: u64,
    pub output_bytes: Option<u64>,
    pub saved_bytes: u64,
    /// The output has another format; not part of the JSON contract.
    #[serde(skip)]
    pub converted: bool,
    /// Journal entry of a replacement; absent for copies and for entries
    /// recorded before it was stored. Not part of the JSON contract.
    #[serde(skip)]
    pub journal_id: Option<i64>,
}

impl HistoryEntry {
    /// Catalog key of the result.
    pub fn status_key(&self) -> &'static str {
        match self.status.as_str() {
            "optimized" => "history-status-optimized",
            "exported" if self.converted => "history-status-converted",
            "exported" => "history-status-resized",
            "skipped" => "history-status-skipped",
            "failed" => "history-status-failed",
            _ => "history-status-cancelled",
        }
    }

    /// Size of the file that was written, if any.
    pub fn written_bytes(&self) -> Option<u64> {
        matches!(self.status.as_str(), "optimized" | "exported")
            .then(|| self.output_bytes.unwrap_or(self.original_bytes))
    }
}

/// One page and the number of entries matching its search across all pages.
#[derive(Debug)]
pub struct HistoryPage {
    pub entries: Vec<HistoryEntry>,
    pub total: u64,
}

/// An open history database.
#[derive(Debug)]
pub struct History {
    conn: Connection,
}

/// Unix time in seconds.
pub fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// RFC 3339 UTC timestamp (`2026-12-13T09:30:00Z`) for Unix seconds.
pub fn iso_utc(unix_seconds: i64) -> String {
    let secs = unix_seconds.max(0);
    let days = secs / SECONDS_PER_DAY;
    let rem = secs % SECONDS_PER_DAY;
    // Civil-from-days (H. Hinnant), proleptic Gregorian calendar.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// Engine revision string stored with every entry.
pub fn engine_revision() -> String {
    let e = EngineInfo::current();
    format!(
        "{}; {}; {}; {}",
        e.engine_version, e.encoder, e.lossless_transcoder, e.metric_version
    )
}

fn status_id(s: FileStatus) -> &'static str {
    match s {
        FileStatus::Optimized => "optimized",
        FileStatus::WouldOptimize => "would_optimize",
        FileStatus::Skipped => "skipped",
        FileStatus::Failed => "failed",
        FileStatus::Cancelled => "cancelled",
        FileStatus::Exported => "exported",
        FileStatus::WouldExport => "would_export",
    }
}

fn to_i64(v: u64) -> i64 {
    i64::try_from(v).unwrap_or(i64::MAX)
}

fn to_u64(v: i64) -> u64 {
    u64::try_from(v).unwrap_or(0)
}

impl History {
    /// Open (creating if needed) the database at `path`.
    pub fn open(path: &Path) -> Result<Self, HistoryError> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let conn = Connection::open(path)?;
        conn.busy_timeout(BUSY_TIMEOUT)?;
        // WAL lets other processes read while one writes. Not fatal if the
        // file system refuses it.
        let _ = conn.pragma_update(None, "journal_mode", "WAL");
        Self::init(conn)
    }

    /// In-memory database (tests).
    pub fn open_in_memory() -> Result<Self, HistoryError> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self, HistoryError> {
        // SQLite's built-in lower() only handles ASCII.
        conn.create_scalar_function(
            "history_lower",
            1,
            FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
            |ctx| {
                Ok(ctx
                    .get::<Option<String>>(0)?
                    .map(|path| path.to_lowercase()))
            },
        )?;
        let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version > HISTORY_SCHEMA_VERSION {
            return Err(HistoryError::NewerSchema(version));
        }
        if version < 1 {
            conn.execute_batch(
                "BEGIN;
                 CREATE TABLE IF NOT EXISTS files (
                     id             INTEGER PRIMARY KEY,
                     recorded_at    INTEGER NOT NULL,
                     interface      TEXT NOT NULL,
                     profile        TEXT NOT NULL,
                     engine         TEXT NOT NULL,
                     source_path    TEXT,
                     output_path    TEXT,
                     source_hash    TEXT,
                     output_hash    TEXT,
                     status         TEXT NOT NULL,
                     reason         TEXT,
                     detail         TEXT,
                     method         TEXT,
                     quality        INTEGER,
                     score          REAL,
                     original_bytes INTEGER NOT NULL,
                     output_bytes   INTEGER,
                     saved_bytes    INTEGER NOT NULL,
                     validation     TEXT
                 );
                 CREATE INDEX IF NOT EXISTS files_output_hash ON files(output_hash);
                 CREATE INDEX IF NOT EXISTS files_recorded_at ON files(recorded_at);
                 PRAGMA user_version = 1;
                 COMMIT;",
            )?;
        }
        Self::add_format_column(&conn)?;
        Self::add_output_format_column(&conn)?;
        Self::add_profile_settings_column(&conn)?;
        Self::add_journal_id_column(&conn)?;
        Ok(Self { conn })
    }

    /// The settings of custom profiles, added in place like the other optional
    /// columns. Earlier rows, and those of older versions, stay empty.
    fn add_profile_settings_column(conn: &Connection) -> Result<(), HistoryError> {
        let present = || {
            conn.prepare(
                "SELECT 1 FROM pragma_table_info('files') WHERE name = 'profile_settings'",
            )?
            .exists([])
        };
        if !present()? {
            let tx = rusqlite::Transaction::new_unchecked(
                conn,
                rusqlite::TransactionBehavior::Immediate,
            )?;
            if !present()? {
                tx.execute_batch("ALTER TABLE files ADD COLUMN profile_settings TEXT")?;
            }
            tx.commit()?;
        }
        Ok(())
    }

    /// The replacement each row stands for, added in place like the other
    /// optional columns. Earlier rows, and those of older versions, stay
    /// empty.
    fn add_journal_id_column(conn: &Connection) -> Result<(), HistoryError> {
        let present = || {
            conn.prepare("SELECT 1 FROM pragma_table_info('files') WHERE name = 'journal_id'")?
                .exists([])
        };
        if !present()? {
            let tx = rusqlite::Transaction::new_unchecked(
                conn,
                rusqlite::TransactionBehavior::Immediate,
            )?;
            if !present()? {
                tx.execute_batch("ALTER TABLE files ADD COLUMN journal_id INTEGER")?;
            }
            tx.commit()?;
        }
        Ok(())
    }

    /// Keep schema version 1 readable by older versions, which omit this column.
    fn add_output_format_column(conn: &Connection) -> Result<(), HistoryError> {
        let present = || {
            conn.prepare("SELECT 1 FROM pragma_table_info('files') WHERE name = 'output_format'")?
                .exists([])
        };
        if !present()? {
            let tx = rusqlite::Transaction::new_unchecked(
                conn,
                rusqlite::TransactionBehavior::Immediate,
            )?;
            if !present()? {
                // A resize can preserve a misleading source extension. If both paths
                // have that same suffix, it cannot establish a different format.
                tx.execute_batch(
                    "ALTER TABLE files ADD COLUMN output_format TEXT;
                     WITH extensions(suffix, id) AS (
                         VALUES ('.jpg', 'jpeg'), ('.jpeg', 'jpeg'), ('.png', 'png'), ('.apng', 'png'),
                                ('.gif', 'gif'), ('.webp', 'webp'), ('.tif', 'tiff'),
                                ('.tiff', 'tiff'), ('.avif', 'avif'), ('.jxl', 'jxl'),
                                ('.heic', 'heif'), ('.heif', 'heif')
                     )
                     UPDATE files SET output_format = (
                         SELECT id FROM extensions
                         WHERE lower(output_path) LIKE '%' || suffix
                           AND (id = format OR lower(source_path) NOT LIKE '%' || suffix)
                     ) WHERE status = 'exported';",
                )?;
            }
            tx.commit()?;
        }
        Ok(())
    }

    /// The source format column, added in place so older versions can still
    /// open the database (they leave it empty). Earlier rows get the format
    /// their method or file name shows unambiguously; the rest stay empty.
    fn add_format_column(conn: &Connection) -> Result<(), HistoryError> {
        let present = conn
            .prepare("SELECT 1 FROM pragma_table_info('files') WHERE name = 'format'")?
            .exists([])?;
        if !present {
            conn.execute_batch(
                "BEGIN;
                 ALTER TABLE files ADD COLUMN format TEXT;
                 UPDATE files SET format = CASE
                     WHEN method IN ('reencode', 'lossless_transcode') THEN 'jpeg'
                     WHEN method = 'webp_reencode' THEN 'webp'
                     WHEN method = 'avif_reencode' THEN 'avif'
                     WHEN method = 'jxl_reencode' THEN 'jxl'
                     WHEN method = 'heif_reencode' THEN 'heif'
                     WHEN lower(source_path) LIKE '%.jpg' OR lower(source_path) LIKE '%.jpeg' THEN 'jpeg'
                     WHEN lower(source_path) LIKE '%.png' OR lower(source_path) LIKE '%.apng' THEN 'png'
                     WHEN lower(source_path) LIKE '%.gif' THEN 'gif'
                     WHEN lower(source_path) LIKE '%.webp' THEN 'webp'
                     WHEN lower(source_path) LIKE '%.tif' OR lower(source_path) LIKE '%.tiff' THEN 'tiff'
                     WHEN lower(source_path) LIKE '%.avif' THEN 'avif'
                     WHEN lower(source_path) LIKE '%.jxl' THEN 'jxl'
                     WHEN lower(source_path) LIKE '%.heic' OR lower(source_path) LIKE '%.heif' THEN 'heif'
                 END;
                 COMMIT;",
            )?;
        }
        Ok(())
    }

    /// Record a batch's results in one transaction. Dry-run results
    /// (`would_optimize`) are not recorded: nothing was written.
    /// Returns the number of rows added.
    pub fn record(
        &mut self,
        ctx: &RunContext,
        results: &[FileResult],
        now: i64,
    ) -> Result<usize, HistoryError> {
        let engine = engine_revision();
        let tx = self.conn.transaction()?;
        let mut added = 0;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO files (recorded_at, interface, profile, engine, source_path,
                     output_path, source_hash, output_hash, status, reason, detail, method,
                     quality, score, original_bytes, output_bytes, saved_bytes, validation,
                     format, output_format, profile_settings, journal_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15,
                     ?16, ?17, ?18, ?19, ?20, ?21, ?22)",
            )?;
            for r in results.iter().filter(|r| {
                !matches!(
                    r.status,
                    FileStatus::WouldOptimize | FileStatus::WouldExport
                )
            }) {
                let path = |p: Option<&Path>| {
                    (!ctx.privacy_mode)
                        .then(|| p.map(|p| p.to_string_lossy().into_owned()))
                        .flatten()
                };
                let validation = r
                    .validation
                    .as_ref()
                    .and_then(|v| serde_json::to_string(v).ok());
                // Only optimized copies are compared with later profiles.
                let made_with =
                    (r.status == FileStatus::Optimized).then(|| r.compression_record(ctx.profile));
                let (profile, settings) = match made_with.as_deref() {
                    Some(text) => match text.split_once(' ') {
                        Some((id, _)) => (id, Some(text)),
                        None => (text, None),
                    },
                    None => (ctx.profile.id(), None),
                };
                stmt.execute(params![
                    now,
                    ctx.interface,
                    profile,
                    engine,
                    path(Some(&r.source_path)),
                    path(r.output_path.as_deref()),
                    r.source_hash,
                    r.output_hash,
                    status_id(r.status),
                    r.reason.map(|c| c.code()),
                    // Details can contain paths; privacy mode drops them.
                    if ctx.privacy_mode {
                        None
                    } else {
                        r.detail.as_deref()
                    },
                    r.method,
                    r.quality,
                    r.score,
                    to_i64(r.original_bytes),
                    r.output_bytes.map(to_i64),
                    // Exports are not savings: a resized copy is a new file.
                    to_i64(if r.status == FileStatus::Exported {
                        0
                    } else {
                        r.saved_bytes
                    }),
                    validation,
                    (r.format != ImageFormat::Unknown).then(|| r.format.id()),
                    r.output_format.map(ImageFormat::id),
                    settings,
                    r.journal_id,
                ])?;
                added += 1;
            }
        }
        tx.commit()?;
        Ok(added)
    }

    /// Hashes of sources already handled (optimized, exported or skipped for
    /// an expected reason). Watch folders use this to avoid reprocessing
    /// files after a restart.
    pub fn processed_sources(&self) -> Result<HashSet<String>, HistoryError> {
        let mut stmt = self.conn.prepare(
            "SELECT DISTINCT source_hash FROM files
             WHERE source_hash IS NOT NULL AND status IN ('optimized', 'exported', 'skipped')",
        )?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Like [`Self::processed_sources`], for sources inside `folder`. Sources
    /// recorded without a path (private history) count as well.
    pub fn processed_sources_in(&self, folder: &Path) -> Result<HashSet<String>, HistoryError> {
        self.sources_in(folder, "'optimized', 'exported', 'skipped'")
    }

    /// Only the sources of [`Self::processed_sources_in`] that were skipped.
    pub fn skipped_sources_in(&self, folder: &Path) -> Result<HashSet<String>, HistoryError> {
        self.sources_in(folder, "'skipped'")
    }

    fn sources_in(
        &self,
        folder: &Path,
        statuses: &'static str,
    ) -> Result<HashSet<String>, HistoryError> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT DISTINCT source_hash, source_path FROM files
             WHERE source_hash IS NOT NULL AND status IN ({statuses})",
        ))?;
        let rows = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
        })?;
        let mut processed = HashSet::new();
        for row in rows {
            let (hash, path) = row?;
            if path.is_none_or(|p| crate::watch::path_under(Path::new(&p), folder).is_some()) {
                processed.insert(hash);
            }
        }
        Ok(processed)
    }

    /// Hashes of written optimized outputs and their strongest recorded profiles.
    pub fn known_outputs(&self) -> Result<HashMap<String, String>, HistoryError> {
        let mut stmt = self.conn.prepare(
            "SELECT DISTINCT output_hash, COALESCE(profile_settings, profile) FROM files
             WHERE status = 'optimized' AND output_hash IS NOT NULL",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut known = HashMap::<String, String>::new();
        for row in rows {
            let (hash, profile) = row?;
            let strongest = known.entry(hash).or_insert_with(|| profile.clone());
            if is_stronger_record(&profile, strongest) {
                *strongest = profile;
            }
        }
        Ok(known)
    }

    /// Recorded sources of every written optimized output, the newest first.
    pub fn known_sources(&self) -> Result<KnownSources, HistoryError> {
        let mut stmt = self.conn.prepare(
            "SELECT output_hash, source_hash, source_path, output_path FROM files
             WHERE status = 'optimized' AND output_hash IS NOT NULL
                 AND source_hash IS NOT NULL
             ORDER BY id DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                KnownSource {
                    hash: r.get(1)?,
                    path: r.get::<_, Option<String>>(2)?.map(PathBuf::from),
                    output: r.get::<_, Option<String>>(3)?.map(PathBuf::from),
                },
            ))
        })?;
        let mut known = KnownSources::new();
        for row in rows {
            let (output, source) = row?;
            let sources = known.entry(output).or_default();
            if !sources.contains(&source) {
                sources.push(source);
            }
        }
        Ok(known)
    }

    /// Aggregate statistics.
    pub fn stats(&self) -> Result<HistoryStats, HistoryError> {
        let stats = self.conn.query_row(
            &format!(
                "SELECT COUNT(*),
                    COALESCE(SUM(status = 'optimized'), 0),
                    COALESCE(SUM(status = 'skipped'), 0),
                    COALESCE(SUM(status = 'failed'), 0),
                    COALESCE(SUM(status = 'cancelled'), 0),
                    COALESCE(SUM(CASE WHEN status = 'optimized' THEN original_bytes END), 0),
                    COALESCE(SUM(CASE WHEN status = 'optimized' THEN output_bytes END), 0),
                    COALESCE(SUM(CASE WHEN status = 'optimized' THEN saved_bytes END), 0),
                    MIN(recorded_at),
                    MAX(recorded_at),
                    COALESCE(SUM({CONVERTED}), 0),
                    COALESCE(SUM(status = 'exported'), 0)
             FROM files"
            ),
            [],
            |r| {
                let converted = to_u64(r.get(10)?);
                Ok(HistoryStats {
                    converted,
                    resized: to_u64(r.get(11)?).saturating_sub(converted),
                    entries: to_u64(r.get(0)?),
                    optimized: to_u64(r.get(1)?),
                    skipped: to_u64(r.get(2)?),
                    failed: to_u64(r.get(3)?),
                    cancelled: to_u64(r.get(4)?),
                    original_bytes: to_u64(r.get(5)?),
                    output_bytes: to_u64(r.get(6)?),
                    saved_bytes: to_u64(r.get(7)?),
                    first_recorded: r.get(8)?,
                    last_recorded: r.get(9)?,
                })
            },
        )?;
        Ok(stats)
    }

    /// Method mix, quality, skip reasons and monthly savings.
    pub fn insights(&self, now: i64, months: usize) -> Result<HistoryInsights, HistoryError> {
        let mut insights = self.conn.query_row(
            "SELECT COALESCE(SUM(status = 'optimized' AND method IN ('lossless_transcode', 'lossless_reencode')), 0),
                    COALESCE(SUM(status = 'optimized' AND method IN ('reencode', 'webp_reencode', 'avif_reencode', 'jxl_reencode', 'heif_reencode')), 0),
                    AVG(CASE WHEN status = 'optimized' AND method = 'reencode' THEN quality END),
                    AVG(CASE WHEN status = 'optimized' AND method IN ('reencode', 'webp_reencode', 'avif_reencode', 'jxl_reencode', 'heif_reencode') THEN score END),
                    MAX(CASE WHEN status = 'optimized' THEN saved_bytes END)
             FROM files",
            [],
            |r| {
                Ok(HistoryInsights {
                    lossless: to_u64(r.get(0)?),
                    reencoded: to_u64(r.get(1)?),
                    average_quality: r.get(2)?,
                    average_score: r.get(3)?,
                    largest_saving: r.get::<_, Option<i64>>(4)?.map(to_u64),
                    ..Default::default()
                })
            },
        )?;
        let mut stmt = self.conn.prepare(
            "SELECT reason, COUNT(*) FROM files
             WHERE status IN ('skipped', 'failed') AND reason IS NOT NULL
             GROUP BY reason ORDER BY COUNT(*) DESC, reason LIMIT 8",
        )?;
        insights.reasons = stmt
            .query_map([], |r| {
                Ok(ReasonCount {
                    reason: r.get(0)?,
                    count: to_u64(r.get(1)?),
                })
            })?
            .collect::<Result<_, _>>()?;
        let mut stmt = self.conn.prepare(
            "SELECT format, COUNT(*), COALESCE(SUM(saved_bytes), 0) FROM files
             WHERE status = 'optimized' AND format IS NOT NULL
             GROUP BY format ORDER BY COUNT(*) DESC, format",
        )?;
        insights.formats = stmt
            .query_map([], |r| {
                Ok(FormatCount {
                    format: r.get(0)?,
                    optimized: to_u64(r.get(1)?),
                    saved_bytes: to_u64(r.get(2)?),
                })
            })?
            .collect::<Result<_, _>>()?;
        let labels = month_labels(now, months);
        let mut by_month: HashMap<String, (u64, u64)> = HashMap::new();
        if let Some(first) = labels.first() {
            let mut stmt = self.conn.prepare(
                "SELECT strftime('%Y-%m', recorded_at, 'unixepoch') AS month,
                        COALESCE(SUM(status = 'optimized'), 0),
                        COALESCE(SUM(CASE WHEN status = 'optimized' THEN saved_bytes END), 0)
                 FROM files WHERE month >= ?1 GROUP BY month",
            )?;
            for row in stmt.query_map([first], |r| {
                Ok((r.get::<_, String>(0)?, to_u64(r.get(1)?), to_u64(r.get(2)?)))
            })? {
                let (month, optimized, saved) = row?;
                by_month.insert(month, (optimized, saved));
            }
        }
        insights.months = labels
            .into_iter()
            .map(|month| {
                let (optimized, saved_bytes) = by_month.get(&month).copied().unwrap_or((0, 0));
                MonthSavings {
                    month,
                    optimized,
                    saved_bytes,
                }
            })
            .collect();
        insights.conversions = self.conversion_insights()?;
        Ok(insights)
    }

    fn conversion_insights(&self) -> Result<ConversionInsights, HistoryError> {
        let mut conversions = self.conn.query_row(
            "SELECT COUNT(CASE WHEN status = 'skipped' THEN 1 END),
                    COUNT(CASE WHEN status = 'failed' THEN 1 END)
             FROM files WHERE reason GLOB 'CONVERSION_*'",
            [],
            |r| {
                Ok(ConversionInsights {
                    skipped: to_u64(r.get(0)?),
                    failed: to_u64(r.get(1)?),
                    ..Default::default()
                })
            },
        )?;
        let mut stmt = self.conn.prepare(
            "SELECT format, output_format, COUNT(*), SUM(original_bytes),
                    COALESCE(SUM(output_bytes), 0)
             FROM files
             WHERE status = 'exported' AND output_format IS NOT NULL AND output_format <> format
             GROUP BY format, output_format ORDER BY COUNT(*) DESC, format, output_format",
        )?;
        conversions.pairs = stmt
            .query_map([], |r| {
                Ok(ConversionPair {
                    source: r.get(0)?,
                    target: r.get(1)?,
                    count: to_u64(r.get(2)?),
                    input_bytes: to_u64(r.get(3)?),
                    output_bytes: to_u64(r.get(4)?),
                })
            })?
            .collect::<Result<_, _>>()?;
        let mut targets = HashMap::new();
        for pair in &conversions.pairs {
            conversions.converted += pair.count;
            conversions.input_bytes = conversions.input_bytes.saturating_add(pair.input_bytes);
            conversions.output_bytes = conversions.output_bytes.saturating_add(pair.output_bytes);
            *targets.entry(pair.target.clone()).or_default() += pair.count;
        }
        conversions.targets = targets.into_iter().collect();
        conversions
            .targets
            .sort_unstable_by(|(a, x), (b, y)| y.cmp(x).then_with(|| a.cmp(b)));
        Ok(conversions)
    }

    /// The most recent entries, newest first.
    pub fn recent(&self, limit: usize) -> Result<Vec<HistoryEntry>, HistoryError> {
        Self::query_entries(&self.conn, None, HistoryFilter::All, 0, limit)
    }

    /// Find a literal substring in either stored path, ignoring case.
    /// An absent or empty search includes entries with no stored paths.
    pub fn search_page(
        &self,
        search: Option<&str>,
        filter: HistoryFilter,
        offset: usize,
        limit: usize,
    ) -> Result<HistoryPage, HistoryError> {
        let search = search.filter(|s| !s.is_empty()).map(str::to_lowercase);
        // Both reads use the same snapshot if another process records or clears history.
        let tx = self.conn.unchecked_transaction()?;
        let total = tx.query_row(
            &format!(
                "SELECT COUNT(*) FROM files WHERE {PATH_MATCH} AND ({})",
                filter.condition()
            ),
            [search.as_deref()],
            |row| row.get::<_, i64>(0).map(to_u64),
        )?;
        let entries = Self::query_entries(&tx, search.as_deref(), filter, offset, limit)?;
        tx.commit()?;
        Ok(HistoryPage { entries, total })
    }

    fn query_entries(
        conn: &Connection,
        search: Option<&str>,
        filter: HistoryFilter,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<HistoryEntry>, HistoryError> {
        let mut stmt = conn.prepare(&format!(
            "SELECT recorded_at, interface, profile, engine, source_path, output_path,
                    source_hash, output_hash, status, reason, method, quality, score,
                    original_bytes, output_bytes, saved_bytes, COALESCE({CONVERTED}, 0), journal_id
             FROM files WHERE {PATH_MATCH} AND ({})
             ORDER BY recorded_at DESC, id DESC LIMIT ?2 OFFSET ?3",
            filter.condition()
        ))?;
        let bounds = params![search, to_i64(limit as u64), to_i64(offset as u64)];
        let rows = stmt.query_map(bounds, |r| {
            Ok(HistoryEntry {
                recorded_at: r.get(0)?,
                interface: r.get(1)?,
                profile: r.get(2)?,
                engine: r.get(3)?,
                source_path: r.get(4)?,
                output_path: r.get(5)?,
                source_hash: r.get(6)?,
                output_hash: r.get(7)?,
                status: r.get(8)?,
                reason: r.get(9)?,
                method: r.get(10)?,
                quality: r.get(11)?,
                score: r.get(12)?,
                original_bytes: to_u64(r.get(13)?),
                output_bytes: r.get::<_, Option<i64>>(14)?.map(to_u64),
                saved_bytes: to_u64(r.get(15)?),
                converted: r.get(16)?,
                journal_id: r.get(17)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Delete entries older than `retention_days` (no-op for `0`).
    pub fn prune(&self, retention_days: u32, now: i64) -> Result<usize, HistoryError> {
        if retention_days == 0 {
            return Ok(0);
        }
        let cutoff = now.saturating_sub(i64::from(retention_days) * SECONDS_PER_DAY);
        Ok(self
            .conn
            .execute("DELETE FROM files WHERE recorded_at < ?1", [cutoff])?)
    }

    /// Delete every entry and compact the file.
    pub fn clear(&self) -> Result<usize, HistoryError> {
        let n = self.conn.execute("DELETE FROM files", [])?;
        self.conn.execute_batch("VACUUM")?;
        Ok(n)
    }

    /// Whether a stored output hash exists (single lookup).
    pub fn is_known_output(&self, hash: &str) -> Result<bool, HistoryError> {
        Ok(self
            .conn
            .query_row(
                "SELECT 1 FROM files WHERE status = 'optimized' AND output_hash = ?1 LIMIT 1",
                [hash],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use svelpix_core::{ImageFormat, ReasonCode};

    fn result(status: FileStatus, out_hash: Option<&str>) -> FileResult {
        FileResult {
            job_id: 1,
            source_path: PathBuf::from("C:/photos/a.jpg"),
            output_path: out_hash.map(|_| PathBuf::from("D:/out/a.jpg")),
            status,
            reason: (status == FileStatus::Skipped).then_some(ReasonCode::InsufficientSavings),
            detail: Some("C:/photos/a.jpg detail".into()),
            format: ImageFormat::Jpeg,
            original_bytes: 1000,
            output_bytes: out_hash.map(|_| 700),
            saved_bytes: if out_hash.is_some() { 300 } else { 0 },
            hdr_detected: false,
            motion_detected: false,
            method: out_hash.map(|_| "reencode"),
            score: out_hash.map(|_| 91.5),
            quality: out_hash.map(|_| 88),
            progressive: None,
            candidates_evaluated: 3,
            validation: None,
            duration_ms: 5,
            source_hash: Some("src".into()),
            output_hash: out_hash.map(str::to_owned),
            recorded_profile: None,
            replaced_original: false,
            backup_path: None,
            journal_id: None,
            export_size: None,
            output_format: None,
            not_resized: None,
            compressed_from: None,
        }
    }

    fn ctx(privacy_mode: bool) -> RunContext {
        RunContext {
            interface: "cli",
            profile: Profile::Balanced,
            privacy_mode,
        }
    }

    #[test]
    fn history_search_matches_either_path_and_treats_wildcards_literally() {
        let mut h = History::open_in_memory().expect("open");
        let mut source = result(FileStatus::Skipped, None);
        source.source_path = PathBuf::from("C:/Fotos/ÁLBUM/100%_A.jpg");
        let mut output = result(FileStatus::Optimized, Some("out"));
        output.output_path = Some(PathBuf::from("D:/Processed/álbum-copy.jpg"));
        h.record(&ctx(false), &[source.clone(), output], 100)
            .expect("record");
        h.record(&ctx(true), &[source], 101)
            .expect("record privately");

        let page = h
            .search_page(Some("ÁlBuM"), HistoryFilter::All, 0, 100)
            .expect("search either path");
        assert_eq!(page.total, 2);
        assert_eq!(
            page.entries[0].output_path.as_deref(),
            Some("D:/Processed/álbum-copy.jpg")
        );
        assert_eq!(
            page.entries[1].source_path.as_deref(),
            Some("C:/Fotos/ÁLBUM/100%_A.jpg")
        );

        let page = h
            .search_page(Some("%_a"), HistoryFilter::All, 0, 100)
            .expect("search literal");
        assert_eq!(page.total, 1);
        assert_eq!(page.entries[0].status, "skipped");
        assert_eq!(
            h.search_page(Some(""), HistoryFilter::All, 0, 100)
                .expect("unfiltered")
                .total,
            3
        );
    }

    #[test]
    fn history_page_orders_by_time_then_id_before_applying_bounds() {
        let mut h = History::open_in_memory().expect("open");
        for (path, time) in [
            ("match-first.jpg", 200),
            ("match-oldest.jpg", 100),
            ("other.jpg", 250),
            ("match-second.jpg", 200),
        ] {
            let mut row = result(FileStatus::Skipped, None);
            row.source_path = PathBuf::from(path);
            h.record(&ctx(false), &[row], time).expect("record");
        }

        let page = h.search_page(None, HistoryFilter::All, 1, 2).expect("page");
        assert_eq!(page.total, 4);
        assert_eq!(page.entries.len(), 2);
        assert_eq!(
            page.entries[0].source_path.as_deref(),
            Some("match-second.jpg")
        );
        assert_eq!(
            page.entries[1].source_path.as_deref(),
            Some("match-first.jpg")
        );

        let page = h
            .search_page(Some("MATCH"), HistoryFilter::All, 1, 1)
            .expect("filtered page");
        assert_eq!(page.total, 3);
        assert_eq!(page.entries.len(), 1);
        assert_eq!(
            page.entries[0].source_path.as_deref(),
            Some("match-first.jpg")
        );

        let end = h
            .search_page(Some("match"), HistoryFilter::All, 3, 1)
            .expect("past the end");
        assert_eq!(end.total, 3);
        assert!(end.entries.is_empty());
        assert!(
            h.search_page(None, HistoryFilter::All, 0, 0)
                .expect("zero limit")
                .entries
                .is_empty()
        );
    }

    #[test]
    fn conversions_and_resizes_have_their_own_kind_and_filter() {
        let mut h = History::open_in_memory().expect("open");
        let export = |target| {
            let mut row = result(FileStatus::Exported, Some("out"));
            row.output_format = Some(target);
            row
        };
        let rows = [
            result(FileStatus::Optimized, Some("a")),
            export(ImageFormat::Avif),
            export(ImageFormat::Avif),
            export(ImageFormat::Jpeg),
            // Written before the format was recorded.
            result(FileStatus::Exported, Some("b")),
            result(FileStatus::Skipped, None),
            result(FileStatus::Failed, None),
            result(FileStatus::Cancelled, None),
        ];
        h.record(&ctx(false), &rows, 1).expect("record");

        let s = h.stats().expect("stats");
        assert_eq!((s.converted, s.resized), (2, 2));
        let shown = s.optimized + s.converted + s.resized + s.skipped + s.failed + s.cancelled;
        assert_eq!(shown, s.entries);

        for (filter, total, key) in [
            (HistoryFilter::Optimized, 1, "history-status-optimized"),
            (HistoryFilter::Converted, 2, "history-status-converted"),
            (HistoryFilter::Resized, 2, "history-status-resized"),
            (HistoryFilter::Skipped, 1, "history-status-skipped"),
        ] {
            let page = h.search_page(Some("a.jpg"), filter, 0, 100).expect("page");
            assert_eq!(page.total, total, "{filter:?}");
            assert!(page.entries.iter().all(|e| e.status_key() == key));
        }
        let failed = h.search_page(None, HistoryFilter::Failed, 0, 100);
        assert_eq!(failed.expect("page").total, 2);
        let all = h.search_page(None, HistoryFilter::All, 0, 100);
        assert_eq!(all.expect("page").total, 8);
        // The filter also applies together with a search that finds nothing.
        let none = h.search_page(Some("nope"), HistoryFilter::Converted, 0, 100);
        assert_eq!(none.expect("page").total, 0);
    }

    #[test]
    fn known_outputs_keep_the_strongest_recorded_profile() {
        let mut h = History::open_in_memory().expect("history");
        let mut copy = result(FileStatus::Optimized, Some("same"));
        let context = RunContext {
            interface: "test",
            profile: Profile::MaximumQuality,
            privacy_mode: false,
        };
        copy.recorded_profile = Some("high_compression".into());
        h.record(&context, &[copy.clone()], 1).expect("record");
        copy.recorded_profile = None;
        h.record(&context, &[copy], 2).expect("record");
        let known = h.known_outputs().expect("outputs");
        assert_eq!(known["same"], "high_compression");
    }

    #[test]
    fn custom_profile_settings_are_kept_and_old_rows_stay_unknown() {
        let mut h = History::open_in_memory().expect("history");
        let context = RunContext {
            interface: "test",
            profile: Profile::Custom(svelpix_core::CustomProfile::default()),
            privacy_mode: true,
        };
        let row = |hash| result(FileStatus::Optimized, Some(hash));
        h.record(&context, &[row("old")], 1).expect("record");
        // A database written before the column existed.
        h.conn
            .execute_batch("ALTER TABLE files DROP COLUMN profile_settings")
            .expect("old schema");
        let mut h = History::init(h.conn).expect("reopen");
        h.record(&context, &[row("new")], 2).expect("record");
        let known = h.known_outputs().expect("outputs");
        assert_eq!(known["old"], "custom");
        assert!(
            known["new"].starts_with("custom quality=90 min_score=80 "),
            "{known:?}"
        );
        let ids: i64 = h
            .conn
            .query_row(
                "SELECT COUNT(*) FROM files WHERE profile = 'custom'",
                [],
                |r| r.get(0),
            )
            .expect("profile IDs");
        assert_eq!(ids, 2);
        // The same bytes made again have known settings from then on.
        h.record(&context, &[row("old")], 3).expect("record");
        assert_eq!(h.known_outputs().expect("outputs")["old"], known["new"]);
    }

    #[test]
    fn records_stats_known_outputs_and_skips_dry_runs() {
        let mut h = History::open_in_memory().expect("open");
        let rows = [
            result(FileStatus::Optimized, Some("out1")),
            result(FileStatus::Skipped, None),
            result(FileStatus::WouldOptimize, Some("dry")),
        ];
        assert_eq!(h.record(&ctx(false), &rows, 1_000).expect("record"), 2);
        let known = h.known_outputs().expect("known");
        assert_eq!(known, HashMap::from([("out1".into(), "balanced".into())]));
        assert!(h.is_known_output("out1").expect("lookup"));
        assert!(!h.is_known_output("dry").expect("lookup"));
        let s = h.stats().expect("stats");
        assert_eq!((s.entries, s.optimized, s.skipped), (2, 1, 1));
        assert_eq!(
            (s.original_bytes, s.output_bytes, s.saved_bytes),
            (1000, 700, 300)
        );
        assert_eq!(
            (s.first_recorded, s.last_recorded),
            (Some(1_000), Some(1_000))
        );
        let recent = h.recent(10).expect("recent");
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0].source_path.as_deref(), Some("C:/photos/a.jpg"));
        assert!(
            recent[0]
                .engine
                .contains(svelpix_core::identity::ENGINE_VERSION)
        );
    }

    #[test]
    fn insights_break_down_methods_reasons_and_months() {
        let mut h = History::open_in_memory().expect("open");
        let empty = h.insights(1_000, 3).expect("insights");
        assert_eq!((empty.lossless, empty.reencoded), (0, 0));
        assert_eq!(empty.average_quality, None);
        assert_eq!(empty.largest_saving, None);
        assert_eq!(empty.months.len(), 3);

        let mut lossless = result(FileStatus::Optimized, Some("l"));
        lossless.method = Some("lossless_reencode");
        lossless.quality = None;
        lossless.saved_bytes = 500;
        let mut second = result(FileStatus::Optimized, Some("r2"));
        second.quality = Some(80);
        second.method = Some("avif_reencode");
        second.score = Some(90.5);
        let mut failed = result(FileStatus::Failed, None);
        failed.reason = Some(ReasonCode::InvalidContainer);
        // 2026-12-17 and 2026-10-05 (UTC); November has no entries.
        let december = 1_797_465_600;
        let october = 1_791_158_400;
        h.record(
            &ctx(false),
            &[
                result(FileStatus::Optimized, Some("r1")),
                second,
                result(FileStatus::Skipped, None),
                result(FileStatus::Skipped, None),
                failed,
            ],
            december,
        )
        .expect("record");
        h.record(&ctx(false), &[lossless], october).expect("record");

        let i = h.insights(december, 3).expect("insights");
        assert_eq!((i.lossless, i.reencoded), (1, 2));
        assert_eq!(i.average_quality, Some(88.0));
        assert_eq!(i.average_score, Some(91.0));
        assert_eq!(i.largest_saving, Some(500));
        assert_eq!(
            i.reasons,
            vec![
                ReasonCount {
                    reason: "INSUFFICIENT_SAVINGS".into(),
                    count: 2
                },
                ReasonCount {
                    reason: "INVALID_CONTAINER".into(),
                    count: 1
                },
            ]
        );
        let months: Vec<_> = i
            .months
            .iter()
            .map(|m| (m.month.as_str(), m.optimized, m.saved_bytes))
            .collect();
        assert_eq!(
            months,
            [("2026-10", 1, 500), ("2026-11", 0, 0), ("2026-12", 2, 600)]
        );
        // Month labels cross the year boundary.
        assert_eq!(
            month_labels(december, 13).first().map(String::as_str),
            Some("2025-12")
        );
    }

    #[test]
    fn privacy_mode_stores_no_paths_or_details() {
        let mut h = History::open_in_memory().expect("open");
        h.record(&ctx(true), &[result(FileStatus::Optimized, Some("o"))], 5)
            .expect("record");
        let e = &h.recent(1).expect("recent")[0];
        assert_eq!(
            (e.source_path.as_deref(), e.output_path.as_deref()),
            (None, None)
        );
        let detail: Option<String> = h
            .conn
            .query_row("SELECT detail FROM files", [], |r| r.get(0))
            .expect("detail");
        assert_eq!(detail, None);
        assert_eq!(e.output_hash.as_deref(), Some("o"));
    }

    #[test]
    fn retention_prune_and_clear() {
        let mut h = History::open_in_memory().expect("open");
        let day = SECONDS_PER_DAY;
        h.record(&ctx(false), &[result(FileStatus::Skipped, None)], 10 * day)
            .expect("old");
        h.record(&ctx(false), &[result(FileStatus::Skipped, None)], 40 * day)
            .expect("new");
        assert_eq!(h.prune(0, 41 * day).expect("keep forever"), 0);
        assert_eq!(h.prune(30, 41 * day).expect("prune"), 1);
        assert_eq!(h.stats().expect("stats").entries, 1);
        assert_eq!(h.clear().expect("clear"), 1);
        assert_eq!(h.stats().expect("stats"), HistoryStats::default());
    }

    #[test]
    fn file_database_persists_and_refuses_newer_schema() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("sub").join(HISTORY_FILE_NAME);
        {
            let mut h = History::open(&path).expect("create");
            h.record(&ctx(false), &[result(FileStatus::Optimized, Some("x"))], 1)
                .expect("record");
        }
        let h = History::open(&path).expect("reopen");
        assert!(h.is_known_output("x").expect("lookup"));
        h.conn
            .pragma_update(None, "user_version", 99)
            .expect("bump");
        drop(h);
        assert!(matches!(
            History::open(&path),
            Err(HistoryError::NewerSchema(99))
        ));
    }

    #[test]
    fn insights_count_optimized_files_by_format() {
        let mut h = History::open_in_memory().expect("open");
        let png = FileResult {
            format: ImageFormat::Png,
            method: Some("lossless_reencode"),
            source_path: PathBuf::from("C:/photos/b.png"),
            ..result(FileStatus::Optimized, Some("out2"))
        };
        let rows = [
            result(FileStatus::Optimized, Some("out1")),
            png.clone(),
            png,
            result(FileStatus::Skipped, None),
        ];
        h.record(&ctx(true), &rows, 1_000).expect("record");
        let formats = h.insights(1_000, 1).expect("insights").formats;
        assert_eq!(
            formats,
            [
                FormatCount {
                    format: "png".into(),
                    optimized: 2,
                    saved_bytes: 600
                },
                FormatCount {
                    format: "jpeg".into(),
                    optimized: 1,
                    saved_bytes: 300
                },
            ]
        );
    }

    fn export_result(source: ImageFormat, target: ImageFormat, output_bytes: u64) -> FileResult {
        FileResult {
            format: source,
            output_format: Some(target),
            output_bytes: Some(output_bytes),
            method: Some("export"),
            ..result(FileStatus::Exported, Some("export"))
        }
    }

    #[test]
    fn legacy_exports_backfill_recognized_output_extensions() {
        let mut h = History::open_in_memory().expect("open");
        let legacy_export = |path: Option<&str>| FileResult {
            output_path: path.map(PathBuf::from),
            output_format: None,
            ..export_result(ImageFormat::Jpeg, ImageFormat::Webp, 700)
        };
        h.record(
            &ctx(false),
            &[
                legacy_export(Some("D:/out/a.WEBP")),
                legacy_export(Some("D:/out/a.bin")),
                legacy_export(None),
                FileResult {
                    source_path: PathBuf::from("C:/photos/mislabeled.png"),
                    ..legacy_export(Some("D:/out/mislabeled-resized.png"))
                },
                legacy_export(Some("D:/out/resized.JPG")),
                result(FileStatus::Optimized, Some("optimized")),
            ],
            1_000,
        )
        .expect("record");
        h.conn
            .execute_batch("ALTER TABLE files DROP COLUMN output_format")
            .expect("old schema");
        let h = History::init(h.conn).expect("reopen");
        let mut stmt = h
            .conn
            .prepare("SELECT output_format FROM files ORDER BY id")
            .expect("query");
        let formats: Vec<Option<String>> = stmt
            .query_map([], |r| r.get(0))
            .expect("formats")
            .collect::<Result<_, _>>()
            .expect("rows");
        assert_eq!(
            formats,
            [
                Some("webp".into()),
                None,
                None,
                None,
                Some("jpeg".into()),
                None
            ]
        );
        assert_eq!(
            h.conn
                .pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .expect("version"),
            HISTORY_SCHEMA_VERSION
        );
    }

    #[test]
    fn conversion_insights_include_growing_outputs_and_skips() {
        let mut h = History::open_in_memory().expect("open");
        let rows = [
            export_result(ImageFormat::Jpeg, ImageFormat::Webp, 1_800),
            export_result(ImageFormat::Jpeg, ImageFormat::Webp, 900),
            export_result(ImageFormat::Webp, ImageFormat::Png, 1_500),
            export_result(ImageFormat::Png, ImageFormat::Webp, 500),
            FileResult {
                reason: Some(ReasonCode::ConversionAlphaUnsupported),
                ..result(FileStatus::Skipped, None)
            },
            result(FileStatus::Skipped, None),
        ];
        h.record(&ctx(true), &rows, 1_000).expect("record");
        let c = h.insights(1_000, 1).expect("insights").conversions;
        assert_eq!((c.converted, c.skipped, c.failed), (4, 1, 0));
        assert_eq!((c.input_bytes, c.output_bytes), (4_000, 4_700));
        assert_eq!(
            c.pairs[0],
            ConversionPair {
                source: "jpeg".into(),
                target: "webp".into(),
                count: 2,
                input_bytes: 2_000,
                output_bytes: 2_700,
            }
        );
        assert_eq!(c.pairs.len(), 3);
        assert_eq!(c.targets, [("webp".into(), 3), ("png".into(), 1)]);
    }

    #[test]
    fn resize_only_exports_are_not_conversions() {
        let mut h = History::open_in_memory().expect("open");
        h.record(
            &ctx(false),
            &[export_result(ImageFormat::Jpeg, ImageFormat::Jpeg, 700)],
            1_000,
        )
        .expect("record");
        assert_eq!(
            h.insights(1_000, 1).expect("insights").conversions,
            ConversionInsights::default()
        );
    }

    #[test]
    fn databases_without_formats_are_backfilled_where_unambiguous() {
        let mut h = History::open_in_memory().expect("open");
        let tiff = FileResult {
            format: ImageFormat::Tiff,
            method: Some("lossless_reencode"),
            source_path: PathBuf::from("C:/photos/c.TIFF"),
            ..result(FileStatus::Optimized, Some("out2"))
        };
        let gif_private = FileResult {
            format: ImageFormat::Gif,
            method: Some("lossless_reencode"),
            ..result(FileStatus::Optimized, Some("out3"))
        };
        h.record(
            &ctx(false),
            &[result(FileStatus::Optimized, Some("out1")), tiff],
            1_000,
        )
        .expect("record");
        // Privacy mode stores no path, so a lossless GIF cannot be told apart.
        h.record(&ctx(true), &[gif_private], 1_000).expect("record");
        // A database written by a version before the format column.
        h.conn
            .execute_batch("ALTER TABLE files DROP COLUMN format")
            .expect("old schema");
        let h = History::init(h.conn).expect("reopen");
        let formats: Vec<_> = h
            .insights(1_000, 1)
            .expect("insights")
            .formats
            .into_iter()
            .map(|f| (f.format, f.optimized))
            .collect();
        assert_eq!(formats, [("jpeg".into(), 1), ("tiff".into(), 1)]);
        let version: i64 = h
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .expect("version");
        assert_eq!(version, HISTORY_SCHEMA_VERSION);
    }
}
