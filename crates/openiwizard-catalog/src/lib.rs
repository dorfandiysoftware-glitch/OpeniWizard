//! Catalog data model for OpeniWizard.
//!
//! The catalog is plain JSON (see `catalog/*.json`). Every download must come
//! from an official host listed in `official_hosts`; [`Category::validate`]
//! enforces that rule so that a bad entry fails CI instead of reaching users.

use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};
use url::Url;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Openness {
    /// Fully free/open-source licence.
    Foss,
    /// Source is available but with restrictions or closed parts.
    Oss,
    /// Source is not available.
    Closed,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlatformInfo {
    /// Oldest supported OS version ("xp", "vista", "7", "8", "8.1", "10", "11").
    pub min: String,
    pub arch: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InstallerKind {
    Exe,
    Msi,
}

/// Direct-download description. The trust anchor is the Authenticode signature:
/// the downloaded file must be validly signed by a subject containing `publisher`.
#[derive(Debug, Clone, Deserialize)]
pub struct Installer {
    pub url: String,
    pub kind: InstallerKind,
    #[serde(default)]
    pub silent_args: Vec<String>,
    /// Text that must appear in the signer certificate subject (case-insensitive).
    pub publisher: String,
    /// Extra hosts the download may be redirected through (CDNs), besides `official_hosts`.
    #[serde(default)]
    pub redirect_hosts: Vec<String>,
    /// Exit codes besides 0 and 3010 that mean "fine" (e.g. 1638 = a newer version is already installed).
    #[serde(default)]
    pub ok_codes: Vec<i32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct App {
    pub id: String,
    pub name: String,
    pub openness: Openness,
    /// True only when the licence was checked against the project itself.
    pub openness_verified: bool,
    #[serde(default)]
    pub evidence_url: Option<String>,
    /// Licence name as shown to the user.
    #[serde(default)]
    pub license: String,
    /// Abandoned upstream (no longer developed).
    #[serde(default)]
    pub abandoned: bool,
    /// "evidence_url" (checked against the project) or "user" (told by the maintainer, not yet checked).
    #[serde(default)]
    pub license_source: String,
    #[serde(default)]
    pub engine: String,
    pub homepage: String,
    pub download_page: String,
    pub official_hosts: Vec<String>,
    #[serde(default)]
    pub platforms: BTreeMap<String, PlatformInfo>,
    #[serde(default)]
    pub notes: String,
    /// Direct installer (Windows). Without it the app only links to the official page.
    #[serde(default)]
    pub installer: Option<Installer>,
    /// Icon candidates, tried in order; each must be https on one of `official_hosts`.
    #[serde(default)]
    pub icons: Vec<String>,
    /// Extra hosts allowed for icons only (images are decoded, never executed).
    #[serde(default)]
    pub icon_hosts: Vec<String>,
    /// Use only the left square of the icon (to cut a wordmark off a logo lockup).
    #[serde(default)]
    pub icon_crop_left_square: bool,
}

impl App {
    /// Hosts a download of the installer may touch.
    pub fn download_hosts(&self) -> Vec<String> {
        let mut v = self.official_hosts.clone();
        if let Some(i) = &self.installer {
            v.extend(i.redirect_hosts.iter().cloned());
        }
        v
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Category {
    pub category: String,
    pub title: String,
    pub apps: Vec<App>,
}

const WINDOWS_VERSIONS: &[&str] = &["xp", "vista", "7", "8", "8.1", "10", "11"];
const PLATFORMS: &[&str] = &["windows", "android", "ios"];

impl Category {
    pub fn parse(json: &str) -> Result<Category, serde_json::Error> {
        serde_json::from_str(json)
    }

    /// Returns every problem found (empty vec means the category is valid).
    pub fn validate(&self) -> Vec<String> {
        let mut errs = Vec::new();
        let mut seen = HashSet::new();
        for app in &self.apps {
            let id = &app.id;
            if !seen.insert(id.clone()) {
                errs.push(format!("{id}: duplicate id"));
            }
            if id.is_empty() || !id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
                errs.push(format!("{id}: id must be lowercase kebab-case"));
            }
            if app.openness_verified && app.evidence_url.as_deref().unwrap_or("").is_empty() {
                errs.push(format!("{id}: verified openness needs evidence_url"));
            }
            if false {
                errs.push(format!("{id}: license is empty"));
            }
            if !app.license.is_empty() && app.license_source != "user" && app.license_source != "evidence_url" {
                errs.push(format!("{id}: license_source must be user or evidence_url"));
            }
            if app.official_hosts.is_empty() {
                errs.push(format!("{id}: official_hosts is empty"));
            }
            for (field, value) in [("homepage", &app.homepage), ("download_page", &app.download_page)] {
                match Url::parse(value) {
                    Ok(u) if u.scheme() == "https" => {
                        let host = u.host_str().unwrap_or("");
                        if !app.official_hosts.iter().any(|h| h == host) {
                            errs.push(format!("{id}: {field} host {host} is not in official_hosts"));
                        }
                    }
                    _ => errs.push(format!("{id}: {field} must be an https URL")),
                }
            }
            if let Some(ev) = &app.evidence_url {
                if Url::parse(ev).map(|u| u.scheme() != "https").unwrap_or(true) {
                    errs.push(format!("{id}: evidence_url must be an https URL"));
                }
            }
            for ic in &app.icons {
                match Url::parse(ic) {
                    Ok(u) if u.scheme() == "https" && app.official_hosts.iter().chain(app.icon_hosts.iter()).any(|h| Some(h.as_str()) == u.host_str()) => {}
                    _ => errs.push(format!("{id}: icon {ic} must be https on official_hosts or icon_hosts")),
                }
            }
            if let Some(inst) = &app.installer {
                match Url::parse(&inst.url) {
                    Ok(u) if u.scheme() == "https" => {
                        let host = u.host_str().unwrap_or("");
                        if !app.official_hosts.iter().any(|h| h == host) {
                            errs.push(format!("{id}: installer host {host} is not in official_hosts"));
                        }
                    }
                    _ => errs.push(format!("{id}: installer url must be https")),
                }
                if inst.publisher.trim().is_empty() {
                    errs.push(format!("{id}: installer needs a publisher to check the signature against"));
                }
                for h in &inst.redirect_hosts {
                    if h.contains('/') || h.contains(':') {
                        errs.push(format!("{id}: redirect host {h} must be a bare host name"));
                    }
                }
            }
            for (p, info) in &app.platforms {
                if !PLATFORMS.contains(&p.as_str()) {
                    errs.push(format!("{id}: unknown platform {p}"));
                }
                if p == "windows" && !WINDOWS_VERSIONS.contains(&info.min.as_str()) {
                    errs.push(format!("{id}: unknown windows version {}", info.min));
                }
                if info.arch.is_empty() {
                    errs.push(format!("{id}: {p} has no arch"));
                }
            }
        }
        errs
    }
}
