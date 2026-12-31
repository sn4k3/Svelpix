//! Transactional in-place replacement of originals (explicit opt-in only).
//!
//! Every replacement is recorded in a SQLite journal before anything is
//! written, and each step updates it:
//!
//! 1. **Prepared**: checks passed (regular file, not read-only, a single hard
//!    link, not on a network share, output strictly smaller).
//! 2. **BackedUp** (unless backups are disabled): the original is copied into
//!    the backup folder, flushed and verified against the hash of the bytes
//!    that were optimized. If this fails, nothing else happens.
//! 3. **Staged**: the validated output is written to a temporary file in the
//!    source folder (same volume), flushed, re-read and verified, and given
//!    the original's modification and creation times.
//! 4. The caller's pre-commit check runs (source unchanged, not cancelled).
//! 5. **Committing**: the temporary file is renamed over the original
//!    (`MoveFileExW` with replace on Windows, `rename(2)` elsewhere; never
//!    delete-then-rename).
//! 6. **Committed**: the file under the original name is re-read and must
//!    hash to the validated output.
//!
//! Anything unfinished is settled by [`recover`] from what is on disk: the
//! file under the original name hashes to the output (committed), to the
//! original (rolled back) or to neither (needs attention). A backup is
//! deleted only when the original is verified intact under its own name, so
//! the only valid copy of an original is never removed.
//!
//! Limitations (see `docs/FILE_SAFETY.md`): the rename does not carry over
//! explicit ACLs or alternate data streams of the original, and the
//! filesystem type is not detected (on FAT/exFAT the rename is not
//! guaranteed atomic; the backup is the protection there).

use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::Serialize;
use svelpix_core::ReasonCode;
use thiserror::Error;

use crate::history::unix_now;
use crate::writer::WriteFailure;

pub const JOURNAL_FILE_NAME: &str = "journal.sqlite3";
pub const BACKUP_DIR_NAME: &str = "backups";
pub const JOURNAL_SCHEMA_VERSION: i64 = 1;
const TEMP_PREFIX: &str = ".svelpix-tmp-";

/// State of one replacement in the journal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OpState {
    Prepared,
    BackedUp,
    Staged,
    Committing,
    Committed,
    RolledBack,
    NeedsAttention,
    Restored,
}

impl OpState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Prepared => "prepared",
            Self::BackedUp => "backed_up",
            Self::Staged => "staged",
            Self::Committing => "committing",
            Self::Committed => "committed",
            Self::RolledBack => "rolled_back",
            Self::NeedsAttention => "needs_attention",
            Self::Restored => "restored",
        }
    }

    fn parse(s: &str) -> Self {
        match s {
            "prepared" => Self::Prepared,
            "backed_up" => Self::BackedUp,
            "staged" => Self::Staged,
            "committing" => Self::Committing,
            "committed" => Self::Committed,
            "rolled_back" => Self::RolledBack,
            "restored" => Self::Restored,
            // Unknown states are never treated as safe to clean up.
            _ => Self::NeedsAttention,
        }
    }

    /// True while recovery still has to decide the outcome.
    pub fn is_unfinished(self) -> bool {
        matches!(
            self,
            Self::Prepared | Self::BackedUp | Self::Staged | Self::Committing
        )
    }
}

/// One journal row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct JournalEntry {
    pub id: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub source_path: String,
    pub source_hash: String,
    pub output_hash: String,
    pub temp_path: Option<String>,
    pub backup_path: Option<String>,
    pub state: OpState,
    pub detail: Option<String>,
}

#[derive(Debug, Error)]
pub enum JournalError {
    #[error(
        "interrupted replacement found, run journal recover locally before replacing more files"
    )]
    RecoveryRequired,
    #[error("journal database: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("journal schema version {0} is newer than this build supports")]
    NewerSchema(i64),
    #[error("journal folder: {0}")]
    Io(#[from] std::io::Error),
    #[error(
        "another in-place replacement or journal command is running; try again when it has finished"
    )]
    Busy,
}

