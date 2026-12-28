use std::os::windows::process::CommandExt;
use std::process::Command;

use sysinfo::{ProcessesToUpdate, ProcessRefreshKind, System};

use crate::knowledge::is_protected_process;
use crate::logger::{self, LogLevel};
use crate::models::{AppGroup, Lang};
use crate::win32;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const HIGH_PERF_GUID: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
const BALANCED_GUID: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";

pub fn terminate_app_group(group: &AppGroup, lang: Lang) -> Result<String, String> {
    if group.is_protected || is_protected_process(&group.group_key) {
        return Err(match lang {
            Lang::De => format!("Geschützter Systemprozess '{}' kann nicht beendet werden.", group.display_name),
            Lang::En => format!("Protected Windows process '{}' cannot be terminated.", group.display_name),
        });
    }
    if group.pids.is_empty() {
        return Err(match lang {
            Lang::De => "Keine laufenden PIDs für diese App gefunden.".to_string(),
            Lang::En => "No running PIDs found for this app.".to_string(),
        });
    }

    // Re-verify live process names by PID before terminating anything!
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    for &pid in &group.pids {
        if let Some(p) = sys.process(sysinfo::Pid::from_u32(pid)) {
            let live_name = p.name().to_string_lossy();
            if is_protected_process(&live_name) {
                return Err(match lang {
                    Lang::De => format!("Abbruch: PID {pid} ({live_name}) ist geschützt."),
                    Lang::En => format!("Refused: PID {pid} ({live_name}) is a protected system process."),
                });
            }
        }
    }

    let mut terminated = 0usize;
    let mut last_err: Option<String> = None;
    for &pid in &group.pids {
        match win32::terminate_pid(pid) {
            Ok(()) => terminated += 1,
            Err(e) => last_err = Some(e),
        }
    }

    if terminated > 0 {
        let msg = match lang {
            Lang::De => format!("{} ({} Prozess(e)) beendet.", group.display_name, terminated),
            Lang::En => format!("Closed {} ({} process(es)).", group.display_name, terminated),
        };
        logger::log(LogLevel::Action, "actions", msg.clone());
        Ok(msg)
    } else {
        let err = last_err.unwrap_or_else(|| "No processes could be terminated".to_string());
        logger::log(LogLevel::Warn, "actions", format!("Terminate failed for {}: {err}", group.display_name));
        Err(err)
    }
}

pub fn set_power_plan(high_perf: bool, lang: Lang) -> Result<String, String> {
    if high_perf {
        let out = Command::new("powercfg")
            .args(["/setactive", HIGH_PERF_GUID])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("powercfg failed: {e}"))?;
        if out.status.success() {
            let msg = match lang {
                Lang::De => "Energieplan auf „Höchstleistung“ umgestellt.".to_string(),
                Lang::En => "Switched power plan to High Performance.".to_string(),
            };
            logger::log(LogLevel::Action, "actions", msg.clone());
            return Ok(msg);
        }
    }

    let out = Command::new("powercfg")
        .args(["/setactive", BALANCED_GUID])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("powercfg failed: {e}"))?;
    if out.status.success() {
        let msg = match lang {
            Lang::De => "Energieplan auf „Ausbalanciert“ umgestellt.".to_string(),
            Lang::En => "Switched power plan to Balanced.".to_string(),
        };
        logger::log(LogLevel::Action, "actions", msg.clone());
        Ok(msg)
    } else {
        logger::log(LogLevel::Warn, "actions", "Failed to switch power plan via powercfg");
        Err(match lang {
            Lang::De => "Energieplan konnte nicht geändert werden.".to_string(),
            Lang::En => "Could not switch Windows power plan.".to_string(),
        })
    }
}

pub fn open_storage_settings() -> Result<(), String> {
    logger::log(LogLevel::Action, "actions", "Opened Windows storage settings");
    win32::open_url_or_uri("ms-settings:storagesense")
}

pub fn open_log_folder() -> Result<(), String> {
    let dir = logger::log_dir_path();
    let _ = std::fs::create_dir_all(&dir);
    let target = dir.to_string_lossy().to_string();
    logger::log(LogLevel::Action, "actions", format!("Opened log folder: {target}"));
    win32::open_url_or_uri(&target)
}

pub fn copy_to_clipboard(text: &str) -> Result<(), String> {
    win32::set_clipboard_text(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::AppCategory;

    #[test]
    fn refuses_protected_group_termination() {
        let protected = AppGroup {
            group_key: "svchost".to_string(),
            display_name: "Windows Service Host".to_string(),
            human_description: "Core services".to_string(),
            category: AppCategory::WindowsSystem,
            process_count: 1,
            pids: vec![4],
            cpu_pct: 2.0,
            ram_bytes: 100_000_000,
            disk_mb_s: 0.0,
            vram_mb: 0,
            is_protected: true,
            is_known_background_hog: false,
        };
        assert!(terminate_app_group(&protected, Lang::En).is_err());

        // Even if caller forgot is_protected flag, protected group_key still blocks!
        let sneaky = AppGroup {
            group_key: "lsass.exe".to_string(),
            is_protected: false,
            ..protected
        };
        assert!(terminate_app_group(&sneaky, Lang::En).is_err());
    }
}
