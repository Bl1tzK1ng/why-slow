use std::fs;
use std::path::PathBuf;
use std::process::Command;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::logger::{self, LogLevel};
use crate::models::Lang;
use crate::win32::{self, HttpError};

pub const REPO_OWNER: &str = "lcandreas02-rgb";
pub const REPO_NAME: &str = "why-slow";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/lcandreas02-rgb/why-slow/releases/latest";
pub const RELEASES_PAGE_URL: &str = "https://github.com/lcandreas02-rgb/why-slow/releases";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryKind {
    Cli,
    Gui,
}

impl BinaryKind {
    pub fn asset_name(self) -> &'static str {
        match self {
            Self::Cli => "why-slow.exe",
            Self::Gui => "why-slow-gui.exe",
        }
    }
}

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub tag_name: String,
    pub release_url: String,
    pub release_notes: String,
    pub asset_download_url: Option<String>,
    pub sha256sums_url: Option<String>,
}

#[derive(Debug, Clone)]
pub enum UpdateCheckResult {
    UpToDate { current_version: String },
    UpdateAvailable(UpdateInfo),
    NoReleasesYet,
    Failed(String),
}

#[derive(Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

pub fn parse_semver(s: &str) -> Option<(u64, u64, u64)> {
    let clean = s.trim().trim_start_matches(['v', 'V']);
    let core = clean.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(c), Some(l)) => l > c,
        _ => false,
    }
}

pub fn is_trusted_download_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host_port = rest.split('/').next().unwrap_or("");
    let host = host_port.split(':').next().unwrap_or("").to_ascii_lowercase();
    host == "github.com"
        || host == "objects.githubusercontent.com"
        || host == "release-assets.githubusercontent.com"
        || host.ends_with(".githubusercontent.com")
}

pub fn parse_sha256sums(content: &str, asset_name: &str) -> Option<String> {
    let target_lower = asset_name.to_ascii_lowercase();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(file_raw) = parts.next() else {
            continue;
        };
        let file = file_raw.trim_start_matches('*');
        let file_base = file
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(file)
            .to_ascii_lowercase();
        if file_base == target_lower
            && hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

pub fn compute_sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn cleanup_old_binary() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let old = PathBuf::from(format!("{}.old", exe.display()));
    if old.exists() {
        let _ = fs::remove_file(&old);
    }
}

pub fn check_for_update(kind: BinaryKind) -> UpdateCheckResult {
    let ua = format!("why-slow/{CURRENT_VERSION}");
    let headers = "Accept: application/vnd.github+json\r\n";
    let bytes = match win32::https_get(LATEST_RELEASE_API, &ua, Some(headers), 4500, 512 * 1024) {
        Ok(b) => b,
        Err(HttpError::Status(404)) => {
            logger::log(LogLevel::Info, "updater", "No GitHub releases published yet (404)");
            return UpdateCheckResult::NoReleasesYet;
        }
        Err(HttpError::Status(code)) => {
            let msg = format!("GitHub API HTTP {code}");
            logger::log(LogLevel::Warn, "updater", &msg);
            return UpdateCheckResult::Failed(msg);
        }
        Err(HttpError::Transport(e)) => {
            logger::log(LogLevel::Warn, "updater", format!("Update check error: {e}"));
            return UpdateCheckResult::Failed(e);
        }
    };

    let release: GithubRelease = match serde_json::from_slice(&bytes) {
        Ok(r) => r,
        Err(e) => {
            let msg = format!("Invalid GitHub release JSON: {e}");
            logger::log(LogLevel::Warn, "updater", &msg);
            return UpdateCheckResult::Failed(msg);
        }
    };

    let latest_clean = release.tag_name.trim_start_matches(['v', 'V']).to_string();
    if !is_newer_version(CURRENT_VERSION, &release.tag_name) {
        logger::log(
            LogLevel::Info,
            "updater",
            format!("Up to date (current={CURRENT_VERSION}, latest={})", release.tag_name),
        );
        return UpdateCheckResult::UpToDate {
            current_version: CURRENT_VERSION.to_string(),
        };
    }

    let wanted_name = kind.asset_name();
    let asset_download_url = release
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(wanted_name))
        .map(|a| a.browser_download_url.clone());

    let sha256sums_url = release
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS.txt"))
        .map(|a| a.browser_download_url.clone());

    logger::log(
        LogLevel::Info,
        "updater",
        format!(
            "Update available: {} -> {} (asset={})",
            CURRENT_VERSION,
            release.tag_name,
            asset_download_url.as_deref().unwrap_or("missing")
        ),
    );

    UpdateCheckResult::UpdateAvailable(UpdateInfo {
        current_version: CURRENT_VERSION.to_string(),
        latest_version: latest_clean,
        tag_name: release.tag_name,
        release_url: release.html_url,
        release_notes: release.body,
        asset_download_url,
        sha256sums_url,
    })
}

