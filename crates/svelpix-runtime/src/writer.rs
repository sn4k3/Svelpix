//! Transactional separate-output writer.
//!
//! 1. Create an exclusive temporary file in the destination directory.
//! 2. Write, flush and `sync_all`.
//! 3. Re-open the temporary file and verify its bytes hash to the validated
//!    in-memory output.
//! 4. Run the caller's pre-commit check (e.g. source unchanged).
//! 5. Commit with a no-clobber rename; never overwrite an existing file.
//!    A name that is taken by a file with exactly these bytes is reused:
//!    the temporary file is discarded and no numbered duplicate is made.
//!    A copy of a copy takes the number after the highest one instead.
//!
//! Originals are never written. In-place replacement is not implemented in
//! this gate (see docs/FILE_SAFETY.md).

use std::ffi::OsString;
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use svelpix_core::ReasonCode;

use crate::discover::is_safe_relative;
use crate::naming::CopyName;

/// How to handle an existing file at the destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CollisionPolicy {
    /// Append ` (1)`, ` (2)`, ... before the extension.
    #[default]
    Rename,
    /// Fail with `OUTPUT_COLLISION`.
    Fail,
}

/// Writer failure with a stable reason code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WriteFailure {
    pub reason: ReasonCode,
    pub detail: String,
}

impl WriteFailure {
    fn new(reason: ReasonCode, detail: impl Into<String>) -> Self {
        Self {
            reason,
            detail: detail.into(),
        }
    }

    fn io(e: &std::io::Error) -> Self {
        Self::new(ReasonCode::WriteFailed, e.to_string())
    }
}

/// Where the output ended up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub path: PathBuf,
    /// An existing file already held exactly these bytes; nothing was written.
    pub existing: bool,
}

const MAX_RENAME_ATTEMPTS: u32 = 10_000;
const TEMP_PREFIX: &str = ".svelpix-tmp-";

fn numbered(path: &Path, n: u32) -> PathBuf {
    let stem = path.file_stem().map(OsString::from).unwrap_or_default();
    let mut name = stem;
    name.push(format!(" ({n})"));
    if let Some(ext) = path.extension() {
        name.push(".");
        name.push(ext);
    }
    path.with_file_name(name)
}

/// Write `bytes` to `output_root/relative` transactionally.
pub fn write_output(
    output_root: &Path,
    relative: &Path,
    bytes: &[u8],
    collision: CollisionPolicy,
    precommit: impl FnOnce() -> Result<(), WriteFailure>,
) -> Result<Written, WriteFailure> {
    write_named(
        output_root,
        relative,
        bytes,
        Names::Free(collision),
        precommit,
    )
}

/// Write a copy of a copy next to it: `photo-x001.jpg` for `photo-x.jpg`, or the
/// number after the highest one of its series in that folder. A copy of the
/// series with exactly these bytes is reused, as in [`write_output`].
pub(crate) fn write_next_copy(
    folder: &Path,
    source: &CopyName<'_>,
    suffix: &str,
    bytes: &[u8],
    precommit: impl FnOnce() -> Result<(), WriteFailure>,
) -> Result<Written, WriteFailure> {
    let names = Names::Series(source, suffix);
    write_named(
        folder,
        Path::new(&source.numbered(1, source.digits)),
        bytes,
        names,
        precommit,
    )
}

/// How a free name is found.
enum Names<'a> {
    Free(CollisionPolicy),
    /// The next number after every copy with this suffix.
    Series(&'a CopyName<'a>, &'a str),
}

/// The next free name of a series, or a copy that already has these bytes.
fn next_in_series(
    folder: &Path,
    source: &CopyName<'_>,
    suffix: &str,
    bytes: &[u8],
) -> Result<Written, WriteFailure> {
    let mut highest = source.number;
    let mut digits = source.digits;
    for entry in std::fs::read_dir(folder).map_err(|e| WriteFailure::io(&e))? {
        let path = entry.map_err(|e| WriteFailure::io(&e))?.path();
        let Some(copy) = CopyName::parse(&path, suffix).filter(|c| c.is_same_series(source)) else {
            continue;
        };
        if same_content(&path, bytes) {
            return Ok(Written {
                path,
                existing: true,
            });
        }
        highest = highest.max(copy.number);
        digits = digits.max(copy.digits);
    }
    let next = highest
        .checked_add(1)
        .ok_or_else(|| WriteFailure::new(ReasonCode::OutputCollision, "no copy number is left"))?;
    Ok(Written {
        path: folder.join(source.numbered(next, digits)),
        existing: false,
    })
}

