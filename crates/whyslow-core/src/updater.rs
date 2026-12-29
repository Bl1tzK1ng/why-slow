use serde::Deserialize;

use crate::logger::{self, LogLevel};
use crate::win32::{self, HttpError};

pub const REPO_OWNER: &str = "Bl1tzK1ng";
pub const REPO_NAME: &str = "why-slow";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/Bl1tzK1ng/why-slow/releases/latest";
pub const RELEASES_PAGE_URL: &str = "https://github.com/Bl1tzK1ng/why-slow/releases";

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
}

#[derive(Debug, Clone)]
pub enum UpdateCheckResult {
    UpToDate { current_version: String },
    UpdateAvailable(UpdateInfo),
    NoReleasesYet,
    Failed(String),
}

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: String,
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

pub fn is_trusted_release_url(url: &str) -> bool {
    let prefix = format!("https://github.com/{REPO_OWNER}/{REPO_NAME}/");
    url.starts_with(&prefix)
}

pub fn check_for_update(_kind: BinaryKind) -> UpdateCheckResult {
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

    let safe_url = if is_trusted_release_url(&release.html_url) {
        release.html_url
    } else {
        RELEASES_PAGE_URL.to_string()
    };

    logger::log(
        LogLevel::Info,
        "updater",
        format!("Update available: {CURRENT_VERSION} -> {}", release.tag_name),
    );

    UpdateCheckResult::UpdateAvailable(UpdateInfo {
        current_version: CURRENT_VERSION.to_string(),
        latest_version: latest_clean,
        tag_name: release.tag_name,
        release_url: safe_url,
        release_notes: release.body,
    })
}

pub fn open_release_page(info: &UpdateInfo) -> Result<(), String> {
    let target = if is_trusted_release_url(&info.release_url) {
        info.release_url.as_str()
    } else {
        RELEASES_PAGE_URL
    };
    logger::log(
        LogLevel::Action,
        "updater",
        format!("Opened release page for {}: {target}", info.tag_name),
    );
    win32::open_url_or_uri(target)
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
    fn trusted_release_url_policy() {
        assert!(is_trusted_release_url(
            "https://github.com/Bl1tzK1ng/why-slow/releases/tag/v0.2.0"
        ));
        assert!(!is_trusted_release_url(
            "http://github.com/Bl1tzK1ng/why-slow/releases"
        ));
        assert!(!is_trusted_release_url(
            "https://github.com/someone-else/why-slow/releases"
        ));
        assert!(!is_trusted_release_url("https://evil.example.com/why-slow.exe"));
    }
}
