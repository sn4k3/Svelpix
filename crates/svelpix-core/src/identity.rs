//! Centralized project identity, loaded from the repository's `branding.toml`.
//!
//! Every presentation surface (window titles, About, CLI help/version, MCP
//! server info, localization placeholders) must obtain the product name from
//! here. Persisted schemas, reason codes, MCP tool names and translation keys
//! must never contain the display name.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

const MANIFEST: &str = include_str!("../../../branding.toml");

/// Product identity values from `branding.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    pub display_name: String,
    pub slug: String,
    pub tagline: String,
    pub product_label: String,
    pub provisional: bool,
    pub public_name_cleared: bool,
}

#[derive(Debug, Deserialize)]
struct Manifest {
    schema_version: u32,
    identity: Identity,
    #[serde(default)]
    distribution: Links,
}

/// Public links from `[distribution]`. Each is `None` until the owner sets it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Links {
    /// Reverse-DNS application identifier (Linux desktop entry, macOS bundle).
    #[serde(default)]
    pub app_id: Option<String>,
    /// Source repository (also the base for issues, discussions and releases).
    #[serde(default, rename = "repository_url")]
    pub repository: Option<String>,
    /// GitHub Sponsors page.
    #[serde(default, rename = "sponsor_github_url")]
    pub sponsor_github: Option<String>,
    /// Ko-fi donation page.
    #[serde(default, rename = "sponsor_kofi_url")]
    pub sponsor_kofi: Option<String>,
    /// PayPal donation page.
    #[serde(default, rename = "sponsor_paypal_url")]
    pub sponsor_paypal: Option<String>,
    /// Publisher and copyright holder.
    #[serde(default)]
    pub publisher: Option<String>,
    /// Author shown in About.
    #[serde(default)]
    pub author: Option<String>,
    /// First year of the copyright notice.
    #[serde(default)]
    pub copyright_since: Option<u16>,
}

impl Links {
    /// Link under the repository, such as `issues/new`; `None` without a repository.
    pub fn repository_page(&self, path: &str) -> Option<String> {
        self.repository
            .as_deref()
            .map(|base| format!("{}/{path}", base.trim_end_matches('/')))
    }

    /// Years for the copyright notice: `since`, or `since-current` once the
    /// current year is later. `None` without `copyright_since`.
    pub fn copyright_years(&self, current_year: u16) -> Option<String> {
        self.copyright_since.map(|since| {
            if current_year > since {
                format!("{since}-{current_year}")
            } else {
                since.to_string()
            }
        })
    }

    fn validate(&self) -> Result<(), IdentityError> {
        if let Some(id) = &self.app_id {
            let parts: Vec<&str> = id.split('.').collect();
            let valid = parts.len() >= 2
                && parts.iter().all(|p| {
                    !p.is_empty()
                        && !p.starts_with(|c: char| c.is_ascii_digit())
                        && p.bytes()
                            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
                });
            if !valid {
                return Err(IdentityError::Invalid(
                    "app_id must be reverse-DNS: lowercase segments joined by '.'",
                ));
            }
        }
        for name in [&self.publisher, &self.author].into_iter().flatten() {
            if name.trim().is_empty() || name.len() > 128 || name.chars().any(char::is_control) {
                return Err(IdentityError::Invalid(
                    "publisher and author must be 1 to 128 characters without control characters",
                ));
            }
        }
        if self
            .copyright_since
            .is_some_and(|year| !(1970..=9999).contains(&year))
        {
            return Err(IdentityError::Invalid(
                "copyright_since must be a year between 1970 and 9999",
            ));
        }
        for url in [
            &self.repository,
            &self.sponsor_github,
            &self.sponsor_kofi,
            &self.sponsor_paypal,
        ]
        .into_iter()
        .flatten()
        {
            let host = url.strip_prefix("https://").unwrap_or_default();
            if host.is_empty() || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
                return Err(IdentityError::Invalid(
                    "distribution links must be https:// URLs",
                ));
            }
        }
        Ok(())
    }
}

