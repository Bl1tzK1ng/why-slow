use std::io::{self, Write};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use clap::Parser;
use whyslow_core::actions;
use whyslow_core::i18n::{
    format_bytes_gb, format_duration_human, power_plan_label, severity_tag, spike_category_label,
    status_label,
};
use whyslow_core::logger::{self, LogLevel};
use whyslow_core::models::{DiagnosticReport, HealthStatus, Lang, Severity};
use whyslow_core::reporter;
use whyslow_core::updater::{self, BinaryKind, UpdateCheckResult};
use whyslow_core::watcher::SpikeWatcher;
use whyslow_core::win32;

#[derive(Parser, Debug)]
#[command(
    name = "why-slow",
    version,
    about = "Fast, plain-language Windows PC bottleneck & lag diagnostic tool"
)]
struct Args {
    /// Fast ~0.6s scan instead of full ~1.4s scan
    #[arg(short, long)]
    quick: bool,

    /// Live Spike-Catcher mode: freezes lag spikes while you game or work
    #[arg(short, long)]
    watch: bool,

    /// Polling interval in milliseconds for --watch mode
    #[arg(long, default_value_t = 1500)]
    interval: u64,

    /// Output anonymized diagnostic report as JSON
    #[arg(long)]
    json: bool,

    /// Output anonymized Markdown report (safe for Reddit/Discord)
    #[arg(long, visible_alias = "md")]
    markdown: bool,

    /// Copy anonymized Markdown report to Windows clipboard
    #[arg(short, long)]
    copy: bool,

    /// Language override: en or de (auto-detected from Windows by default)
    #[arg(long)]
    lang: Option<String>,

    /// Disable ANSI colors in terminal output
    #[arg(long)]
    no_color: bool,

    /// Number of top grouped apps to display
    #[arg(long, default_value_t = 6)]
    top: usize,

    /// Show the last N lines from the local diagnostic log (default: 40)
    #[arg(long, num_args = 0..=1, default_missing_value = "40", value_name = "N")]
    show_log: Option<usize>,

    /// Print the path to the local rotating log file and exit
    #[arg(long)]
    log_path: bool,

    /// Disable writing to the local log file for this run
    #[arg(long)]
    no_log: bool,

    /// Check GitHub Releases and open the download page if a newer version exists
    #[arg(long)]
    update: bool,

    /// Skip the automatic background update check on startup
    #[arg(long)]
    no_update_check: bool,

    /// Exit immediately without waiting for input even when launched via double-click
    #[arg(long)]
    no_pause: bool,
}

struct Palette {
    enabled: bool,
}

impl Palette {
    fn new(enabled: bool) -> Self {
        Self { enabled }
    }
    fn wrap(&self, code: &str, text: &str) -> String {
        if self.enabled {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_string()
        }
    }
    fn bold(&self, t: &str) -> String {
        self.wrap("1", t)
    }
    fn dim(&self, t: &str) -> String {
        self.wrap("2;37", t)
    }
    fn green(&self, t: &str) -> String {
        self.wrap("1;32", t)
    }
    fn yellow(&self, t: &str) -> String {
        self.wrap("1;33", t)
    }
    fn red(&self, t: &str) -> String {
        self.wrap("1;31", t)
    }
    fn cyan(&self, t: &str) -> String {
        self.wrap("1;36", t)
    }
    fn blue(&self, t: &str) -> String {
        self.wrap("1;34", t)
    }
}