/// The replacement journal (one SQLite file, safe to share between threads).
///
/// An open journal holds an exclusive lock file next to the database, so at
/// most one process replaces, recovers, restores or prunes at a time:
/// recovery in one process must never settle an operation that another
/// process is still running.
#[derive(Debug)]
pub struct Journal {
    conn: Mutex<Connection>,
    /// Held for the journal's lifetime; `None` for in-memory journals.
    _lock: Option<std::fs::File>,
    /// Folder holding the database (and, by default, the backups).
    dir: Option<PathBuf>,
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS ops (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    source_path TEXT NOT NULL,
    source_hash TEXT NOT NULL,
    output_hash TEXT NOT NULL,
    temp_path TEXT,
    backup_path TEXT,
    state TEXT NOT NULL,
    detail TEXT
);
CREATE INDEX IF NOT EXISTS ops_state ON ops(state);
CREATE INDEX IF NOT EXISTS ops_backup ON ops(backup_path) WHERE backup_path IS NOT NULL;
";

impl Journal {
    pub fn open(path: &Path) -> Result<Self, JournalError> {
        // Absolute, so recorded paths never depend on the working directory.
        let path = std::path::absolute(path)?;
        let dir = path.parent().map(Path::to_path_buf);
        if let Some(dir) = &dir {
            std::fs::create_dir_all(dir)?;
        }
        let lock = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path.with_extension("lock"))?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(std::fs::TryLockError::WouldBlock) => return Err(JournalError::Busy),
            Err(std::fs::TryLockError::Error(e)) => return Err(JournalError::Io(e)),
        }
        let conn = Connection::open(&path)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        // Durability matters more than speed here.
        conn.pragma_update(None, "synchronous", "FULL")?;
        Self::init(conn, Some(lock), dir)
    }

    pub fn open_in_memory() -> Result<Self, JournalError> {
        Self::init(Connection::open_in_memory()?, None, None)
    }

    /// Folder of the journal database (`None` in memory). Discovery for an
    /// in-place run excludes it, so backups are never optimized themselves.
    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    fn init(
        conn: Connection,
        lock: Option<std::fs::File>,
        dir: Option<PathBuf>,
    ) -> Result<Self, JournalError> {
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version > JOURNAL_SCHEMA_VERSION {
            return Err(JournalError::NewerSchema(version));
        }
        conn.execute_batch(SCHEMA)?;
        conn.pragma_update(None, "user_version", JOURNAL_SCHEMA_VERSION)?;
        Ok(Self {
            conn: Mutex::new(conn),
            _lock: lock,
            dir,
        })
    }

    fn with<T>(
        &self,
        f: impl FnOnce(&Connection) -> rusqlite::Result<T>,
    ) -> Result<T, JournalError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| JournalError::Io(std::io::Error::other("journal lock poisoned")))?;
        Ok(f(&conn)?)
    }

    fn insert(
        &self,
        source: &Path,
        source_hash: &str,
        output_hash: &str,
    ) -> Result<i64, JournalError> {
        let now = unix_now();
        self.with(|c| {
            c.execute(
                "INSERT INTO ops (created_at, updated_at, source_path, source_hash, output_hash, state)
                 VALUES (?1, ?1, ?2, ?3, ?4, ?5)",
                params![
                    now,
                    source.to_string_lossy(),
                    source_hash,
                    output_hash,
                    OpState::Prepared.as_str()
                ],
            )?;
            Ok(c.last_insert_rowid())
        })
    }

    /// Update the state; `temp`, `backup` and `detail` are kept when `None`.
    fn set(
        &self,
        id: i64,
        state: OpState,
        temp: Option<&Path>,
        backup: Option<&Path>,
        detail: Option<&str>,
    ) -> Result<(), JournalError> {
        let temp = temp.map(|p| p.to_string_lossy().into_owned());
        let backup = backup.map(|p| p.to_string_lossy().into_owned());
        self.with(|c| {
            c.execute(
                "UPDATE ops SET state = ?2, updated_at = ?3,
                    temp_path = COALESCE(?4, temp_path),
                    backup_path = COALESCE(?5, backup_path),
                    detail = COALESCE(?6, detail)
                 WHERE id = ?1",
                params![id, state.as_str(), unix_now(), temp, backup, detail],
            )
            .map(|_| ())
        })
    }

    fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<JournalEntry> {
        Ok(JournalEntry {
            id: r.get(0)?,
            created_at: r.get(1)?,
            updated_at: r.get(2)?,
            source_path: r.get(3)?,
            source_hash: r.get(4)?,
            output_hash: r.get(5)?,
            temp_path: r.get(6)?,
            backup_path: r.get(7)?,
            state: OpState::parse(&r.get::<_, String>(8)?),
            detail: r.get(9)?,
        })
    }

    const COLUMNS: &str = "id, created_at, updated_at, source_path, source_hash, output_hash,
        temp_path, backup_path, state, detail";

    pub fn get(&self, id: i64) -> Result<Option<JournalEntry>, JournalError> {
        self.with(|c| {
            c.query_row(
                &format!("SELECT {} FROM ops WHERE id = ?1", Self::COLUMNS),
                [id],
                Self::row,
            )
            .optional()
        })
    }

    /// Newest entries first.
    pub fn list(&self, limit: usize) -> Result<Vec<JournalEntry>, JournalError> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        self.with(|c| {
            let mut stmt = c.prepare(&format!(
                "SELECT {} FROM ops ORDER BY id DESC LIMIT ?1",
                Self::COLUMNS
            ))?;
            stmt.query_map([limit], Self::row)?.collect()
        })
    }

    /// Forget the backup of an entry (after it was removed by retention).
    fn clear_backup(&self, id: i64, detail: &str) -> Result<(), JournalError> {
        self.with(|c| {
            c.execute(
                "UPDATE ops SET backup_path = NULL, updated_at = ?2, detail = ?3 WHERE id = ?1",
                params![id, unix_now(), detail],
            )
            .map(|_| ())
        })
    }

    /// Finished entries (committed or restored) that still have a backup and
    /// were last updated at or before `cutoff`, oldest first.
    fn prunable(&self, cutoff: i64) -> Result<Vec<JournalEntry>, JournalError> {
        self.with(|c| {
            let mut stmt = c.prepare(&format!(
                "SELECT {} FROM ops
                 WHERE state IN ('committed', 'restored') AND backup_path IS NOT NULL
                   AND updated_at <= ?1
                 ORDER BY id",
                Self::COLUMNS
            ))?;
            stmt.query_map([cutoff], Self::row)?.collect()
        })
    }

    /// Hashes of files that unattended runs must leave alone: outputs that
    /// replaced an original, and originals the user restored or that need
    /// attention.
    pub fn settled_files(&self) -> Result<HashSet<String>, JournalError> {
        self.with(|c| {
            let mut stmt = c.prepare(
                "SELECT output_hash FROM ops
                 WHERE state IN ('committed', 'restored', 'needs_attention')
                 UNION
                 SELECT source_hash FROM ops WHERE state IN ('restored', 'needs_attention')",
            )?;
            stmt.query_map([], |r| r.get(0))?.collect()
        })
    }

    fn unfinished(&self) -> Result<Vec<JournalEntry>, JournalError> {
        self.with(|c| {
            let mut stmt = c.prepare(&format!(
                "SELECT {} FROM ops WHERE state IN ('prepared', 'backed_up', 'staged', 'committing')
                 ORDER BY id",
                Self::COLUMNS
            ))?;
            stmt.query_map([], Self::row)?.collect()
        })
    }
}

/// In-place replacement settings for a batch.
#[derive(Debug)]
pub struct InPlace {
    pub journal: Journal,
    /// Where originals are copied first; `None` disables backups (explicit
    /// user choice).
    pub backup_dir: Option<PathBuf>,
}

impl InPlace {
    /// A restricted client must never settle operations outside its granted roots.
    pub fn scoped_with_backups(store: &crate::SettingsStore) -> Result<Self, JournalError> {
        let journal = Journal::open(&store.journal_path())?;
        if !journal.unfinished()?.is_empty() {
            return Err(JournalError::RecoveryRequired);
        }
        Ok(Self {
            journal,
            backup_dir: Some(store.backup_dir()),
        })
    }

    /// Start with verified local backups and settle any interrupted operation.
    pub fn with_backups(store: &crate::SettingsStore) -> Result<Self, JournalError> {
        let journal = Journal::open(&store.journal_path())?;
        recover(&journal)?;
        Ok(Self {
            journal,
            backup_dir: Some(store.backup_dir()),
        })
    }

    /// Recycle only a verified backup after commit. On refusal the backup
    /// stays in the journal and can still be restored normally.
    pub fn recycle_backup(
        &self,
        path: &Path,
        recycle: impl FnOnce(&Path) -> std::io::Result<()>,
    ) -> Result<(), JournalError> {
        let entry = self.journal.with(|c| {
            c.query_row(
                &format!("SELECT {} FROM ops WHERE backup_path = ?1 AND state = 'committed' ORDER BY id DESC LIMIT 1", Journal::COLUMNS),
                [path.to_string_lossy()],
                Journal::row,
            )
        })?;
        if path.parent().and_then(Path::parent) != self.backup_dir.as_deref()
            || !std::fs::symlink_metadata(path)?.is_file()
            || hash_file(path).as_deref() != Some(entry.source_hash.as_str())
            || hash_file(Path::new(&entry.source_path)).as_deref()
                != Some(entry.output_hash.as_str())
        {
            return Err(std::io::Error::other("backup or output changed before recycling").into());
        }
        recycle(path)?;
        if path.try_exists()? {
            return Err(std::io::Error::other("backup was not recycled").into());
        }
        self.journal
            .clear_backup(entry.id, "backup moved to system trash")?;
        if let Some(parent) = path.parent() {
            let _ = std::fs::remove_dir(parent);
        }
        Ok(())
    }
}

/// A completed replacement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replaced {
    pub journal_id: i64,
    pub backup_path: Option<PathBuf>,
}

/// Steps where tests inject faults.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Prepared,
    BackedUp,
    Staged,
    BeforeRename,
    Renamed,
}

/// An injected fault: an I/O error at that step (normal error handling
/// runs), or a crash (the process stops: no cleanup, no journal update).
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fault {
    Error,
    Crash,
}

pub(crate) trait Faults {
    fn at(&self, step: Step) -> Option<Fault>;
}

struct NoFaults;

impl Faults for NoFaults {
    fn at(&self, _: Step) -> Option<Fault> {
        None
    }
}

enum Abort {
    Fail(WriteFailure),
    /// Simulated crash (tests only): stop without cleanup.
    Crash,
}

impl From<WriteFailure> for Abort {
    fn from(f: WriteFailure) -> Self {
        Self::Fail(f)
    }
}

fn failure(reason: ReasonCode, detail: impl Into<String>) -> WriteFailure {
    WriteFailure {
        reason,
        detail: detail.into(),
    }
}

