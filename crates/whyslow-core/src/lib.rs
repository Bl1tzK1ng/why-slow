pub mod actions;
pub mod collectors;
pub mod engine;
pub mod i18n;
pub mod knowledge;
pub mod logger;
pub mod models;
pub mod reporter;
pub mod updater;
pub mod watcher;
pub mod win32;

use logger::LogLevel;
use models::{DiagnosticReport, Lang, Severity};

pub fn detect_language() -> Lang {
    win32::detect_ui_language()
}

pub fn run_scan(quick: bool, lang: Lang) -> DiagnosticReport {
    logger::log(
        LogLevel::Scan,
        "scan",
        format!(
            "Starting {} diagnostic scan (lang={})",
            if quick { "quick" } else { "full" },
            lang.code()
        ),
    );
    let inputs = collectors::collect_snapshot(quick, lang);
    let report = engine::analyze(inputs, lang);

    logger::log(
        LogLevel::Scan,
        "scan",
        format!(
            "Scan finished in {} ms: score={}/100 ({:?}), CPU={:.0}%, RAM={:.0}%, DiskActive={:.0}%, NetDown={:.1}Mbps",
            report.scan_duration_ms,
            report.health_score,
            report.status,
            report.cpu.total_pct,
            report.memory.used_pct,
            report.disk.active_pct.unwrap_or(0.0),
            report.network.download_mbps,
        ),
    );
    for f in &report.findings {
        if matches!(f.severity, Severity::Critical | Severity::Warning) {
            let lvl = if f.severity == Severity::Critical {
                LogLevel::Warn
            } else {
                LogLevel::Info
            };
            logger::log(lvl, "engine", format!("[{}] {} ({})", f.id, f.title, f.evidence));
        }
    }
    report
}
