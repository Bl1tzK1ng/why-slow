use std::collections::HashMap;

use sysinfo::System;

use crate::knowledge::{classify_process, is_protected_process};
use crate::models::{AppCategory, AppGroup, Lang};

pub fn group_processes(
    sys: &System,
    elapsed_secs: f64,
    logical_cores: usize,
    pid_vram_mb: &HashMap<u32, u64>,
    lang: Lang,
) -> (Vec<AppGroup>, Vec<String>) {
    struct Acc {
        group_key: String,
        display_name: String,
        human_description: String,
        category: AppCategory,
        process_count: usize,
        pids: Vec<u32>,
        cpu_pct: f32,
        ram_bytes: u64,
        disk_mb_s: f64,
        vram_mb: u64,
        is_protected: bool,
        is_known_background_hog: bool,
    }

    let cores = logical_cores.max(1) as f32;
    let dt = elapsed_secs.max(0.1);
    let mut groups: HashMap<String, Acc> = HashMap::new();
    let mut win_tasks: Vec<String> = Vec::new();

    for (pid, proc_info) in sys.processes() {
        let raw_name = proc_info.name().to_string_lossy().to_string();
        if raw_name.eq_ignore_ascii_case("System Idle Process") || raw_name.eq_ignore_ascii_case("Idle") {
            continue;
        }

        let pid_u32 = pid.as_u32();
        let meta = classify_process(&raw_name);

        let cpu_norm = (proc_info.cpu_usage() / cores).clamp(0.0, 100.0);
        let ram = proc_info.memory();
        let disk_usage = proc_info.disk_usage();
        let disk_mb_s = ((disk_usage.read_bytes + disk_usage.written_bytes) as f64 / (1024.0 * 1024.0)) / dt;
        let vram_mb = pid_vram_mb.get(&pid_u32).copied().unwrap_or(0);

        if let Some(task_label) = meta.windows_task_label(lang) {
            if cpu_norm >= 1.5 || disk_mb_s >= 5.0 {
                let label = task_label.to_string();
                if !win_tasks.contains(&label) {
                    win_tasks.push(label);
                }
            }
        }

        let entry = groups.entry(meta.group_key.clone()).or_insert_with(|| Acc {
            group_key: meta.group_key.clone(),
            display_name: meta.display_name.clone(),
            human_description: meta.description(lang).to_string(),
            category: meta.category,
            process_count: 0,
            pids: Vec::new(),
            cpu_pct: 0.0,
            ram_bytes: 0,
            disk_mb_s: 0.0,
            vram_mb: 0,
            is_protected: meta.is_protected,
            is_known_background_hog: meta.is_known_background_hog,
        });

        entry.process_count += 1;
        entry.pids.push(pid_u32);
        entry.cpu_pct += cpu_norm;
        entry.ram_bytes = entry.ram_bytes.saturating_add(ram);
        entry.disk_mb_s += disk_mb_s;
        entry.vram_mb = entry.vram_mb.saturating_add(vram_mb);
        // Any protected child process marks the group protected.
        if is_protected_process(&raw_name) {
            entry.is_protected = true;
        }
    }

    let mut result: Vec<AppGroup> = groups
        .into_values()
        .map(|a| AppGroup {
            group_key: a.group_key,
            display_name: a.display_name,
            human_description: a.human_description,
            category: a.category,
            process_count: a.process_count,
            pids: a.pids,
            cpu_pct: a.cpu_pct,
            ram_bytes: a.ram_bytes,
            disk_mb_s: a.disk_mb_s,
            vram_mb: a.vram_mb,
            is_protected: a.is_protected,
            is_known_background_hog: a.is_known_background_hog,
        })
        .collect();

    // Sort by composite impact (CPU + RAM share + Disk I/O + modest VRAM weight)
    result.sort_by(|a, b| {
        let score = |g: &AppGroup| -> f64 {
            (g.cpu_pct as f64 * 2.5)
                + (g.ram_bytes as f64 / (1024.0 * 1024.0 * 1024.0)) * 12.0
                + (g.disk_mb_s * 1.2)
                + (g.vram_mb as f64 / 1024.0) * 1.5
        };
        score(b)
            .partial_cmp(&score(a))
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    (result, win_tasks)
}
