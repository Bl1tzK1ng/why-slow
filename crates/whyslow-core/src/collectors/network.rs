use std::thread;
use std::time::Duration;

use crate::logger::{self, LogLevel};
use crate::models::{Lang, PingStats};
use crate::win32::{self, IcmpSession};

pub struct LatencyProbeResult {
    pub gateway_ip: Option<String>,
    pub gateway_ping: Option<PingStats>,
    pub internet_pings: Vec<PingStats>,
}

struct TargetAcc {
    label: String,
    target: String,
    is_gateway: bool,
    samples: Vec<Result<u32, u32>>,
}

impl TargetAcc {
    fn new(label: impl Into<String>, target: impl Into<String>, is_gateway: bool) -> Self {
        Self {
            label: label.into(),
            target: target.into(),
            is_gateway,
            samples: Vec::new(),
        }
    }

    fn loss_count(&self) -> usize {
        self.samples.iter().filter(|r| r.is_err()).count()
    }

    fn format_samples(&self) -> String {
        self.samples
            .iter()
            .map(|r| match r {
                Ok(ms) => format!("{ms}ms"),
                Err(code) => format!("DROP({code})"),
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn into_stats(self, confirmed_loss: bool) -> PingStats {
        let sent = self.samples.len() as u32;
        let rtts: Vec<f64> = self
            .samples
            .iter()
            .filter_map(|r| r.ok().map(|ms| ms as f64))
            .collect();
        let raw_rtts_ms: Vec<Option<u32>> = self.samples.iter().map(|r| r.ok()).collect();
        let received = rtts.len() as u32;
        let loss_pct = if sent > 0 {
            ((sent - received) as f32 / sent as f32) * 100.0
        } else {
            0.0
        };

        if rtts.is_empty() {
            return PingStats {
                label: self.label,
                target: self.target,
                avg_ms: None,
                min_ms: None,
                max_ms: None,
                jitter_ms: None,
                loss_pct,
                sent,
                received,
                raw_rtts_ms,
                confirmed_loss,
            };
        }

        let avg = rtts.iter().sum::<f64>() / rtts.len() as f64;
        let min = rtts.iter().copied().fold(f64::INFINITY, f64::min);
        let max = rtts.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let jitter = if rtts.len() >= 2 {
            let diffs: f64 = rtts.windows(2).map(|w| (w[1] - w[0]).abs()).sum();
            Some(diffs / (rtts.len() - 1) as f64)
        } else {
            Some(0.0)
        };

        PingStats {
            label: self.label,
            target: self.target,
            avg_ms: Some(avg),
            min_ms: Some(min),
            max_ms: Some(max),
            jitter_ms: jitter,
            loss_pct,
            sent,
            received,
            raw_rtts_ms,
            confirmed_loss,
        }
    }
}

pub fn probe_latencies(quick: bool, _lang: Lang) -> LatencyProbeResult {
    let gateway_ip = win32::get_default_gateway();
    let Some(session) = IcmpSession::open() else {
        logger::log(LogLevel::Error, "network", "Failed to open Win32 ICMP handle");
        return LatencyProbeResult {
            gateway_ip,
            gateway_ping: None,
            internet_pings: Vec::new(),
        };
    };

    let rounds = if quick { 4usize } else { 5usize };
    let inter_sleep = Duration::from_millis(if quick { 50 } else { 75 });
    let timeout_ms = if quick { 900 } else { 1200 };

    let mut targets: Vec<TargetAcc> = Vec::with_capacity(3);
    if let Some(ref gw) = gateway_ip {
        targets.push(TargetAcc::new("Router (Gateway)", gw.clone(), true));
    }
    targets.push(TargetAcc::new("Cloudflare (1.1.1.1)", "1.1.1.1", false));
    targets.push(TargetAcc::new("Google DNS (8.8.8.8)", "8.8.8.8", false));

    // Staggered round-robin probing so consecutive pings to the same host are spaced ~150-225ms apart
    for round in 0..rounds {
        for idx in 0..targets.len() {
            let res = session.ping(&targets[idx].target, timeout_ms);
            targets[idx].samples.push(res);
            let is_very_last = round + 1 == rounds && idx + 1 == targets.len();
            if !is_very_last {
                thread::sleep(inter_sleep);
            }
        }
    }

    // Confirmation burst for any target that experienced at least 1 drop
    let mut confirmed_flags = vec![false; targets.len()];
    for (idx, t) in targets.iter_mut().enumerate() {
        let initial_drops = t.loss_count();
        if initial_drops > 0 {
            logger::log(
                LogLevel::Net,
                "network",
                format!(
                    "{} ({}) had {initial_drops}/{} drop(s) [{}]; running 3-ping confirmation burst...",
                    t.label,
                    t.target,
                    t.samples.len(),
                    t.format_samples()
                ),
            );
            let mut confirm_drops = 0usize;
            for c_idx in 0..3 {
                thread::sleep(Duration::from_millis(220));
                let res = session.ping(&t.target, timeout_ms);
                if res.is_err() {
                    confirm_drops += 1;
                }
                t.samples.push(res);
                let _ = c_idx;
            }
            let total_drops = t.loss_count();
            confirmed_flags[idx] = (total_drops >= 2 && confirm_drops >= 1) || total_drops >= 3;
        }
    }

    let mut gateway_ping = None;
    let mut internet_pings = Vec::new();

    for (idx, acc) in targets.into_iter().enumerate() {
        let is_gw = acc.is_gateway;
        let samples_str = acc.format_samples();
        let stats = acc.into_stats(confirmed_flags[idx]);
        let avg_txt = stats
            .avg_ms
            .map(|m| format!("{m:.1}ms"))
            .unwrap_or_else(|| "Timeout".to_string());
        logger::log(
            LogLevel::Net,
            "network",
            format!(
                "{} [{}] avg={avg_txt} jitter={:.1}ms loss={:.0}% ({}/{}) confirmed_loss={} rtts=[{samples_str}]",
                stats.label,
                stats.target,
                stats.jitter_ms.unwrap_or(0.0),
                stats.loss_pct,
                stats.received,
                stats.sent,
                stats.confirmed_loss
            ),
        );
        if is_gw {
            gateway_ping = Some(stats);
        } else {
            internet_pings.push(stats);
        }
    }

    LatencyProbeResult {
        gateway_ip,
        gateway_ping,
        internet_pings,
    }
}