fn main() {
    let args = Args::parse();
    if args.no_log {
        logger::set_file_logging_enabled(false);
    }

    if args.log_path {
        println!("{}", logger::log_file_path().display());
        return;
    }

    if let Some(n) = args.show_log {
        let lines = logger::tail_file(n.max(1));
        if lines.is_empty() {
            println!("(no log entries yet at {})", logger::log_file_path().display());
        } else {
            for line in lines {
                println!("{line}");
            }
        }
        if should_pause(args.no_pause) {
            let lang = args
                .lang
                .as_deref()
                .and_then(Lang::parse_str)
                .unwrap_or_else(whyslow_core::detect_language);
            let use_color = !args.no_color && win32::enable_ansi_console();
            pause_before_exit(lang, &Palette::new(use_color));
        }
        return;
    }

    let lang = args
        .lang
        .as_deref()
        .and_then(Lang::parse_str)
        .unwrap_or_else(whyslow_core::detect_language);

    let use_color = !args.no_color && !args.json && !args.markdown && win32::enable_ansi_console();
    let pal = Palette::new(use_color);

    if args.update {
        run_cli_self_update(lang, &pal, should_pause(args.no_pause));
        return;
    }

    if args.watch {
        logger::log(
            LogLevel::Info,
            "cli",
            format!("Started CLI Spike-Catcher (--watch, interval={}ms)", args.interval.max(400)),
        );
        run_watch_mode(args.interval.max(400), lang, &pal);
        return;
    }

    let auto_check_rx = if !args.json && !args.markdown && !args.no_update_check {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let _ = tx.send(updater::check_for_update(BinaryKind::Cli));
        });
        Some(rx)
    } else {
        None
    };

    if !args.json && !args.markdown {
        let msg = match lang {
            Lang::De => "Scanne System-Telemetrie (CPU, RAM, GPU, SSD, Netzwerk, Energie)...",
            Lang::En => "Scanning system telemetry (CPU, RAM, GPU, Disk, Network, Power)...",
        };
        eprint!("{}", pal.dim(msg));
        let _ = io::stderr().flush();
    }

    let mut report = whyslow_core::run_scan(args.quick, lang);

    if !args.json && !args.markdown {
        eprint!("\r{}\r", " ".repeat(72));
        let _ = io::stderr().flush();
    }

    if args.json {
        match reporter::to_anonymized_json(&report) {
            Ok(j) => println!("{j}"),
            Err(e) => {
                eprintln!("JSON serialization error: {e}");
                std::process::exit(1);
            }
        }
    } else if args.markdown {
        let md = reporter::to_anonymized_markdown(&report, lang);
        println!("{md}");
        if args.copy {
            if let Err(e) = actions::copy_to_clipboard(&md) {
                eprintln!("Clipboard error: {e}");
            }
        }
        return;
    } else {
        render_dashboard(&report, lang, args.top, &pal);
        if let Some(rx) = auto_check_rx {
            if let Ok(UpdateCheckResult::UpdateAvailable(info)) =
                rx.recv_timeout(Duration::from_millis(150))
            {
                let notice = match lang {
                    Lang::De => format!(
                        "★ Update verfügbar: {} (aktuell v{}) — starte `why-slow --update` oder besuche: {}",
                        info.tag_name, info.current_version, info.release_url
                    ),
                    Lang::En => format!(
                        "★ Update available: {} (current v{}) — run `why-slow --update` or visit: {}",
                        info.tag_name, info.current_version, info.release_url
                    ),
                };
                println!("\n{}", pal.green(&notice));
            }
        }
    }

    if args.copy {
        let md = reporter::to_anonymized_markdown(&report, lang);
        match actions::copy_to_clipboard(&md) {
            Ok(()) => {
                let ok_msg = match lang {
                    Lang::De => "Anonymisierter Markdown-Report in Zwischenablage kopiert!",
                    Lang::En => "Anonymized Markdown report copied to clipboard!",
                };
                println!("\n{}", pal.green(&format!("✓ {ok_msg}")));
            }
            Err(e) => eprintln!("\nClipboard error: {e}"),
        }
    }

    if !args.json && !args.markdown && should_pause(args.no_pause) {
        let mut input = String::new();
        loop {
            let prompt = match lang {
                Lang::De => {
                    "\n[r] Neu scannen  |  [w] Live Spike-Catcher  |  [c] Report kopieren  |  [Enter] Beenden > "
                }
                Lang::En => {
                    "\n[r] Re-scan  |  [w] Live Spike-Catcher  |  [c] Copy Report  |  [Enter] Exit > "
                }
            };
            print!("{}", pal.cyan(prompt));
            let _ = io::stdout().flush();

            input.clear();
            match io::stdin().read_line(&mut input) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }

            match input.trim().to_ascii_lowercase().as_str() {
                "" | "q" | "exit" => break,
                "r" | "rescan" => {
                    println!();
                    let msg = match lang {
                        Lang::De => {
                            "Scanne System-Telemetrie (CPU, RAM, GPU, SSD, Netzwerk, Energie)..."
                        }
                        Lang::En => {
                            "Scanning system telemetry (CPU, RAM, GPU, Disk, Network, Power)..."
                        }
                    };
                    eprint!("{}", pal.dim(msg));
                    let _ = io::stderr().flush();

                    report = whyslow_core::run_scan(args.quick, lang);

                    eprint!("\r{}\r", " ".repeat(72));
                    let _ = io::stderr().flush();
                    render_dashboard(&report, lang, args.top, &pal);
                }
                "w" | "watch" => {
                    println!();
                    logger::log(
                        LogLevel::Info,
                        "cli",
                        format!(
                            "Started CLI Spike-Catcher from interactive prompt (interval={}ms)",
                            args.interval.max(400)
                        ),
                    );
                    run_watch_mode(args.interval.max(400), lang, &pal);
                    break;
                }
                "c" | "copy" => {
                    let md = reporter::to_anonymized_markdown(&report, lang);
                    match actions::copy_to_clipboard(&md) {
                        Ok(()) => {
                            let ok_msg = match lang {
                                Lang::De => {
                                    "Anonymisierter Markdown-Report in Zwischenablage kopiert!"
                                }
                                Lang::En => "Anonymized Markdown report copied to clipboard!",
                            };
                            println!("{}", pal.green(&format!("✓ {ok_msg}")));
                        }
                        Err(e) => eprintln!("Clipboard error: {e}"),
                    }
                }
                _ => {
                    let hint = match lang {
                        Lang::De => {
                            "Unbekannte Eingabe — tippe r, w, c oder drücke einfach [Enter] zum Beenden."
                        }
                        Lang::En => {
                            "Unknown input — type r, w, c or press [Enter] to exit."
                        }
                    };
                    println!("{}", pal.dim(hint));
                }
            }
        }
    }
}

