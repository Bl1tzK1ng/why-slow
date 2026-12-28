use crate::i18n::{format_bytes_gb, format_duration_human, power_plan_label, severity_tag, status_label};
use crate::models::{DiagnosticReport, Lang, SpikeEvent};

pub fn redact_sensitive_text(input: &str, gateway_ip: Option<&str>) -> String {
    let mut out = input.to_string();

    if let Ok(user) = std::env::var("USERNAME") {
        if !user.is_empty() {
            out = out.replace(&user, "<user>");
            out = out.replace(&user.to_ascii_lowercase(), "<user>");
        }
    }
    if let Ok(comp) = std::env::var("COMPUTERNAME") {
        if !comp.is_empty() {
            out = out.replace(&comp, "<pc>");
            out = out.replace(&comp.to_ascii_lowercase(), "<pc>");
        }
    }
    if let Some(gw) = gateway_ip {
        if !gw.is_empty() {
            out = out.replace(gw, "<local-gateway>");
        }
    }

    out = redact_windows_user_paths(&out);
    out
}

fn redact_windows_user_paths(s: &str) -> String {
    let mut res = String::with_capacity(s.len());
    let mut rest = s;
    loop {
        let lower = rest.to_ascii_lowercase();
        let idx = lower.find(":\\users\\").or_else(|| lower.find(":/users/"));
        let Some(pos) = idx else {
            res.push_str(rest);
            break;
        };
        if pos == 0 {
            res.push_str(&rest[..8]);
            rest = &rest[8..];
            continue;
        }
        let drive_start = pos - 1;
        res.push_str(&rest[..drive_start]);
        res.push_str(&rest[drive_start..pos + 8]);
        let after = &rest[pos + 8..];
        let seg_len = after
            .find(|c| c == '\\' || c == '/' || c == ' ' || c == '"' || c == '\'')
            .unwrap_or(after.len());
        res.push_str("<user>");
        rest = &after[seg_len..];
    }
    res
}

pub fn to_anonymized_report_struct(report: &DiagnosticReport) -> DiagnosticReport {
    let mut cloned = report.clone();
    let gw = cloned.network.gateway_ip.clone();
    let gw_ref = gw.as_deref();

    if cloned.network.gateway_ip.is_some() {
        cloned.network.gateway_ip = Some("<local-gateway>".to_string());
    }
    if let Some(ref mut gping) = cloned.network.gateway_ping {
        gping.target = "<local-gateway>".to_string();
    }
    for f in &mut cloned.findings {
        f.title = redact_sensitive_text(&f.title, gw_ref);
        f.detail = redact_sensitive_text(&f.detail, gw_ref);
        f.evidence = redact_sensitive_text(&f.evidence, gw_ref);
        f.suggestion = redact_sensitive_text(&f.suggestion, gw_ref);
    }
    for a in &mut cloned.top_apps {
        a.display_name = redact_sensitive_text(&a.display_name, gw_ref);
        a.human_description = redact_sensitive_text(&a.human_description, gw_ref);
    }
    cloned
}

pub fn to_anonymized_json(report: &DiagnosticReport) -> Result<String, serde_json::Error> {
    let anon = to_anonymized_report_struct(report);
    serde_json::to_string_pretty(&anon)
}

