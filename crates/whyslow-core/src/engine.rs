use crate::i18n::{format_bytes_gb, format_duration_human, power_plan_label};
use crate::models::{
    ActionKind, AppGroup, DiagnosticReport, Finding, HealthStatus, Lang, PowerPlan, Severity,
    SnapshotInputs,
};

pub fn analyze(inputs: SnapshotInputs, lang: Lang) -> DiagnosticReport {
    let mut findings: Vec<Finding> = Vec::new();
    let total_disk_mb_s = inputs.disk.read_mb_s + inputs.disk.write_mb_s;

    // 1. CPU Saturation
    if inputs.cpu.total_pct >= 85.0 {
        let top_cpu = top_by_cpu(&inputs.top_apps);
        let culprit_text = format_culprit_cpu(top_cpu, lang);
        let action = terminate_action_if_safe(top_cpu);
        findings.push(Finding {
            id: "cpu_critical".to_string(),
            severity: Severity::Critical,
            category: "CPU".to_string(),
            title: pick(
                lang,
                "CPU is heavily overloaded",
                "CPU ist stark ausgelastet",
            )
            .to_string(),
            detail: match lang {
                Lang::De => format!(
                    "Deine Gesamt-CPU liegt bei {:.0}% ({}). Dadurch ruckeln Spiele, Audio und Programme spürbar.",
                    inputs.cpu.total_pct, culprit_text
                ),
                Lang::En => format!(
                    "Total CPU usage is at {:.0}% ({}). This causes noticeable frame drops, input lag, and UI stutter.",
                    inputs.cpu.total_pct, culprit_text
                ),
            },
            evidence: format!(
                "CPU {:.0}% | Max Core {:.0}% | {} MHz",
                inputs.cpu.total_pct, inputs.cpu.max_core_pct, inputs.cpu.freq_mhz
            ),
            suggestion: pick(
                lang,
                "Close or pause the top CPU-heavy background app before playing or working.",
                "Beende oder pausiere den größten CPU-Fresser, bevor du weiterzockst oder arbeitest.",
            )
            .to_string(),
            impact_points: 28,
            action,
        });
    } else if inputs.cpu.total_pct >= 65.0 {
        let top_cpu = top_by_cpu(&inputs.top_apps);
        let culprit_text = format_culprit_cpu(top_cpu, lang);
        let action = terminate_action_if_safe(top_cpu);
        findings.push(Finding {
            id: "cpu_warning".to_string(),
            severity: Severity::Warning,
            category: "CPU".to_string(),
            title: pick(lang, "High CPU background load", "Hohe CPU-Hintergrundlast").to_string(),
            detail: match lang {
                Lang::De => format!(
                    "Die CPU läuft aktuell auf {:.0}% ({}). Bei Lastspitzen kann das zu Mikrorucklern führen.",
                    inputs.cpu.total_pct, culprit_text
                ),
                Lang::En => format!(
                    "CPU usage is elevated at {:.0}% ({}). Spikes on top of this can trigger micro-stutters.",
                    inputs.cpu.total_pct, culprit_text
                ),
            },
            evidence: format!("CPU {:.0}% | Max Core {:.0}%", inputs.cpu.total_pct, inputs.cpu.max_core_pct),
            suggestion: pick(
                lang,
                "Check if an updater, browser tab, or encoder is running unnecessarily.",
                "Prüfe, ob ein Updater, Browser-Tab oder Encoder unnötig im Hintergrund läuft.",
            )
            .to_string(),
            impact_points: 14,
            action,
        });
    }

    // 2. Single-Core Bottleneck
    if inputs.cpu.total_pct < 60.0 && inputs.cpu.max_core_pct >= 95.0 {
        findings.push(Finding {
            id: "cpu_single_core".to_string(),
            severity: Severity::Warning,
            category: "CPU".to_string(),
            title: pick(
                lang,
                "Single-core CPU bottleneck detected",
                "Einzelkern-Engpass (Single-Core Limit)",
            )
            .to_string(),
            detail: match lang {
                Lang::De => format!(
                    "Gesamt-CPU wirkt mit {:.0}% niedrig, aber Kern #{} hängt am Limit ({:.0}%). Viele Spiele/Apps werden dadurch ausgebremst.",
                    inputs.cpu.total_pct, inputs.cpu.max_core_index + 1, inputs.cpu.max_core_pct
                ),
                Lang::En => format!(
                    "Overall CPU looks moderate ({:.0}%), but Core #{} is pegged at {:.0}%. Single-threaded apps and games still stutter here.",
                    inputs.cpu.total_pct, inputs.cpu.max_core_index + 1, inputs.cpu.max_core_pct
                ),
            },
            evidence: format!(
                "Core #{}: {:.0}% vs Total {:.0}%",
                inputs.cpu.max_core_index + 1,
                inputs.cpu.max_core_pct,
                inputs.cpu.total_pct
            ),
            suggestion: pick(
                lang,
                "Close CPU-heavy background tasks or lower CPU-bound settings (physics/view distance).",
                "Schließe Hintergrund-Tools oder reduziere CPU-lastige Spiel-Settings (z. B. Physik/Sichtweite).",
            )
            .to_string(),
            impact_points: 12,
            action: ActionKind::None,
        });
    }

    // 3. CPU Throttling Suspected
    if inputs.cpu.total_pct >= 40.0
        && inputs.cpu.freq_mhz > 0
        && inputs.cpu.base_freq_mhz > 0
        && (inputs.cpu.freq_mhz as f64) < (inputs.cpu.base_freq_mhz as f64) * 0.65
    {
        findings.push(Finding {
            id: "cpu_throttle".to_string(),
            severity: Severity::Warning,
            category: "CPU".to_string(),
            title: pick(
                lang,
                "CPU clock speed looks throttled under load",
                "CPU-Takt ist unter Last stark gedrosselt",
            )
            .to_string(),
            detail: match lang {
                Lang::De => format!(
                    "Trotz {:.0}% Last taktet die CPU nur bei {} MHz (Basis: {} MHz). Häufige Gründe: Hitze, Akkubetrieb oder Energiesparplan.",
                    inputs.cpu.total_pct, inputs.cpu.freq_mhz, inputs.cpu.base_freq_mhz
                ),
                Lang::En => format!(
                    "Despite {:.0}% load, CPU clock is only {} MHz (base: {} MHz). Common causes: thermal throttling, battery mode, or Power Saver.",
                    inputs.cpu.total_pct, inputs.cpu.freq_mhz, inputs.cpu.base_freq_mhz
                ),
            },
            evidence: format!("{} MHz / {} MHz base", inputs.cpu.freq_mhz, inputs.cpu.base_freq_mhz),
            suggestion: pick(
                lang,
                "Check laptop cooling/vents, plug in the charger, and switch off Power Saver.",
                "Prüfe Kühlung/Lüfter, stecke das Netzteil an und deaktiviere den Energiesparmodus.",
            )
            .to_string(),
            impact_points: 15,
            action: ActionKind::None,
        });
    }

    // 4. RAM Pressure
    if inputs.memory.used_pct >= 90.0 {
        let top_ram = top_by_ram(&inputs.top_apps);
        let culprit = format_culprit_ram(top_ram, lang);
        let action = terminate_action_if_safe(top_ram);
        findings.push(Finding {
            id: "ram_critical".to_string(),
            severity: Severity::Critical,
            category: "RAM".to_string(),
            title: pick(lang, "Memory (RAM) is critically full", "Arbeitsspeicher (RAM) ist kritisch voll")
                .to_string(),
            detail: match lang {
                Lang::De => format!(
                    "Es sind {:.0}% des RAMs belegt ({} / {}). Windows muss ständig auf die SSD auslagern — das verursacht starke Hänger ({}).",
                    inputs.memory.used_pct,
                    format_bytes_gb(inputs.memory.used_bytes),
                    format_bytes_gb(inputs.memory.total_bytes),
                    culprit
                ),
                Lang::En => format!(
                    "{:.0}% of RAM is in use ({} / {}). Windows is forced to page to disk, causing severe freezes ({}).",
                    inputs.memory.used_pct,
                    format_bytes_gb(inputs.memory.used_bytes),
                    format_bytes_gb(inputs.memory.total_bytes),
                    culprit
                ),
            },
            evidence: format!(
                "{} / {} ({:.0}%)",
                format_bytes_gb(inputs.memory.used_bytes),
                format_bytes_gb(inputs.memory.total_bytes),
                inputs.memory.used_pct
            ),
            suggestion: pick(
                lang,
                "Close memory-hungry browsers, VMs, or unused launchers right now.",
                "Schließe speicherhungrige Browser-Tabs, VMs/Docker oder ungenutzte Launcher.",
            )
            .to_string(),
            impact_points: 28,
            action,
        });
    } else if inputs.memory.used_pct >= 80.0 {
        let top_ram = top_by_ram(&inputs.top_apps);
        let culprit = format_culprit_ram(top_ram, lang);
        let action = terminate_action_if_safe(top_ram);
        findings.push(Finding {
            id: "ram_warning".to_string(),
            severity: Severity::Warning,
            category: "RAM".to_string(),
            title: pick(lang, "High memory (RAM) usage", "Hohe RAM-Auslastung").to_string(),
            detail: match lang {
                Lang::De => format!(
                    "{:.0}% RAM belegt ({} / {}). Größter Verbraucher: {}.",
                    inputs.memory.used_pct,
                    format_bytes_gb(inputs.memory.used_bytes),
                    format_bytes_gb(inputs.memory.total_bytes),
                    culprit
                ),
                Lang::En => format!(
                    "{:.0}% RAM used ({} / {}). Top consumer: {}.",
                    inputs.memory.used_pct,
                    format_bytes_gb(inputs.memory.used_bytes),
                    format_bytes_gb(inputs.memory.total_bytes),
                    culprit
                ),
            },
            evidence: format!("{:.0}% RAM", inputs.memory.used_pct),
            suggestion: pick(
                lang,
                "Keep some headroom before launching heavy games or creative apps.",
                "Gib vor großen Spielen oder Schnittprogrammen etwas RAM durch Schließen alter Tabs frei.",
            )
            .to_string(),
            impact_points: 14,
            action,
        });
    }

    // 5. Swap / Paging Thrashing
    let pages_sec = inputs.memory.pages_per_sec.unwrap_or(0.0);
    if (inputs.memory.swap_used_pct >= 75.0 && inputs.memory.used_pct >= 70.0)
        || (pages_sec >= 500.0 && inputs.memory.used_pct >= 75.0)
        || pages_sec >= 1200.0
    {
        findings.push(Finding {
            id: "ram_paging".to_string(),
            severity: Severity::Warning,
            category: "RAM".to_string(),
            title: pick(
                lang,
                "Heavy pagefile / swap activity",
                "Starke Auslagerungsdatei-Aktivität (Paging)",
            )
            .to_string(),
            detail: match lang {
                Lang::De => format!(
                    "Windows lagert aktiv Speicher auf die Festplatte aus (Swap {:.0}%, {:.0} Pages/s). Das führt oft zu kurzen Frame-Freezes.",
                    inputs.memory.swap_used_pct, pages_sec
                ),
                Lang::En => format!(
                    "Windows is actively swapping memory to disk (Swap {:.0}%, {:.0} Pages/s), which frequently causes micro-freezes.",
                    inputs.memory.swap_used_pct, pages_sec
                ),
            },
            evidence: format!("Swap {:.0}% | {:.0} Pages/s", inputs.memory.swap_used_pct, pages_sec),
            suggestion: pick(
                lang,
                "Free up physical RAM by closing background Electron apps or browser tabs.",
                "Reduziere belegten RAM durch Schließen von Browser-Tabs oder Electron-Apps.",
            )
            .to_string(),
            impact_points: 15,
            action: ActionKind::None,
        });
    }

    // 6 & 7. GPU Thermal / Throttling & VRAM
    for gpu in &inputs.gpus {
        if let Some(temp) = gpu.temp_c {
            if temp >= 86 || !gpu.throttle_reasons.is_empty() {
                let is_crit = temp >= 88 || gpu.throttle_reasons.iter().any(|r| r.contains("Thermal"));
                findings.push(Finding {
                    id: "gpu_thermal".to_string(),
                    severity: if is_crit { Severity::Critical } else { Severity::Warning },
                    category: "GPU".to_string(),
                    title: pick(
                        lang,
                        "GPU thermal or power throttling",
                        "GPU drosselt wegen Temperatur oder Power-Limit",
                    )
                    .to_string(),
                    detail: match lang {
                        Lang::De => format!(
                            "{} erreicht {}°C{}. Die Grafikkarte taktet herunter, um sich zu schützen.",
                            gpu.name,
                            temp,
                            if gpu.throttle_reasons.is_empty() {
                                String::new()
                            } else {
                                format!(" ({})", gpu.throttle_reasons.join(", "))
                            }
                        ),
                        Lang::En => format!(
                            "{} is running at {}°C{}. The GPU is downclocking to stay safe.",
                            gpu.name,
                            temp,
                            if gpu.throttle_reasons.is_empty() {
                                String::new()
                            } else {
                                format!(" ({})", gpu.throttle_reasons.join(", "))
                            }
                        ),
                    },
                    evidence: format!(
                        "{}°C | {}",
                        temp,
                        if gpu.throttle_reasons.is_empty() {
                            "High Temp".to_string()
                        } else {
                            gpu.throttle_reasons.join(", ")
                        }
                    ),
                    suggestion: pick(
                        lang,
                        "Clean dust from fans/vents, improve airflow, or cap FPS slightly.",
                        "Lüfter/Lufteinlässe reinigen, Laptop auf harte Unterlage stellen oder FPS leicht cappen.",
                    )
                    .to_string(),
                    impact_points: if is_crit { 22 } else { 12 },
                    action: ActionKind::None,
                });
            } else if temp >= 80 {
                findings.push(Finding {
                    id: "gpu_warm".to_string(),
                    severity: Severity::Info,
                    category: "GPU".to_string(),
                    title: pick(lang, "GPU running warm", "GPU läuft relativ warm").to_string(),
                    detail: match lang {
                        Lang::De => format!("{} liegt bei {}°C (noch im Rahmen, aber nah am Limit).", gpu.name, temp),
                        Lang::En => format!("{} is at {}°C (acceptable under load, getting close to throttle range).", gpu.name, temp),
                    },
                    evidence: format!("{}°C", temp),
                    suggestion: pick(
                        lang,
                        "Keep airflow unobstructed during long gaming sessions.",
                        "Während langer Sessions auf freie Luftzufuhr achten.",
                    )
                    .to_string(),
                    impact_points: 4,
                    action: ActionKind::None,
                });
            }
        }

        if let (Some(used), Some(total)) = (gpu.vram_used_mb, gpu.vram_total_mb) {
            if total > 0 {
                let pct = (used as f32 / total as f32) * 100.0;
                if pct >= 90.0 {
                    let top_vram = top_by_vram(&inputs.top_apps);
                    findings.push(Finding {
                        id: "gpu_vram_crit".to_string(),
                        severity: Severity::Critical,
                        category: "GPU".to_string(),
                        title: pick(lang, "GPU VRAM nearly exhausted", "Grafikkarten-VRAM fast voll").to_string(),
                        detail: match lang {
                            Lang::De => format!(
                                "{} nutzt {used} / {total} MB VRAM ({pct:.0}%). Überlaufender VRAM verursacht extreme FPS-Einbrüche ({}).",
                                gpu.name,
                                format_culprit_vram(top_vram, lang)
                            ),
                            Lang::En => format!(
                                "{} is using {used} / {total} MB VRAM ({pct:.0}%). VRAM overflow causes heavy stutters ({}).",
                                gpu.name,
                                format_culprit_vram(top_vram, lang)
                            ),
                        },
                        evidence: format!("{used} / {total} MB ({pct:.0}%)"),
                        suggestion: pick(
                            lang,
                            "Lower texture quality or close background GPU apps (Wallpaper Engine, browser hardware accel).",
                            "Texturqualität leicht senken oder Hintergrund-GPU-Apps (Wallpaper Engine, Browser) schließen.",
                        )
                        .to_string(),
                        impact_points: 18,
                        action: terminate_action_if_safe(top_vram),
                    });
                } else if pct >= 82.0 {
                    findings.push(Finding {
                        id: "gpu_vram_warn".to_string(),
                        severity: Severity::Warning,
                        category: "GPU".to_string(),
                        title: pick(lang, "High GPU VRAM usage", "Hohe VRAM-Belegung").to_string(),
                        detail: match lang {
                            Lang::De => format!("{} nutzt {used} / {total} MB VRAM ({pct:.0}%).", gpu.name),
                            Lang::En => format!("{} is using {used} / {total} MB VRAM ({pct:.0}%).", gpu.name),
                        },
                        evidence: format!("{used} / {total} MB ({pct:.0}%)"),
                        suggestion: pick(
                            lang,
                            "Avoid running video editors or extra browser streams while gaming.",
                            "Vermeide parallele Video-Streams oder GPU-Overlays beim Zocken.",
                        )
                        .to_string(),
                        impact_points: 10,
                        action: ActionKind::None,
                    });
                }
            }
        }
    }

    // 8. Disk Bottleneck
    let disk_active = inputs.disk.active_pct.unwrap_or(0.0);
    let disk_queue = inputs.disk.queue_length.unwrap_or(0.0);
    if disk_active >= 85.0 || disk_queue >= 3.0 || total_disk_mb_s >= 250.0 {
        let is_crit = disk_active >= 95.0 || disk_queue >= 6.0;
        let top_disk = top_by_disk(&inputs.top_apps);
        let culprit = format_culprit_disk(top_disk, lang);
        findings.push(Finding {
            id: "disk_busy".to_string(),
            severity: if is_crit { Severity::Critical } else { Severity::Warning },
            category: "Disk".to_string(),
            title: pick(
                lang,
                "Disk / SSD is heavily saturated",
                "SSD / Festplatte ist stark ausgelastet",
            )
            .to_string(),
            detail: match lang {
                Lang::De => format!(
                    "Datenträger-Aktivität liegt bei {:.0}% (Queue {:.1}, {:.1} MB/s I/O). Verursacher: {}.",
                    disk_active, disk_queue, total_disk_mb_s, culprit
                ),
                Lang::En => format!(
                    "Disk activity is at {:.0}% (queue {:.1}, {:.1} MB/s I/O). Top I/O app: {}.",
                    disk_active, disk_queue, total_disk_mb_s, culprit
                ),
            },
            evidence: format!(
                "Active {:.0}% | Queue {:.1} | R {:.1} / W {:.1} MB/s",
                disk_active, disk_queue, inputs.disk.read_mb_s, inputs.disk.write_mb_s
            ),
            suggestion: pick(
                lang,
                "Pause Steam/Epic downloads, Windows Updates, or Defender scans before gaming.",
                "Pausiere laufende Steam-/Epic-Downloads, Updates oder Scans bevor du spielst.",
            )
            .to_string(),
            impact_points: if is_crit { 22 } else { 14 },
            action: terminate_action_if_safe(top_disk),
        });
    }

    // 9. Low System Drive Space
    if let Some(sys_drive) = inputs
        .disk
        .drives
        .iter()
        .find(|d| d.is_system_drive)
        .or_else(|| inputs.disk.drives.first())
    {
        let avail_gb = sys_drive.available_bytes as f64 / 1_073_741_824.0;
        if avail_gb < 15.0 || sys_drive.used_pct >= 92.0 {
            findings.push(Finding {
                id: "disk_space_crit".to_string(),
                severity: Severity::Critical,
                category: "Disk".to_string(),
                title: pick(
                    lang,
                    "System drive is dangerously full",
                    "Systemlaufwerk ist gefährlich voll",
                )
                .to_string(),
                detail: match lang {
                    Lang::De => format!(
                        "Auf {} sind nur noch {:.1} GB frei ({:.0}% belegt). Volle SSDs verlieren stark an Schreibgeschwindigkeit und bremsen die Auslagerungsdatei.",
                        sys_drive.mount, avail_gb, sys_drive.used_pct
                    ),
                    Lang::En => format!(
                        "Only {:.1} GB free on {} ({:.0}% full). Nearly full SSDs slow down dramatically and starve Windows virtual memory.",
                        avail_gb, sys_drive.mount, sys_drive.used_pct
                    ),
                },
                evidence: format!("{} {:.1} GB free ({:.0}% used)", sys_drive.mount, avail_gb, sys_drive.used_pct),
                suggestion: pick(
                    lang,
                    "Free up at least 20–30 GB (old clips, Temp files, unused games).",
                    "Mindestens 20–30 GB freischaufeln (alte Clips, Temp-Ordner, ungenutzte Spiele).",
                )
                .to_string(),
                impact_points: 20,
                action: ActionKind::OpenStorageSettings,
            });
        } else if avail_gb < 25.0 || sys_drive.used_pct >= 85.0 {
            findings.push(Finding {
                id: "disk_space_warn".to_string(),
                severity: Severity::Warning,
                category: "Disk".to_string(),
                title: pick(
                    lang,
                    "System drive getting tight on space",
                    "Auf dem Systemlaufwerk wird der Platz knapp",
                )
                .to_string(),
                detail: match lang {
                    Lang::De => format!(
                        "Auf {} sind nur noch {:.1} GB frei ({:.0}% belegt).",
                        sys_drive.mount, avail_gb, sys_drive.used_pct
                    ),
                    Lang::En => format!(
                        "Only {:.1} GB remaining on {} ({:.0}% used).",
                        avail_gb, sys_drive.mount, sys_drive.used_pct
                    ),
                },
                evidence: format!("{} {:.1} GB free", sys_drive.mount, avail_gb),
                suggestion: pick(
                    lang,
                    "Keep at least 15% free on your SSD for consistent write speeds.",
                    "Halte idealerweise mindestens 15% Speicherplatz für volle SSD-Geschwindigkeit frei.",
                )
                .to_string(),
                impact_points: 10,
                action: ActionKind::OpenStorageSettings,
            });
        }
    }

    // 10. Network: Local Wi-Fi/Router vs. ISP Route + Bandwidth Saturation
    let gw_bad = inputs.network.gateway_ping.as_ref().map(|gw| {
        let avg = gw.avg_ms.unwrap_or(999.0);
        let jit = gw.jitter_ms.unwrap_or(0.0);
        has_real_loss(gw) || avg >= 25.0 || jit >= 15.0
    });

    if let Some(gw) = &inputs.network.gateway_ping {
        let avg = gw.avg_ms.unwrap_or(999.0);
        let _jit = gw.jitter_ms.unwrap_or(0.0);
        if gw_bad.unwrap_or(false) {
            let is_crit = is_critical_loss(gw) || avg >= 60.0 || gw.avg_ms.is_none();
            findings.push(Finding {
                id: "net_local_lag".to_string(),
                severity: if is_crit { Severity::Critical } else { Severity::Warning },
                category: "Network".to_string(),
                title: pick(
                    lang,
                    "Local Wi-Fi / Router latency or packet loss",
                    "Lokales WLAN / Router verursacht Ping-Spikes",
                )
                .to_string(),
                detail: match lang {
                    Lang::De => format!(
                        "Schon die Verbindung bis zu deinem Router ist instabil ({} | Loss {:.0}%, {}/{} Pakete). Das liegt an deinem WLAN, Repeater oder LAN-Kabel — nicht am Spieleserver.",
                        format_ping_summary(gw), gw.loss_pct, gw.received, gw.sent
                    ),
                    Lang::En => format!(
                        "Your connection to your own router is already unstable ({} | Loss {:.0}%, {}/{} packets). This points to Wi-Fi interference, a repeater, or a bad cable — not the game server.",
                        format_ping_summary(gw), gw.loss_pct, gw.received, gw.sent
                    ),
                },
                evidence: format!(
                    "Gateway: {} | Loss {:.0}% ({}/{})",
                    format_ping_summary(gw),
                    gw.loss_pct,
                    gw.received,
                    gw.sent
                ),
                suggestion: pick(
                    lang,
                    "Switch to an Ethernet cable or 5/6 GHz Wi-Fi closer to the router.",
                    "Wechsle auf LAN-Kabel oder 5/6-GHz-WLAN näher am Router.",
                )
                .to_string(),
                impact_points: if is_crit { 26 } else { 15 },
                action: ActionKind::None,
            });
        } else if let Some(best_inet) = best_internet_ping(&inputs.network.internet_pings) {
            let inet_avg = best_inet.avg_ms.unwrap_or(999.0);
            let inet_jit = best_inet.jitter_ms.unwrap_or(0.0);
            if has_real_loss(best_inet) || inet_avg >= 90.0 || inet_jit >= 25.0 || best_inet.avg_ms.is_none() {
                let is_crit = is_critical_loss(best_inet) || inet_avg >= 150.0 || best_inet.avg_ms.is_none();
                findings.push(Finding {
                    id: "net_isp_lag".to_string(),
                    severity: if is_crit { Severity::Critical } else { Severity::Warning },
                    category: "Network".to_string(),
                    title: pick(
                        lang,
                        "Internet / ISP connection lag (local router is fine)",
                        "Internetleitung / ISP laggt (dein Router ist sauber)",
                    )
                    .to_string(),
                    detail: match lang {
                        Lang::De => format!(
                            "Dein Router antwortet top ({}), aber ins Internet ({}) gibt es hohe Latenz/Loss ({} | Loss {:.0}%, {}/{}). Problem liegt beim Provider oder jemand lastet die Leitung aus.",
                            format_ping_summary(gw), best_inet.label, format_ping_summary(best_inet), best_inet.loss_pct, best_inet.received, best_inet.sent
                        ),
                        Lang::En => format!(
                            "Your local router is healthy ({}), but internet traffic ({}) shows high latency/loss ({} | Loss {:.0}%, {}/{}). This is your ISP line or another device saturating bandwidth.",
                            format_ping_summary(gw), best_inet.label, format_ping_summary(best_inet), best_inet.loss_pct, best_inet.received, best_inet.sent
                        ),
                    },
                    evidence: format!(
                        "GW {} vs {} {} ({}/{})",
                        format_ping_summary(gw),
                        best_inet.target,
                        format_ping_summary(best_inet),
                        best_inet.received,
                        best_inet.sent
                    ),
                    suggestion: pick(
                        lang,
                        "Check if another device on your network is downloading/streaming, or restart your modem.",
                        "Prüfe, ob ein anderes Gerät im Haushalt gerade lädt/streamt, oder starte den Router neu.",
                    )
                    .to_string(),
                    impact_points: if is_crit { 24 } else { 15 },
                    action: ActionKind::None,
                });
            }
        }
    } else if let Some(best_inet) = best_internet_ping(&inputs.network.internet_pings) {
        let inet_avg = best_inet.avg_ms.unwrap_or(999.0);
        if has_real_loss(best_inet) || inet_avg >= 90.0 || best_inet.avg_ms.is_none() {
            findings.push(Finding {
                id: "net_isp_lag_nogw".to_string(),
                severity: Severity::Warning,
                category: "Network".to_string(),
                title: pick(
                    lang,
                    "High internet latency or packet loss",
                    "Hoher Internet-Ping oder Paketverlust",
                )
                .to_string(),
                detail: match lang {
                    Lang::De => format!(
                        "Messung zu {} zeigt {} (Loss {:.0}%).",
                        best_inet.label, format_ping_summary(best_inet), best_inet.loss_pct
                    ),
                    Lang::En => format!(
                        "Probe to {} shows {} (Loss {:.0}%).",
                        best_inet.label, format_ping_summary(best_inet), best_inet.loss_pct
                    ),
                },
                evidence: format_ping_summary(best_inet),
                suggestion: pick(
                    lang,
                    "Check background downloads or Wi-Fi signal strength.",
                    "Prüfe Hintergrund-Downloads oder deine WLAN-Signalstärke.",
                )
                .to_string(),
                impact_points: 16,
                action: ActionKind::None,
            });
        }
    }

    if inputs.network.download_mbps >= 30.0 || inputs.network.upload_mbps >= 15.0 {
        findings.push(Finding {
            id: "net_bandwidth_busy".to_string(),
            severity: Severity::Warning,
            category: "Network".to_string(),
            title: pick(
                lang,
                "Heavy background network download/upload active",
                "Starker Hintergrund-Download/Upload aktiv",
            )
            .to_string(),
            detail: match lang {
                Lang::De => format!(
                    "Aktiver Traffic auf diesem PC: {:.1} Mbit/s Down, {:.1} Mbit/s Up. Stille Downloads (Steam, Windows Update, Cloud) treiben den Gaming-Ping hoch.",
                    inputs.network.download_mbps, inputs.network.upload_mbps
                ),
                Lang::En => format!(
                    "Active traffic on this PC: {:.1} Mbps down, {:.1} Mbps up. Silent downloads (Steam, Windows Update, Cloud) frequently spike game ping.",
                    inputs.network.download_mbps, inputs.network.upload_mbps
                ),
            },
            evidence: format!(
                "Down {:.1} Mbps | Up {:.1} Mbps",
                inputs.network.download_mbps, inputs.network.upload_mbps
            ),
            suggestion: pick(
                lang,
                "Pause active launcher updates or cloud sync while playing online.",
                "Pausiere laufende Launcher-Downloads oder Cloud-Sync beim Online-Zocken.",
            )
            .to_string(),
            impact_points: 12,
            action: ActionKind::None,
        });
    }

    // 11. Power Plan & Battery Traps
    if inputs.system.power_plan == PowerPlan::PowerSaver {
        findings.push(Finding {
            id: "power_saver".to_string(),
            severity: Severity::Warning,
            category: "Power".to_string(),
            title: pick(
                lang,
                "Windows Power Saver mode is active",
                "Windows-Energiesparmodus ist aktiv",
            )
            .to_string(),
            detail: match lang {
                Lang::De => format!(
                    "Aktiver Energieplan: „{}“. Dadurch werden CPU-Boost und Hintergrund-Performance stark gedrosselt.",
                    power_plan_label(&inputs.system.power_plan, lang)
                ),
                Lang::En => format!(
                    "Active power plan is \"{}\", which aggressively caps CPU boost clocks and responsiveness.",
                    power_plan_label(&inputs.system.power_plan, lang)
                ),
            },
            evidence: power_plan_label(&inputs.system.power_plan, lang),
            suggestion: pick(
                lang,
                "Switch to Balanced or High Performance for gaming and heavy work.",
                "Wechsle auf „Ausbalanciert“ oder „Höchstleistung“ für Gaming und Arbeit.",
            )
            .to_string(),
            impact_points: 18,
            action: ActionKind::SetPowerPlanHigh,
        });
    }

    if inputs.system.on_battery || inputs.system.battery_saver {
        let batt_info = inputs
            .system
            .battery_pct
            .map(|p| format!("{p}%"))
            .unwrap_or_else(|| "?".to_string());
        findings.push(Finding {
            id: "power_battery".to_string(),
            severity: Severity::Warning,
            category: "Power".to_string(),
            title: pick(
                lang,
                "Laptop running on battery / Battery Saver",
                "Laptop läuft im Akkubetrieb / Stromsparmodus",
            )
            .to_string(),
            detail: match lang {
                Lang::De => format!(
                    "Netzteil nicht angeschlossen (Akku: {batt_info}{}). Gaming-Laptops limitieren GPU & CPU im Akkubetrieb massiv.",
                    if inputs.system.battery_saver { ", Stromsparmodus AN" } else { "" }
                ),
                Lang::En => format!(
                    "Charger is unplugged (Battery: {batt_info}{}). Gaming laptops heavily throttle CPU & GPU power on battery.",
                    if inputs.system.battery_saver { ", Battery Saver ON" } else { "" }
                ),
            },
            evidence: format!("Battery {batt_info} | Saver {}", inputs.system.battery_saver),
            suggestion: pick(
                lang,
                "Plug in your AC power adapter for full CPU/GPU performance.",
                "Schließe das Netzteil an, um volle CPU-/GPU-Leistung zu erhalten.",
            )
            .to_string(),
            impact_points: 16,
            action: ActionKind::None,
        });
    }

    // 12. Windows Background Activity
    if !inputs.system.active_windows_tasks.is_empty() {
        let tasks = inputs.system.active_windows_tasks.join(", ");
        findings.push(Finding {
            id: "win_bg_tasks".to_string(),
            severity: Severity::Info,
            category: "Windows".to_string(),
            title: pick(
                lang,
                "Windows background maintenance running",
                "Windows-Hintergrunddienste sind gerade aktiv",
            )
            .to_string(),
            detail: match lang {
                Lang::De => format!(
                    "Aktiv erkannt: {tasks}. Diese Aufgaben bremsen manchmal kurz die SSD oder CPU.",
                ),
                Lang::En => format!(
                    "Currently active: {tasks}. These built-in tasks can temporarily consume CPU or disk bandwidth.",
                ),
            },
            evidence: tasks,
            suggestion: pick(
                lang,
                "Usually finishes on its own in a few minutes; avoid hard-killing Windows Update or Defender.",
                "Erledigt sich meist in wenigen Minuten von selbst; Windows Update/Defender nicht hart abschießen.",
            )
            .to_string(),
            impact_points: 5,
            action: ActionKind::None,
        });
    }

    // 13. Fast-Startup Uptime Trap
    if inputs.system.uptime_secs > 7 * 86_400 {
        let dur = format_duration_human(inputs.system.uptime_secs, lang);
        findings.push(Finding {
            id: "win_uptime".to_string(),
            severity: Severity::Info,
            category: "Windows".to_string(),
            title: pick(
                lang,
                "Long Windows uptime (Fast Startup trap)",
                "Lange Windows-Laufzeit (Schnellstart-Falle)",
            )
            .to_string(),
            detail: match lang {
                Lang::De => format!(
                    "Dein PC läuft ohne echten Neustart seit {dur}. Durch „Herunterfahren“ mit Windows-Schnellstart bleiben Treiber & Kernel im Speicher hängen.",
                ),
                Lang::En => format!(
                    "Windows hasn't had a real reboot in {dur}. Normal Shutdown uses Fast Startup and keeps kernel/driver state cached.",
                ),
            },
            evidence: dur,
            suggestion: pick(
                lang,
                "Use Start -> Restart (not Shutdown) to cleanly reset memory and drivers.",
                "Klicke explizit auf Start -> „Neu starten“ (nicht Herunterfahren) für einen sauberen Reset.",
            )
            .to_string(),
            impact_points: 5,
            action: ActionKind::None,
        });
    }

    // 14. Startup Bloat
    if inputs.system.startup_entry_count >= 18 {
        findings.push(Finding {
            id: "win_startup".to_string(),
            severity: Severity::Info,
            category: "Windows".to_string(),
            title: pick(
                lang,
                "Many startup programs configured",
                "Viele Autostart-Programme aktiv",
            )
            .to_string(),
            detail: match lang {
                Lang::De => format!(
                    "Es wurden {} Autostart-Einträge gefunden. Viele Launcher/Tools starten automatisch mit und fressen RAM.",
                    inputs.system.startup_entry_count
                ),
                Lang::En => format!(
                    "Found {} startup entries. Extra background tools slow down boot and stay resident in RAM.",
                    inputs.system.startup_entry_count
                ),
            },
            evidence: match lang {
                Lang::De => format!("{} Autostart-Einträge", inputs.system.startup_entry_count),
                Lang::En => format!("{} startup entries", inputs.system.startup_entry_count),
            },
            suggestion: pick(
                lang,
                "Disable unneeded apps in Task Manager -> Startup apps.",
                "Deaktiviere unnötige Programme im Task-Manager -> Autostart.",
            )
            .to_string(),
            impact_points: 4,
            action: ActionKind::None,
        });
    }

    // Healthy summary if no Critical or Warning issues found
    let has_problems = findings
        .iter()
        .any(|f| matches!(f.severity, Severity::Critical | Severity::Warning));
    if !has_problems {
        findings.insert(
            0,
            Finding {
                id: "all_good".to_string(),
                severity: Severity::Ok,
                category: "Health".to_string(),
                title: pick(
                    lang,
                    "No active PC bottleneck detected right now",
                    "Aktuell kein PC-Engpass erkannt",
                )
                .to_string(),
                detail: match lang {
                    Lang::De => "CPU, RAM, SSD, GPU und Netzwerk sehen im Moment sauber und flüssig aus. Falls es nur ingame sporadisch ruckelt, starte den Spike-Catcher (--watch).".to_string(),
                    Lang::En => "CPU, RAM, Disk, GPU, and Network all look healthy right now. If stutters happen only mid-game, run the Spike-Catcher (--watch) while playing.".to_string(),
                },
                evidence: format!(
                    "CPU {:.0}% | RAM {:.0}% | Disk {:.1} MB/s",
                    inputs.cpu.total_pct, inputs.memory.used_pct, total_disk_mb_s
                ),
                suggestion: pick(
                    lang,
                    "Use Spike-Catcher while gaming to automatically freeze short lag spikes.",
                    "Nutze den Spike-Catcher beim Zocken, um kurze Lag-Spikes automatisch einzufrieren.",
                )
                .to_string(),
                impact_points: 0,
                action: ActionKind::None,
            },
        );
    }

    findings.sort_by(|a, b| {
        a.severity
            .cmp(&b.severity)
            .then_with(|| b.impact_points.cmp(&a.impact_points))
    });

    let total_penalty: u32 = findings.iter().map(|f| f.impact_points as u32).sum();
    let health_score = 100u32.saturating_sub(total_penalty.min(95)) as u8;
    let status = match health_score {
        85..=100 => HealthStatus::Smooth,
        65..=84 => HealthStatus::MinorLag,
        40..=64 => HealthStatus::Bottleneck,
        _ => HealthStatus::Critical,
    };

    DiagnosticReport {
        timestamp_utc: inputs.timestamp_utc,
        scan_duration_ms: inputs.scan_duration_ms,
        health_score,
        status,
        cpu: inputs.cpu,
        memory: inputs.memory,
        gpus: inputs.gpus,
        disk: inputs.disk,
        network: inputs.network,
        system: inputs.system,
        top_apps: inputs.top_apps,
        findings,
    }
}