fn should_pause(no_pause: bool) -> bool {
    !no_pause && win32::launched_in_own_console()
}

fn pause_before_exit(lang: Lang, pal: &Palette) {
    let prompt = match lang {
        Lang::De => "\nDrücke [Enter] zum Beenden...",
        Lang::En => "\nPress [Enter] to exit...",
    };
    print!("{}", pal.dim(prompt));
    let _ = io::stdout().flush();
    let mut buf = String::new();
    let _ = io::stdin().read_line(&mut buf);
}

fn run_cli_self_update(lang: Lang, pal: &Palette, pause: bool) {
    let checking = match lang {
        Lang::De => "Prüfe GitHub Releases für why-slow...",
        Lang::En => "Checking GitHub Releases for why-slow...",
    };
    println!("{}", pal.dim(checking));

    match updater::check_for_update(BinaryKind::Cli) {
        UpdateCheckResult::UpToDate { current_version } => {
            let msg = match lang {
                Lang::De => format!("Du nutzt bereits die neueste Version (v{current_version})."),
                Lang::En => format!("You are already running the latest version (v{current_version})."),
            };
            println!("{}", pal.green(&format!("✓ {msg}")));
        }
        UpdateCheckResult::NoReleasesYet => {
            let msg = match lang {
                Lang::De => format!(
                    "Noch kein GitHub Release veröffentlicht (aktuell v{}). Seite: {}",
                    updater::CURRENT_VERSION,
                    updater::RELEASES_PAGE_URL
                ),
                Lang::En => format!(
                    "No GitHub releases published yet (current v{}). Page: {}",
                    updater::CURRENT_VERSION,
                    updater::RELEASES_PAGE_URL
                ),
            };
            println!("{}", pal.yellow(&msg));
        }
        UpdateCheckResult::Failed(e) => {
            let msg = match lang {
                Lang::De => format!("Update-Check fehlgeschlagen: {e}"),
                Lang::En => format!("Update check failed: {e}"),
            };
            eprintln!("{}", pal.red(&msg));
            if pause {
                pause_before_exit(lang, pal);
            }
            std::process::exit(1);
        }
        UpdateCheckResult::UpdateAvailable(info) => {
            let found = match lang {
                Lang::De => format!(
                    "Neue Version verfügbar: {} (aktuell v{})\n  Download: {}",
                    info.tag_name, info.current_version, info.release_url
                ),
                Lang::En => format!(
                    "New version available: {} (current v{})\n  Download: {}",
                    info.tag_name, info.current_version, info.release_url
                ),
            };
            println!("{}", pal.cyan(&found));
            if updater::open_release_page(&info).is_ok() {
                let opened = match lang {
                    Lang::De => "Release-Seite wurde im Browser geöffnet.",
                    Lang::En => "Opened release page in your browser.",
                };
                println!("{}", pal.green(&format!("✓ {opened}")));
            }
        }
    }

    if pause {
        pause_before_exit(lang, pal);
    }
}

