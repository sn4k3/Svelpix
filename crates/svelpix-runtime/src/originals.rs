//! Finds the original of an earlier copy, so that compressing the copy
//! further can start from it. Only the search is here: whether a file really
//! is the original is decided by [`CopyOptimization::original_policy`].

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use svelpix_core::optimize::CopyOptimization;
use svelpix_core::{Inspection, sniff_format};

use crate::batch::BatchRequest;
use crate::naming::CopyName;

/// A source the local history recorded for an output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownSource {
    /// BLAKE3 (hex) of the source bytes.
    pub hash: String,
    /// `None` when it was recorded in privacy mode.
    pub path: Option<PathBuf>,
}

/// Recorded sources by the hash of the output they made.
pub type KnownSources = HashMap<String, Vec<KnownSource>>;

/// Files held in memory while looking for the original of one copy.
const MAX_CANDIDATES: usize = 2;

/// A readable file that may be the original of a copy.
pub(crate) struct Candidate {
    pub path: PathBuf,
    pub data: Vec<u8>,
    pub hash: String,
    /// The history names exactly these bytes as a source of the copy.
    pub recorded: bool,
    pub inspection: Inspection,
}

/// Every recorded source `hash` descends from, the closest first.
fn ancestors<'a>(known: &'a KnownSources, hash: &str) -> Vec<&'a KnownSource> {
    let mut found: Vec<&KnownSource> = Vec::new();
    let mut seen = HashSet::from([hash]);
    let mut level = vec![hash];
    while !level.is_empty() {
        let sources: Vec<_> = level
            .iter()
            .filter_map(|hash| known.get(*hash))
            .flatten()
            .collect();
        level.clear();
        for source in sources {
            if seen.insert(&source.hash) {
                level.push(&source.hash);
            }
            if level.contains(&source.hash.as_str()) {
                found.push(source);
            }
        }
    }
    found
}

/// Files that may be the original of the copy at `path`, the best first: the
/// one its name points to, then recorded sources, the farthest back first.
pub(crate) fn candidates(
    path: &Path,
    data: &[u8],
    hash: &str,
    req: &BatchRequest,
) -> Vec<Candidate> {
    let ancestors = ancestors(&req.known_sources, hash);
    let recorded: HashSet<&str> = ancestors.iter().map(|s| s.hash.as_str()).collect();
    let beside = req
        .copy_suffix
        .as_deref()
        .and_then(|suffix| CopyName::parse(path, suffix))
        .map(|copy| path.with_file_name(copy.source()));
    let mut seen = HashSet::from([path.to_path_buf()]);
    beside
        .into_iter()
        .chain(ancestors.iter().rev().filter_map(|s| s.path.clone()))
        .filter(|path| seen.insert(path.clone()))
        .filter_map(|path| read(path, data, &recorded, req))
        .take(MAX_CANDIDATES)
        .collect()
}

/// Read a candidate. Anything unreadable, linked, too large, outside the
/// permitted folders or of another format or size is left out: the copy itself
/// is used instead.
fn read(
    path: PathBuf,
    copy: &[u8],
    recorded: &HashSet<&str>,
    req: &BatchRequest,
) -> Option<Candidate> {
    let meta = std::fs::symlink_metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > req.policy.limits.max_file_bytes {
        return None;
    }
    if let Some(roots) = &req.original_roots {
        let real = std::fs::canonicalize(&path).ok()?;
        if !roots.iter().any(|root| real.starts_with(root)) {
            return None;
        }
    }
    let data = std::fs::read(&path).ok()?;
    let hash = blake3::hash(&data).to_hex().to_string();
    // The history knows the source of this copy: nothing else will do.
    let is_recorded = recorded.contains(hash.as_str());
    if data == copy
        || (!recorded.is_empty() && !is_recorded)
        || sniff_format(&data) != sniff_format(copy)
    {
        return None;
    }
    let inspection = CopyOptimization::new(&data, &req.policy, None).inspect();
    Some(Candidate {
        path,
        hash,
        recorded: is_recorded,
        inspection,
        data,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ancestors_follow_the_chain_once() {
        let source = |hash: &str| KnownSource {
            hash: hash.into(),
            path: Some(hash.into()),
        };
        let known = KnownSources::from([
            ("c".into(), vec![source("b"), source("a")]),
            ("b".into(), vec![source("a")]),
            // A loop must not hang.
            ("a".into(), vec![source("c"), source("root")]),
        ]);
        let hashes = |hash| -> Vec<&str> {
            ancestors(&known, hash)
                .into_iter()
                .map(|s| s.hash.as_str())
                .collect()
        };
        assert_eq!(hashes("c"), ["b", "a", "root"]);
        assert_eq!(hashes("b"), ["a", "c", "root"]);
        assert!(hashes("unknown").is_empty());
    }
}