fn io_failure(context: &str, e: &std::io::Error) -> WriteFailure {
    failure(ReasonCode::WriteFailed, format!("{context}: {e}"))
}

fn journal_failure(e: &JournalError) -> WriteFailure {
    failure(ReasonCode::WriteFailed, e.to_string())
}

/// The entries of the journal at `path`, newest first, for display: read
/// without the writer lock, so that a replacement can start meanwhile, and
/// without creating or initializing anything.
pub fn snapshot(path: &Path) -> Result<Vec<JournalEntry>, JournalError> {
    if !path.try_exists()? {
        return Ok(Vec::new());
    }
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version > JOURNAL_SCHEMA_VERSION {
        return Err(JournalError::NewerSchema(version));
    }
    // A journal that is only now being created may not have its table yet.
    if version == 0 {
        return Ok(Vec::new());
    }
    let mut stmt = conn.prepare(&format!(
        "SELECT {} FROM ops ORDER BY id DESC",
        Journal::COLUMNS
    ))?;
    let entries = stmt.query_map([], Journal::row)?;
    Ok(entries.collect::<rusqlite::Result<_>>()?)
}

/// Whether the file at `path` holds exactly the content with this hash.
pub fn file_holds(path: &Path, hash: &str) -> bool {
    hash_file(path).as_deref() == Some(hash)
}

/// What a file is right now: a save by another program changes it, whether it
/// wrote into the file or renamed a new one over it.
fn stamp(path: &Path) -> std::io::Result<(u64, u64, std::time::SystemTime)> {
    let meta = std::fs::metadata(path)?;
    #[cfg(unix)]
    let file = std::os::unix::fs::MetadataExt::ino(&meta);
    #[cfg(windows)]
    let file = winapi_util::file::information(&std::fs::File::open(path)?)?.file_index();
    #[cfg(not(any(windows, unix)))]
    let file = 0;
    Ok((file, meta.len(), meta.modified()?))
}

fn hash_file(path: &Path) -> Option<String> {
    let mut data = Vec::new();
    std::fs::File::open(path)
        .and_then(|mut f| f.read_to_end(&mut data))
        .ok()?;
    Some(blake3::hash(&data).to_hex().to_string())
}

/// Number of hard links to a file.
#[cfg(windows)]
fn link_count(path: &Path) -> std::io::Result<u64> {
    let file = std::fs::File::open(path)?;
    Ok(winapi_util::file::information(&file)?.number_of_links())
}

#[cfg(unix)]
fn link_count(path: &Path) -> std::io::Result<u64> {
    use std::os::unix::fs::MetadataExt;
    Ok(std::fs::symlink_metadata(path)?.nlink())
}

#[cfg(not(any(windows, unix)))]
fn link_count(_: &Path) -> std::io::Result<u64> {
    Err(std::io::Error::other("hard-link count unavailable"))
}

/// True for network shares (`\\server\share`), including mapped drives once
/// resolved. Replacement there is refused: atomic rename and flush semantics
/// depend on the server.
fn is_network_path(real: &Path) -> bool {
    let s = real.to_string_lossy();
    s.starts_with(r"\\?\UNC\") || (s.starts_with(r"\\") && !s.starts_with(r"\\?\"))
}

/// Refuse sources that cannot be replaced safely.
fn check_source(source: &Path) -> Result<PathBuf, WriteFailure> {
    let unsupported = |detail: &str| failure(ReasonCode::UnsupportedOperation, detail);
    let meta = std::fs::symlink_metadata(source).map_err(|e| io_failure("source", &e))?;
    if !meta.file_type().is_file() {
        return Err(unsupported("in-place replacement needs a regular file"));
    }
    if meta.permissions().readonly() {
        return Err(unsupported("the original is read-only"));
    }
    match link_count(source) {
        Ok(1) => {}
        Ok(_) => {
            return Err(unsupported(
                "the original has several hard links; replacing it would split them",
            ));
        }
        Err(e) => return Err(io_failure("hard-link check", &e)),
    }
    let real = std::fs::canonicalize(source).map_err(|e| io_failure("source", &e))?;
    if is_network_path(&real) {
        return Err(unsupported(
            "in-place replacement is not supported on network shares",
        ));
    }
    Ok(real)
}

fn sync_file(path: &Path) -> std::io::Result<()> {
    std::fs::OpenOptions::new()
        .write(true)
        .open(path)?
        .sync_all()
}

/// Give `temp` the original's modification (and, on Windows, creation) time.
fn copy_times(from: &std::fs::Metadata, temp: &Path) -> std::io::Result<()> {
    let mut times = std::fs::FileTimes::new();
    if let Ok(m) = from.modified() {
        times = times.set_modified(m);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileTimesExt;
        if let Ok(c) = from.created() {
            times = times.set_created(c);
        }
    }
    let f = std::fs::OpenOptions::new().write(true).open(temp)?;
    f.set_times(times)?;
    f.sync_all()
}

#[cfg(unix)]
fn sync_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::File::open(dir)?.sync_all()
}

#[cfg(not(unix))]
fn sync_dir(_: &Path) -> std::io::Result<()> {
    // NTFS journals the rename itself; directories cannot be flushed via std.
    Ok(())
}

/// Remove a temporary file this module created (recorded in the journal and
/// carrying our prefix). Never touches other files.
/// Copy `from` to a new file `to`; fails if `to` exists.
fn copy_new(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut src = std::fs::File::open(from)?;
    let mut dst = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(to)?;
    std::io::copy(&mut src, &mut dst)?;
    dst.flush()
}

fn remove_temp(temp: &Path) {
    let ours = temp
        .file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with(TEMP_PREFIX));
    if ours {
        let _ = std::fs::remove_file(temp);
    }
}

/// Replace `source` with `bytes`, where `original` is the content that was
/// read and optimized. `precommit` runs right before the commit (source
/// unchanged, not cancelled).
pub fn replace_in_place(
    inp: &InPlace,
    source: &Path,
    original: &[u8],
    bytes: &[u8],
    precommit: impl FnOnce() -> Result<(), WriteFailure>,
) -> Result<Replaced, WriteFailure> {
    match run(inp, source, original, bytes, precommit, &NoFaults) {
        Ok(r) => Ok(r),
        Err(Abort::Fail(f)) => Err(f),
        Err(Abort::Crash) => Err(failure(ReasonCode::WriteFailed, "interrupted")),
    }
}