fn run_watch_mode(interval_ms: u64, lang: Lang, pal: &Palette) {
    let title = match lang {
        Lang::De => format!(
            "why-slow Spike-Catcher aktiv (Intervall {interval_ms} ms) — Drücke Strg+C zum Beenden"
        ),
        Lang::En => format!(
            "why-slow Spike-Catcher active ({interval_ms} ms interval) — Press Ctrl+C to stop"
        ),
    };
    println!("{}", pal.cyan(&title));
    println!(
        "{}",
        pal.dim(match lang {
            Lang::De => "Friert CPU-, Disk-, RAM- & Ping-Spitzen automatisch samt Verursacher ein...",
            Lang::En => "Automatically freezes CPU, Disk, RAM & Ping lag spikes with top culprit...",
        })
    );

    let mut watcher = SpikeWatcher::new(lang);
    thread::sleep(Duration::from_millis(450));

    loop {
        let (sample, spikes) = watcher.tick();

        for spike in spikes {
            let tag = format!("[SPIKE {}]", spike.timestamp);
            let cat = spike_category_label(spike.category, lang);
            if pal.enabled {
                print!("\r\x1b[2K");
            } else {
                println!();
            }
            println!(
                "{} {} — {} ({}) -> {} ({})",
                pal.red(&tag),
                pal.bold(cat),
                spike.trigger_reason,
                pal.yellow(&spike.peak_value),
                pal.bold(&spike.top_culprit_name),
                spike.top_culprit_detail
            );
        }

        let ping_txt = sample
            .ping_ms
            .map(|m| format!("{m:.0}ms"))
            .unwrap_or_else(|| "TIMEOUT".to_string());
        let top_txt = sample.top_cpu_app.as_deref().unwrap_or("-");
        let status = format!(
            "[{}] CPU {:>4.0}% | RAM {:>4.0}% | Disk {:>5.1} MB/s | Ping {:>7} | Top: {}",
            sample.timestamp_local,
            sample.cpu_pct,
            sample.ram_pct,
            sample.disk_mb_s,
            ping_txt,
            top_txt
        );

        if pal.enabled {
            print!("\r\x1b[2K{}", pal.dim(&status));
        } else {
            println!("{status}");
        }
        let _ = io::stdout().flush();

        thread::sleep(Duration::from_millis(interval_ms));
    }
}

