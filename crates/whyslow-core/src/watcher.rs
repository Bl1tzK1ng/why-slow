use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use chrono::Local;
use sysinfo::{CpuRefreshKind, MemoryRefreshKind, ProcessRefreshKind, RefreshKind, System};

use crate::knowledge::classify_process;
use crate::logger::{self, LogLevel};
use crate::models::{Lang, SpikeCategory, SpikeEvent, WatchSample};
use crate::win32;

pub struct SpikeWatcher {
    sys: System,
    pdh: Option<win32::PdhSampler>,
    history: VecDeque<WatchSample>,
    last_spike_at: HashMap<&'static str, Instant>,
    lang: Lang,
    last_tick: Instant,
}

impl SpikeWatcher {
    pub fn new(lang: Lang) -> Self {
        let refresh_kind = RefreshKind::nothing()
            .with_cpu(CpuRefreshKind::everything())
            .with_memory(MemoryRefreshKind::everything())
            .with_processes(ProcessRefreshKind::everything());
        let sys = System::new_with_specifics(refresh_kind);
        let pdh = win32::PdhSampler::open();
        if let Some(ref p) = pdh {
            p.collect_first();
        }
        Self {
            sys,
            pdh,
            history: VecDeque::with_capacity(64),
            last_spike_at: HashMap::new(),
            lang,
            last_tick: Instant::now(),
        }
    }

    pub fn set_lang(&mut self, lang: Lang) {
        self.lang = lang;
    }

    pub fn history(&self) -> &VecDeque<WatchSample> {
        &self.history
    }

    pub fn tick(&mut self) -> (WatchSample, Vec<SpikeEvent>) {
        let dt = self.last_tick.elapsed().as_secs_f64().max(0.2);
        self.last_tick = Instant::now();

        self.sys.refresh_cpu_all();
        self.sys.refresh_memory();
        self.sys.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::everything(),
        );

        let pdh_vals = self.pdh.as_ref().map(|p| p.collect_second());
        let ping_ms = win32::icmp_ping("1.1.1.1", 600).map(|v| v as f64);

        let cpu_pct = self.sys.global_cpu_usage();
        let total_mem = self.sys.total_memory().max(1);
        let ram_pct = (self.sys.used_memory() as f32 / total_mem as f32) * 100.0;
        let cores = self.sys.cpus().len().max(1) as f32;

        let mut total_disk_mb_s = 0.0f64;
        let mut per_app_cpu: HashMap<String, (String, f32)> = HashMap::new();
        let mut per_app_disk: HashMap<String, (String, f64)> = HashMap::new();
        let mut per_app_ram: HashMap<String, (String, u64)> = HashMap::new();

        for (_pid, proc_info) in self.sys.processes() {
            let name = proc_info.name().to_string_lossy().to_string();
            if name.eq_ignore_ascii_case("System Idle Process") || name.eq_ignore_ascii_case("Idle") {
                continue;
            }
            let meta = classify_process(&name);
            let cpu = (proc_info.cpu_usage() / cores).clamp(0.0, 100.0);
            let disk = ((proc_info.disk_usage().read_bytes + proc_info.disk_usage().written_bytes) as f64
                / (1024.0 * 1024.0))
                / dt;
            let ram = proc_info.memory();
            total_disk_mb_s += disk;

            let c = per_app_cpu
                .entry(meta.group_key.clone())
                .or_insert_with(|| (meta.display_name.clone(), 0.0));
            c.1 += cpu;

            let d = per_app_disk
                .entry(meta.group_key.clone())
                .or_insert_with(|| (meta.display_name.clone(), 0.0));
            d.1 += disk;

            let r = per_app_ram
                .entry(meta.group_key.clone())
                .or_insert_with(|| (meta.display_name.clone(), 0));
            r.1 = r.1.saturating_add(ram);
        }

        let top_cpu = per_app_cpu
            .into_values()
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        let top_disk = per_app_disk
            .into_values()
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        let top_ram = per_app_ram.into_values().max_by_key(|a| a.1);

        let timestamp_local = Local::now().format("%H:%M:%S").to_string();
        let disk_active_pct = pdh_vals.as_ref().and_then(|v| v.disk_active_pct);
        let gpu_pct = pdh_vals.as_ref().and_then(|v| v.gpu_util_pct);

        // Compute rolling CPU average before pushing this sample
        let avg_cpu = if self.history.len() >= 4 {
            let sum: f32 = self.history.iter().map(|s| s.cpu_pct).sum();
            Some(sum / self.history.len() as f32)
        } else {
            None
        };

        let sample = WatchSample {
            timestamp_local: timestamp_local.clone(),
            cpu_pct,
            ram_pct,
            disk_mb_s: total_disk_mb_s,
            disk_active_pct,
            ping_ms,
            gpu_pct,
            top_cpu_app: top_cpu.as_ref().map(|(n, v)| format!("{n} ({v:.0}%)")),
            top_disk_app: top_disk.as_ref().map(|(n, v)| format!("{n} ({v:.1} MB/s)")),
        };

