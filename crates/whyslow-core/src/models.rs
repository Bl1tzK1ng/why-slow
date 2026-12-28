use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    En,
    De,
}

impl Lang {
    pub fn parse_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "en" | "eng" | "english" => Some(Self::En),
            "de" | "deu" | "ger" | "german" | "deutsch" => Some(Self::De),
            _ => None,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::De => "de",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Critical,
    Warning,
    Info,
    Ok,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HealthStatus {
    Smooth,
    MinorLag,
    Bottleneck,
    Critical,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CpuMetrics {
    pub total_pct: f32,
    pub max_core_pct: f32,
    pub max_core_index: usize,
    pub logical_cores: usize,
    pub physical_cores: usize,
    pub freq_mhz: u64,
    pub base_freq_mhz: u64,
    pub brand: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MemoryMetrics {
    pub used_bytes: u64,
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub used_pct: f32,
    pub swap_used_bytes: u64,
    pub swap_total_bytes: u64,
    pub swap_used_pct: f32,
    pub pages_per_sec: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GpuVendor {
    Nvidia,
    Amd,
    Intel,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuMetrics {
    pub name: String,
    pub vendor: GpuVendor,
    pub utilization_pct: Option<f32>,
    pub vram_used_mb: Option<u64>,
    pub vram_total_mb: Option<u64>,
    pub temp_c: Option<u32>,
    pub power_w: Option<f32>,
    pub throttle_reasons: Vec<String>,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriveInfo {
    pub mount: String,
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub used_pct: f32,
    pub is_system_drive: bool,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DiskMetrics {
    pub active_pct: Option<f64>,
    pub queue_length: Option<f64>,
    pub read_mb_s: f64,
    pub write_mb_s: f64,
    pub drives: Vec<DriveInfo>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PingStats {
    pub label: String,
    pub target: String,
    pub avg_ms: Option<f64>,
    pub min_ms: Option<f64>,
    pub max_ms: Option<f64>,
    pub jitter_ms: Option<f64>,
    pub loss_pct: f32,
    pub sent: u32,
    pub received: u32,
    #[serde(default)]
    pub raw_rtts_ms: Vec<Option<u32>>,
    #[serde(default)]
    pub confirmed_loss: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct NetworkMetrics {
    pub download_mbps: f64,
    pub upload_mbps: f64,
    pub gateway_ip: Option<String>,
    pub gateway_ping: Option<PingStats>,
    pub internet_pings: Vec<PingStats>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerPlan {
    Balanced,
    PowerSaver,
    HighPerformance,
    UltimatePerformance,
    Custom(String),
}

impl Default for PowerPlan {
    fn default() -> Self {
        Self::Balanced
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PowerAndSystem {
    pub power_plan: PowerPlan,
    pub on_battery: bool,
    pub battery_pct: Option<u8>,
    pub battery_saver: bool,
    pub uptime_secs: u64,
    pub startup_entry_count: usize,
    pub active_windows_tasks: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppCategory {
    Browser,
    GameOrLauncher,
    CreatorOrOverlay,
    DevOrVm,
    WindowsSystem,
    CloudSync,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppGroup {
    pub group_key: String,
    pub display_name: String,
    pub human_description: String,
    pub category: AppCategory,
    pub process_count: usize,
    pub pids: Vec<u32>,
    pub cpu_pct: f32,
    pub ram_bytes: u64,
    pub disk_mb_s: f64,
    pub vram_mb: u64,
    pub is_protected: bool,
    pub is_known_background_hog: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ActionKind {
    TerminateApp {
        group_key: String,
        display_name: String,
        pids: Vec<u32>,
    },
    SetPowerPlanHigh,
    SetPowerPlanBalanced,
    OpenStorageSettings,
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Finding {
    pub id: String,
    pub severity: Severity,
    pub category: String,
    pub title: String,
    pub detail: String,
    pub evidence: String,
    pub suggestion: String,
    pub impact_points: u8,
    pub action: ActionKind,
}

#[derive(Debug, Clone)]
pub struct SnapshotInputs {
    pub timestamp_utc: String,
    pub scan_duration_ms: u64,
    pub cpu: CpuMetrics,
    pub memory: MemoryMetrics,
    pub gpus: Vec<GpuMetrics>,
    pub disk: DiskMetrics,
    pub network: NetworkMetrics,
    pub system: PowerAndSystem,
    pub top_apps: Vec<AppGroup>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagnosticReport {
    pub timestamp_utc: String,
    pub scan_duration_ms: u64,
    pub health_score: u8,
    pub status: HealthStatus,
    pub cpu: CpuMetrics,
    pub memory: MemoryMetrics,
    pub gpus: Vec<GpuMetrics>,
    pub disk: DiskMetrics,
    pub network: NetworkMetrics,
    pub system: PowerAndSystem,
    pub top_apps: Vec<AppGroup>,
    pub findings: Vec<Finding>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchSample {
    pub timestamp_local: String,
    pub cpu_pct: f32,
    pub ram_pct: f32,
    pub disk_mb_s: f64,
    pub disk_active_pct: Option<f64>,
    pub ping_ms: Option<f64>,
    pub gpu_pct: Option<f32>,
    pub top_cpu_app: Option<String>,
    pub top_disk_app: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpikeCategory {
    Cpu,
    Disk,
    NetworkPing,
    Memory,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpikeEvent {
    pub timestamp: String,
    pub category: SpikeCategory,
    pub trigger_reason: String,
    pub peak_value: String,
    pub top_culprit_name: String,
    pub top_culprit_detail: String,
}
