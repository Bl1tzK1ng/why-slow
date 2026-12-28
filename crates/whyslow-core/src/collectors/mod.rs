pub mod gpu;
pub mod network;
pub mod processes;

use std::thread;
use std::time::{Duration, Instant};

use chrono::Utc;
use sysinfo::{CpuRefreshKind, DiskKind, Disks, MemoryRefreshKind, Networks, ProcessRefreshKind, RefreshKind, System};

use crate::models::{
    CpuMetrics, DiskMetrics, DriveInfo, Lang, MemoryMetrics, NetworkMetrics, PowerAndSystem,
    SnapshotInputs,
};
use crate::win32;

pub fn collect_snapshot(quick: bool, lang: Lang) -> SnapshotInputs {
    let start = Instant::now();
    let sample_window = Duration::from_millis(if quick { 600 } else { 1350 });

    let pdh = win32::PdhSampler::open();
    if let Some(ref p) = pdh {
        p.collect_first();
    }

    let refresh_kind = RefreshKind::nothing()
        .with_cpu(CpuRefreshKind::everything())
        .with_memory(MemoryRefreshKind::everything())
        .with_processes(ProcessRefreshKind::everything());
    let mut sys = System::new_with_specifics(refresh_kind);
    let mut networks = Networks::new_with_refreshed_list();

    let net_handle = thread::spawn(move || network::probe_latencies(quick, lang));
    let gpu_handle = thread::spawn(gpu::collect_nvidia_smi);

    let elapsed_so_far = start.elapsed();
    if elapsed_so_far < sample_window {
        thread::sleep(sample_window - elapsed_so_far);
    }

    let sample_dt = start.elapsed().as_secs_f64().max(0.2);

    sys.refresh_cpu_all();
    sys.refresh_memory();
    sys.refresh_processes_specifics(sysinfo::ProcessesToUpdate::All, true, ProcessRefreshKind::everything());
    networks.refresh(true);

    let pdh_values = pdh.as_ref().map(|p| p.collect_second());
    let pdh_active = pdh_values.as_ref().and_then(|v| v.disk_active_pct);
    let pdh_queue = pdh_values.as_ref().and_then(|v| v.disk_queue_length);
    let pdh_gpu_util = pdh_values.as_ref().and_then(|v| v.gpu_util_pct);

    // CPU metrics
    let cpus = sys.cpus();
    let logical_cores = cpus.len().max(1);
    let physical_cores = sys.physical_core_count().unwrap_or(logical_cores);
    let mut max_core_pct = 0.0f32;
    let mut max_core_index = 0usize;
    let mut freq_sum = 0u64;
    for (idx, c) in cpus.iter().enumerate() {
        let u = c.cpu_usage();
        if u > max_core_pct {
            max_core_pct = u;
            max_core_index = idx;
        }
        freq_sum += c.frequency();
    }
    let avg_freq_mhz = freq_sum / logical_cores as u64;
    let brand = cpus
        .first()
        .map(|c| c.brand().trim().to_string())
        .unwrap_or_else(|| "Unknown CPU".to_string());
    let base_freq_mhz = parse_base_mhz_from_brand(&brand).unwrap_or(avg_freq_mhz);

    let cpu = CpuMetrics {
        total_pct: sys.global_cpu_usage(),
        max_core_pct,
        max_core_index,
        logical_cores,
        physical_cores,
        freq_mhz: avg_freq_mhz,
        base_freq_mhz,
        brand,
    };

    // Memory metrics
    let total_mem = sys.total_memory();
    let used_mem = sys.used_memory();
    let avail_mem = sys.available_memory();
    let used_pct = if total_mem > 0 {
        (used_mem as f32 / total_mem as f32) * 100.0
    } else {
        0.0
    };
    let total_swap = sys.total_swap();
    let used_swap = sys.used_swap();
    let swap_used_pct = if total_swap > 0 {
        (used_swap as f32 / total_swap as f32) * 100.0
    } else {
        0.0
    };
    let memory = MemoryMetrics {
        used_bytes: used_mem,
        total_bytes: total_mem,
        available_bytes: avail_mem,
        used_pct,
        swap_used_bytes: used_swap,
        swap_total_bytes: total_swap,
        swap_used_pct,
        pages_per_sec: pdh_values.as_ref().and_then(|v| v.memory_pages_per_sec),
    };

    // Network throughput
    let mut rx_bytes = 0u64;
    let mut tx_bytes = 0u64;
    for (_iface, data) in &networks {
        rx_bytes = rx_bytes.saturating_add(data.received());
        tx_bytes = tx_bytes.saturating_add(data.transmitted());
    }
    let download_mbps = (rx_bytes as f64 * 8.0) / (sample_dt * 1_000_000.0);
    let upload_mbps = (tx_bytes as f64 * 8.0) / (sample_dt * 1_000_000.0);

    let lat_res = net_handle.join().unwrap_or(network::LatencyProbeResult {
        gateway_ip: None,
        gateway_ping: None,
        internet_pings: Vec::new(),
    });
    let network = NetworkMetrics {
        download_mbps,
        upload_mbps,
        gateway_ip: lat_res.gateway_ip,
        gateway_ping: lat_res.gateway_ping,
        internet_pings: lat_res.internet_pings,
    };

    // GPUs: prefer nvidia-smi, supplement or fallback with PDH
    let mut gpus = gpu_handle.join().unwrap_or_default();
    let max_known_vram_mb = gpus.iter().filter_map(|g| g.vram_total_mb).max();

    // Processes + per-PID VRAM (filter out driver virtual/outlier allocations exceeding physical VRAM)
    let mut pid_vram = pdh_values
        .map(|v| v.pid_vram_mb)
        .unwrap_or_default();
    if let Some(cap_mb) = max_known_vram_mb {
        pid_vram.retain(|_, &mut mb| mb <= cap_mb);
    }
    let (top_apps, active_windows_tasks) =
        processes::group_processes(&sys, sample_dt, logical_cores, &pid_vram, lang);

    // Compute read/write MB/s across all non-idle processes
    let mut total_read_bytes = 0u64;
    let mut total_write_bytes = 0u64;
    for (_pid, p) in sys.processes() {
        let d = p.disk_usage();
        total_read_bytes = total_read_bytes.saturating_add(d.read_bytes);
        total_write_bytes = total_write_bytes.saturating_add(d.written_bytes);
    }
    let read_mb_s = (total_read_bytes as f64 / (1024.0 * 1024.0)) / sample_dt;
    let write_mb_s = (total_write_bytes as f64 / (1024.0 * 1024.0)) / sample_dt;

    // Drives
    let sys_drive_prefix = std::env::var("SystemDrive")
        .unwrap_or_else(|_| "C:".to_string())
        .to_ascii_uppercase();
    let disks = Disks::new_with_refreshed_list();
    let mut drives = Vec::new();
    for d in &disks {
        let mount = d.mount_point().to_string_lossy().to_string();
        let total = d.total_space();
        if total == 0 {
            continue;
        }
        let avail = d.available_space();
        let used_pct = ((total.saturating_sub(avail)) as f32 / total as f32) * 100.0;
        let is_system_drive = mount.to_ascii_uppercase().starts_with(&sys_drive_prefix);
        let kind = match d.kind() {
            DiskKind::SSD => "SSD",
            DiskKind::HDD => "HDD",
            DiskKind::Unknown(_) => "Unknown",
        }
        .to_string();
        drives.push(DriveInfo {
            mount,
            total_bytes: total,
            available_bytes: avail,
            used_pct,
            is_system_drive,
            kind,
        });
    }

    let disk = DiskMetrics {
        active_pct: pdh_active,
        queue_length: pdh_queue,
        read_mb_s,
        write_mb_s,
        drives,
    };

    if gpus.is_empty() {
        let total_pid_vram: u64 = pid_vram.values().sum();
        if let Some(fallback) = gpu::build_pdh_fallback_gpu(pdh_gpu_util, total_pid_vram) {
            gpus.push(fallback);
        }
    }

    // Power & system state
    let power_plan = win32::get_power_plan();
    let (on_battery, battery_pct, battery_saver) = win32::get_power_status();
    let uptime_secs = win32::get_uptime_secs();
    let startup_entry_count = if quick { 0 } else { win32::count_startup_entries() };

    let system = PowerAndSystem {
        power_plan,
        on_battery,
        battery_pct,
        battery_saver,
        uptime_secs,
        startup_entry_count,
        active_windows_tasks,
    };

    SnapshotInputs {
        timestamp_utc: Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        scan_duration_ms: start.elapsed().as_millis() as u64,
        cpu,
        memory,
        gpus,
        disk,
        network,
        system,
        top_apps,
    }
}

fn parse_base_mhz_from_brand(brand: &str) -> Option<u64> {
    // Examples: "13th Gen Intel(R) Core(TM) i7-13700H" or "AMD Ryzen 7 5800X @ 3.80GHz"
    for token in brand.split_whitespace() {
        let upper = token.to_ascii_uppercase();
        if let Some(num_str) = upper.strip_suffix("GHZ") {
            if let Ok(ghz) = num_str.parse::<f64>() {
                if ghz > 0.5 && ghz < 7.0 {
                    return Some((ghz * 1000.0).round() as u64);
                }
            }
        }
    }
    None
}