fn pick(lang: Lang, en: &'static str, de: &'static str) -> &'static str {
    match lang {
        Lang::En => en,
        Lang::De => de,
    }
}

fn top_by_cpu(apps: &[AppGroup]) -> Option<&AppGroup> {
    apps.iter()
        .max_by(|a, b| a.cpu_pct.partial_cmp(&b.cpu_pct).unwrap_or(std::cmp::Ordering::Equal))
}

fn top_by_ram(apps: &[AppGroup]) -> Option<&AppGroup> {
    apps.iter().max_by_key(|a| a.ram_bytes)
}

fn top_by_disk(apps: &[AppGroup]) -> Option<&AppGroup> {
    apps.iter()
        .max_by(|a, b| a.disk_mb_s.partial_cmp(&b.disk_mb_s).unwrap_or(std::cmp::Ordering::Equal))
}

fn top_by_vram(apps: &[AppGroup]) -> Option<&AppGroup> {
    apps.iter().max_by_key(|a| a.vram_mb)
}

fn terminate_action_if_safe(app: Option<&AppGroup>) -> ActionKind {
    match app {
        Some(g) if !g.is_protected && !g.pids.is_empty() => ActionKind::TerminateApp {
            group_key: g.group_key.clone(),
            display_name: g.display_name.clone(),
            pids: g.pids.clone(),
        },
        _ => ActionKind::None,
    }
}