/// Error parsing a branding manifest.
#[derive(Debug, thiserror::Error)]
pub enum IdentityError {
    #[error("invalid branding manifest: {0}")]
    Parse(#[from] toml::de::Error),
    #[error("unsupported branding schema version {0}")]
    Schema(u32),
    #[error("invalid branding value: {0}")]
    Invalid(&'static str),
}

impl Identity {
    /// Parse and validate a branding manifest.
    pub fn from_manifest(text: &str) -> Result<(Self, String), IdentityError> {
        Self::from_manifest_with_links(text).map(|(id, app_id, _)| (id, app_id))
    }

    /// Parse and validate a branding manifest, including its public links.
    pub fn from_manifest_with_links(text: &str) -> Result<(Self, String, Links), IdentityError> {
        let m: Manifest = toml::from_str(text)?;
        if m.schema_version != 1 {
            return Err(IdentityError::Schema(m.schema_version));
        }
        let id = m.identity;
        if id.display_name.trim().is_empty() {
            return Err(IdentityError::Invalid("display_name is empty"));
        }
        if id.slug.is_empty()
            || !id
                .slug
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err(IdentityError::Invalid(
                "slug must be lowercase ASCII, digits or '-'",
            ));
        }
        if id.public_name_cleared && id.provisional {
            return Err(IdentityError::Invalid(
                "public_name_cleared requires provisional = false",
            ));
        }
        m.distribution.validate()?;
        let app_id = m
            .distribution
            .app_id
            .clone()
            .ok_or(IdentityError::Invalid("app_id is required"))?;
        Ok((id, app_id, m.distribution))
    }

    /// Public distribution is allowed only for an approved, cleared identity.
    pub fn public_release_allowed(&self) -> bool {
        !self.provisional && self.public_name_cleared
    }

    /// Main window title.
    pub fn window_title(&self) -> String {
        self.display_name.clone()
    }

    /// One-line version string for CLI `--version` and About.
    pub fn version_line(&self, version: &str) -> String {
        if self.provisional {
            format!("{} {version} (provisional name)", self.display_name)
        } else {
            format!("{} {version}", self.display_name)
        }
    }
}

static CURRENT: OnceLock<(Identity, String, Links)> = OnceLock::new();

fn current_pair() -> &'static (Identity, String, Links) {
    CURRENT.get_or_init(|| {
        // The manifest is embedded at compile time and validated by tests and
        // CI; a failure here is a build defect, not a runtime input error.
        Identity::from_manifest_with_links(MANIFEST).expect("embedded branding.toml must be valid")
    })
}

/// Public links compiled into this build.
pub fn links() -> &'static Links {
    &current_pair().2
}

/// The identity compiled into this build.
pub fn identity() -> &'static Identity {
    &current_pair().0
}

/// Reverse-DNS application identifier (Linux desktop entry, macOS bundle).
pub fn app_id() -> &'static str {
    &current_pair().1
}