pub fn to_anonymized_markdown(report: &DiagnosticReport, lang: Lang) -> String {
    let anon = to_anonymized_report_struct(report);
    let mut md = String::new();

    md.push_str(&format!(
        "### why-slow Diagnostic Report — Score: **{}/100 ({})**\n",
        anon.health_score,
        status_label(anon.status, lang)
    ));
    md.push_str(&format!(
        "_Scan: {} ms | Privacy: username, hostname & LAN IP redacted_\n\n",
        anon.scan_duration_ms
    ));

    md.push_str(match lang {
        Lang::De => "**Wichtigste Diagnosen:**\n",
        Lang::En => "**Key Findings:**\n",
    });
    for f in &anon.findings {
        md.push_str(&format!(
            "- **[{}]** {} — {} (`{}`)\n",
            severity_tag(f.severity, lang),
            f.title,
            f.detail,
            f.evidence
        ));
    }

    md.push_str("\n**System Snapshot:**\n");
    md.push_str(&format!(
        "- **CPU:** {} — {:.0}% total (Max Core {:.0}%, {} MHz, {}/{} cores)\n",
        anon.cpu.brand,
        anon.cpu.total_pct,
        anon.cpu.max_core_pct,
        anon.cpu.freq_mhz,
        anon.cpu.physical_cores,
        anon.cpu.logical_cores
    ));
    md.push_str(&format!(
        "- **RAM:** {} / {} ({:.0}%) | Swap: {:.0}%\n",
        format_bytes_gb(anon.memory.used_bytes),
        format_bytes_gb(anon.memory.total_bytes),
        anon.memory.used_pct,
        anon.memory.swap_used_pct
    ));
    for g in &anon.gpus {
        let util = g
            .utilization_pct
            .map(|u| format!("{u:.0}%"))
            .unwrap_or_else(|| "-".to_string());
        let vram = match (g.vram_used_mb, g.vram_total_mb) {
            (Some(u), Some(t)) => format!("{u}/{t} MB"),
            (Some(u), None) => format!("{u} MB"),
            _ => "-".to_string(),
        };
        let temp = g.temp_c.map(|t| format!("{t}°C")).unwrap_or_else(|| "-".to_string());
        md.push_str(&format!("- **GPU:** {} — Load {util}, VRAM {vram}, Temp {temp}\n", g.name));
    }
    md.push_str(&format!(
        "- **Disk:** Active {:.0}% | R {:.1} MB/s / W {:.1} MB/s\n",
        anon.disk.active_pct.unwrap_or(0.0),
        anon.disk.read_mb_s,
        anon.disk.write_mb_s
    ));
    if let Some(gw) = &anon.network.gateway_ping {
        md.push_str(&format!(
            "- **Router Ping:** {:.0} ms avg (jitter {:.0} ms, {:.0}% loss)\n",
            gw.avg_ms.unwrap_or(0.0),
            gw.jitter_ms.unwrap_or(0.0),
            gw.loss_pct
        ));
    }
    for p in &anon.network.internet_pings {
        md.push_str(&format!(
            "- **{}:** {} (jitter {:.0} ms, {:.0}% loss)\n",
            p.label,
            p.avg_ms.map(|m| format!("{m:.0} ms")).unwrap_or_else(|| "Timeout".to_string()),
            p.jitter_ms.unwrap_or(0.0),
            p.loss_pct
        ));
    }
    md.push_str(&format!(
        "- **Power / Uptime:** {} | Uptime {}\n",
        power_plan_label(&anon.system.power_plan, lang),
        format_duration_human(anon.system.uptime_secs, lang)
    ));

    md.push_str("\n**Top Apps:**\n");
    for a in anon.top_apps.iter().take(6) {
        md.push_str(&format!(
            "- **{}** ({}) — CPU {:.1}% | RAM {} | Disk {:.1} MB/s\n",
            a.display_name,
            a.process_count,
            a.cpu_pct,
            format_bytes_gb(a.ram_bytes),
            a.disk_mb_s
        ));
    }

    md
}

pub fn spikes_to_markdown(spikes: &[SpikeEvent], lang: Lang) -> String {
    let mut md = String::from("### why-slow Spike-Catcher Log\n\n");
    if spikes.is_empty() {
        md.push_str(match lang {
            Lang::De => "_Keine Spikes aufgezeichnet._\n",
            Lang::En => "_No spikes captured._\n",
        });
        return md;
    }
    for s in spikes {
        md.push_str(&format!(
            "- `{}` **{}** ({}) — Peak `{}` | Culprit: **{}** ({})\n",
            s.timestamp,
            crate::i18n::spike_category_label(s.category, lang),
            s.trigger_reason,
            s.peak_value,
            s.top_culprit_name,
            s.top_culprit_detail
        ));
    }
    md
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::analyze;
    use crate::models::*;

    #[test]
    fn redacts_user_paths_and_gateway_ip() {
        let cleaned = redact_sensitive_text(
            r"Path C:\Users\SecretGamer\AppData\Local\foo gw 192.168.178.1",
            Some("192.168.178.1"),
        );
        assert!(!cleaned.contains("SecretGamer"));
        assert!(!cleaned.contains("192.168.178.1"));
        assert!(cleaned.contains(r"C:\Users\<user>\AppData"));
        assert!(cleaned.contains("<local-gateway>"));
    }

    #[test]
    fn report_outputs_strip_gateway_and_user_env() {
        let snap = SnapshotInputs {
            timestamp_utc: "2026-12-28T22:00:00Z".to_string(),
            scan_duration_ms: 500,
            cpu: CpuMetrics::default(),
            memory: MemoryMetrics::default(),
            gpus: Vec::new(),
            disk: DiskMetrics::default(),
            network: NetworkMetrics {
                download_mbps: 1.0,
                upload_mbps: 0.2,
                gateway_ip: Some("192.168.254.1".to_string()),
                gateway_ping: Some(PingStats {
                    label: "Router".to_string(),
                    target: "192.168.254.1".to_string(),
                    avg_ms: Some(3.0),
                    min_ms: Some(2.0),
                    max_ms: Some(4.0),
                    jitter_ms: Some(1.0),
                    loss_pct: 0.0,
                    sent: 5,
                    received: 5,
                    raw_rtts_ms: Vec::new(),
                    confirmed_loss: false,
                }),
                internet_pings: Vec::new(),
            },
            system: PowerAndSystem::default(),
            top_apps: Vec::new(),
        };
        let rep = analyze(snap, Lang::En);
        let md = to_anonymized_markdown(&rep, Lang::En);
        let js = to_anonymized_json(&rep).unwrap();
        assert!(!md.contains("192.168.254.1"));
        assert!(!js.contains("192.168.254.1"));
        if let Ok(user) = std::env::var("USERNAME") {
            if user.len() >= 3 {
                assert!(!md.contains(&user));
                assert!(!js.contains(&user));
            }
        }
    }
}
