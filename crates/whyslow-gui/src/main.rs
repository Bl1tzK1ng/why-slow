#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod theme;
mod widgets;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, RichText, Stroke, Vec2};
use whyslow_core::actions;
use whyslow_core::i18n::{
    format_bytes_gb, format_duration_human, power_plan_label, severity_tag, spike_category_label,
    status_label,
};
use whyslow_core::logger::{self, LogLevel};
use whyslow_core::models::{
    ActionKind, AppCategory, AppGroup, DiagnosticReport, Lang, PowerPlan, SpikeEvent, WatchSample,
};
use whyslow_core::reporter;
use whyslow_core::updater::{self, BinaryKind, UpdateCheckResult, UpdateInfo};
use whyslow_core::watcher::SpikeWatcher;
use whyslow_core::win32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveTab {
    Diagnosis,
    TopApps,
    SpikeCatcher,
    Logs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LogFilter {
    All,
    Network,
    Scans,
    Spikes,
    Warnings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AppSort {
    Impact,
    Cpu,
    Ram,
    Disk,
    Vram,
}

enum ScanMsg {
    Finished(DiagnosticReport),
}

enum WatchMsg {
    Tick(WatchSample, Vec<SpikeEvent>),
}

struct WhySlowApp {
    lang: Lang,
    tab: ActiveTab,
    app_sort: AppSort,
    app_filter: String,
    log_filter: LogFilter,

    report: Option<DiagnosticReport>,
    scanning: bool,
    scan_rx: Option<Receiver<ScanMsg>>,

    watching: bool,
    watch_stop: Option<Arc<AtomicBool>>,
    watch_rx: Option<Receiver<WatchMsg>>,
    watch_history: VecDeque<WatchSample>,
    captured_spikes: Vec<SpikeEvent>,

    pending_kill: Option<AppGroup>,
    toast: Option<(String, Color32, Instant)>,

    update_rx: Option<Receiver<(bool, UpdateCheckResult)>>,
    update_apply_rx: Option<Receiver<Result<String, String>>>,
    available_update: Option<UpdateInfo>,
    update_banner_dismissed: bool,
    checking_update: bool,
    applying_update: bool,
}

impl WhySlowApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply_dark_theme(&cc.egui_ctx);
        let lang = whyslow_core::detect_language();
        let mut app = Self {
            lang,
            tab: ActiveTab::Diagnosis,
            app_sort: AppSort::Impact,
            app_filter: String::new(),
            log_filter: LogFilter::All,
            report: None,
            scanning: false,
            scan_rx: None,
            watching: false,
            watch_stop: None,
            watch_rx: None,
            watch_history: VecDeque::with_capacity(64),
            captured_spikes: Vec::new(),
            pending_kill: None,
            toast: None,
            update_rx: None,
            update_apply_rx: None,
            available_update: None,
            update_banner_dismissed: false,
            checking_update: false,
            applying_update: false,
        };
        logger::log(LogLevel::Info, "gui", format!("GUI started (lang={})", lang.code()));
        app.start_scan(false, cc.egui_ctx.clone());
        app.start_update_check(cc.egui_ctx.clone(), false);
        app
    }

    fn start_update_check(&mut self, ctx: egui::Context, manual: bool) {
        if self.checking_update || self.applying_update {
            return;
        }
        self.checking_update = true;
        let (tx, rx) = mpsc::channel();
        self.update_rx = Some(rx);
        thread::spawn(move || {
            let res = updater::check_for_update(BinaryKind::Gui);
            let _ = tx.send((manual, res));
            ctx.request_repaint();
        });
    }

    fn start_update_apply(&mut self, info: UpdateInfo, ctx: egui::Context) {
        if self.applying_update {
            return;
        }
        self.applying_update = true;
        let lang = self.lang;
        let (tx, rx) = mpsc::channel();
        self.update_apply_rx = Some(rx);
        thread::spawn(move || {
            let res = updater::download_and_apply_update(&info, BinaryKind::Gui, true, lang);
            let _ = tx.send(res);
            ctx.request_repaint();
        });
    }

    fn set_toast(&mut self, msg: String, color: Color32) {
        self.toast = Some((msg, color, Instant::now()));
    }

    fn start_scan(&mut self, quick: bool, ctx: egui::Context) {
        if self.scanning {
            return;
        }
        self.scanning = true;
        let lang = self.lang;
        let (tx, rx) = mpsc::channel();
        self.scan_rx = Some(rx);
        thread::spawn(move || {
            let rep = whyslow_core::run_scan(quick, lang);
            let _ = tx.send(ScanMsg::Finished(rep));
            ctx.request_repaint();
        });
    }

    fn start_watching(&mut self, ctx: egui::Context) {
        if self.watching {
            return;
        }
        logger::log(LogLevel::Info, "gui", "Started Spike-Catcher live monitor");
        let stop = Arc::new(AtomicBool::new(false));
        let stop_clone = stop.clone();
        let lang = self.lang;
        let (tx, rx) = mpsc::channel();
        self.watch_stop = Some(stop);
        self.watch_rx = Some(rx);
        self.watching = true;

        thread::spawn(move || {
            let mut watcher = SpikeWatcher::new(lang);
            thread::sleep(Duration::from_millis(400));
            while !stop_clone.load(Ordering::Relaxed) {
                let (sample, spikes) = watcher.tick();
                if tx.send(WatchMsg::Tick(sample, spikes)).is_err() {
                    break;
                }
                ctx.request_repaint();
                for _ in 0..15 {
                    if stop_clone.load(Ordering::Relaxed) {
                        break;
                    }
                    thread::sleep(Duration::from_millis(100));
                }
            }
        });
    }

    fn stop_watching(&mut self) {
        if self.watching {
            logger::log(LogLevel::Info, "gui", "Stopped Spike-Catcher live monitor");
        }
        if let Some(flag) = self.watch_stop.take() {
            flag.store(true, Ordering::Relaxed);
        }
        self.watch_rx = None;
        self.watching = false;
    }

    fn poll_channels(&mut self) {
        if let Some(ref rx) = self.scan_rx {
            if let Ok(ScanMsg::Finished(rep)) = rx.try_recv() {
                self.report = Some(rep);
                self.scanning = false;
                self.scan_rx = None;
            }
        }
        if let Some(ref rx) = self.watch_rx {
            while let Ok(WatchMsg::Tick(sample, spikes)) = rx.try_recv() {
                if self.watch_history.len() >= 60 {
                    self.watch_history.pop_front();
                }
                self.watch_history.push_back(sample);
                for s in spikes {
                    self.captured_spikes.insert(0, s);
                }
                if self.captured_spikes.len() > 200 {
                    self.captured_spikes.truncate(200);
                }
            }
        }
        if let Some((_, _, t)) = &self.toast {
            if t.elapsed() > Duration::from_secs(4) {
                self.toast = None;
            }
        }
        if let Some(ref rx) = self.update_rx {
            if let Ok((manual, res)) = rx.try_recv() {
                self.checking_update = false;
                self.update_rx = None;
                match res {
                    UpdateCheckResult::UpdateAvailable(info) => {
                        self.available_update = Some(info);
                        self.update_banner_dismissed = false;
                    }
                    UpdateCheckResult::UpToDate { current_version } if manual => {
                        self.set_toast(
                            match self.lang {
                                Lang::De => format!("Aktuell (v{current_version})"),
                                Lang::En => format!("Up to date (v{current_version})"),
                            },
                            theme::ACCENT_EMERALD,
                        );
                    }
                    UpdateCheckResult::NoReleasesYet if manual => {
                        self.set_toast(
                            self.t(
                                "No GitHub releases published yet",
                                "Noch kein GitHub Release veröffentlicht",
                            )
                            .to_string(),
                            theme::ACCENT_SKY,
                        );
                    }
                    UpdateCheckResult::Failed(e) if manual => {
                        self.set_toast(e, theme::ACCENT_ROSE);
                    }
                    _ => {}
                }
            }
        }
    }

    fn poll_update_apply(&mut self, ctx: &egui::Context) {
        if let Some(ref rx) = self.update_apply_rx {
            if let Ok(res) = rx.try_recv() {
                self.applying_update = false;
                self.update_apply_rx = None;
                match res {
                    Ok(_) => {
                        // New binary has already been spawned; close old instance cleanly
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    Err(e) => self.set_toast(e, theme::ACCENT_ROSE),
                }
            }
        }
    }

    fn t(&self, en: &'static str, de: &'static str) -> &'static str {
        match self.lang {
            Lang::En => en,
            Lang::De => de,
        }
    }
}

