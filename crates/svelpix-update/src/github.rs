//! GitHub releases API client.
use std::sync::Arc;
use std::time::Duration;

use semver::Version;
use serde::Deserialize;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::{Error, Source};

/// Largest release list accepted (30 releases with notes fit easily).
const LIST_LIMIT: u64 = 8 * 1024 * 1024;

/// A published release whose tag is a version (`v1.2.3` or `1.2.3`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub tag: String,
    pub name: String,
    /// Release notes (Markdown, as written on GitHub).
    pub notes: String,
    /// Release page.
    pub url: String,
    pub prerelease: bool,
    pub published_at: Option<String>,
    pub assets: Vec<Asset>,
}

/// A file attached to a release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    /// GitHub's digest, `sha256:<hex>`, when GitHub computed one.
    pub digest: Option<String>,
}

#[derive(Deserialize)]
struct RawRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<RawAsset>,
}

#[derive(Deserialize)]
struct RawAsset {
    name: String,
    browser_download_url: String,
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

/// HTTPS client for one repository.
#[derive(Debug, Clone)]
pub struct Client {
    pub(crate) agent: ureq::Agent,
    api: String,
    source: Source,
}

impl Client {
    /// Client for `api.github.com`, HTTPS only, verified with the operating
    /// system's certificate store.
    pub fn new(source: Source) -> Self {
        Self::with_api(source, "https://api.github.com", true)
    }

    /// Client for another API origin. `https_only = false` exists for tests
    /// against a local server.
    pub fn with_api(source: Source, api: &str, https_only: bool) -> Self {
        // ring rather than aws-lc-rs: no extra C toolchain on every target and
        // no OpenSSL-licensed code. Its lack of post-quantum key exchange is
        // why rustls deprecates it; that is acceptable for public release
        // metadata whose files are also checked against SHA-256 digests.
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let tls = TlsConfig::builder()
            .provider(TlsProvider::Rustls)
            .root_certs(RootCerts::PlatformVerifier)
            .unversioned_rustls_crypto_provider(provider)
            .build();
        let identity = svelpix_core::identity::identity();
        let config = ureq::Agent::config_builder()
            .tls_config(tls)
            .https_only(https_only)
            .user_agent(format!(
                "{}-updater/{}",
                identity.slug,
                env!("CARGO_PKG_VERSION")
            ))
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .timeout_per_read(Some(Duration::from_secs(60)))
            .max_redirects(5)
            .build();
        Self {
            agent: config.into(),
            api: api.trim_end_matches('/').to_owned(),
            source,
        }
    }

    /// The release page list, newest first as GitHub returns it. Drafts and
    /// releases whose tag is not a version are left out.
    pub fn releases(&self) -> Result<Vec<Release>, Error> {
        let url = format!(
            "{}/repos/{}/{}/releases?per_page=30",
            self.api, self.source.owner, self.source.repo
        );
        let mut response = self
            .agent
            .get(&url)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .call()
            .map_err(network)?;
        let text = response
            .body_mut()
            .with_config()
            .limit(LIST_LIMIT)
            .read_to_string()
            .map_err(network)?;
        parse_releases(&text)
    }
}

pub(crate) fn network(e: ureq::Error) -> Error {
    match e {
        ureq::Error::StatusCode(403 | 429) => {
            Error::Network("GitHub rate limit reached, try again later".into())
        }
        ureq::Error::StatusCode(404) => Error::Network("release list not found".into()),
        other => Error::Network(other.to_string()),
    }
}

pub(crate) fn parse_releases(json: &str) -> Result<Vec<Release>, Error> {
    let raw: Vec<RawRelease> =
        serde_json::from_str(json).map_err(|e| Error::Response(e.to_string()))?;
    Ok(raw
        .into_iter()
        .filter(|r| !r.draft)
        .filter_map(|r| {
            let version =
                Version::parse(r.tag_name.strip_prefix('v').unwrap_or(&r.tag_name)).ok()?;
            Some(Release {
                version,
                name: r
                    .name
                    .filter(|n| !n.trim().is_empty())
                    .unwrap_or_else(|| r.tag_name.clone()),
                tag: r.tag_name,
                notes: r.body.unwrap_or_default(),
                url: r.html_url,
                prerelease: r.prerelease,
                published_at: r.published_at,
                assets: r
                    .assets
                    .into_iter()
                    .map(|a| Asset {
                        name: a.name,
                        url: a.browser_download_url,
                        size: a.size,
                        digest: a.digest,
                    })
                    .collect(),
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drafts_and_non_version_tags_are_skipped() {
        let json = r#"[
          {"tag_name":"v1.2.0","name":"","body":"notes","html_url":"https://x/r/1","draft":false,"prerelease":false,
           "assets":[{"name":"a.msi","browser_download_url":"https://x/a.msi","size":3,"digest":"sha256:00"}]},
          {"tag_name":"v1.3.0","html_url":"https://x/r/2","draft":true},
          {"tag_name":"nightly","html_url":"https://x/r/3"},
          {"tag_name":"1.1.0-beta.1","name":"Beta","html_url":"https://x/r/4","prerelease":true}
        ]"#;
        let r = parse_releases(json).expect("parses");
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].version, Version::new(1, 2, 0));
        assert_eq!(r[0].name, "v1.2.0", "an empty name falls back to the tag");
        assert_eq!(r[0].assets[0].digest.as_deref(), Some("sha256:00"));
        assert!(r[1].prerelease);
        assert_eq!(r[1].name, "Beta");
    }

    #[test]
    fn malformed_json_is_an_error_not_a_panic() {
        assert!(parse_releases("{").is_err());
        assert!(parse_releases(r#"{"message":"Not Found"}"#).is_err());
    }
}