        if self.history.len() >= 60 {
            self.history.pop_front();
        }
        self.history.push_back(sample.clone());

        let mut spikes = Vec::new();
        let cooldown = Duration::from_secs(5);
        let now = Instant::now();

        let can_trigger = |map: &HashMap<&'static str, Instant>, key: &'static str| -> bool {
            map.get(key)
                .map(|t| now.duration_since(*t) >= cooldown)
                .unwrap_or(true)
        };

        // CPU Spike
        let cpu_jumped = avg_cpu.map(|a| cpu_pct >= a + 40.0 && cpu_pct >= 55.0).unwrap_or(false);
        if (cpu_pct >= 85.0 || cpu_jumped) && can_trigger(&self.last_spike_at, "cpu") {
            self.last_spike_at.insert("cpu", now);
            let (culprit, detail) = match &top_cpu {
                Some((n, v)) => (n.clone(), format!("{v:.0}% CPU")),
                None => ("System".to_string(), format!("{cpu_pct:.0}% total")),
            };
            spikes.push(SpikeEvent {
                timestamp: timestamp_local.clone(),
                category: SpikeCategory::Cpu,
                trigger_reason: match self.lang {
                    Lang::De => if cpu_jumped { "Plötzlicher CPU-Anstieg" } else { "CPU über 85%" },
                    Lang::En => if cpu_jumped { "Sudden CPU jump" } else { "CPU above 85%" },
                }
                .to_string(),
                peak_value: format!("{cpu_pct:.0}%"),
                top_culprit_name: culprit,
                top_culprit_detail: detail,
            });
        }

        // Disk Spike
        let d_act = disk_active_pct.unwrap_or(0.0);
        if (total_disk_mb_s >= 150.0 || d_act >= 85.0) && can_trigger(&self.last_spike_at, "disk") {
            self.last_spike_at.insert("disk", now);
            let (culprit, detail) = match &top_disk {
                Some((n, v)) => (n.clone(), format!("{v:.1} MB/s")),
                None => ("Disk I/O".to_string(), format!("{total_disk_mb_s:.1} MB/s")),
            };
            spikes.push(SpikeEvent {
                timestamp: timestamp_local.clone(),
                category: SpikeCategory::Disk,
                trigger_reason: match self.lang {
                    Lang::De => "Hohe SSD/Disk-Spitze",
                    Lang::En => "Heavy Disk I/O spike",
                }
                .to_string(),
                peak_value: format!("{d_act:.0}% / {total_disk_mb_s:.0} MB/s"),
                top_culprit_name: culprit,
                top_culprit_detail: detail,
            });
        }

        // Ping Spike / Timeout
        let ping_bad = ping_ms.map(|ms| ms >= 100.0).unwrap_or(true);
        if ping_bad && can_trigger(&self.last_spike_at, "ping") {
            self.last_spike_at.insert("ping", now);
            let peak = ping_ms
                .map(|m| format!("{m:.0} ms"))
                .unwrap_or_else(|| "Timeout".to_string());
            spikes.push(SpikeEvent {
                timestamp: timestamp_local.clone(),
                category: SpikeCategory::NetworkPing,
                trigger_reason: match self.lang {
                    Lang::De => if ping_ms.is_none() { "Paketverlust / Timeout" } else { "Ping über 100 ms" },
                    Lang::En => if ping_ms.is_none() { "Packet loss / Timeout" } else { "Ping above 100 ms" },
                }
                .to_string(),
                peak_value: peak,
                top_culprit_name: "1.1.1.1".to_string(),
                top_culprit_detail: match self.lang {
                    Lang::De => "Netzwerk-Latenzspitze",
                    Lang::En => "Network latency spike",
                }
                .to_string(),
            });
        }

        // RAM Limit Spike
        if ram_pct >= 92.0 && can_trigger(&self.last_spike_at, "ram") {
            self.last_spike_at.insert("ram", now);
            let (culprit, detail) = match &top_ram {
                Some((n, b)) => (n.clone(), format!("{:.1} GB RAM", *b as f64 / 1_073_741_824.0)),
                None => ("RAM".to_string(), format!("{ram_pct:.0}%")),
            };
            spikes.push(SpikeEvent {
                timestamp: timestamp_local,
                category: SpikeCategory::Memory,
                trigger_reason: match self.lang {
                    Lang::De => "RAM über 92%",
                    Lang::En => "RAM above 92%",
                }
                .to_string(),
                peak_value: format!("{ram_pct:.0}%"),
                top_culprit_name: culprit,
                top_culprit_detail: detail,
            });
        }

        for s in &spikes {
            logger::log(
                LogLevel::Spike,
                "watcher",
                format!(
                    "{} ({}) peak={} culprit={} ({})",
                    s.trigger_reason,
                    crate::i18n::spike_category_label(s.category, self.lang),
                    s.peak_value,
                    s.top_culprit_name,
                    s.top_culprit_detail
                ),
            );
        }

        (sample, spikes)
    }
}
