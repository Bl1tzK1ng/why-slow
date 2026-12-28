use std::os::windows::process::CommandExt;
use std::process::Command;

use crate::models::{GpuMetrics, GpuVendor};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn collect_nvidia_smi() -> Vec<GpuMetrics> {
    let output = Command::new("nvidia-smi")
        .args([
            "--query-gpu=name,utilization.gpu,memory.used,memory.total,temperature.gpu,power.draw,clocks_throttle_reasons.hw_thermal_slowdown,clocks_throttle_reasons.hw_power_brake_slowdown,clocks_throttle_reasons.sw_thermal_slowdown",
            "--format=csv,noheader,nounits",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    let Ok(out) = output else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }

    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut gpus = Vec::new();
    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
        if cols.len() < 6 {
            continue;
        }
        let name = cols[0].to_string();
        let utilization_pct = cols[1].parse::<f32>().ok();
        let vram_used_mb = cols[2].parse::<f64>().ok().map(|v| v.round() as u64);
        let vram_total_mb = cols[3].parse::<f64>().ok().map(|v| v.round() as u64);
        let temp_c = cols[4].parse::<f64>().ok().map(|v| v.round() as u32);
        let power_w = cols[5].parse::<f32>().ok();

        let mut throttle_reasons = Vec::new();
        if cols.get(6).map(|s| s.eq_ignore_ascii_case("Active")).unwrap_or(false) {
            throttle_reasons.push("Hardware Thermal Slowdown".to_string());
        }
        if cols.get(7).map(|s| s.eq_ignore_ascii_case("Active")).unwrap_or(false) {
            throttle_reasons.push("Hardware Power Brake".to_string());
        }
        if cols.get(8).map(|s| s.eq_ignore_ascii_case("Active")).unwrap_or(false) {
            throttle_reasons.push("Software Thermal Slowdown".to_string());
        }

        gpus.push(GpuMetrics {
            name,
            vendor: GpuVendor::Nvidia,
            utilization_pct,
            vram_used_mb,
            vram_total_mb,
            temp_c,
            power_w,
            throttle_reasons,
            source: "nvidia-smi".to_string(),
        });
    }
    gpus
}

pub fn build_pdh_fallback_gpu(pdh_gpu_util: Option<f32>, total_pid_vram_mb: u64) -> Option<GpuMetrics> {
    if pdh_gpu_util.is_none() && total_pid_vram_mb == 0 {
        return None;
    }
    Some(GpuMetrics {
        name: "GPU (Windows PDH)".to_string(),
        vendor: GpuVendor::Unknown,
        utilization_pct: pdh_gpu_util,
        vram_used_mb: if total_pid_vram_mb > 0 {
            Some(total_pid_vram_mb)
        } else {
            None
        },
        vram_total_mb: None,
        temp_c: None,
        power_w: None,
        throttle_reasons: Vec::new(),
        source: "pdh".to_string(),
    })
}