fn write_named(
    output_root: &Path,
    relative: &Path,
    bytes: &[u8],
    names: Names<'_>,
    precommit: impl FnOnce() -> Result<(), WriteFailure>,
) -> Result<Written, WriteFailure> {
    if !is_safe_relative(relative) {
        return Err(WriteFailure::new(
            ReasonCode::PathNotAllowed,
            "unsafe relative output path",
        ));
    }
    std::fs::create_dir_all(output_root).map_err(|e| WriteFailure::io(&e))?;
    let root = canonical(output_root)?;
    let target = root.join(relative);
    let parent = target
        .parent()
        .ok_or_else(|| WriteFailure::new(ReasonCode::PathNotAllowed, "no parent directory"))?;
    std::fs::create_dir_all(parent).map_err(|e| WriteFailure::io(&e))?;
    // Containment: the real parent directory must still be inside the root
    // (defends against a pre-existing link inside the output tree).
    let real_parent = canonical(parent)?;
    if !real_parent.starts_with(&root) {
        return Err(WriteFailure::new(
            ReasonCode::PathNotAllowed,
            "destination escapes the output folder",
        ));
    }
    let target = real_parent.join(target.file_name().unwrap_or_default());

    let mut tmp = tempfile::Builder::new()
        .prefix(TEMP_PREFIX)
        .tempfile_in(&real_parent)
        .map_err(|e| WriteFailure::io(&e))?;
    tmp.write_all(bytes).map_err(|e| WriteFailure::io(&e))?;
    tmp.flush().map_err(|e| WriteFailure::io(&e))?;
    tmp.as_file().sync_all().map_err(|e| WriteFailure::io(&e))?;

    // Re-open and verify the bytes that actually reached the filesystem.
    let mut reread = Vec::with_capacity(bytes.len());
    std::fs::File::open(tmp.path())
        .and_then(|mut f| f.read_to_end(&mut reread))
        .map_err(|e| WriteFailure::io(&e))?;
    if blake3::hash(&reread) != blake3::hash(bytes) {
        return Err(WriteFailure::new(
            ReasonCode::WriteFailed,
            "written bytes differ from validated output",
        ));
    }

    precommit()?;

    let mut candidate = target.clone();
    let mut attempt = 0u32;
    loop {
        if let Names::Series(source, suffix) = names {
            // Looked up again after a collision: another worker or program
            // may have just taken the number.
            match next_in_series(&real_parent, source, suffix, bytes) {
                Ok(next) if !next.existing => candidate = next.path,
                found => {
                    discard(tmp);
                    return found.map(|w| Written {
                        path: crate::paths::simplify(&w.path),
                        ..w
                    });
                }
            }
        }
        match tmp.persist_noclobber(&candidate) {
            Ok(_) => {
                return Ok(Written {
                    path: crate::paths::simplify(&candidate),
                    existing: false,
                });
            }
            Err(e) if e.error.kind() == ErrorKind::AlreadyExists => {
                if same_content(&candidate, bytes) {
                    discard(e.file);
                    return Ok(Written {
                        path: crate::paths::simplify(&candidate),
                        existing: true,
                    });
                }
                if matches!(names, Names::Free(CollisionPolicy::Fail))
                    || attempt >= MAX_RENAME_ATTEMPTS
                {
                    discard(e.file);
                    return Err(WriteFailure::new(
                        ReasonCode::OutputCollision,
                        format!("{} already exists", candidate.display()),
                    ));
                }
                tmp = e.file;
                attempt += 1;
                candidate = numbered(&target, attempt);
            }
            Err(e) => {
                discard(e.file);
                return Err(WriteFailure::io(&e.error));
            }
        }
    }
}

/// Delete an unused temporary file. Right after it was written, another
/// process (such as a virus scanner on Windows) may hold it open for a
/// moment and make the first attempts fail, so retry briefly. A file that
/// still cannot be removed keeps its temporary name, which marks it as safe
/// to delete.
fn discard(file: tempfile::NamedTempFile) {
    let Ok(path) = file.into_temp_path().keep() else {
        return;
    };
    for _ in 0..50 {
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != ErrorKind::NotFound => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            _ => return,
        }
    }
}