fn format_culprit_cpu(app: Option<&AppGroup>, lang: Lang) -> String {
    match app {
        Some(g) if g.cpu_pct >= 2.0 => match lang {
            Lang::De => format!("Top-Verbraucher: {} ({:.0}% CPU)", g.display_name, g.cpu_pct),
            Lang::En => format!("Top app: {} ({:.0}% CPU)", g.display_name, g.cpu_pct),
        },
        _ => pick(lang, "spread across multiple tasks", "auf mehrere Prozesse verteilt").to_string(),
    }
}

fn format_culprit_ram(app: Option<&AppGroup>, lang: Lang) -> String {
    match app {
        Some(g) => match lang {
            Lang::De => format!("{} ({}, {} Proz.)", g.display_name, format_bytes_gb(g.ram_bytes), g.process_count),
            Lang::En => format!("{} ({}, {} proc)", g.display_name, format_bytes_gb(g.ram_bytes), g.process_count),
        },
        None => "-".to_string(),
    }
}

fn format_culprit_disk(app: Option<&AppGroup>, lang: Lang) -> String {
    match app {
        Some(g) if g.disk_mb_s >= 1.0 => format!("{} ({:.1} MB/s)", g.display_name, g.disk_mb_s),
        _ => pick(lang, "multiple background tasks", "mehrere Hintergrundprozesse").to_string(),
    }
}

