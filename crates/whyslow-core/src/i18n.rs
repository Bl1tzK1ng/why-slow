use crate::models::{HealthStatus, Lang, PowerPlan, Severity, SpikeCategory};

pub fn status_label(status: HealthStatus, lang: Lang) -> &'static str {
    match (status, lang) {
        (HealthStatus::Smooth, Lang::De) => "FLÜSSIG",
        (HealthStatus::Smooth, Lang::En) => "SMOOTH",
        (HealthStatus::MinorLag, Lang::De) => "LEICHT GEBREMST",
        (HealthStatus::MinorLag, Lang::En) => "MINOR LAG",
        (HealthStatus::Bottleneck, Lang::De) => "ENGPASS ERKANNT",
        (HealthStatus::Bottleneck, Lang::En) => "BOTTLENECK",
        (HealthStatus::Critical, Lang::De) => "KRITISCH",
        (HealthStatus::Critical, Lang::En) => "CRITICAL",
    }
}

pub fn severity_tag(sev: Severity, lang: Lang) -> &'static str {
    match (sev, lang) {
        (Severity::Critical, Lang::De) => "KRIT",
        (Severity::Critical, Lang::En) => "CRIT",
        (Severity::Warning, Lang::De) => "WARN",
        (Severity::Warning, Lang::En) => "WARN",
        (Severity::Info, Lang::De) => "INFO",
        (Severity::Info, Lang::En) => "INFO",
        (Severity::Ok, Lang::De) => " OK ",
        (Severity::Ok, Lang::En) => " OK ",
    }
}

pub fn power_plan_label(plan: &PowerPlan, lang: Lang) -> String {
    match (plan, lang) {
        (PowerPlan::Balanced, Lang::De) => "Ausbalanciert".to_string(),
        (PowerPlan::Balanced, Lang::En) => "Balanced".to_string(),
        (PowerPlan::PowerSaver, Lang::De) => "Energiesparmodus".to_string(),
        (PowerPlan::PowerSaver, Lang::En) => "Power Saver".to_string(),
        (PowerPlan::HighPerformance, Lang::De) => "Höchstleistung".to_string(),
        (PowerPlan::HighPerformance, Lang::En) => "High Performance".to_string(),
        (PowerPlan::UltimatePerformance, Lang::De) => "Ultimative Leistung".to_string(),
        (PowerPlan::UltimatePerformance, Lang::En) => "Ultimate Performance".to_string(),
        (PowerPlan::Custom(name), _) => name.clone(),
    }
}

pub fn spike_category_label(cat: SpikeCategory, lang: Lang) -> &'static str {
    match (cat, lang) {
        (SpikeCategory::Cpu, Lang::De) => "CPU-Spike",
        (SpikeCategory::Cpu, Lang::En) => "CPU Spike",
        (SpikeCategory::Disk, Lang::De) => "SSD/Disk-Spike",
        (SpikeCategory::Disk, Lang::En) => "Disk Spike",
        (SpikeCategory::NetworkPing, Lang::De) => "Ping-Spike",
        (SpikeCategory::NetworkPing, Lang::En) => "Ping Spike",
        (SpikeCategory::Memory, Lang::De) => "RAM-Limit",
        (SpikeCategory::Memory, Lang::En) => "RAM Spike",
    }
}

pub fn format_duration_human(secs: u64, lang: Lang) -> String {
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3_600;
    let mins = (secs % 3_600) / 60;
    if days > 0 {
        match lang {
            Lang::De => format!("{days}T {hours}Std"),
            Lang::En => format!("{days}d {hours}h"),
        }
    } else if hours > 0 {
        match lang {
            Lang::De => format!("{hours}Std {mins}Min"),
            Lang::En => format!("{hours}h {mins}m"),
        }
    } else {
        match lang {
            Lang::De => format!("{mins}Min"),
            Lang::En => format!("{mins}m"),
        }
    }
}

pub fn format_bytes_gb(bytes: u64) -> String {
    let gb = bytes as f64 / 1_073_741_824.0;
    if gb >= 10.0 {
        format!("{gb:.1} GB")
    } else if gb >= 0.1 {
        format!("{gb:.2} GB")
    } else {
        let mb = bytes as f64 / 1_048_576.0;
        format!("{mb:.0} MB")
    }
}

pub struct UiText;

impl UiText {
    pub fn pick(lang: Lang, en: &'static str, de: &'static str) -> &'static str {
        match lang {
            Lang::En => en,
            Lang::De => de,
        }
    }
}