impl Drop for WhySlowApp {
    fn drop(&mut self) {
        self.stop_watching();
    }
}

impl eframe::App for WhySlowApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_channels();
        self.poll_update_apply(ctx);

        // Top Header & Navigation Bar (responsive for narrow & wide windows)
        egui::TopBottomPanel::top("header")
            .frame(
                egui::Frame::NONE
                    .fill(theme::BG_SURFACE)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                    .inner_margin(egui::Margin::symmetric(14, 10)),
            )
            .show(ctx, |ui| {
                let narrow = ui.available_width() < 690.0_f32;
                let mut trigger_scan = false;
                let mut toggle_lang = false;
                let mut copy_rep = false;

                let render_brand = |ui: &mut egui::Ui, report: &Option<DiagnosticReport>, lang: Lang| {
                    ui.horizontal(|ui| {
                        if let Some(ref rep) = report {
                            let col = theme::status_color(rep.status);
                            widgets::score_ring(ui, rep.health_score, col, 48.0_f32);
                            ui.add_space(4.0_f32);
                            ui.vertical(|ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new("why-slow")
                                            .size(19.0_f32)
                                            .strong()
                                            .color(theme::TEXT_PRIMARY),
                                    );
                                    widgets::pill_badge(ui, status_label(rep.status, lang), col, 30);
                                });
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(match lang {
                                            Lang::De => format!(
                                                "Scan {} ms • Ohne Admin • {} Apps",
                                                rep.scan_duration_ms,
                                                rep.top_apps.len()
                                            ),
                                            Lang::En => format!(
                                                "Scan {} ms • No admin • {} apps",
                                                rep.scan_duration_ms,
                                                rep.top_apps.len()
                                            ),
                                        })
                                        .small()
                                        .color(theme::TEXT_SECONDARY),
                                    )
                                    .wrap(),
                                );
                            });
                        } else {
                            ui.spinner();
                            ui.add_space(6.0_f32);
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new("why-slow")
                                        .size(19.0_f32)
                                        .strong()
                                        .color(theme::TEXT_PRIMARY),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(match lang {
                                            Lang::De => "Scanne CPU, RAM, GPU, SSD, Netzwerk & Energie...",
                                            Lang::En => "Scanning CPU, RAM, GPU, Disk, Network & Power...",
                                        })
                                        .small()
                                        .color(theme::TEXT_SECONDARY),
                                    )
                                    .wrap(),
                                );
                            });
                        }
                    });
                };

                let scan_label = if self.scanning {
                    self.t("Scanning...", "Scanne...")
                } else {
                    self.t("Re-Scan", "Neu scannen")
                };
                let copy_label = self.t("Copy Report", "Report kopieren");
                let has_rep = self.report.is_some();

                if narrow {
                    render_brand(ui, &self.report, self.lang);
                    ui.add_space(6.0_f32);
                    ui.horizontal_wrapped(|ui| {
                        let scan_btn = egui::Button::new(
                            RichText::new(scan_label).strong().color(theme::TEXT_PRIMARY),
                        )
                        .fill(theme::tint_bg(theme::ACCENT_SKY, 42))
                        .stroke(Stroke::new(1.0_f32, theme::ACCENT_SKY));
                        if ui.add_enabled(!self.scanning, scan_btn).clicked() {
                            trigger_scan = true;
                        }
                        if ui.add_enabled(has_rep, egui::Button::new(copy_label)).clicked() {
                            copy_rep = true;
                        }
                        let lang_btn = if self.lang == Lang::De { "DE / EN" } else { "EN / DE" };
                        if ui.button(RichText::new(lang_btn).strong()).clicked() {
                            toggle_lang = true;
                        }
                    });
                } else {
                    ui.horizontal(|ui| {
                        render_brand(ui, &self.report, self.lang);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let lang_btn = if self.lang == Lang::De { "DE" } else { "EN" };
                            if ui
                                .button(RichText::new(lang_btn).strong())
                                .on_hover_text(self.t("Switch language (EN / DE)", "Sprache wechseln (DE / EN)"))
                                .clicked()
                            {
                                toggle_lang = true;
                            }
                            if ui.add_enabled(has_rep, egui::Button::new(copy_label)).clicked() {
                                copy_rep = true;
                            }
                            let scan_btn = egui::Button::new(
                                RichText::new(scan_label).strong().color(theme::TEXT_PRIMARY),
                            )
                            .fill(theme::tint_bg(theme::ACCENT_SKY, 42))
                            .stroke(Stroke::new(1.0_f32, theme::ACCENT_SKY));
                            if ui.add_enabled(!self.scanning, scan_btn).clicked() {
                                trigger_scan = true;
                            }
                        });
                    });
                }

                if toggle_lang {
                    self.lang = match self.lang {
                        Lang::De => Lang::En,
                        Lang::En => Lang::De,
                    };
                    self.start_scan(true, ctx.clone());
                } else if trigger_scan {
                    self.start_scan(false, ctx.clone());
                }

                if copy_rep {
                    if let Some(ref rep) = self.report {
                        let md = reporter::to_anonymized_markdown(rep, self.lang);
                        match actions::copy_to_clipboard(&md) {
                            Ok(()) => self.set_toast(
                                self.t(
                                    "Anonymized report copied to clipboard!",
                                    "Anonymisierter Report in Zwischenablage kopiert!",
                                )
                                .to_string(),
                                theme::ACCENT_EMERALD,
                            ),
                            Err(e) => self.set_toast(e, theme::ACCENT_ROSE),
                        }
                    }
                }

                ui.add_space(6.0_f32);

                // Segmented Tab Strip
                let spike_label = if self.watching {
                    if self.captured_spikes.is_empty() {
                        "Spike-Catcher (LIVE)".to_string()
                    } else {
                        format!("Spike-Catcher (LIVE • {})", self.captured_spikes.len())
                    }
                } else if self.captured_spikes.is_empty() {
                    "Spike-Catcher".to_string()
                } else {
                    format!("Spike-Catcher ({})", self.captured_spikes.len())
                };

                ui.horizontal_wrapped(|ui| {
                    let tabs = [
                        (ActiveTab::Diagnosis, self.t("Diagnosis", "Diagnose").to_string()),
                        (ActiveTab::TopApps, self.t("Top Apps", "Top-Fresser").to_string()),
                        (ActiveTab::SpikeCatcher, spike_label),
                        (ActiveTab::Logs, self.t("Log", "Protokoll").to_string()),
                    ];
                    for (t_id, label) in tabs {
                        let selected = self.tab == t_id;
                        let is_live_tab = t_id == ActiveTab::SpikeCatcher && self.watching;
                        let accent = if is_live_tab {
                            theme::ACCENT_EMERALD
                        } else {
                            theme::ACCENT_SKY
                        };
                        let fill = if selected {
                            theme::tint_bg(accent, 34)
                        } else {
                            theme::BG_ELEVATED
                        };
                        let stroke = if selected {
                            Stroke::new(1.0_f32, accent)
                        } else {
                            Stroke::new(1.0_f32, theme::BORDER_SUBTLE)
                        };
                        let text_col = if selected {
                            theme::TEXT_PRIMARY
                        } else if is_live_tab {
                            theme::ACCENT_EMERALD
                        } else {
                            theme::TEXT_SECONDARY
                        };
                        if ui
                            .add(
                                egui::Button::new(RichText::new(label).strong().color(text_col))
                                    .fill(fill)
                                    .stroke(stroke),
                            )
                            .clicked()
                        {
                            self.tab = t_id;
                        }
                    }
                });
            });

        // Bottom Status & Toast Bar
        egui::TopBottomPanel::bottom("footer")
            .frame(
                egui::Frame::NONE
                    .fill(theme::BG_SURFACE)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                    .inner_margin(egui::Margin::symmetric(14, 6)),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "why-slow v{}  •  {}",
                            updater::CURRENT_VERSION,
                            self.t(
                                "100% local  •  Privacy-safe reports",
                                "100% lokal  •  Anonymisierte Reports",
                            )
                        ))
                        .small()
                        .color(theme::TEXT_MUTED),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let upd_lbl = if self.checking_update {
                            self.t("Checking...", "Prüfe...")
                        } else {
                            self.t("Check Updates", "Updates prüfen")
                        };
                        if ui
                            .add_enabled(
                                !self.checking_update && !self.applying_update,
                                egui::Button::new(RichText::new(upd_lbl).small()),
                            )
                            .clicked()
                        {
                            self.start_update_check(ctx.clone(), true);
                        }
                        if let Some((ref msg, col, _)) = self.toast {
                            widgets::pill_badge(ui, msg, col, 26);
                        }
                    });
                });
            });

        // Main Scrollable Body (strictly bounded to window width)
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(theme::BG_PRIMARY)
                    .inner_margin(egui::Margin::same(14)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let max_w = ui.available_width().max(100.0_f32);
                        ui.set_max_width(max_w);
                        self.render_update_banner(ui, ctx);
                        match self.tab {
                            ActiveTab::Diagnosis => self.render_diagnosis_tab(ui, ctx),
                            ActiveTab::TopApps => self.render_top_apps_tab(ui),
                            ActiveTab::SpikeCatcher => self.render_spike_catcher_tab(ui, ctx),
                            ActiveTab::Logs => self.render_logs_tab(ui),
                        }
                    });
            });

        self.render_kill_modal(ctx);
    }
}