fn format_culprit_vram(app: Option<&AppGroup>, lang: Lang) -> String {
    match app {
        Some(g) if g.vram_mb >= 100 => format!("{} ({} MB VRAM)", g.display_name, g.vram_mb),
        _ => pick(lang, "active graphics apps", "aktive Grafik-Apps").to_string(),
    }
}

fn has_real_loss(p: &crate::models::PingStats) -> bool {
    let lost = p.sent.saturating_sub(p.received);
    (lost >= 2 && p.loss_pct >= 15.0) || (p.sent > 0 && p.received == 0)
}

fn is_critical_loss(p: &crate::models::PingStats) -> bool {
    let lost = p.sent.saturating_sub(p.received);
    (lost >= 3 && p.loss_pct >= 30.0) || (p.sent > 0 && p.received == 0)
}

fn best_internet_ping(pings: &[crate::models::PingStats]) -> Option<&crate::models::PingStats> {
    pings.iter().min_by(|a, b| {
        let a_alive = a.received > 0;
        let b_alive = b.received > 0;
        b_alive
            .cmp(&a_alive)
            .then_with(|| {
                a.loss_pct
                    .partial_cmp(&b.loss_pct)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| {
                let aa = a.avg_ms.unwrap_or(9999.0);
                let bb = b.avg_ms.unwrap_or(9999.0);
                aa.partial_cmp(&bb).unwrap_or(std::cmp::Ordering::Equal)
            })
    })
}

fn format_ping_summary(p: &crate::models::PingStats) -> String {
    match p.avg_ms {
        Some(avg) => format!(
            "{:.0}ms (jitter {:.0}ms)",
            avg,
            p.jitter_ms.unwrap_or(0.0)
        ),
        None => "Timeout".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::*;

    fn base_snapshot() -> SnapshotInputs {
        SnapshotInputs {
            timestamp_utc: "2026-12-28T22:00:00Z".to_string(),
            scan_duration_ms: 1200,
            cpu: CpuMetrics {
                total_pct: 12.0,
                max_core_pct: 25.0,
                max_core_index: 0,
                logical_cores: 16,
                physical_cores: 8,
                freq_mhz: 3800,
                base_freq_mhz: 3200,
                brand: "Test CPU".to_string(),
            },
            memory: MemoryMetrics {
                used_bytes: 7 * 1024 * 1024 * 1024,
                total_bytes: 16 * 1024 * 1024 * 1024,
                available_bytes: 9 * 1024 * 1024 * 1024,
                used_pct: 43.7,
                swap_used_bytes: 512 * 1024 * 1024,
                swap_total_bytes: 4 * 1024 * 1024 * 1024,
                swap_used_pct: 12.5,
                pages_per_sec: Some(5.0),
            },
            gpus: vec![GpuMetrics {
                name: "Test GPU".to_string(),
                vendor: GpuVendor::Nvidia,
                utilization_pct: Some(15.0),
                vram_used_mb: Some(1200),
                vram_total_mb: Some(8192),
                temp_c: Some(55),
                power_w: Some(25.0),
                throttle_reasons: Vec::new(),
                source: "nvidia-smi".to_string(),
            }],
            disk: DiskMetrics {
                active_pct: Some(3.0),
                queue_length: Some(0.05),
                read_mb_s: 2.0,
                write_mb_s: 1.0,
                drives: vec![DriveInfo {
                    mount: "C:\\".to_string(),
                    total_bytes: 500 * 1024 * 1024 * 1024,
                    available_bytes: 200 * 1024 * 1024 * 1024,
                    used_pct: 60.0,
                    is_system_drive: true,
                    kind: "SSD".to_string(),
                }],
            },
            network: NetworkMetrics {
                download_mbps: 0.4,
                upload_mbps: 0.1,
                gateway_ip: Some("192.168.1.1".to_string()),
                gateway_ping: Some(PingStats {
                    label: "Router".to_string(),
                    target: "192.168.1.1".to_string(),
                    avg_ms: Some(2.0),
                    min_ms: Some(1.0),
                    max_ms: Some(3.0),
                    jitter_ms: Some(0.5),
                    loss_pct: 0.0,
                    sent: 5,
                    received: 5,
                    raw_rtts_ms: Vec::new(),
                    confirmed_loss: false,
                }),
                internet_pings: vec![PingStats {
                    label: "Cloudflare".to_string(),
                    target: "1.1.1.1".to_string(),
                    avg_ms: Some(14.0),
                    min_ms: Some(13.0),
                    max_ms: Some(15.0),
                    jitter_ms: Some(1.0),
                    loss_pct: 0.0,
                    sent: 5,
                    received: 5,
                    raw_rtts_ms: Vec::new(),
                    confirmed_loss: false,
                }],
            },
            system: PowerAndSystem {
                power_plan: PowerPlan::Balanced,
                on_battery: false,
                battery_pct: Some(100),
                battery_saver: false,
                uptime_secs: 3600,
                startup_entry_count: 6,
                active_windows_tasks: Vec::new(),
            },
            top_apps: vec![AppGroup {
                group_key: "chrome".to_string(),
                display_name: "Google Chrome".to_string(),
                human_description: "Browser".to_string(),
                category: AppCategory::Browser,
                process_count: 10,
                pids: vec![1001, 1002],
                cpu_pct: 4.0,
                ram_bytes: 1500 * 1024 * 1024,
                disk_mb_s: 0.2,
                vram_mb: 120,
                is_protected: false,
                is_known_background_hog: true,
            }],
        }
    }

    #[test]
    fn healthy_system_scores_high() {
        let rep = analyze(base_snapshot(), Lang::En);
        assert!(rep.health_score >= 95);
        assert_eq!(rep.status, HealthStatus::Smooth);
        assert_eq!(rep.findings[0].severity, Severity::Ok);
    }

    #[test]
    fn detects_single_core_bottleneck() {
        let mut s = base_snapshot();
        s.cpu.total_pct = 18.0;
        s.cpu.max_core_pct = 99.0;
        let rep = analyze(s, Lang::En);
        assert!(rep.findings.iter().any(|f| f.id == "cpu_single_core"));
    }

    #[test]
    fn detects_power_saver_and_battery_trap() {
        let mut s = base_snapshot();
        s.system.power_plan = PowerPlan::PowerSaver;
        s.system.on_battery = true;
        let rep = analyze(s, Lang::De);
        assert!(rep.findings.iter().any(|f| f.id == "power_saver" && f.action == ActionKind::SetPowerPlanHigh));
        assert!(rep.findings.iter().any(|f| f.id == "power_battery"));
        assert!(rep.health_score < 70);
    }

    #[test]
    fn distinguishes_local_wifi_lag_from_isp_lag() {
        let mut wifi_bad = base_snapshot();
        wifi_bad.network.gateway_ping.as_mut().unwrap().avg_ms = Some(48.0);
        wifi_bad.network.gateway_ping.as_mut().unwrap().sent = 8;
        wifi_bad.network.gateway_ping.as_mut().unwrap().received = 5;
        wifi_bad.network.gateway_ping.as_mut().unwrap().loss_pct = 37.5;
        let r1 = analyze(wifi_bad, Lang::En);
        assert!(r1.findings.iter().any(|f| f.id == "net_local_lag"));
        assert!(!r1.findings.iter().any(|f| f.id == "net_isp_lag"));

        let mut isp_bad = base_snapshot();
        isp_bad.network.internet_pings[0].avg_ms = Some(140.0);
        isp_bad.network.internet_pings[0].sent = 8;
        isp_bad.network.internet_pings[0].received = 5;
        isp_bad.network.internet_pings[0].loss_pct = 37.5;
        let r2 = analyze(isp_bad, Lang::En);
        assert!(r2.findings.iter().any(|f| f.id == "net_isp_lag"));
        assert!(!r2.findings.iter().any(|f| f.id == "net_local_lag"));
    }

    #[test]
    fn single_isolated_icmp_drop_does_not_flag_router_lag() {
        let mut s = base_snapshot();
        let gw = s.network.gateway_ping.as_mut().unwrap();
        gw.sent = 5;
        gw.received = 4;
        gw.loss_pct = 20.0;
        gw.avg_ms = Some(2.0);
        let rep = analyze(s, Lang::De);
        assert!(!rep.findings.iter().any(|f| f.id == "net_local_lag"));
        assert_eq!(rep.status, HealthStatus::Smooth);
    }

    #[test]
    fn one_dns_rate_limited_while_other_healthy_does_not_blame_isp() {
        let mut s = base_snapshot();
        s.network.internet_pings = vec![
            PingStats {
                label: "Cloudflare (1.1.1.1)".to_string(),
                target: "1.1.1.1".to_string(),
                avg_ms: Some(17.0),
                min_ms: Some(14.0),
                max_ms: Some(20.0),
                jitter_ms: Some(2.0),
                loss_pct: 25.0,
                sent: 4,
                received: 3,
                raw_rtts_ms: Vec::new(),
                confirmed_loss: false,
            },
            PingStats {
                label: "Google DNS (8.8.8.8)".to_string(),
                target: "8.8.8.8".to_string(),
                avg_ms: Some(19.0),
                min_ms: Some(18.0),
                max_ms: Some(20.0),
                jitter_ms: Some(1.0),
                loss_pct: 0.0,
                sent: 4,
                received: 4,
                raw_rtts_ms: Vec::new(),
                confirmed_loss: false,
            },
        ];
        let rep = analyze(s, Lang::En);
        assert!(!rep.findings.iter().any(|f| f.id == "net_isp_lag"));
        assert_eq!(rep.status, HealthStatus::Smooth);
    }

    #[test]
    fn confirmed_router_packet_loss_triggers_local_lag() {
        let mut s = base_snapshot();
        let gw = s.network.gateway_ping.as_mut().unwrap();
        gw.sent = 8;
        gw.received = 5;
        gw.loss_pct = 37.5;
        gw.confirmed_loss = true;
        gw.avg_ms = Some(3.0);
        let rep = analyze(s, Lang::De);
        assert!(rep.findings.iter().any(|f| f.id == "net_local_lag" && f.severity == Severity::Critical));
    }

    #[test]
    fn detects_critical_ram_and_low_disk_space() {
        let mut s = base_snapshot();
        s.memory.used_pct = 94.0;
        s.memory.swap_used_pct = 85.0;
        s.disk.drives[0].available_bytes = 8 * 1024 * 1024 * 1024;
        s.disk.drives[0].used_pct = 95.0;
        let rep = analyze(s, Lang::En);
        assert_eq!(rep.status, HealthStatus::Critical);
        assert!(rep.findings.iter().any(|f| f.id == "ram_critical"));
        assert!(rep.findings.iter().any(|f| f.id == "disk_space_crit"));
    }

    #[test]
    fn detects_gpu_thermal_throttling_and_long_uptime() {
        let mut s = base_snapshot();
        s.gpus[0].temp_c = Some(89);
        s.gpus[0].throttle_reasons = vec!["Hardware Thermal Slowdown".to_string()];
        s.system.uptime_secs = 10 * 86_400;
        let rep = analyze(s, Lang::De);
        assert!(rep.findings.iter().any(|f| f.id == "gpu_thermal" && f.severity == Severity::Critical));
        assert!(rep.findings.iter().any(|f| f.id == "win_uptime"));
    }
}
