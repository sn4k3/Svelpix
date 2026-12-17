//! Persistent desktop queue: the sources that were waiting or running when
//! the app closed or crashed.
//!
//! Only source paths are stored, never results: restored entries go through
//! the normal batch again, so every source is re-read, re-inspected and
//! re-validated (a stale source is never resumed). Writes are atomic.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const QUEUE_FILE_NAME: &str = "queue.json";
pub const QUEUE_SCHEMA_VERSION: u32 = 1;
/// Upper bound on restored entries.
pub const MAX_QUEUE_ENTRIES: usize = 100_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct QueueFile {
    schema_version: u32,
    /// Sources in queue order.
    pending: Vec<PathBuf>,
}

/// Save the pending sources (an empty list removes the file).
pub fn save_queue(path: &Path, pending: &[PathBuf]) -> std::io::Result<()> {
    if pending.is_empty() {
        return match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(dir)?;
    let body = serde_json::to_vec(&QueueFile {
        schema_version: QUEUE_SCHEMA_VERSION,
        pending: pending.iter().take(MAX_QUEUE_ENTRIES).cloned().collect(),
    })
    .map_err(std::io::Error::other)?;
    let mut tmp = tempfile::Builder::new()
        .prefix(".queue-")
        .tempfile_in(dir)?;
    std::io::Write::write_all(&mut tmp, &body)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

/// Load saved sources (files or added folders) that still exist; symbolic
/// links are dropped, as discovery never follows them. A missing,
/// unreadable or invalid file yields an empty list.
pub fn load_queue(path: &Path) -> Vec<PathBuf> {
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    let Ok(file) = serde_json::from_slice::<QueueFile>(&bytes) else {
        return Vec::new();
    };
    if file.schema_version > QUEUE_SCHEMA_VERSION {
        return Vec::new();
    }
    file.pending
        .into_iter()
        .take(MAX_QUEUE_ENTRIES)
        .filter(|p| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_file() || m.is_dir()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_drops_missing_files_and_empty_list_removes_file() {
        let dir = tempfile::tempdir().expect("tmp");
        let q = dir.path().join(QUEUE_FILE_NAME);
        let a = dir.path().join("a.jpg");
        std::fs::write(&a, b"x").expect("w");
        let gone = dir.path().join("gone.jpg");
        save_queue(&q, &[a.clone(), gone]).expect("save");
        assert_eq!(load_queue(&q), vec![a]);
        save_queue(&q, &[]).expect("clear");
        assert!(!q.exists());
        std::fs::write(&q, b"{ not json").expect("w");
        assert!(load_queue(&q).is_empty());
    }
}
