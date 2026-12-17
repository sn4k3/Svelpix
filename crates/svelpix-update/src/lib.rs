//! Update check, verified download and installation from GitHub releases.
//!
//! The flow follows the StageKit.Updatum design, ported to Rust:
//!
//! 1. [`Client::releases`] lists the repository's published releases.
//! 2. [`newer_releases`] keeps the ones ahead of the running version.
//! 3. [`InstallKind::detect`] works out how this copy was installed, and
//!    [`select_asset`] picks the matching release file.
//! 4. [`Client::download`] fetches it into a private temporary folder and
//!    verifies its SHA-256 (GitHub's digest, or the `.sha256` file next to
//!    it). An unverified file is never installed.
//! 5. [`install`] hands it to the platform installer or swaps the files, and
//!    restarts the application.
//!
//! The only network traffic is to the GitHub API and release downloads, over
//! HTTPS, with the operating system's certificate store. Nothing about the
//! user or their photos is sent.

mod download;
mod github;
mod install;
mod select;

use std::path::PathBuf;

pub use download::Downloaded;
pub use github::{Asset, Client, Release};
pub use install::{Installed, cleanup_stale, install};
pub use select::{Arch, InstallKind, changelog, checksum_asset, newer_releases, select_asset};

/// Everything that can stop an update. The desktop shows these as text;
/// they are not a machine contract.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("network error: {0}")]
    Network(String),
    #[error("unexpected response from GitHub: {0}")]
    Response(String),
    #[error("the release has no file for this system")]
    NoAsset,
    #[error("the release file has no SHA-256 checksum, so it cannot be verified")]
    NoChecksum,
    #[error("the downloaded file does not match its SHA-256 checksum")]
    ChecksumMismatch,
    #[error("the download was cancelled")]
    Cancelled,
    #[error("this copy cannot update itself ({0}); download the new version from the release page")]
    Unsupported(&'static str),
    #[error("cannot write to {0}")]
    NotWritable(PathBuf),
    #[error("administrator rights are needed, and no prompt (pkexec) is available")]
    NoElevation,
    #[error("the installer failed: {0}")]
    InstallFailed(String),
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

/// Where releases are published: `https://github.com/<owner>/<repo>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub owner: String,
    pub repo: String,
}

impl Source {
    /// Parse a GitHub repository URL (as in `branding.toml`).
    pub fn from_repository_url(url: &str) -> Option<Self> {
        let rest = url.trim().strip_prefix("https://github.com/")?;
        let mut parts = rest.trim_end_matches('/').split('/');
        let owner = parts.next()?.to_owned();
        let repo = parts.next()?.trim_end_matches(".git").to_owned();
        let valid = |s: &str| {
            !s.is_empty()
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        };
        (parts.next().is_none() && valid(&owner) && valid(&repo)).then_some(Self { owner, repo })
    }

    /// The source of the running product, from `branding.toml`.
    pub fn of_product() -> Option<Self> {
        svelpix_core::identity::links()
            .repository
            .as_deref()
            .and_then(Self::from_repository_url)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repository_urls_parse_strictly() {
        let s = Source::from_repository_url("https://github.com/o-1/r.x/").expect("valid");
        assert_eq!((s.owner.as_str(), s.repo.as_str()), ("o-1", "r.x"));
        for bad in [
            "http://github.com/o/r",
            "https://github.com/o",
            "https://github.com/o/r/tree/main",
            "https://example.com/o/r",
            "https://github.com/o/r?x",
        ] {
            assert!(Source::from_repository_url(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn the_product_has_a_source() {
        assert!(Source::of_product().is_some());
    }
}