fn run(
    inp: &InPlace,
    source: &Path,
    original: &[u8],
    bytes: &[u8],
    precommit: impl FnOnce() -> Result<(), WriteFailure>,
    faults: &dyn Faults,
) -> Result<Replaced, Abort> {
    if bytes.len() >= original.len() {
        return Err(failure(
            ReasonCode::InsufficientSavings,
            "an in-place result must be strictly smaller than the original",
        )
        .into());
    }
    let source = check_source(source)?;
    let meta = std::fs::metadata(&source).map_err(|e| io_failure("source", &e))?;
    let source_hash = blake3::hash(original).to_hex().to_string();
    let output_hash = blake3::hash(bytes).to_hex().to_string();
    let id = inp
        .journal
        .insert(&crate::paths::simplify(&source), &source_hash, &output_hash)
        .map_err(|e| journal_failure(&e))?;

    // Failure before the rename: settle (deletes our temp file and a backup
    // that is no longer needed) and report the original error.
    let fail = |f: WriteFailure| -> Abort {
        let _ = settle(&inp.journal, id, Some(&f.detail));
        Abort::Fail(f)
    };
    let step = |s: Step| -> Result<(), Abort> {
        match faults.at(s) {
            None => Ok(()),
            Some(Fault::Crash) => Err(Abort::Crash),
            Some(Fault::Error) => Err(fail(failure(
                ReasonCode::WriteFailed,
                format!("injected I/O error at {s:?}"),
            ))),
        }
    };
    step(Step::Prepared)?;

    // 2. Backup.
    let mut backup_path = None;
    if let Some(dir) = &inp.backup_dir {
        let name = source.file_name().unwrap_or_default();
        // A fresh folder per operation (never an existing one, even if the
        // journal was recreated and ids repeat), recorded before any copy.
        let folder = std::fs::create_dir_all(dir)
            .and_then(|()| {
                tempfile::Builder::new()
                    .prefix(&format!("{id}-"))
                    .rand_bytes(6)
                    .tempdir_in(dir)
            })
            .map(tempfile::TempDir::keep)
            .map_err(|e| fail(io_failure("backup", &e)))?;
        let path = folder.join(name);
        inp.journal
            .set(id, OpState::Prepared, None, Some(&path), None)
            .map_err(|e| fail(journal_failure(&e)))?;
        let made = copy_new(&source, &path)
            .and_then(|()| sync_file(&path))
            .and_then(|()| sync_dir(&folder))
            .and_then(|()| sync_dir(dir))
            .map_err(|e| io_failure("backup", &e));
        if let Err(f) = made {
            return Err(fail(f));
        }
        if hash_file(&path).as_deref() != Some(source_hash.as_str()) {
            return Err(fail(failure(
                ReasonCode::WriteFailed,
                "backup does not match the original; nothing was replaced",
            )));
        }
        inp.journal
            .set(id, OpState::BackedUp, None, None, None)
            .map_err(|e| fail(journal_failure(&e)))?;
        backup_path = Some(path);
        step(Step::BackedUp)?;
    }

    // 3. Stage the output next to the original (same volume).
    let dir = source
        .parent()
        .ok_or_else(|| fail(failure(ReasonCode::PathNotAllowed, "no parent folder")))?;
    let mut tmp = tempfile::Builder::new()
        .prefix(TEMP_PREFIX)
        .tempfile_in(dir)
        .map_err(|e| fail(io_failure("temporary file", &e)))?;
    let temp = tmp.path().to_path_buf();
    inp.journal
        .set(id, OpState::Staged, Some(&temp), None, None)
        .map_err(|e| fail(journal_failure(&e)))?;
    let written = tmp
        .write_all(bytes)
        .and_then(|()| tmp.flush())
        .and_then(|()| tmp.as_file().sync_all())
        .map_err(|e| io_failure("temporary file", &e));
    // From here the journal owns the temporary file's lifetime.
    let _ = tmp.into_temp_path().keep();
    written.map_err(fail)?;
    if hash_file(&temp).as_deref() != Some(output_hash.as_str()) {
        return Err(fail(failure(
            ReasonCode::WriteFailed,
            "written bytes differ from validated output",
        )));
    }
    copy_times(&meta, &temp).map_err(|e| fail(io_failure("file times", &e)))?;
    step(Step::Staged)?;

    // 4. Pre-commit check.
    precommit().map_err(fail)?;

    // 5. Commit.
    inp.journal
        .set(id, OpState::Committing, None, None, None)
        .map_err(|e| fail(journal_failure(&e)))?;
    step(Step::BeforeRename)?;
    if let Err(e) = std::fs::rename(&temp, &source) {
        return Err(fail(io_failure("replace", &e)));
    }
    let _ = sync_dir(dir);
    match faults.at(Step::Renamed) {
        None => {}
        Some(Fault::Crash) => return Err(Abort::Crash),
        Some(Fault::Error) => {
            let state = settle(&inp.journal, id, Some("injected I/O error after rename"));
            return Err(Abort::Fail(failure(
                ReasonCode::WriteFailed,
                format!("injected I/O error after rename (settled as {state:?})"),
            )));
        }
    }

    // 6. Verify what is now under the original name.
    if hash_file(&source).as_deref() == Some(output_hash.as_str()) {
        inp.journal
            .set(id, OpState::Committed, None, None, None)
            .map_err(|e| Abort::Fail(journal_failure(&e)))?;
        Ok(Replaced {
            journal_id: id,
            backup_path,
        })
    } else {
        let _ = settle(
            &inp.journal,
            id,
            Some("the replaced file does not match the validated output"),
        );
        Err(Abort::Fail(failure(
            ReasonCode::WriteFailed,
            "the replaced file does not match the validated output",
        )))
    }
}

/// Decide the outcome of one unfinished operation from the files on disk.
fn settle(journal: &Journal, id: i64, detail: Option<&str>) -> OpState {
    let Ok(Some(e)) = journal.get(id) else {
        return OpState::NeedsAttention;
    };
    if !e.state.is_unfinished() {
        return e.state;
    }
    let source = Path::new(&e.source_path);
    let current = hash_file(source);
    let temp = e.temp_path.as_deref().map(Path::new);
    let backup = e.backup_path.as_deref().map(Path::new);
    let state = if current.as_deref() == Some(e.output_hash.as_str()) {
        // The rename happened: the output is in place, the backup stays.
        OpState::Committed
    } else if current.as_deref() == Some(e.source_hash.as_str()) {
        // The original is intact under its own name: the backup copy is not
        // needed.
        // Only a verified copy of that same original is deleted.
        if let Some(b) = backup
            && hash_file(b).as_deref() == Some(e.source_hash.as_str())
        {
            let _ = std::fs::remove_file(b);
            if let Some(parent) = b.parent() {
                let _ = std::fs::remove_dir(parent);
            }
        }
        OpState::RolledBack
    } else if e.state == OpState::Committing {
        // Neither the original nor the output: keep every file.
        OpState::NeedsAttention
    } else {
        // Never renamed (the file was changed by someone else): keep the
        // backup of what was optimized, nothing was replaced.
        OpState::RolledBack
    };
    // The temporary file only ever holds output bytes, never the only copy
    // of an original; remove it unless the original name is missing.
    if let Some(t) = temp
        && (current.is_some() || state != OpState::NeedsAttention)
    {
        remove_temp(t);
    }
    let _ = journal.set(id, state, None, None, detail);
    state
}

/// Settle every unfinished operation (after a crash or power loss). Returns
/// the operations that were settled, with their new state.
pub fn recover(journal: &Journal) -> Result<Vec<JournalEntry>, JournalError> {
    let mut settled = Vec::new();
    for e in journal.unfinished()? {
        settle(journal, e.id, Some("settled by recovery"));
        if let Some(updated) = journal.get(e.id)? {
            settled.push(updated);
        }
    }
    Ok(settled)
}

/// Put the backed-up original back. Refused unless the file still holds the
/// output that replaced it. A save that lands between the last check and the
/// rename right after it is the one edit this cannot see.
pub fn restore(journal: &Journal, id: i64) -> Result<JournalEntry, WriteFailure> {
    restore_checked(journal, id, || {})
}