impl WhySlowApp {
    fn render_diagnosis_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let Some(report) = self.report.clone() else {
            ui.vertical_centered(|ui| {
                ui.add_space(60.0_f32);
                ui.spinner();
                ui.add_space(10.0_f32);
                ui.label(
                    RichText::new(self.t(
                        "Running initial diagnostic scan...",
                        "Erster System-Scan läuft...",
                    ))
                    .color(theme::TEXT_SECONDARY),
                );
            });
            return;
        };

        // 1. Findings Section
        ui.label(
            RichText::new(self.t("WHAT'S HAPPENING", "DIAGNOSE & URSACHEN"))
                .small()
                .strong()
                .color(theme::TEXT_MUTED),
        );
        ui.add_space(2.0_f32);

        for f in &report.findings {
            let sev_col = theme::severity_color(f.severity);
            widgets::accent_card(ui, Some(sev_col), |ui| {
                ui.horizontal_wrapped(|ui| {
                    widgets::pill_badge(ui, severity_tag(f.severity, self.lang), sev_col, 30);
                    ui.add(
                        egui::Label::new(RichText::new(&f.title).strong().color(theme::TEXT_PRIMARY))
                            .wrap(),
                    );
                    widgets::pill_badge(ui, &f.evidence, theme::TEXT_SECONDARY, 16);
                });

                ui.add_space(3.0_f32);
                ui.add(
                    egui::Label::new(RichText::new(&f.detail).color(theme::TEXT_PRIMARY)).wrap(),
                );
                ui.add_space(2.0_f32);
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("{} {}", self.t("Fix:", "Tipp:"), f.suggestion))
                            .small()
                            .color(theme::ACCENT_SKY),
                    )
                    .wrap(),
                );