fn render_dashboard(report: &DiagnosticReport, lang: Lang, top_n: usize, pal: &Palette) {
    let status_txt = status_label(report.status, lang);
    let score_str = format!("{}/100 • {}", report.health_score, status_txt);
    let colored_score = match report.status {
        HealthStatus::Smooth => pal.green(&score_str),
        HealthStatus::MinorLag => pal.yellow(&score_str),
        HealthStatus::Bottleneck | HealthStatus::Critical => pal.red(&score_str),
    };

    let bar = make_bar(report.health_score as f32, 20, pal);
    println!(
        "{}  {}  {}  {}",
        pal.bold("why-slow"),
        colored_score,
        bar,
        pal.dim(&format!("({} ms)", report.scan_duration_ms))
    );
    println!("{}", pal.dim(&"─".repeat(78)));

    // Section 1: Findings
    let findings_hdr = match lang {
        Lang::De => "DIAGNOSE & URSACHEN",
        Lang::En => "DIAGNOSIS & FINDINGS",
    };
    println!("{}", pal.bold(findings_hdr));
    for f in &report.findings {
        let raw_tag = format!("[{}]", severity_tag(f.severity, lang));
        let badge = match f.severity {
            Severity::Critical => pal.red(&raw_tag),
            Severity::Warning => pal.yellow(&raw_tag),
            Severity::Info => pal.blue(&raw_tag),
            Severity::Ok => pal.green(&raw_tag),
        };
        println!("  {} {} {}", badge, pal.bold(&f.title), pal.dim(&format!("({})", f.evidence)));
        println!("         {}", f.detail);
        let tip_prefix = match lang {
            Lang::De => "Tipp:",
            Lang::En => "Fix :",
        };
        println!("         {} {}", pal.cyan(tip_prefix), f.suggestion);
    }

    println!("\n{}", pal.dim(&"─".repeat(78)));

    // Section 2: System Snapshot
    let snap_hdr = match lang {
        Lang::De => "SYSTEM-ÜBERSICHT",
        Lang::En => "SYSTEM SNAPSHOT",
    };
    println!("{}", pal.bold(snap_hdr));
    println!(
        "  {:<8} {:>5.0}% total | Max Core #{}: {:>3.0}% | {} MHz | {}",
        pal.bold("CPU"),
        report.cpu.total_pct,
        report.cpu.max_core_index + 1,
        report.cpu.max_core_pct,
        report.cpu.freq_mhz,
        pal.dim(&report.cpu.brand)
    );
    println!(
        "  {:<8} {} / {} ({:.0}%) | Swap {:.0}%{}",
        pal.bold("RAM"),
        format_bytes_gb(report.memory.used_bytes),
        format_bytes_gb(report.memory.total_bytes),
        report.memory.used_pct,
        report.memory.swap_used_pct,
        report
            .memory
            .pages_per_sec
            .map(|p| format!(" | {p:.0} Pages/s"))
            .unwrap_or_default()
    );
    for g in &report.gpus {
        let load = g
            .utilization_pct
            .map(|v| format!("{v:.0}%"))
            .unwrap_or_else(|| "-".to_string());
        let vram = match (g.vram_used_mb, g.vram_total_mb) {
            (Some(u), Some(t)) => format!("{u}/{t} MB"),
            (Some(u), None) => format!("{u} MB"),
            _ => "-".to_string(),
        };
        let temp = g.temp_c.map(|t| format!("{t}°C")).unwrap_or_else(|| "-".to_string());
        println!(
            "  {:<8} {} | Load {} | VRAM {} | Temp {}",
            pal.bold("GPU"),
            g.name,
            load,
            vram,
            temp
        );
    }

    let sys_drive_str = report
        .disk
        .drives
        .iter()
        .find(|d| d.is_system_drive)
        .map(|d| {
            format!(
                " | {} {:.1} GB frei ({:.0}%)",
                d.mount,
                d.available_bytes as f64 / 1_073_741_824.0,
                d.used_pct
            )
        })
        .unwrap_or_default();
    println!(
        "  {:<8} Active {:.0}% | Queue {:.1} | R {:.1} / W {:.1} MB/s{}",
        pal.bold("Disk"),
        report.disk.active_pct.unwrap_or(0.0),
        report.disk.queue_length.unwrap_or(0.0),
        report.disk.read_mb_s,
        report.disk.write_mb_s,
        sys_drive_str
    );

    let gw_str = report
        .network
        .gateway_ping
        .as_ref()
        .map(|p| {
            format!(
                "Router {} (loss {:.0}%)",
                p.avg_ms.map(|m| format!("{m:.0}ms")).unwrap_or_else(|| "Timeout".to_string()),
                p.loss_pct
            )
        })
        .unwrap_or_else(|| "Router -".to_string());
    let inet_str = report
        .network
        .internet_pings
        .first()
        .map(|p| {
            format!(
                "{} {} (jitter {:.0}ms, loss {:.0}%)",
                p.target,
                p.avg_ms.map(|m| format!("{m:.0}ms")).unwrap_or_else(|| "Timeout".to_string()),
                p.jitter_ms.unwrap_or(0.0),
                p.loss_pct
            )
        })
        .unwrap_or_else(|| "Internet -".to_string());
    println!(
        "  {:<8} Down {:.1} / Up {:.1} Mbps | {} | {}",
        pal.bold("Net"),
        report.network.download_mbps,
        report.network.upload_mbps,
        gw_str,
        inet_str
    );

    let batt_str = if report.system.on_battery {
        match lang {
            Lang::De => format!("Akku ({}%)", report.system.battery_pct.unwrap_or(0)),
            Lang::En => format!("On Battery ({}%)", report.system.battery_pct.unwrap_or(0)),
        }
    } else {
        match lang {
            Lang::De => "Netzteil".to_string(),
            Lang::En => "AC Power".to_string(),
        }
    };
    println!(
        "  {:<8} {} | {} | Uptime {}",
        pal.bold("Power"),
        power_plan_label(&report.system.power_plan, lang),
        batt_str,
        format_duration_human(report.system.uptime_secs, lang)
    );

    // Section 3: Top Grouped Apps
    println!("\n{}", pal.dim(&"─".repeat(78)));
    let apps_hdr = match lang {
        Lang::De => "TOP RESSOURCEN-VERBRAUCHER (gruppiert)",
        Lang::En => "TOP RESOURCE CONSUMERS (grouped)",
    };
    println!("{}", pal.bold(apps_hdr));
    println!(
        "  {}",
        pal.dim(&format!(
            "{:<26} {:>6} {:>9} {:>10} {:>8}  {}",
            "App", "CPU", "RAM", "Disk", "VRAM", "Info"
        ))
    );
    for app in report.top_apps.iter().take(top_n) {
        let name_cnt = if app.process_count > 1 {
            format!("{} ({})", app.display_name, app.process_count)
        } else {
            app.display_name.clone()
        };
        let short_name = if name_cnt.chars().count() > 25 {
            format!("{}…", name_cnt.chars().take(24).collect::<String>())
        } else {
            name_cnt
        };
        let vram_str = if app.vram_mb > 0 {
            format!("{} MB", app.vram_mb)
        } else {
            "-".to_string()
        };
        println!(
            "  {:<26} {:>5.1}% {:>9} {:>7.1}MB/s {:>8}  {}",
            short_name,
            app.cpu_pct,
            format_bytes_gb(app.ram_bytes),
            app.disk_mb_s,
            vram_str,
            pal.dim(&app.human_description)
        );
    }

    println!("\n{}", pal.dim(&"─".repeat(78)));
    let hint = match lang {
        Lang::De => "Tipp: `why-slow --watch` beim Zocken für Spike-Catcher | `--copy` für Discord/Reddit-Report",
        Lang::En => "Tip: `why-slow --watch` while gaming to catch spikes | `--copy` for Reddit/Discord report",
    };
    println!("{}", pal.dim(hint));
}

fn make_bar(pct: f32, width: usize, pal: &Palette) -> String {
    let filled = ((pct.clamp(0.0, 100.0) / 100.0) * width as f32).round() as usize;
    let empty = width.saturating_sub(filled);
    let inner = format!("{}{}", "█".repeat(filled), "░".repeat(empty));
    let colored = if pct >= 85.0 {
        pal.green(&inner)
    } else if pct >= 65.0 {
        pal.yellow(&inner)
    } else {
        pal.red(&inner)
    };
    format!("[{colored}]")
}