/// True when `path` is a regular file (not a link) holding exactly `bytes`.
/// Any error reading it counts as different.
fn same_content(path: &Path, bytes: &[u8]) -> bool {
    let regular = std::fs::symlink_metadata(path)
        .is_ok_and(|m| m.file_type().is_file() && m.len() == bytes.len() as u64);
    regular && std::fs::read(path).is_ok_and(|existing| existing == bytes)
}

/// Resolve to a real path. On Windows this yields the verbatim (`\\?\`)
/// form; containment checks only compare canonical paths with each other,
/// and verbatim paths also lift the legacy `MAX_PATH` limit.
fn canonical(p: &Path) -> Result<PathBuf, WriteFailure> {
    std::fs::canonicalize(p).map_err(|e| WriteFailure::io(&e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_and_renames_on_collision() {
        let dir = tempfile::tempdir().expect("tmp");
        let rel = Path::new("Trip/a.jpg");
        let p1 =
            write_output(dir.path(), rel, b"one", CollisionPolicy::Rename, || Ok(())).expect("1");
        let p2 =
            write_output(dir.path(), rel, b"two", CollisionPolicy::Rename, || Ok(())).expect("2");
        assert!(!p1.existing && !p2.existing);
        let (p1, p2) = (p1.path, p2.path);
        assert_ne!(p1, p2);
        assert!(
            p2.file_name()
                .expect("name")
                .to_string_lossy()
                .ends_with("a (1).jpg")
        );
        assert_eq!(std::fs::read(&p1).expect("r"), b"one");
        assert_eq!(std::fs::read(&p2).expect("r"), b"two");
        let err = write_output(dir.path(), rel, b"x", CollisionPolicy::Fail, || Ok(()))
            .expect_err("collide");
        assert_eq!(err.reason, ReasonCode::OutputCollision);
        assert_eq!(std::fs::read(&p1).expect("r"), b"one");
    }

    #[test]
    fn identical_existing_output_is_reused_not_duplicated() {
        let dir = tempfile::tempdir().expect("tmp");
        let rel = Path::new("a.jpg");
        let write = |bytes: &[u8], policy| {
            write_output(dir.path(), rel, bytes, policy, || Ok(())).expect("write")
        };
        let one = write(b"one", CollisionPolicy::Rename);
        let two = write(b"two", CollisionPolicy::Rename);
        // Same bytes as the numbered copy: found along the chain, not a third file.
        let again = write(b"two", CollisionPolicy::Rename);
        assert!(again.existing);
        assert_eq!(again.path, two.path);
        let same = write(b"one", CollisionPolicy::Fail);
        assert!(same.existing);
        assert_eq!(same.path, one.path);
        // Same length, different bytes: still a new numbered copy.
        let other = write(b"owe", CollisionPolicy::Rename);
        assert!(!other.existing);
        let names: Vec<_> = std::fs::read_dir(dir.path())
            .expect("ls")
            .map(|e| e.expect("entry").file_name())
            .collect();
        assert_eq!(names.len(), 3, "{names:?}");
        assert_eq!(std::fs::read(&one.path).expect("r"), b"one");
        assert_eq!(std::fs::read(&two.path).expect("r"), b"two");
    }

    #[test]
    fn precommit_failure_leaves_no_output_or_temp() {
        let dir = tempfile::tempdir().expect("tmp");
        let err = write_output(
            dir.path(),
            Path::new("a.jpg"),
            b"x",
            CollisionPolicy::Rename,
            || Err(WriteFailure::new(ReasonCode::SourceChanged, "changed")),
        )
        .expect_err("fail");
        assert_eq!(err.reason, ReasonCode::SourceChanged);
        assert_eq!(std::fs::read_dir(dir.path()).expect("ls").count(), 0);
    }

    #[test]
    fn rejects_traversal() {
        let dir = tempfile::tempdir().expect("tmp");
        let err = write_output(
            dir.path(),
            Path::new("../evil.jpg"),
            b"x",
            CollisionPolicy::Rename,
            || Ok(()),
        )
        .expect_err("traversal");
        assert_eq!(err.reason, ReasonCode::PathNotAllowed);
    }
}