/// [`restore`], with `checked` run after the last content check (tests save
/// the file there).
fn restore_checked(
    journal: &Journal,
    id: i64,
    checked: impl FnOnce(),
) -> Result<JournalEntry, WriteFailure> {
    let e = journal
        .get(id)
        .map_err(|e| journal_failure(&e))?
        .ok_or_else(|| failure(ReasonCode::UnsupportedOperation, "no such journal entry"))?;
    if e.state != OpState::Committed {
        return Err(failure(
            ReasonCode::UnsupportedOperation,
            format!("entry is {}, not committed", e.state.as_str()),
        ));
    }
    let backup = e.backup_path.as_deref().map(PathBuf::from).ok_or_else(|| {
        failure(
            ReasonCode::UnsupportedOperation,
            "no backup (none was made, or it was removed by retention)",
        )
    })?;
    let source = PathBuf::from(&e.source_path);
    let restored = |journal: &Journal| -> Result<JournalEntry, WriteFailure> {
        journal
            .set(
                id,
                OpState::Restored,
                None,
                None,
                Some("restored from backup"),
            )
            .map_err(|e| journal_failure(&e))?;
        journal
            .get(id)
            .map_err(|e| journal_failure(&e))?
            .ok_or_else(|| failure(ReasonCode::WriteFailed, "journal entry vanished"))
    };
    let current = hash_file(&source);
    if current.as_deref() == Some(e.source_hash.as_str()) {
        // An earlier restore put the original back but stopped before the
        // journal recorded it.
        return restored(journal);
    }
    if current.as_deref() != Some(e.output_hash.as_str()) {
        return Err(failure(
            ReasonCode::SourceChanged,
            "the file changed after it was replaced; restore it by hand from the backup",
        ));
    }
    let mut original = Vec::new();
    std::fs::File::open(&backup)
        .and_then(|mut f| f.read_to_end(&mut original))
        .map_err(|e| io_failure("backup", &e))?;
    if blake3::hash(&original).to_hex().as_str() != e.source_hash {
        return Err(failure(
            ReasonCode::WriteFailed,
            "the backup does not match the recorded original",
        ));
    }
    let dir = source
        .parent()
        .ok_or_else(|| failure(ReasonCode::PathNotAllowed, "no parent folder"))?;
    let meta = std::fs::metadata(&source).map_err(|e| io_failure("source", &e))?;
    let mut tmp = tempfile::Builder::new()
        .prefix(TEMP_PREFIX)
        .tempfile_in(dir)
        .map_err(|e| io_failure("temporary file", &e))?;
    tmp.write_all(&original)
        .and_then(|()| tmp.flush())
        .and_then(|()| tmp.as_file().sync_all())
        .map_err(|e| io_failure("temporary file", &e))?;
    copy_times(&meta, tmp.path()).map_err(|e| io_failure("file times", &e))?;
    if hash_file(tmp.path()).as_deref() != Some(e.source_hash.as_str()) {
        return Err(failure(
            ReasonCode::WriteFailed,
            "the staged original does not match the backup; nothing was restored",
        ));
    }
    // Last check right before overwriting. Reading a large file takes a
    // while, so a save made meanwhile is looked for once more after it.
    let changed = || {
        failure(
            ReasonCode::SourceChanged,
            "the file changed during restore; nothing was restored",
        )
    };
    let before = stamp(&source).map_err(|e| io_failure("source", &e))?;
    if hash_file(&source).as_deref() != Some(e.output_hash.as_str()) {
        return Err(changed());
    }
    checked();
    if stamp(&source).map_err(|e| io_failure("source", &e))? != before {
        return Err(changed());
    }
    tmp.persist(&source)
        .map_err(|e| io_failure("restore", &e.error))?;
    let _ = sync_dir(dir);
    if hash_file(&source).as_deref() != Some(e.source_hash.as_str()) {
        return Err(failure(
            ReasonCode::WriteFailed,
            "the restored file does not match the backup",
        ));
    }
    restored(journal)
}

/// Apply automatic retention to an open journal. Zero disables cleanup.
pub fn apply_backup_retention(
    journal: &Journal,
    days: u32,
    now: i64,
) -> Result<PruneReport, JournalError> {
    if days == 0 {
        return Ok(PruneReport::default());
    }
    let report = prune_backups(journal, i64::from(days) * 86_400, now)?;
    if !report.kept.is_empty() {
        tracing::warn!(
            count = report.kept.len(),
            "automatic retention kept backups that could not be verified or removed"
        );
    }
    Ok(report)
}

/// Result of [`prune_backups`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PruneReport {
    /// Entries whose backup was deleted.
    pub removed: Vec<i64>,
    /// Bytes freed.
    pub freed_bytes: u64,
    /// Entries whose backup file was already gone (the journal now says so).
    pub missing: Vec<i64>,
    /// Entries whose backup was kept because it no longer matches the
    /// recorded original or could not be read or deleted.
    pub kept: Vec<i64>,
}