/// Engine version (workspace version).
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adopted_and_cleared_name_allows_public_release() {
        let id = identity();
        assert_eq!(id.slug, "svelpix");
        assert_eq!(id.display_name, "Svelpix");
        assert_eq!(id.version_line("1.2.3"), "Svelpix 1.2.3");
        assert!(!id.provisional);
        assert!(id.public_name_cleared);
        assert!(id.public_release_allowed());
        assert_eq!(app_id(), "pt.ptrtech.svelpix");
    }

    #[test]
    fn presentation_derives_from_manifest() {
        let synthetic =
            MANIFEST.replace("display_name = \"Svelpix\"", "display_name = \"Zephyrine\"");
        let (id, _) = Identity::from_manifest(&synthetic).expect("synthetic");
        assert_eq!(id.window_title(), "Zephyrine");
        assert!(id.version_line("1.2.3").starts_with("Zephyrine 1.2.3"));
        assert!(!id.version_line("1.2.3").contains("Svelpix"));
    }

    #[test]
    fn app_id_is_required_reverse_dns() {
        let line = "app_id = \"pt.ptrtech.svelpix\"";
        assert!(MANIFEST.contains(line));
        let missing = MANIFEST.replace(line, "");
        assert!(Identity::from_manifest(&missing).is_err());
        for bad in [
            "svelpix",
            "pt..svelpix",
            "Pt.ptrtech.svelpix",
            "pt.1x.svelpix",
            "pt.ptr tech.x",
        ] {
            let text = MANIFEST.replace(line, &format!("app_id = \"{bad}\""));
            assert!(Identity::from_manifest(&text).is_err(), "{bad}");
        }
        let ok = MANIFEST.replace(line, "app_id = \"io.github.someone.app_2\"");
        assert!(Identity::from_manifest(&ok).is_ok());
    }

    #[test]
    fn links_are_optional_and_https_only() {
        let l = links();
        assert!(
            l.repository
                .as_deref()
                .is_some_and(|u| u.starts_with("https://"))
        );
        assert_eq!(
            l.repository_page("issues/new"),
            Some(format!(
                "{}/issues/new",
                l.repository.as_deref().unwrap_or_default()
            ))
        );
        let none = MANIFEST.replace("repository_url", "# repository_url");
        let (_, _, l) = Identity::from_manifest_with_links(&none).expect("no links");
        assert_eq!(l.repository_page("issues"), None);
        // Drop any configured PayPal link so the bad value is the only one.
        let base: String = MANIFEST
            .lines()
            .filter(|line| !line.trim_start().starts_with("sponsor_paypal_url"))
            .map(|line| format!("{line}\n"))
            .collect();
        let good = base.replace(
            "[distribution]",
            "[distribution]\nsponsor_paypal_url = \"https://example.invalid/pay\"",
        );
        assert!(Identity::from_manifest_with_links(&good).is_ok());
        for bad in [
            "http://example.invalid",
            "https://",
            "https://a b",
            "javascript:x",
        ] {
            let text = base.replace(
                "[distribution]",
                &format!("[distribution]\nsponsor_paypal_url = \"{bad}\""),
            );
            assert!(Identity::from_manifest_with_links(&text).is_err(), "{bad}");
        }
    }

    #[test]
    fn publisher_is_optional_and_plain_text() {
        assert_eq!(links().publisher.as_deref(), Some("PTRTECH"));
        let without: String = MANIFEST
            .lines()
            .filter(|line| !line.trim_start().starts_with("publisher"))
            .map(|line| format!("{line}\n"))
            .collect();
        let (_, _, l) = Identity::from_manifest_with_links(&without).expect("no publisher");
        assert_eq!(l.publisher, None);
        for bad in ["", "  ", "A\\u0007B"] {
            let text = without.replace(
                "[distribution]",
                &format!("[distribution]\npublisher = \"{bad}\""),
            );
            assert!(
                Identity::from_manifest_with_links(&text).is_err(),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn copyright_years_cover_since_to_now() {
        let l = links();
        assert_eq!(l.author.as_deref(), Some("Tiago Conceição"));
        assert_eq!(l.copyright_years(2026).as_deref(), Some("2026"));
        assert_eq!(l.copyright_years(2031).as_deref(), Some("2026-2031"));
        // A clock set in the past never produces a reversed range.
        assert_eq!(l.copyright_years(2001).as_deref(), Some("2026"));
        let bad = MANIFEST.replace("copyright_since = 2026", "copyright_since = 12");
        assert!(Identity::from_manifest_with_links(&bad).is_err());
    }

    #[test]
    fn rejects_inconsistent_clearance() {
        let bad = MANIFEST
            .replace("provisional = false", "provisional = true")
            .replace("public_name_cleared = false", "public_name_cleared = true");
        assert!(Identity::from_manifest(&bad).is_err());
    }
}