                let has_action = !matches!(f.action, ActionKind::None);
                if has_action {
                    ui.add_space(4.0_f32);
                    ui.horizontal_wrapped(|ui| match &f.action {
                        ActionKind::SetPowerPlanHigh | ActionKind::SetPowerPlanBalanced => {
                            let btn = self.t(
                                "Switch to High Performance",
                                "Auf Höchstleistung wechseln",
                            );
                            if ui.button(btn).clicked() {
                                match actions::set_power_plan(true, self.lang) {
                                    Ok(m) => {
                                        self.set_toast(m, theme::ACCENT_EMERALD);
                                        self.start_scan(true, ctx.clone());
                                    }
                                    Err(e) => self.set_toast(e, theme::ACCENT_ROSE),
                                }
                            }
                        }
                        ActionKind::OpenStorageSettings => {
                            if ui
                                .button(self.t(
                                    "Open Windows Storage",
                                    "Speicher-Einstellungen öffnen",
                                ))
                                .clicked()
                            {
                                if let Err(e) = actions::open_storage_settings() {
                                    self.set_toast(e, theme::ACCENT_ROSE);
                                }
                            }
                        }
                        ActionKind::TerminateApp {
                            group_key,
                            display_name,
                            ..
                        } => {
                            if let Some(app_grp) = report
                                .top_apps
                                .iter()
                                .find(|g| &g.group_key == group_key && !g.is_protected)
                            {
                                let label = match self.lang {
                                    Lang::De => format!("{display_name} beenden"),
                                    Lang::En => format!("Close {display_name}"),
                                };
                                if ui.button(label).clicked() {
                                    self.pending_kill = Some(app_grp.clone());
                                }
                            }
                        }
                        ActionKind::None => {}
                    });
                }
            });
            ui.add_space(4.0_f32);
        }

        ui.add_space(6.0_f32);
        ui.label(
            RichText::new(self.t("SYSTEM METRICS", "SYSTEM-KENNZAHLEN"))
                .small()
                .strong()
                .color(theme::TEXT_MUTED),
        );
        ui.add_space(2.0_f32);

        // 2. Responsive Metric Grid (3 cols wide, 2 cols medium, 1 col narrow)
        let lang = self.lang;
        widgets::responsive_grid(ui, 250.0_f32, 3, 6, |ui, idx| match idx {
            0 => {
                let accent = if report.cpu.total_pct >= 85.0 {
                    theme::ACCENT_ROSE
                } else if report.cpu.total_pct >= 65.0 || report.cpu.max_core_pct >= 95.0 {
                    theme::ACCENT_AMBER
                } else {
                    theme::ACCENT_EMERALD
                };
                let tip = format!(
                    "{}\nCores: {} physical / {} logical\nBase: {} MHz • Current: {} MHz",
                    report.cpu.brand,
                    report.cpu.physical_cores,
                    report.cpu.logical_cores,
                    report.cpu.base_freq_mhz,
                    report.cpu.freq_mhz
                );
                widgets::metric_card(
                    ui,
                    "CPU",
                    match lang {
                        Lang::De => "Prozessor",
                        Lang::En => "Processor",
                    },
                    &format!("{:.0}%", report.cpu.total_pct),
                    &format!(
                        "Max Core #{}: {:.0}% • {} MHz",
                        report.cpu.max_core_index + 1,
                        report.cpu.max_core_pct,
                        report.cpu.freq_mhz
                    ),
                    &tip,
                    accent,
                    Some(report.cpu.total_pct / 100.0_f32),
                );
            }
            1 => {
                let accent = if report.memory.used_pct >= 90.0 {
                    theme::ACCENT_ROSE
                } else if report.memory.used_pct >= 80.0 {
                    theme::ACCENT_AMBER
                } else {
                    theme::ACCENT_EMERALD
                };
                let pages = report
                    .memory
                    .pages_per_sec
                    .map(|p| format!("{p:.0} Pages/s"))
                    .unwrap_or_else(|| "-".to_string());
                let tip = format!(
                    "Available: {}\nSwap: {} / {} ({:.0}%)\nPaging: {pages}",
                    format_bytes_gb(report.memory.available_bytes),
                    format_bytes_gb(report.memory.swap_used_bytes),
                    format_bytes_gb(report.memory.swap_total_bytes),
                    report.memory.swap_used_pct
                );
                widgets::metric_card(
                    ui,
                    "RAM",
                    match lang {
                        Lang::De => "Arbeitsspeicher",
                        Lang::En => "Memory",
                    },
                    &format!(
                        "{} / {}",
                        format_bytes_gb(report.memory.used_bytes),
                        format_bytes_gb(report.memory.total_bytes)
                    ),
                    &match lang {
                        Lang::De => format!(
                            "{:.0}% belegt • Swap {:.0}%",
                            report.memory.used_pct, report.memory.swap_used_pct
                        ),
                        Lang::En => format!(
                            "{:.0}% used • Swap {:.0}%",
                            report.memory.used_pct, report.memory.swap_used_pct
                        ),
                    },
                    &tip,
                    accent,
                    Some(report.memory.used_pct / 100.0_f32),
                );
            }
            2 => {
                if let Some(gpu) = report.gpus.first() {
                    let load = gpu.utilization_pct.unwrap_or(0.0);
                    let accent = if gpu.temp_c.unwrap_or(0) >= 86 {
                        theme::ACCENT_ROSE
                    } else if gpu.temp_c.unwrap_or(0) >= 80 {
                        theme::ACCENT_AMBER
                    } else {
                        theme::ACCENT_SKY
                    };
                    let primary = match (gpu.utilization_pct, gpu.temp_c) {
                        (Some(u), Some(t)) => format!("{u:.0}% • {t}°C"),
                        (Some(u), None) => format!("{u:.0}%"),
                        (None, Some(t)) => format!("{t}°C"),
                        _ => match lang {
                            Lang::De => "Aktiv".to_string(),
                            Lang::En => "Active".to_string(),
                        },
                    };
                    let vram = match (gpu.vram_used_mb, gpu.vram_total_mb) {
                        (Some(u), Some(t)) => format!("VRAM {u}/{t} MB"),
                        (Some(u), None) => format!("VRAM {u} MB"),
                        _ => gpu.name.clone(),
                    };
                    let tip = format!(
                        "{}\nSource: {}\nPower: {}",
                        gpu.name,
                        gpu.source,
                        gpu.power_w
                            .map(|w| format!("{w:.1} W"))
                            .unwrap_or_else(|| "-".to_string())
                    );
                    widgets::metric_card(
                        ui,
                        "GPU",
                        &gpu.source,
                        &primary,
                        &vram,
                        &tip,
                        accent,
                        Some(load / 100.0_f32),
                    );
                } else {
                    widgets::metric_card(
                        ui,
                        "GPU",
                        "Graphics",
                        "N/A",
                        match lang {
                            Lang::De => "Kein GPU-Counter aktiv",
                            Lang::En => "No GPU counter active",
                        },
                        "",
                        theme::TEXT_SECONDARY,
                        None,
                    );
                }
            }
            3 => {
                let act = report.disk.active_pct.unwrap_or(0.0) as f32;
                let accent = if act >= 90.0 {
                    theme::ACCENT_ROSE
                } else if act >= 75.0 {
                    theme::ACCENT_AMBER
                } else {
                    theme::ACCENT_EMERALD
                };
                let free_str = report
                    .disk
                    .drives
                    .iter()
                    .find(|d| d.is_system_drive)
                    .map(|d| match lang {
                        Lang::De => format!(
                            "{} {:.0} GB frei",
                            d.mount,
                            d.available_bytes as f64 / 1_073_741_824.0
                        ),
                        Lang::En => format!(
                            "{} {:.0} GB free",
                            d.mount,
                            d.available_bytes as f64 / 1_073_741_824.0
                        ),
                    })
                    .unwrap_or_default();
                let drives_tip = report
                    .disk
                    .drives
                    .iter()
                    .map(|d| {
                        format!(
                            "{} [{}] {:.1} / {:.1} GB free ({:.0}% used)",
                            d.mount,
                            d.kind,
                            d.available_bytes as f64 / 1_073_741_824.0,
                            d.total_bytes as f64 / 1_073_741_824.0,
                            d.used_pct
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                widgets::metric_card(
                    ui,
                    "SSD",
                    match lang {
                        Lang::De => "Datenträger",
                        Lang::En => "Disk / SSD",
                    },
                    &match lang {
                        Lang::De => format!("{act:.0}% aktiv"),
                        Lang::En => format!("{act:.0}% active"),
                    },
                    &format!(
                        "R {:.1} / W {:.1} MB/s • {free_str}",
                        report.disk.read_mb_s, report.disk.write_mb_s
                    ),
                    &drives_tip,
                    accent,
                    Some(act / 100.0_f32),
                );
            }
            4 => {
                let gw_ms = report
                    .network
                    .gateway_ping
                    .as_ref()
                    .and_then(|p| p.avg_ms)
                    .map(|m| format!("{m:.0}ms"))
                    .unwrap_or_else(|| "-".to_string());
                let inet_ping = report.network.internet_pings.first();
                let inet_ms = inet_ping
                    .and_then(|p| p.avg_ms)
                    .map(|m| format!("{m:.0} ms"))
                    .unwrap_or_else(|| "Timeout".to_string());
                let loss = inet_ping.map(|p| p.loss_pct).unwrap_or(0.0);
                let accent = if loss >= 5.0 {
                    theme::ACCENT_ROSE
                } else {
                    theme::ACCENT_EMERALD
                };
                let tip = report
                    .network
                    .internet_pings
                    .iter()
                    .map(|p| {
                        format!(
                            "{}: {} (jitter {:.0} ms, loss {:.0}%)",
                            p.label,
                            p.avg_ms
                                .map(|m| format!("{m:.0} ms"))
                                .unwrap_or_else(|| "Timeout".to_string()),
                            p.jitter_ms.unwrap_or(0.0),
                            p.loss_pct
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                widgets::metric_card(
                    ui,
                    "NET",
                    match lang {
                        Lang::De => "Netzwerk & Ping",
                        Lang::En => "Network & Ping",
                    },
                    &format!("Net {inet_ms} • GW {gw_ms}"),
                    &match lang {
                        Lang::De => format!(
                            "Down {:.1} / Up {:.1} Mbps • Verlust {:.0}%",
                            report.network.download_mbps, report.network.upload_mbps, loss
                        ),
                        Lang::En => format!(
                            "Down {:.1} / Up {:.1} Mbps • Loss {:.0}%",
                            report.network.download_mbps, report.network.upload_mbps, loss
                        ),
                    },
                    &tip,
                    accent,
                    None,
                );
            }
            _ => {
                let accent = if report.system.on_battery
                    || matches!(report.system.power_plan, PowerPlan::PowerSaver)
                {
                    theme::ACCENT_AMBER
                } else {
                    theme::ACCENT_EMERALD
                };
                let batt = if report.system.on_battery {
                    match lang {
                        Lang::De => format!("Akku {}%", report.system.battery_pct.unwrap_or(0)),
                        Lang::En => format!("Battery {}%", report.system.battery_pct.unwrap_or(0)),
                    }
                } else {
                    match lang {
                        Lang::De => "Netzteil".to_string(),
                        Lang::En => "AC Power".to_string(),
                    }
                };
                let tip = format!(
                    "Startup entries: {}\nActive Windows tasks: {}",
                    report.system.startup_entry_count,
                    if report.system.active_windows_tasks.is_empty() {
                        "None".to_string()
                    } else {
                        report.system.active_windows_tasks.join(", ")
                    }
                );
                widgets::metric_card(
                    ui,
                    "PWR",
                    match lang {
                        Lang::De => "Energie & Laufzeit",
                        Lang::En => "Power & Uptime",
                    },
                    &power_plan_label(&report.system.power_plan, lang),
                    &match lang {
                        Lang::De => format!(
                            "{batt} • Laufzeit {}",
                            format_duration_human(report.system.uptime_secs, lang)
                        ),
                        Lang::En => format!(
                            "{batt} • Uptime {}",
                            format_duration_human(report.system.uptime_secs, lang)
                        ),
                    },
                    &tip,
                    accent,
                    None,
                );
            }
        });
    }

    fn render_top_apps_tab(&mut self, ui: &mut egui::Ui) {
        let Some(mut apps) = self.report.as_ref().map(|r| r.top_apps.clone()) else {
            ui.label(self.t("Waiting for initial scan...", "Warte auf ersten Scan..."));
            return;
        };

        // Responsive search + sort bar
        ui.horizontal_wrapped(|ui| {
            let hint = self.t("Filter apps...", "App filtern...");
            ui.add(
                egui::TextEdit::singleline(&mut self.app_filter)
                    .hint_text(hint)
                    .desired_width(170.0_f32),
            );
            if !self.app_filter.is_empty() && ui.button("×").clicked() {
                self.app_filter.clear();
            }

            ui.add_space(6.0_f32);
            ui.label(
                RichText::new(self.t("Sort:", "Sortieren:"))
                    .small()
                    .color(theme::TEXT_MUTED),
            );
            for (s, label) in [
                (AppSort::Impact, "Impact"),
                (AppSort::Cpu, "CPU"),
                (AppSort::Ram, "RAM"),
                (AppSort::Disk, "Disk"),
                (AppSort::Vram, "VRAM"),
            ] {
                let selected = self.app_sort == s;
                let btn = egui::Button::new(RichText::new(label).small().strong().color(
                    if selected {
                        theme::TEXT_PRIMARY
                    } else {
                        theme::TEXT_SECONDARY
                    },
                ))
                .fill(if selected {
                    theme::tint_bg(theme::ACCENT_SKY, 34)
                } else {
                    theme::BG_ELEVATED
                })
                .stroke(Stroke::new(
                    1.0_f32,
                    if selected {
                        theme::ACCENT_SKY
                    } else {
                        theme::BORDER_SUBTLE
                    },
                ));
                if ui.add(btn).clicked() {
                    self.app_sort = s;
                }
            }
        });
        ui.add_space(6.0_f32);

        let filter_lower = self.app_filter.trim().to_ascii_lowercase();
        if !filter_lower.is_empty() {
            apps.retain(|a| {
                a.display_name.to_ascii_lowercase().contains(&filter_lower)
                    || a.human_description
                        .to_ascii_lowercase()
                        .contains(&filter_lower)
            });
        }

        match self.app_sort {
            AppSort::Impact => {}
            AppSort::Cpu => apps.sort_by(|a, b| {
                b.cpu_pct
                    .partial_cmp(&a.cpu_pct)
                    .unwrap_or(std::cmp::Ordering::Equal)
            }),
            AppSort::Ram => apps.sort_by(|a, b| b.ram_bytes.cmp(&a.ram_bytes)),
            AppSort::Disk => apps.sort_by(|a, b| {
                b.disk_mb_s
                    .partial_cmp(&a.disk_mb_s)
                    .unwrap_or(std::cmp::Ordering::Equal)
            }),
            AppSort::Vram => apps.sort_by(|a, b| b.vram_mb.cmp(&a.vram_mb)),
        }

        if apps.is_empty() {
            widgets::accent_card(ui, None, |ui| {
                ui.label(
                    RichText::new(self.t(
                        "No apps match your filter.",
                        "Keine Apps passen zum Filter.",
                    ))
                    .color(theme::TEXT_SECONDARY),
                );
            });
            return;
        }

        let end_lbl = self.t("End App", "Beenden");
        let prot_lbl = self.t("Protected", "Geschützt");

        for app in apps.into_iter().take(25) {
            let cat_col = match app.category {
                AppCategory::Browser => theme::ACCENT_SKY,
                AppCategory::GameOrLauncher => theme::ACCENT_EMERALD,
                AppCategory::CreatorOrOverlay => theme::ACCENT_INDIGO,
                AppCategory::WindowsSystem => theme::ACCENT_AMBER,
                _ => theme::TEXT_SECONDARY,
            };

            widgets::accent_card(ui, Some(cat_col), |ui| {
                // Header row: wraps cleanly + right-aligned action
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(&app.display_name)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    if app.process_count > 1 {
                        widgets::pill_badge(
                            ui,
                            &format!("{}x", app.process_count),
                            theme::TEXT_SECONDARY,
                            20,
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if app.is_protected {
                            widgets::pill_badge(ui, prot_lbl, theme::TEXT_MUTED, 18);
                        } else if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(end_lbl).small().color(theme::ACCENT_ROSE),
                                )
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    theme::tint_bg(theme::ACCENT_ROSE, 120),
                                )),
                            )
                            .clicked()
                        {
                            self.pending_kill = Some(app.clone());
                        }
                    });
                });

                ui.add(
                    egui::Label::new(
                        RichText::new(&app.human_description)
                            .small()
                            .color(theme::TEXT_SECONDARY),
                    )
                    .wrap(),
                );
                ui.add_space(4.0_f32);

                // Responsive stat chips (wrap onto 2 lines automatically if narrow!)
                ui.horizontal_wrapped(|ui| {
                    let cpu_col = if app.cpu_pct >= 25.0 {
                        theme::ACCENT_ROSE
                    } else if app.cpu_pct >= 10.0 {
                        theme::ACCENT_AMBER
                    } else {
                        theme::TEXT_PRIMARY
                    };
                    widgets::stat_chip(ui, "CPU", &format!("{:.1}%", app.cpu_pct), cpu_col);
                    widgets::stat_chip(ui, "RAM", &format_bytes_gb(app.ram_bytes), theme::TEXT_PRIMARY);
                    widgets::stat_chip(
                        ui,
                        "Disk",
                        &format!("{:.1} MB/s", app.disk_mb_s),
                        if app.disk_mb_s >= 20.0 {
                            theme::ACCENT_AMBER
                        } else {
                            theme::TEXT_PRIMARY
                        },
                    );
                    if app.vram_mb > 0 {
                        widgets::stat_chip(
                            ui,
                            "VRAM",
                            &format!("{} MB", app.vram_mb),
                            theme::ACCENT_SKY,
                        );
                    }
                });
            });
            ui.add_space(3.0_f32);
        }
    }

    fn render_spike_catcher_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal_wrapped(|ui| {
            let toggle_text = if self.watching {
                self.t("Stop Spike-Catcher", "Spike-Catcher stoppen")
            } else {
                self.t("Start Spike-Catcher", "Spike-Catcher starten")
            };
            let btn_col = if self.watching {
                theme::ACCENT_ROSE
            } else {
                theme::ACCENT_EMERALD
            };
            if ui
                .add(
                    egui::Button::new(RichText::new(toggle_text).strong().color(theme::TEXT_PRIMARY))
                        .fill(theme::tint_bg(btn_col, 42))
                        .stroke(Stroke::new(1.0_f32, btn_col)),
                )
                .clicked()
            {
                if self.watching {
                    self.stop_watching();
                } else {
                    self.start_watching(ctx.clone());
                }
            }

            if self.watching {
                widgets::pill_badge(ui, "LIVE", theme::ACCENT_EMERALD, 32);
            } else {
                widgets::pill_badge(
                    ui,
                    self.t("READY", "BEREIT"),
                    theme::TEXT_SECONDARY,
                    18,
                );
            }

            if !self.captured_spikes.is_empty() {
                if ui
                    .button(self.t("Copy Spike Log", "Spike-Log kopieren"))
                    .clicked()
                {
                    let md = reporter::spikes_to_markdown(&self.captured_spikes, self.lang);
                    match actions::copy_to_clipboard(&md) {
                        Ok(()) => self.set_toast(
                            self.t("Spike log copied!", "Spike-Log kopiert!")
                                .to_string(),
                            theme::ACCENT_EMERALD,
                        ),
                        Err(e) => self.set_toast(e, theme::ACCENT_ROSE),
                    }
                }
                if ui.button(self.t("Clear Log", "Leeren")).clicked() {
                    self.captured_spikes.clear();
                }
            }
        });

        ui.add_space(4.0_f32);
        ui.add(
            egui::Label::new(
                RichText::new(self.t(
                    "Leave this running while gaming — short lag spikes are automatically frozen with their exact culprit.",
                    "Lass dies beim Zocken mitlaufen — kurze Lag-Spikes werden automatisch samt Verursacher eingefroren.",
                ))
                .small()
                .color(theme::TEXT_SECONDARY),
            )
            .wrap(),
        );

        if let Some(latest) = self.watch_history.back() {
            ui.add_space(4.0_f32);
            ui.horizontal_wrapped(|ui| {
                if let Some(ref c) = latest.top_cpu_app {
                    widgets::stat_chip(ui, "Top CPU", c, theme::ACCENT_SKY);
                }
                if let Some(ref d) = latest.top_disk_app {
                    widgets::stat_chip(ui, "Top Disk", d, theme::ACCENT_AMBER);
                }
            });
        }

        ui.add_space(8.0_f32);

        let cpu_vals: Vec<f32> = self.watch_history.iter().map(|s| s.cpu_pct).collect();
        let disk_vals: Vec<f32> = self
            .watch_history
            .iter()
            .map(|s| s.disk_mb_s as f32)
            .collect();
        let ping_vals: Vec<f32> = self
            .watch_history
            .iter()
            .map(|s| s.ping_ms.unwrap_or(150.0) as f32)
            .collect();

        let latest = self.watch_history.back();
        let cpu_lbl = latest
            .map(|s| format!("{:.0}%", s.cpu_pct))
            .unwrap_or_else(|| "-".to_string());
        let disk_lbl = latest
            .map(|s| format!("{:.1} MB/s", s.disk_mb_s))
            .unwrap_or_else(|| "-".to_string());
        let ping_lbl = latest
            .map(|s| {
                s.ping_ms
                    .map(|p| format!("{p:.0} ms"))
                    .unwrap_or_else(|| "Timeout".to_string())
            })
            .unwrap_or_else(|| "-".to_string());

        let disk_max = disk_vals
            .iter()
            .copied()
            .fold(50.0_f32, f32::max)
            .max(50.0_f32);
        let ping_max = ping_vals
            .iter()
            .copied()
            .fold(100.0_f32, f32::max)
            .max(100.0_f32);

        widgets::responsive_grid(ui, 250.0_f32, 3, 3, |ui, idx| match idx {
            0 => widgets::sparkline_chart(
                ui,
                "CPU %",
                &cpu_lbl,
                &cpu_vals,
                100.0_f32,
                "%",
                theme::ACCENT_SKY,
            ),
            1 => widgets::sparkline_chart(
                ui,
                "Disk I/O",
                &disk_lbl,
                &disk_vals,
                disk_max,
                " MB/s",
                theme::ACCENT_AMBER,
            ),
            _ => widgets::sparkline_chart(
                ui,
                "Ping (1.1.1.1)",
                &ping_lbl,
                &ping_vals,
                ping_max,
                "ms",
                theme::ACCENT_EMERALD,
            ),
        });

        ui.add_space(10.0_f32);
        ui.label(
            RichText::new(self.t("CAPTURED LAG SPIKES", "AUFGEZEICHNETE LAG-SPIKES"))
                .small()
                .strong()
                .color(theme::TEXT_MUTED),
        );
        ui.add_space(2.0_f32);

        if self.captured_spikes.is_empty() {
            widgets::accent_card(ui, None, |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(self.t(
                            "No spikes captured yet. Press Start Spike-Catcher above to monitor live.",
                            "Noch keine Spikes aufgezeichnet. Oben auf „Spike-Catcher starten“ klicken.",
                        ))
                        .color(theme::TEXT_SECONDARY),
                    )
                    .wrap(),
                );
            });
        } else {
            let lang = self.lang;
            for s in &self.captured_spikes {
                widgets::accent_card(ui, Some(theme::ACCENT_ROSE), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        widgets::pill_badge(ui, &s.timestamp, theme::ACCENT_ROSE, 28);
                        ui.label(
                            RichText::new(spike_category_label(s.category, lang))
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        widgets::pill_badge(ui, &s.peak_value, theme::ACCENT_AMBER, 26);
                        widgets::stat_chip(
                            ui,
                            &s.top_culprit_name,
                            &s.top_culprit_detail,
                            theme::ACCENT_SKY,
                        );
                    });
                    ui.add(
                        egui::Label::new(
                            RichText::new(&s.trigger_reason)
                                .small()
                                .color(theme::TEXT_SECONDARY),
                        )
                        .wrap(),
                    );
                });
                ui.add_space(3.0_f32);
            }
        }
    }

    fn render_logs_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(self.t("Filter:", "Filter:"))
                    .small()
                    .color(theme::TEXT_MUTED),
            );
            for (flt, label) in [
                (LogFilter::All, self.t("All", "Alle")),
                (LogFilter::Network, self.t("Network", "Netzwerk")),
                (LogFilter::Scans, "Scans"),
                (LogFilter::Spikes, "Spikes"),
                (LogFilter::Warnings, "Warn/Err"),
            ] {
                let selected = self.log_filter == flt;
                let btn = egui::Button::new(RichText::new(label).small().strong().color(
                    if selected {
                        theme::TEXT_PRIMARY
                    } else {
                        theme::TEXT_SECONDARY
                    },
                ))
                .fill(if selected {
                    theme::tint_bg(theme::ACCENT_SKY, 34)
                } else {
                    theme::BG_ELEVATED
                })
                .stroke(Stroke::new(
                    1.0_f32,
                    if selected {
                        theme::ACCENT_SKY
                    } else {
                        theme::BORDER_SUBTLE
                    },
                ));
                if ui.add(btn).clicked() {
                    self.log_filter = flt;
                }
            }

            if ui
                .button(self.t("Open Log Folder", "Log-Ordner öffnen"))
                .clicked()
            {
                if let Err(e) = actions::open_log_folder() {
                    self.set_toast(e, theme::ACCENT_ROSE);
                }
            }

            if ui
                .button(self.t("Copy Log", "Log kopieren"))
                .clicked()
            {
                let gw = self
                    .report
                    .as_ref()
                    .and_then(|r| r.network.gateway_ip.as_deref());
                let txt = logger::export_anonymized_log(gw);
                match actions::copy_to_clipboard(&txt) {
                    Ok(()) => self.set_toast(
                        self.t(
                            "Anonymized log copied to clipboard!",
                            "Anonymisiertes Log in Zwischenablage kopiert!",
                        )
                        .to_string(),
                        theme::ACCENT_EMERALD,
                    ),
                    Err(e) => self.set_toast(e, theme::ACCENT_ROSE),
                }
            }

            if ui
                .button(self.t("Clear View", "Ansicht leeren"))
                .clicked()
            {
                logger::clear_memory();
            }
        });

        ui.add_space(4.0_f32);
        ui.add(
            egui::Label::new(
                RichText::new(format!(
                    "{}: {}",
                    self.t("Log file", "Log-Datei"),
                    logger::log_file_path().display()
                ))
                .small()
                .color(theme::TEXT_MUTED),
            )
            .wrap(),
        );
        ui.add_space(6.0_f32);

        let entries: Vec<_> = logger::recent_entries()
            .into_iter()
            .rev()
            .filter(|e| match self.log_filter {
                LogFilter::All => true,
                LogFilter::Network => e.level == LogLevel::Net,
                LogFilter::Scans => e.level == LogLevel::Scan,
                LogFilter::Spikes => e.level == LogLevel::Spike,
                LogFilter::Warnings => matches!(e.level, LogLevel::Warn | LogLevel::Error),
            })
            .collect();

        if entries.is_empty() {
            widgets::accent_card(ui, None, |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(self.t(
                            "No log entries matching the current filter.",
                            "Keine Log-Einträge für diesen Filter.",
                        ))
                        .color(theme::TEXT_SECONDARY),
                    )
                    .wrap(),
                );
            });
            return;
        }

        for entry in entries {
            let lvl_col = match entry.level {
                LogLevel::Net => theme::ACCENT_SKY,
                LogLevel::Scan => theme::ACCENT_INDIGO,
                LogLevel::Spike => theme::ACCENT_AMBER,
                LogLevel::Action => theme::ACCENT_EMERALD,
                LogLevel::Warn | LogLevel::Error => theme::ACCENT_ROSE,
                LogLevel::Info => theme::TEXT_SECONDARY,
            };
            widgets::accent_card(ui, Some(lvl_col), |ui| {
                ui.horizontal_wrapped(|ui| {
                    widgets::pill_badge(ui, entry.level.tag(), lvl_col, 28);
                    ui.label(
                        RichText::new(&entry.timestamp_local)
                            .small()
                            .color(theme::TEXT_MUTED),
                    );
                    widgets::pill_badge(ui, &entry.source, theme::TEXT_SECONDARY, 16);
                });
                ui.add_space(2.0_f32);
                ui.add(
                    egui::Label::new(
                        RichText::new(&entry.message)
                            .small()
                            .color(theme::TEXT_PRIMARY),
                    )
                    .wrap(),
                );
            });
            ui.add_space(3.0_f32);
        }
    }

    fn render_update_banner(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.update_banner_dismissed {
            return;
        }
        let Some(info) = self.available_update.clone() else {
            return;
        };

        widgets::accent_card(ui, Some(theme::ACCENT_EMERALD), |ui| {
            ui.horizontal_wrapped(|ui| {
                widgets::pill_badge(ui, "UPDATE", theme::ACCENT_EMERALD, 34);
                ui.add(
                    egui::Label::new(
                        RichText::new(match self.lang {
                            Lang::De => format!(
                                "Neue Version {} verfügbar (aktuell v{})",
                                info.tag_name, info.current_version
                            ),
                            Lang::En => format!(
                                "New version {} available (current v{})",
                                info.tag_name, info.current_version
                            ),
                        })
                        .strong()
                        .color(theme::TEXT_PRIMARY),
                    )
                    .wrap(),
                );

                let btn_lbl = if self.applying_update {
                    self.t("Updating...", "Aktualisiere...")
                } else {
                    self.t("Update Now", "Jetzt aktualisieren")
                };
                if ui
                    .add_enabled(
                        !self.applying_update,
                        egui::Button::new(
                            RichText::new(btn_lbl).small().strong().color(theme::TEXT_PRIMARY),
                        )
                        .fill(theme::tint_bg(theme::ACCENT_EMERALD, 45))
                        .stroke(Stroke::new(1.0_f32, theme::ACCENT_EMERALD)),
                    )
                    .clicked()
                {
                    self.start_update_apply(info.clone(), ctx.clone());
                }

                if ui
                    .button(RichText::new(self.t("Release Notes", "Release-Notes")).small())
                    .clicked()
                {
                    if let Err(e) = win32::open_url_or_uri(&info.release_url) {
                        self.set_toast(e, theme::ACCENT_ROSE);
                    }
                }

                if ui
                    .add_enabled(!self.applying_update, egui::Button::new(RichText::new("×").small()))
                    .clicked()
                {
                    self.update_banner_dismissed = true;
                }
            });
        });
        ui.add_space(6.0_f32);
    }

    fn render_kill_modal(&mut self, ctx: &egui::Context) {
        let Some(target) = self.pending_kill.clone() else {
            return;
        };

        let title = self.t("Confirm Closing App", "App wirklich schließen?");
        let max_w = (ctx.screen_rect().width() - 48.0_f32).clamp(240.0_f32, 420.0_f32);
        let mut close_modal = false;
        let mut confirm = false;

        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .max_width(max_w)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.add(
                    egui::Label::new(match self.lang {
                        Lang::De => format!(
                            "Möchtest du „{}“ ({} Prozess(e)) wirklich beenden? Ungespeicherte Arbeit in dieser App geht verloren.",
                            target.display_name, target.process_count
                        ),
                        Lang::En => format!(
                            "Close \"{}\" ({} process(es))? Unsaved work inside that app will be lost.",
                            target.display_name, target.process_count
                        ),
                    })
                    .wrap(),
                );
                ui.add_space(10.0_f32);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button(RichText::new(self.t("Cancel", "Abbrechen")))
                        .clicked()
                    {
                        close_modal = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(self.t("Yes, Close App", "Ja, App beenden"))
                                    .strong()
                                    .color(theme::ACCENT_ROSE),
                            )
                            .fill(theme::tint_bg(theme::ACCENT_ROSE, 34))
                            .stroke(Stroke::new(1.0_f32, theme::ACCENT_ROSE)),
                        )
                        .clicked()
                    {
                        confirm = true;
                        close_modal = true;
                    }
                });
            });

        if confirm {
            match actions::terminate_app_group(&target, self.lang) {
                Ok(msg) => {
                    self.set_toast(msg, theme::ACCENT_EMERALD);
                    self.start_scan(true, ctx.clone());
                }
                Err(e) => self.set_toast(e, theme::ACCENT_ROSE),
            }
        }
        if close_modal {
            self.pending_kill = None;
        }
    }
}

fn main() -> eframe::Result<()> {
    updater::cleanup_old_binary();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1060.0_f32, 740.0_f32])
            .with_min_inner_size([480.0_f32, 420.0_f32])
            .with_title("why-slow — PC Lag & Bottleneck Diagnostics")
            .with_icon(Arc::new(theme::build_app_icon())),
        ..Default::default()
    };

    eframe::run_native(
        "why-slow",
        options,
        Box::new(|cc| Ok(Box::new(WhySlowApp::new(cc)))),
    )
}
