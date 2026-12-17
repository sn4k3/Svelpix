//! Verified download into a private temporary folder.
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use sha2::{Digest, Sha256};

use crate::github::network;
use crate::{Asset, Client, Error, Release, checksum_asset};

/// Larger release files are refused.
const MAX_ASSET: u64 = 2 * 1024 * 1024 * 1024;
/// A `.sha256` file is one line.
const MAX_CHECKSUM_FILE: u64 = 4096;

/// Prefix of update folders under the temporary directory.
pub(crate) fn work_prefix() -> String {
    format!("{}-update-", svelpix_core::identity::identity().slug)
}

/// A downloaded, verified release file. Its folder outlives the process
/// (installers run after the application exits); [`Downloaded::discard`]
/// removes it when it is not installed, and [`crate::cleanup_stale`] removes
/// leftovers on a later start.
#[derive(Debug, Clone)]
pub struct Downloaded {
    pub dir: PathBuf,
    pub path: PathBuf,
    /// Lowercase hex SHA-256 of the file, as verified.
    pub sha256: String,
    pub version: semver::Version,
}

impl Downloaded {
    /// Remove the download and its folder (best effort).
    pub fn discard(self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Client {
    /// Download `asset` of `release` and verify it against GitHub's SHA-256
    /// digest, or the `<asset>.sha256` file when GitHub has none. Without
    /// either, nothing is downloaded. `progress` gets (bytes so far, total);
    /// setting `cancel` stops the download and removes it.
    pub fn download(
        &self,
        release: &Release,
        asset: &Asset,
        progress: &mut dyn FnMut(u64, u64),
        cancel: &AtomicBool,
    ) -> Result<Downloaded, Error> {
        if asset.name.contains(['/', '\\']) || asset.name.starts_with('.') || asset.size > MAX_ASSET
        {
            return Err(Error::Response(format!(
                "refusing release file {:?}",
                asset.name
            )));
        }
        let expected = match asset.digest.as_deref().and_then(github_digest) {
            Some(d) => d,
            None => {
                let file = checksum_asset(release, asset).ok_or(Error::NoChecksum)?;
                self.checksum_file(file)?
            }
        };

        let dir = tempfile::Builder::new()
            .prefix(&work_prefix())
            .tempdir()?
            .keep();
        let path = dir.join(&asset.name);
        let result = self.fetch(asset, &path, &expected, progress, cancel);
        match result {
            Ok(()) => Ok(Downloaded {
                dir,
                path,
                sha256: expected,
                version: release.version.clone(),
            }),
            Err(e) => {
                let _ = std::fs::remove_dir_all(&dir);
                Err(e)
            }
        }
    }

    fn checksum_file(&self, file: &Asset) -> Result<String, Error> {
        let mut response = self.agent.get(&file.url).call().map_err(network)?;
        let text = response
            .body_mut()
            .with_config()
            .limit(MAX_CHECKSUM_FILE)
            .read_to_string()
            .map_err(network)?;
        parse_checksum_file(&text).ok_or(Error::NoChecksum)
    }

    fn fetch(
        &self,
        asset: &Asset,
        path: &Path,
        expected: &str,
        progress: &mut dyn FnMut(u64, u64),
        cancel: &AtomicBool,
    ) -> Result<(), Error> {
        let mut response = self.agent.get(&asset.url).call().map_err(network)?;
        let mut reader = response
            .body_mut()
            .with_config()
            .limit(asset.size.max(1))
            .reader();
        let mut file = File::create_new(path)?;
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; 64 * 1024];
        let mut done = 0u64;
        progress(0, asset.size);
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            let n = reader
                .read(&mut buf)
                .map_err(|e| Error::Network(e.to_string()))?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            file.write_all(&buf[..n])?;
            done += n as u64;
            progress(done, asset.size);
        }
        file.sync_all()?;
        if done != asset.size {
            return Err(Error::Network(format!(
                "incomplete download ({done} of {} bytes)",
                asset.size
            )));
        }
        if hex(&hasher.finalize()) != expected {
            return Err(Error::ChecksumMismatch);
        }
        Ok(())
    }
}

/// `sha256:<64 hex>` → lowercase hex.
fn github_digest(digest: &str) -> Option<String> {
    digest.strip_prefix("sha256:").and_then(sha256_hex)
}

/// A bare digest or `<digest>  <file name>`.
pub(crate) fn parse_checksum_file(text: &str) -> Option<String> {
    text.split_whitespace().next().and_then(sha256_hex)
}

fn sha256_hex(s: &str) -> Option<String> {
    (s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())).then(|| s.to_ascii_lowercase())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const D: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

    #[test]
    fn digests_are_strict() {
        assert_eq!(
            github_digest(&format!("sha256:{}", D.to_uppercase())).as_deref(),
            Some(D)
        );
        assert_eq!(github_digest(&format!("sha512:{D}")), None);
        assert_eq!(github_digest("sha256:abc"), None);
        assert_eq!(
            parse_checksum_file(&format!("{D}  svelpix.msi\n")).as_deref(),
            Some(D)
        );
        assert_eq!(parse_checksum_file(D).as_deref(), Some(D));
        assert_eq!(parse_checksum_file("not a digest"), None);
        assert_eq!(parse_checksum_file(""), None);
        assert_eq!(hex(&Sha256::digest(b"test")), D);
    }
}