pub fn download_and_apply_update(
    info: &UpdateInfo,
    kind: BinaryKind,
    relaunch: bool,
    lang: Lang,
) -> Result<String, String> {
    let url = info.asset_download_url.as_deref().ok_or_else(|| match lang {
        Lang::De => format!(
            "Release {} enthält keine '{}'-Datei.",
            info.tag_name,
            kind.asset_name()
        ),
        Lang::En => format!(
            "Release {} does not contain asset '{}'.",
            info.tag_name,
            kind.asset_name()
        ),
    })?;

    if !is_trusted_download_url(url) {
        return Err(format!("Refusing untrusted download URL: {url}"));
    }

    let ua = format!("why-slow/{CURRENT_VERSION}");
    logger::log(LogLevel::Action, "updater", format!("Downloading {} from {url}", kind.asset_name()));
    let bytes = win32::https_get(url, &ua, None, 30_000, 48 * 1024 * 1024)
        .map_err(|e| format!("Download failed: {e}"))?;

    if bytes.len() < 64 * 1024 || !bytes.starts_with(b"MZ") {
        return Err("Downloaded file is not a valid Windows executable".to_string());
    }

    // Verify SHA-256 against SHA256SUMS.txt if present
    if let Some(ref sums_url) = info.sha256sums_url {
        if !is_trusted_download_url(sums_url) {
            return Err(format!("Untrusted SHA256SUMS URL: {sums_url}"));
        }
        let sum_bytes = win32::https_get(sums_url, &ua, None, 10_000, 256 * 1024)
            .map_err(|e| format!("Failed to download SHA256SUMS.txt: {e}"))?;
        let sum_text = String::from_utf8_lossy(&sum_bytes);
        if let Some(expected) = parse_sha256sums(&sum_text, kind.asset_name()) {
            let actual = compute_sha256_hex(&bytes);
            if actual != expected {
                logger::log(
                    LogLevel::Error,
                    "updater",
                    format!("SHA-256 mismatch! expected={expected}, actual={actual}"),
                );
                return Err(match lang {
                    Lang::De => "SHA-256 Prüfsumme stimmt nicht überein! Update abgebrochen.".to_string(),
                    Lang::En => "SHA-256 checksum mismatch! Update aborted.".to_string(),
                });
            }
            logger::log(LogLevel::Action, "updater", format!("SHA-256 verified: {actual}"));
        }
    }

    let current_exe = std::env::current_exe().map_err(|e| format!("current_exe failed: {e}"))?;
    let new_exe = PathBuf::from(format!("{}.new", current_exe.display()));
    let old_exe = PathBuf::from(format!("{}.old", current_exe.display()));

    fs::write(&new_exe, &bytes).map_err(|e| format!("Write failed: {e}"))?;
    if old_exe.exists() {
        let _ = fs::remove_file(&old_exe);
    }

    fs::rename(&current_exe, &old_exe).map_err(|e| {
        let _ = fs::remove_file(&new_exe);
        format!("Could not stage current exe: {e}")
    })?;

    if let Err(e) = fs::rename(&new_exe, &current_exe) {
        let _ = fs::rename(&old_exe, &current_exe);
        let _ = fs::remove_file(&new_exe);
        return Err(format!("Could not install new exe: {e}"));
    }

    let ok_msg = match lang {
        Lang::De => format!("Erfolgreich auf {} aktualisiert!", info.tag_name),
        Lang::En => format!("Updated to {} successfully!", info.tag_name),
    };
    logger::log(LogLevel::Action, "updater", ok_msg.clone());

    if relaunch {
        let _ = Command::new(&current_exe).spawn();
    }

    Ok(ok_msg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_works() {
        assert!(is_newer_version("0.1.0", "v0.2.0"));
        assert!(is_newer_version("0.1.0", "0.1.1"));
        assert!(is_newer_version("0.9.9", "v1.0.0"));
        assert!(!is_newer_version("0.2.0", "v0.2.0"));
        assert!(!is_newer_version("0.3.0", "v0.2.9"));
        assert!(!is_newer_version("1.0.0", "v0.9.9"));
    }

    #[test]
    fn sha256sums_parsing_and_digest_verification() {
        let sample = b"hello why-slow";
        let actual = compute_sha256_hex(sample);
        assert_eq!(actual.len(), 64);

        let sums = format!(
            "{}  why-slow.exe\n{} *dist/why-slow-gui.exe\n",
            "a".repeat(64),
            actual
        );
        assert_eq!(parse_sha256sums(&sums, "why-slow.exe"), Some("a".repeat(64)));
        assert_eq!(parse_sha256sums(&sums, "why-slow-gui.exe"), Some(actual));
        assert_eq!(parse_sha256sums(&sums, "other.exe"), None);
    }

    #[test]
    fn trusted_download_url_policy() {
        assert!(is_trusted_download_url(
            "https://github.com/lcandreas02-rgb/why-slow/releases/download/v0.2.0/why-slow.exe"
        ));
        assert!(is_trusted_download_url(
            "https://objects.githubusercontent.com/github-production-release-asset-2e65be/abc"
        ));
        assert!(!is_trusted_download_url("http://github.com/evil.exe"));
        assert!(!is_trusted_download_url("https://evil.example.com/why-slow.exe"));
        assert!(!is_trusted_download_url("https://github.com.evil.com/why-slow.exe"));
    }
}