/// Delete the backups of replacements that finished (committed or restored)
/// at least `older_than_secs` before `now`. A backup is deleted only when its
/// content still hashes to the recorded original, so nothing else is ever
/// removed. Unfinished, rolled-back and needs-attention entries keep their
/// backups. Run [`recover`] first so that interrupted operations are settled.
pub fn prune_backups(
    journal: &Journal,
    older_than_secs: i64,
    now: i64,
) -> Result<PruneReport, JournalError> {
    let mut report = PruneReport::default();
    for e in journal.prunable(now.saturating_sub(older_than_secs))? {
        let Some(path) = e.backup_path.as_deref().map(Path::new) else {
            continue;
        };
        let meta = match std::fs::symlink_metadata(path) {
            Ok(m) => m,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                journal.clear_backup(e.id, "backup missing when pruned")?;
                report.missing.push(e.id);
                continue;
            }
            Err(_) => {
                report.kept.push(e.id);
                continue;
            }
        };
        if !meta.is_file() || hash_file(path).as_deref() != Some(e.source_hash.as_str()) {
            report.kept.push(e.id);
            continue;
        }
        // The photo must still hold what the operation left there (the
        // output, or the original after a restore). A photo that was later
        // deleted, edited or damaged keeps its backup: it may be the last
        // readable copy.
        let expected = if e.state == OpState::Restored {
            &e.source_hash
        } else {
            &e.output_hash
        };
        if hash_file(Path::new(&e.source_path)).as_deref() != Some(expected.as_str()) {
            report.kept.push(e.id);
            continue;
        }
        if std::fs::remove_file(path).is_err() {
            report.kept.push(e.id);
            continue;
        }
        if let Some(parent) = path.parent() {
            // Only removes the per-entry folder when it is empty.
            let _ = std::fs::remove_dir(parent);
        }
        journal.clear_backup(e.id, "backup removed by retention")?;
        report.freed_bytes += meta.len();
        report.removed.push(e.id);
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGINAL: &[u8] = b"original jpeg bytes, a little longer than the output";
    const OUTPUT: &[u8] = b"smaller output bytes";

    struct Setup {
        _dir: tempfile::TempDir,
        source: PathBuf,
        inp: InPlace,
    }

    fn setup(backups: bool) -> Setup {
        let dir = tempfile::tempdir().expect("tmp");
        let photos = dir.path().join("photos");
        std::fs::create_dir(&photos).expect("mkdir");
        let source = photos.join("a.jpg");
        std::fs::write(&source, ORIGINAL).expect("write");
        let inp = InPlace {
            journal: Journal::open(&dir.path().join("cfg").join(JOURNAL_FILE_NAME))
                .expect("journal"),
            backup_dir: backups.then(|| dir.path().join("cfg").join(BACKUP_DIR_NAME)),
        };
        Setup {
            _dir: dir,
            source,
            inp,
        }
    }

    struct At(Step, Fault);

    impl Faults for At {
        fn at(&self, step: Step) -> Option<Fault> {
            (step == self.0).then_some(self.1)
        }
    }

    fn run_with(s: &Setup, faults: &dyn Faults) -> Result<Replaced, Abort> {
        run(&s.inp, &s.source, ORIGINAL, OUTPUT, || Ok(()), faults)
    }

    fn temps_in(dir: &Path) -> usize {
        std::fs::read_dir(dir)
            .expect("ls")
            .filter(|e| {
                e.as_ref()
                    .is_ok_and(|e| e.file_name().to_string_lossy().starts_with(TEMP_PREFIX))
            })
            .count()
    }

    /// SAFE-02 invariant: a valid original exists (under its name or as a
    /// verified backup), and the file under the original name is either the
    /// original or the validated output.
    fn assert_safe(s: &Setup) {
        let current = std::fs::read(&s.source).expect("source readable");
        assert!(
            current == ORIGINAL || current == OUTPUT,
            "unvalidated bytes under the original name"
        );
        if current == OUTPUT {
            let e = &s.inp.journal.list(1).expect("list")[0];
            if s.inp.backup_dir.is_some() {
                let backup = e.backup_path.as_deref().expect("backup recorded");
                assert_eq!(std::fs::read(backup).expect("backup"), ORIGINAL);
            }
        }
    }

    #[test]
    fn recycling_requires_an_intact_pair_and_clears_the_journal_only_on_success() {
        let s = setup(true);
        let r = replace_in_place(&s.inp, &s.source, ORIGINAL, OUTPUT, || Ok(())).expect("commit");
        let backup = r.backup_path.expect("backup");
        let entry = || {
            s.inp
                .journal
                .get(r.journal_id)
                .expect("journal")
                .expect("entry")
        };
        let destination = s._dir.path().join("recycled.jpg");
        let recycle = |path: &Path| std::fs::rename(path, &destination);
        std::fs::write(&s.source, b"later edit").expect("edit");
        assert!(s.inp.recycle_backup(&backup, recycle).is_err());
        std::fs::write(&s.source, OUTPUT).expect("undo edit");
        assert!(
            s.inp
                .recycle_backup(&backup, |_| Err(std::io::Error::other("unavailable")))
                .is_err()
        );
        assert!(entry().backup_path.is_some());
        assert_eq!(std::fs::read(&backup).expect("retained"), ORIGINAL);
        s.inp.recycle_backup(&backup, recycle).expect("recycle");
        assert!(entry().backup_path.is_none());
        assert_eq!(std::fs::read(destination).expect("recycled"), ORIGINAL);
        assert_eq!(std::fs::read(&s.source).expect("source"), OUTPUT);
    }

    #[test]
    fn replaces_with_verified_backup_and_keeps_times() {
        let s = setup(true);
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000);
        std::fs::File::options()
            .write(true)
            .open(&s.source)
            .and_then(|f| f.set_modified(old))
            .expect("times");
        let r = replace_in_place(&s.inp, &s.source, ORIGINAL, OUTPUT, || Ok(())).expect("ok");
        assert_eq!(std::fs::read(&s.source).expect("r"), OUTPUT);
        let backup = r.backup_path.expect("backup");
        assert_eq!(std::fs::read(&backup).expect("b"), ORIGINAL);
        let modified = std::fs::metadata(&s.source)
            .and_then(|m| m.modified())
            .expect("m");
        assert_eq!(modified, old);
        let e = s.inp.journal.get(r.journal_id).expect("get").expect("row");
        assert_eq!(e.state, OpState::Committed);
        assert_eq!(temps_in(s.source.parent().expect("dir")), 0);
        // Restore puts the original back and records it.
        let restored = restore(&s.inp.journal, r.journal_id).expect("restore");
        assert_eq!(restored.state, OpState::Restored);
        assert_eq!(std::fs::read(&s.source).expect("r"), ORIGINAL);
        assert!(restore(&s.inp.journal, r.journal_id).is_err(), "only once");
    }

    /// Retention deletes only old backups of finished replacements whose
    /// content is still the recorded original; restore then reports that no
    /// backup exists.
    #[test]
    fn prune_removes_only_old_verified_backups() {
        let s = setup(true);
        let photos = s.source.parent().expect("dir").to_path_buf();
        let mut ids = Vec::new();
        for name in ["a.jpg", "b.jpg", "c.jpg", "d.jpg"] {
            let src = photos.join(name);
            std::fs::write(&src, ORIGINAL).expect("write");
            let r = replace_in_place(&s.inp, &src, ORIGINAL, OUTPUT, || Ok(())).expect("ok");
            ids.push((r.journal_id, r.backup_path.expect("backup")));
        }
        // b: backup altered after the fact; c: backup deleted by hand.
        std::fs::write(&ids[1].1, b"something else").expect("tamper");
        std::fs::remove_file(&ids[2].1).expect("rm");
        // d: an unfinished entry is never pruned.
        s.inp
            .journal
            .set(ids[3].0, OpState::Committing, None, None, None)
            .expect("set");
        let now = unix_now();

        // Nothing is old enough yet.
        let none = prune_backups(&s.inp.journal, 3600, now).expect("prune");
        assert_eq!(none, PruneReport::default());

        let report = prune_backups(&s.inp.journal, 0, now + 1).expect("prune");
        assert_eq!(report.removed, vec![ids[0].0]);
        assert_eq!(report.freed_bytes, ORIGINAL.len() as u64);
        assert_eq!(report.missing, vec![ids[2].0]);
        assert_eq!(report.kept, vec![ids[1].0]);
        assert!(!ids[0].1.exists());
        assert!(
            !ids[0].1.parent().expect("p").exists(),
            "empty folder removed"
        );
        assert!(ids[1].1.exists(), "altered backup kept");
        assert!(ids[3].1.exists(), "unfinished entry keeps its backup");
        let e = s.inp.journal.get(ids[0].0).expect("get").expect("row");
        assert_eq!((e.state, e.backup_path), (OpState::Committed, None));
        let err = restore(&s.inp.journal, ids[0].0).expect_err("no backup");
        assert_eq!(err.reason, ReasonCode::UnsupportedOperation);
        // Files under the original names are untouched.
        assert_eq!(std::fs::read(photos.join("a.jpg")).expect("a"), OUTPUT);
        // A second run finds only the kept one again.
        let again = prune_backups(&s.inp.journal, 0, now + 1).expect("prune");
        assert_eq!((again.removed.len(), again.kept), (0, vec![ids[1].0]));
    }

    /// Review finding: a photo deleted or edited after replacement keeps
    /// its backup, which may be the last readable copy.
    #[test]
    fn prune_keeps_the_backup_of_a_photo_that_changed_or_vanished() {
        let s = setup(true);
        let photos = s.source.parent().expect("dir").to_path_buf();
        let mut ids = Vec::new();
        for name in ["a.jpg", "b.jpg", "c.jpg"] {
            let src = photos.join(name);
            std::fs::write(&src, ORIGINAL).expect("write");
            let r = replace_in_place(&s.inp, &src, ORIGINAL, OUTPUT, || Ok(())).expect("ok");
            ids.push(r);
        }
        std::fs::remove_file(photos.join("a.jpg")).expect("rm");
        std::fs::write(photos.join("b.jpg"), b"edited later").expect("edit");
        let report = prune_backups(&s.inp.journal, 0, unix_now() + 1).expect("prune");
        assert_eq!(report.removed, vec![ids[2].journal_id]);
        assert_eq!(report.kept, vec![ids[0].journal_id, ids[1].journal_id]);
        for r in &ids[..2] {
            let b = r.backup_path.as_deref().expect("backup");
            assert_eq!(std::fs::read(b).expect("kept"), ORIGINAL);
        }
    }

    #[test]
    fn automatic_retention_only_removes_old_completed_backups_when_enabled() {
        let s = setup(true);
        let photos = s.source.parent().expect("photos folder");
        let make_backup = |name| {
            let source = photos.join(name);
            std::fs::write(&source, ORIGINAL).expect("fixture");
            let replaced =
                replace_in_place(&s.inp, &source, ORIGINAL, OUTPUT, || Ok(())).expect("replace");
            (replaced.journal_id, replaced.backup_path.expect("backup"))
        };
        let (old_id, old) = make_backup("old.jpg");
        let (_, recent) = make_backup("recent.jpg");
        let (pending_id, pending) = make_backup("pending.jpg");
        let (attention_id, attention) = make_backup("attention.jpg");
        let journal = &s.inp.journal;
        journal
            .set(pending_id, OpState::Committing, None, None, None)
            .expect("mark incomplete");
        journal
            .set(attention_id, OpState::NeedsAttention, None, None, None)
            .expect("mark recovery pending");
        let now = unix_now();
        journal
            .with(|conn| {
                conn.execute(
                    "UPDATE ops SET updated_at = ?1 WHERE id IN (?2, ?3, ?4)",
                    params![now - 2 * 86_400, old_id, pending_id, attention_id],
                )
            })
            .expect("age entries");

        assert_eq!(
            apply_backup_retention(journal, 0, now).expect("disabled retention"),
            PruneReport::default()
        );
        assert!(old.is_file());
        let report = apply_backup_retention(journal, 1, now).expect("enabled retention");
        assert_eq!(report.removed, vec![old_id]);
        assert!(!old.exists());
        for kept in [recent, pending, attention] {
            assert_eq!(std::fs::read(kept).expect("kept backup"), ORIGINAL);
        }
    }

    /// Review finding: two processes must not use one journal at once
    /// (recovery in one would settle the other's live operation).
    #[test]
    fn a_second_journal_on_the_same_file_is_refused_until_the_first_closes() {
        let dir = tempfile::tempdir().expect("tmp");
        let path = dir.path().join("cfg").join(JOURNAL_FILE_NAME);
        let first = Journal::open(&path).expect("first");
        assert!(matches!(Journal::open(&path), Err(JournalError::Busy)));
        assert_eq!(first.dir(), Some(dir.path().join("cfg").as_path()));
        drop(first);
        Journal::open(&path).expect("reopened after close");
    }

    /// Review finding: a recreated journal reuses ids; an earlier backup
    /// must never be overwritten or deleted by a later operation.
    #[test]
    fn backups_never_reuse_a_folder_and_rollback_deletes_only_its_own_copy() {
        let s = setup(true);
        let first = replace_in_place(&s.inp, &s.source, ORIGINAL, OUTPUT, || Ok(()))
            .expect("first")
            .backup_path
            .expect("backup");
        // Same id again from a fresh database, same file name, different
        // original; this one fails before the rename and rolls back.
        let cfg = s
            .inp
            .backup_dir
            .as_deref()
            .expect("dir")
            .parent()
            .expect("cfg");
        let fresh = InPlace {
            journal: Journal::open_in_memory().expect("journal"),
            backup_dir: s.inp.backup_dir.clone(),
        };
        let other: &[u8] = b"another original, also longer than the output bytes";
        std::fs::write(&s.source, other).expect("write");
        let err = replace_in_place(&fresh, &s.source, other, OUTPUT, || {
            Err(failure(ReasonCode::SourceChanged, "simulated"))
        })
        .expect_err("precommit fails");
        assert_eq!(err.reason, ReasonCode::SourceChanged);
        assert_eq!(std::fs::read(&first).expect("first backup kept"), ORIGINAL);
        assert_eq!(std::fs::read(&s.source).expect("src"), other);
        assert!(cfg.exists());

        // A recorded backup path that holds something else is not deleted
        // when an operation rolls back.
        let e = fresh.journal.list(1).expect("list")[0].clone();
        let foreign = s.source.with_file_name("foreign.bin");
        std::fs::write(&foreign, b"not a copy of the original").expect("write");
        let id = fresh
            .journal
            .insert(&s.source, &e.source_hash, &e.output_hash)
            .expect("insert");
        fresh
            .journal
            .set(id, OpState::BackedUp, None, Some(&foreign), None)
            .expect("set");
        assert_eq!(settle(&fresh.journal, id, None), OpState::RolledBack);
        assert!(foreign.exists(), "foreign file kept");
    }

    /// A save that another program finishes while the restore makes its last
    /// check is kept.
    #[test]
    fn restore_keeps_a_save_made_during_the_last_check() {
        for renamed_over in [false, true] {
            let s = setup(true);
            let r = replace_in_place(&s.inp, &s.source, ORIGINAL, OUTPUT, || Ok(())).expect("ok");
            // As long as the output, so that only the file itself tells.
            let edited = vec![b'x'; OUTPUT.len()];
            let err = restore_checked(&s.inp.journal, r.journal_id, || {
                if renamed_over {
                    let next = s.source.with_file_name("next.tmp");
                    std::fs::write(&next, &edited).expect("write");
                    std::fs::rename(&next, &s.source).expect("rename");
                } else {
                    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(2);
                    std::fs::write(&s.source, &edited).expect("write");
                    std::fs::File::options()
                        .write(true)
                        .open(&s.source)
                        .and_then(|f| f.set_modified(later))
                        .expect("time");
                }
            })
            .expect_err("changed");
            assert_eq!(err.reason, ReasonCode::SourceChanged);
            assert_eq!(std::fs::read(&s.source).expect("src"), edited);
            assert_eq!(temps_in(s.source.parent().expect("dir")), 0);
            let e = s.inp.journal.get(r.journal_id).expect("get").expect("row");
            assert_eq!(e.state, OpState::Committed);
        }
    }

    #[test]
    fn a_snapshot_reads_beside_the_writer_and_creates_nothing() {
        let dir = tempfile::tempdir().expect("tmp");
        let path = dir.path().join("cfg").join(JOURNAL_FILE_NAME);
        assert!(snapshot(&path).expect("absent").is_empty());
        assert!(!path.parent().expect("cfg").exists());

        let s = setup(true);
        let path = s.inp.journal.dir().expect("dir").join(JOURNAL_FILE_NAME);
        let r = replace_in_place(&s.inp, &s.source, ORIGINAL, OUTPUT, || Ok(())).expect("ok");
        // The writer still holds its lock.
        let seen = snapshot(&path).expect("held");
        assert_eq!(seen.len(), 1);
        assert_eq!(
            (seen[0].id, seen[0].state),
            (r.journal_id, OpState::Committed)
        );
        // And after it closed, when no write-ahead log is left.
        drop(s.inp);
        assert_eq!(snapshot(&path).expect("closed").len(), 1);
    }

    /// Review finding: a restore interrupted after the rename completes on
    /// the next attempt instead of being refused forever.
    #[test]
    fn restore_interrupted_before_the_journal_update_completes_on_retry() {
        let s = setup(true);
        let r = replace_in_place(&s.inp, &s.source, ORIGINAL, OUTPUT, || Ok(())).expect("ok");
        // Simulate: the original is back under its name, the row still says
        // committed.
        std::fs::write(&s.source, ORIGINAL).expect("write");
        let e = restore(&s.inp.journal, r.journal_id).expect("completes");
        assert_eq!(e.state, OpState::Restored);
        assert_eq!(std::fs::read(&s.source).expect("src"), ORIGINAL);
    }

    #[test]
    fn refuses_unsafe_sources_and_non_smaller_output() {
        let s = setup(true);
        let err = replace_in_place(&s.inp, &s.source, ORIGINAL, ORIGINAL, || Ok(()))
            .expect_err("same size");
        assert_eq!(err.reason, ReasonCode::InsufficientSavings);
        // Read-only original.
        let mut perms = std::fs::metadata(&s.source).expect("m").permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&s.source, perms.clone()).expect("ro");
        let err = replace_in_place(&s.inp, &s.source, ORIGINAL, OUTPUT, || Ok(()))
            .expect_err("read-only");
        assert_eq!(err.reason, ReasonCode::UnsupportedOperation);
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        std::fs::set_permissions(&s.source, perms).expect("rw");
        // Hard-linked original.
        let link = s.source.with_file_name("b.jpg");
        std::fs::hard_link(&s.source, &link).expect("link");
        let err = replace_in_place(&s.inp, &s.source, ORIGINAL, OUTPUT, || Ok(()))
            .expect_err("hard link");
        assert_eq!(err.reason, ReasonCode::UnsupportedOperation);
        assert_eq!(std::fs::read(&s.source).expect("r"), ORIGINAL);
        // Nothing was journaled for refused files.
        assert!(s.inp.journal.list(10).expect("list").is_empty());
    }

    #[test]
    fn precommit_failure_rolls_back_and_removes_backup_and_temp() {
        let s = setup(true);
        let err = replace_in_place(&s.inp, &s.source, ORIGINAL, OUTPUT, || {
            Err(failure(ReasonCode::Cancelled, "cancelled before commit"))
        })
        .expect_err("cancel");
        assert_eq!(err.reason, ReasonCode::Cancelled);
        assert_eq!(std::fs::read(&s.source).expect("r"), ORIGINAL);
        let e = &s.inp.journal.list(1).expect("list")[0];
        assert_eq!(e.state, OpState::RolledBack);
        assert!(!Path::new(e.backup_path.as_deref().expect("b")).exists());
        assert_eq!(temps_in(s.source.parent().expect("dir")), 0);
    }

    #[test]
    fn source_changed_keeps_the_backup_of_what_was_optimized() {
        let s = setup(true);
        let edited = b"edited by someone else meanwhile";
        let err = replace_in_place(&s.inp, &s.source, ORIGINAL, OUTPUT, || {
            std::fs::write(&s.source, edited).expect("edit");
            Err(failure(ReasonCode::SourceChanged, "changed"))
        })
        .expect_err("changed");
        assert_eq!(err.reason, ReasonCode::SourceChanged);
        assert_eq!(std::fs::read(&s.source).expect("r"), edited);
        let e = &s.inp.journal.list(1).expect("list")[0];
        assert_eq!(e.state, OpState::RolledBack);
        assert_eq!(
            std::fs::read(e.backup_path.as_deref().expect("b")).expect("backup"),
            ORIGINAL
        );
    }

    /// SAFE-01/SAFE-02: an I/O error or a crash at every step leaves a valid
    /// original, and recovery settles the journal without losing it.
    #[test]
    fn faults_and_crashes_at_every_step_are_recoverable() {
        let steps = [
            Step::Prepared,
            Step::BackedUp,
            Step::Staged,
            Step::BeforeRename,
            Step::Renamed,
        ];
        for backups in [true, false] {
            for step in steps {
                if step == Step::BackedUp && !backups {
                    continue;
                }
                for fault in [Fault::Error, Fault::Crash] {
                    let s = setup(backups);
                    let res = run_with(&s, &At(step, fault));
                    assert!(res.is_err(), "{step:?} {fault:?}");
                    assert_safe(&s);
                    let settled = recover(&s.inp.journal).expect("recover");
                    let e = &s.inp.journal.list(1).expect("list")[0];
                    let current = std::fs::read(&s.source).expect("source");
                    let ctx = format!("backups={backups} {step:?} {fault:?} -> {:?}", e.state);
                    if step == Step::Renamed {
                        assert_eq!(current, OUTPUT, "{ctx}");
                        assert_eq!(e.state, OpState::Committed, "{ctx}");
                    } else {
                        assert_eq!(current, ORIGINAL, "{ctx}");
                        assert_eq!(e.state, OpState::RolledBack, "{ctx}");
                        if let Some(b) = e.backup_path.as_deref() {
                            assert!(!Path::new(b).exists(), "backup kept: {ctx}");
                        }
                    }
                    assert_eq!(temps_in(s.source.parent().expect("dir")), 0, "{ctx}");
                    assert_safe(&s);
                    // Crashes leave unfinished rows; errors settle inline.
                    assert_eq!(settled.is_empty(), fault == Fault::Error, "{ctx}");
                    assert!(recover(&s.inp.journal).expect("again").is_empty());
                }
            }
        }
    }

    #[test]
    fn indeterminate_commit_keeps_every_copy() {
        let s = setup(true);
        let res = run_with(&s, &At(Step::BeforeRename, Fault::Crash));
        assert!(res.is_err());
        // Something else overwrote the file during the outage.
        std::fs::write(&s.source, b"unexpected").expect("w");
        let settled = recover(&s.inp.journal).expect("recover");
        assert_eq!(settled[0].state, OpState::NeedsAttention);
        let backup = settled[0].backup_path.as_deref().expect("b");
        assert_eq!(std::fs::read(backup).expect("backup"), ORIGINAL);
    }

    #[test]
    fn backup_failure_stops_before_anything_is_replaced() {
        let s = setup(true);
        // Make the backup folder a file so creating it fails.
        let dir = s.inp.backup_dir.clone().expect("dir");
        std::fs::create_dir_all(dir.parent().expect("p")).expect("mk");
        std::fs::write(&dir, b"not a folder").expect("block");
        let err = replace_in_place(&s.inp, &s.source, ORIGINAL, OUTPUT, || Ok(()))
            .expect_err("backup fails");
        assert_eq!(err.reason, ReasonCode::WriteFailed);
        assert_eq!(std::fs::read(&s.source).expect("r"), ORIGINAL);
        assert_eq!(temps_in(s.source.parent().expect("dir")), 0);
    }

    #[cfg(windows)]
    #[test]
    fn locked_original_fails_without_damage() {
        use std::os::windows::fs::OpenOptionsExt;
        let s = setup(true);
        // Another program holds the file open without sharing delete access.
        let _lock = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1) // FILE_SHARE_READ only
            .open(&s.source)
            .expect("lock");
        let err =
            replace_in_place(&s.inp, &s.source, ORIGINAL, OUTPUT, || Ok(())).expect_err("locked");
        assert_eq!(err.reason, ReasonCode::WriteFailed);
        assert_eq!(std::fs::read(&s.source).expect("r"), ORIGINAL);
        assert_eq!(temps_in(s.source.parent().expect("dir")), 0);
        let e = &s.inp.journal.list(1).expect("list")[0];
        assert_eq!(e.state, OpState::RolledBack);
    }
}
