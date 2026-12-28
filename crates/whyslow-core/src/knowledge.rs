use crate::models::{AppCategory, Lang};

const PROTECTED_PROCESSES: &[&str] = &[
    "system",
    "idle",
    "system idle process",
    "registry",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "winlogon.exe",
    "services.exe",
    "lsass.exe",
    "lsaiso.exe",
    "svchost.exe",
    "dwm.exe",
    "explorer.exe",
    "fontdrvhost.exe",
    "sihost.exe",
    "taskhostw.exe",
    "ctfmon.exe",
    "conhost.exe",
    "runtimebroker.exe",
    "audiodg.exe",
    "spoolsv.exe",
    "memory compression",
    "wudfhost.exe",
    "dashost.exe",
    "msmpeng.exe",
    "mpdefendercoreservice.exe",
    "nissrv.exe",
    "securityhealthservice.exe",
    "tiworker.exe",
    "trustedinstaller.exe",
    "why-slow.exe",
    "why-slow-gui.exe",
];

#[derive(Debug, Clone)]
pub struct ProcessMeta {
    pub group_key: String,
    pub display_name: String,
    pub desc_en: String,
    pub desc_de: String,
    pub category: AppCategory,
    pub is_protected: bool,
    pub is_known_background_hog: bool,
    pub windows_task_label_en: Option<&'static str>,
    pub windows_task_label_de: Option<&'static str>,
}

impl ProcessMeta {
    pub fn description(&self, lang: Lang) -> &str {
        match lang {
            Lang::En => &self.desc_en,
            Lang::De => &self.desc_de,
        }
    }

    pub fn windows_task_label(&self, lang: Lang) -> Option<&'static str> {
        match lang {
            Lang::En => self.windows_task_label_en,
            Lang::De => self.windows_task_label_de,
        }
    }
}

pub fn is_protected_process(process_name: &str) -> bool {
    let lower = process_name.trim().to_ascii_lowercase();
    PROTECTED_PROCESSES.contains(&lower.as_str())
}

struct KnownEntry {
    exe_names: &'static [&'static str],
    group_key: &'static str,
    display_name: &'static str,
    desc_en: &'static str,
    desc_de: &'static str,
    category: AppCategory,
    is_hog: bool,
    win_task_en: Option<&'static str>,
    win_task_de: Option<&'static str>,
}

const KNOWN_ENTRIES: &[KnownEntry] = &[
    KnownEntry {
        exe_names: &["chrome.exe"],
        group_key: "chrome",
        display_name: "Google Chrome",
        desc_en: "Browser tabs, extensions & GPU helper",
        desc_de: "Browser-Tabs, Erweiterungen & GPU-Prozesse",
        category: AppCategory::Browser,
        is_hog: true,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["msedge.exe", "msedgewebview2.exe"],
        group_key: "edge",
        display_name: "Microsoft Edge / WebView2",
        desc_en: "Browser tabs & embedded WebView2 app hosts",
        desc_de: "Browser-Tabs & eingebettete WebView2-Dienste",
        category: AppCategory::Browser,
        is_hog: true,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["firefox.exe"],
        group_key: "firefox",
        display_name: "Mozilla Firefox",
        desc_en: "Browser tabs & web content workers",
        desc_de: "Browser-Tabs & Web-Content-Prozesse",
        category: AppCategory::Browser,
        is_hog: true,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["brave.exe"],
        group_key: "brave",
        display_name: "Brave Browser",
        desc_en: "Browser tabs & background extensions",
        desc_de: "Browser-Tabs & Hintergrund-Erweiterungen",
        category: AppCategory::Browser,
        is_hog: true,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["opera.exe", "opera_gx.exe"],
        group_key: "opera",
        display_name: "Opera / Opera GX",
        desc_en: "Browser tabs & sidebar modules",
        desc_de: "Browser-Tabs & Seitenleisten-Module",
        category: AppCategory::Browser,
        is_hog: true,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["vivaldi.exe"],
        group_key: "vivaldi",
        display_name: "Vivaldi",
        desc_en: "Browser tabs & UI processes",
        desc_de: "Browser-Tabs & UI-Prozesse",
        category: AppCategory::Browser,
        is_hog: true,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["steam.exe", "steamwebhelper.exe", "steamservice.exe"],
        group_key: "steam",
        display_name: "Steam",
        desc_en: "Steam client, store overlay & game updates",
        desc_de: "Steam-Client, Store-Overlay & Spiel-Updates",
        category: AppCategory::GameOrLauncher,
        is_hog: true,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["epicgameslauncher.exe", "epicwebhelper.exe"],
        group_key: "epic",
        display_name: "Epic Games Launcher",
        desc_en: "Epic store & background game downloads",
        desc_de: "Epic Store & Hintergrund-Downloads",
        category: AppCategory::GameOrLauncher,
        is_hog: true,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["battle.net.exe", "agent.exe"],
        group_key: "battlenet",
        display_name: "Battle.net",
        desc_en: "Blizzard launcher & update agent",
        desc_de: "Blizzard Launcher & Update-Agent",
        category: AppCategory::GameOrLauncher,
        is_hog: true,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["riotclientservices.exe", "riotclientux.exe", "riotclientuxrender.exe"],
        group_key: "riot",
        display_name: "Riot Client",
        desc_en: "Riot Games launcher & patcher",
        desc_de: "Riot Games Launcher & Patcher",
        category: AppCategory::GameOrLauncher,
        is_hog: true,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["vgc.exe", "vgtray.exe"],
        group_key: "vanguard",
        display_name: "Riot Vanguard",
        desc_en: "Kernel anti-cheat service for Riot games",
        desc_de: "Anti-Cheat-Dienst für Riot-Spiele",
        category: AppCategory::GameOrLauncher,
        is_hog: false,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["eadesktop.exe", "eadownloadhelper.exe", "eabackgroundservice.exe"],
        group_key: "ea",
        display_name: "EA App",
        desc_en: "EA launcher & background download service",
        desc_de: "EA-Launcher & Hintergrund-Downloaddienst",
        category: AppCategory::GameOrLauncher,
        is_hog: true,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["upc.exe", "ubisoftconnect.exe", "ubisoftgamelauncher.exe"],
        group_key: "ubisoft",
        display_name: "Ubisoft Connect",
        desc_en: "Ubisoft launcher & overlay",
        desc_de: "Ubisoft-Launcher & Overlay",
        category: AppCategory::GameOrLauncher,
        is_hog: true,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["cs2.exe"],
        group_key: "cs2",
        display_name: "Counter-Strike 2",
        desc_en: "Active game process",
        desc_de: "Aktives Spiel",
        category: AppCategory::GameOrLauncher,
        is_hog: false,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["valorant.exe", "valorant-win64-shipping.exe"],
        group_key: "valorant",
        display_name: "VALORANT",
        desc_en: "Active game process",
        desc_de: "Aktives Spiel",
        category: AppCategory::GameOrLauncher,
        is_hog: false,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["discord.exe", "discordptb.exe", "discordcanary.exe"],
        group_key: "discord",
        display_name: "Discord",
        desc_en: "Voice chat, Electron UI & game overlay",
        desc_de: "Voice-Chat, Electron-UI & Spiele-Overlay",
        category: AppCategory::CreatorOrOverlay,
        is_hog: false,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["obs64.exe", "obs32.exe"],
        group_key: "obs",
        display_name: "OBS Studio",
        desc_en: "Live recording / streaming encoder",
        desc_de: "Bildschirmaufnahme / Streaming-Encoder",
        category: AppCategory::CreatorOrOverlay,
        is_hog: false,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["wallpaper64.exe", "wallpaper32.exe", "ui32.exe"],
        group_key: "wallpaper_engine",
        display_name: "Wallpaper Engine",
        desc_en: "Animated desktop wallpaper (uses GPU/VRAM)",
        desc_de: "Animierter Desktop-Hintergrund (nutzt GPU/VRAM)",
        category: AppCategory::CreatorOrOverlay,
        is_hog: true,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["overwolf.exe", "overwolfbrowser.exe"],
        group_key: "overwolf",
        display_name: "Overwolf",
        desc_en: "In-game overlay & companion apps",
        desc_de: "In-Game-Overlay & Zusatz-Apps",
        category: AppCategory::CreatorOrOverlay,
        is_hog: true,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["medal.exe", "medalencoder.exe"],
        group_key: "medal",
        display_name: "Medal.tv",
        desc_en: "Background clip recorder & video encoder",
        desc_de: "Hintergrund-Cliprekorder & Video-Encoder",
        category: AppCategory::CreatorOrOverlay,
        is_hog: true,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["nvidia overlay.exe", "nvidia share.exe", "nvcontainer.exe"],
        group_key: "nvidia_overlay",
        display_name: "NVIDIA Overlay / Container",
        desc_en: "NVIDIA instant replay, HUD & telemetry",
        desc_de: "NVIDIA Sofortwiedergabe, HUD & Telemetrie",
        category: AppCategory::CreatorOrOverlay,
        is_hog: false,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["lghub.exe", "lghub_agent.exe", "lghub_system_tray.exe"],
        group_key: "lghub",
        display_name: "Logitech G HUB",
        desc_en: "Peripheral driver & RGB profile suite",
        desc_de: "Maus/Tastatur-Treiber & RGB-Software",
        category: AppCategory::CreatorOrOverlay,
        is_hog: false,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["icue.exe"],
        group_key: "icue",
        display_name: "Corsair iCUE",
        desc_en: "RGB lighting & peripheral sensor daemon",
        desc_de: "RGB-Beleuchtung & Sensor-Dienst",
        category: AppCategory::CreatorOrOverlay,
        is_hog: true,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["razer synapse 3.exe", "razersynapse.exe", "razer central.exe"],
        group_key: "razer",
        display_name: "Razer Synapse",
        desc_en: "Razer peripheral & lighting suite",
        desc_de: "Razer Peripherie- & RGB-Software",
        category: AppCategory::CreatorOrOverlay,
        is_hog: true,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["msmpeng.exe", "mpdefendercoreservice.exe", "nissrv.exe"],
        group_key: "defender",
        display_name: "Windows Defender",
        desc_en: "Real-time antivirus & background malware scan",
        desc_de: "Echtzeit-Virenschutz & Hintergrund-Scan",
        category: AppCategory::WindowsSystem,
        is_hog: true,
        win_task_en: Some("Windows Defender Scan"),
        win_task_de: Some("Windows Defender-Scan"),
    },
    KnownEntry {
        exe_names: &["tiworker.exe", "trustedinstaller.exe", "mousocoreworker.exe", "usoclient.exe", "usocoreworker.exe"],
        group_key: "win_update",
        display_name: "Windows Update",
        desc_en: "Installing or preparing Windows updates",
        desc_de: "Installiert oder bereitet Windows-Updates vor",
        category: AppCategory::WindowsSystem,
        is_hog: true,
        win_task_en: Some("Windows Update"),
        win_task_de: Some("Windows Update"),
    },
    KnownEntry {
        exe_names: &["dosvc.exe"],
        group_key: "delivery_opt",
        display_name: "Windows Delivery Optimization",
        desc_en: "Downloading/uploading Windows & Store update chunks",
        desc_de: "Lädt/teilt Windows- & Store-Updatepakete",
        category: AppCategory::WindowsSystem,
        is_hog: true,
        win_task_en: Some("Delivery Optimization"),
        win_task_de: Some("Übermittlungsoptimierung"),
    },
    KnownEntry {
        exe_names: &["searchindexer.exe", "searchprotocolhost.exe", "searchfilterhost.exe"],
        group_key: "win_search",
        display_name: "Windows Search Indexing",
        desc_en: "Indexing files in the background for Windows Search",
        desc_de: "Indiziert Dateien im Hintergrund für die Suche",
        category: AppCategory::WindowsSystem,
        is_hog: true,
        win_task_en: Some("Windows Search Indexing"),
        win_task_de: Some("Windows-Suchindizierung"),
    },
    KnownEntry {
        exe_names: &["compattelrunner.exe"],
        group_key: "win_telemetry",
        display_name: "Windows Compatibility Telemetry",
        desc_en: "Microsoft background diagnostics & compatibility check",
        desc_de: "Microsoft Diagnose- & Kompatibilitätsprüfung",
        category: AppCategory::WindowsSystem,
        is_hog: true,
        win_task_en: Some("Compatibility Telemetry"),
        win_task_de: Some("Kompatibilitätstelemetrie"),
    },
    KnownEntry {
        exe_names: &["svchost.exe"],
        group_key: "svchost",
        display_name: "Windows Service Host",
        desc_en: "Core Windows background services (network, audio, updates)",
        desc_de: "Zentrale Windows-Dienste (Netzwerk, Audio, Updates)",
        category: AppCategory::WindowsSystem,
        is_hog: false,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["dwm.exe"],
        group_key: "dwm",
        display_name: "Desktop Window Manager",
        desc_en: "Renders all Windows desktop windows & animations",
        desc_de: "Zeichnet alle Windows-Fenster & Desktop-Effekte",
        category: AppCategory::WindowsSystem,
        is_hog: false,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["explorer.exe"],
        group_key: "explorer",
        display_name: "Windows Explorer",
        desc_en: "Taskbar, desktop shell & file explorer",
        desc_de: "Taskleiste, Desktop-Oberfläche & Datei-Explorer",
        category: AppCategory::WindowsSystem,
        is_hog: false,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["memory compression"],
        group_key: "mem_compression",
        display_name: "Windows Memory Compression",
        desc_en: "Compresses idle RAM pages to avoid disk paging",
        desc_de: "Komprimiert RAM-Daten, um Auslagerung zu sparen",
        category: AppCategory::WindowsSystem,
        is_hog: false,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["onedrive.exe", "onedrive.sync.service.exe"],
        group_key: "onedrive",
        display_name: "Microsoft OneDrive",
        desc_en: "Cloud file syncing & background hashing",
        desc_de: "Cloud-Dateisynchronisation im Hintergrund",
        category: AppCategory::CloudSync,
        is_hog: true,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["dropbox.exe"],
        group_key: "dropbox",
        display_name: "Dropbox",
        desc_en: "Cloud file synchronization",
        desc_de: "Cloud-Dateisynchronisation",
        category: AppCategory::CloudSync,
        is_hog: true,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["googledrivefs.exe", "googledrivesync.exe"],
        group_key: "gdrive",
        display_name: "Google Drive",
        desc_en: "Cloud drive streaming & sync",
        desc_de: "Google Drive Cloud-Synchronisation",
        category: AppCategory::CloudSync,
        is_hog: true,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["vmmem", "vmmemwsl", "wsl.exe", "wslservice.exe"],
        group_key: "wsl_vm",
        display_name: "WSL2 / Virtual Machine (Vmmem)",
        desc_en: "Linux subsystem or Docker VM reserved memory",
        desc_de: "WSL2-Linux oder Docker-VM Speicherverbrauch",
        category: AppCategory::DevOrVm,
        is_hog: true,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["docker.exe", "com.docker.backend.exe", "docker desktop.exe"],
        group_key: "docker",
        display_name: "Docker Desktop",
        desc_en: "Container engine & VM backend",
        desc_de: "Container-Engine & VM-Backend",
        category: AppCategory::DevOrVm,
        is_hog: true,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["code.exe"],
        group_key: "vscode",
        display_name: "Visual Studio Code",
        desc_en: "Code editor, language servers & extensions",
        desc_de: "Code-Editor, Language-Server & Erweiterungen",
        category: AppCategory::DevOrVm,
        is_hog: false,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["cursor.exe"],
        group_key: "cursor",
        display_name: "Cursor IDE",
        desc_en: "AI code editor & language servers",
        desc_de: "KI-Code-Editor & Language-Server",
        category: AppCategory::DevOrVm,
        is_hog: false,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["antigravity.exe"],
        group_key: "antigravity",
        display_name: "Antigravity",
        desc_en: "IDE & AI coding environment",
        desc_de: "IDE & KI-Entwicklungsumgebung",
        category: AppCategory::DevOrVm,
        is_hog: false,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["node.exe"],
        group_key: "nodejs",
        display_name: "Node.js",
        desc_en: "JavaScript runtime / dev server or build tool",
        desc_de: "JavaScript-Laufzeit / Dev-Server oder Build-Tool",
        category: AppCategory::DevOrVm,
        is_hog: false,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["python.exe", "pythonw.exe"],
        group_key: "python",
        display_name: "Python",
        desc_en: "Python script or background worker",
        desc_de: "Python-Skript oder Hintergrunddienst",
        category: AppCategory::DevOrVm,
        is_hog: false,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["spotify.exe"],
        group_key: "spotify",
        display_name: "Spotify",
        desc_en: "Music player & Chromium UI cache",
        desc_de: "Musik-Player & UI-Cache",
        category: AppCategory::Other,
        is_hog: false,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["teams.exe", "ms-teams.exe"],
        group_key: "teams",
        display_name: "Microsoft Teams",
        desc_en: "Video meetings, chat & background sync",
        desc_de: "Videokonferenzen, Chat & Synchronisation",
        category: AppCategory::Other,
        is_hog: true,
        win_task_en: None,
        win_task_de: None,
    },
    KnownEntry {
        exe_names: &["zoom.exe"],
        group_key: "zoom",
        display_name: "Zoom",
        desc_en: "Video conferencing client",
        desc_de: "Videokonferenz-Client",
        category: AppCategory::Other,
        is_hog: false,
        win_task_en: None,
        win_task_de: None,
    },
];

pub fn classify_process(raw_name: &str) -> ProcessMeta {
    let trimmed = raw_name.trim();
    let lower = trimmed.to_ascii_lowercase();
    let protected = is_protected_process(&lower);

    for entry in KNOWN_ENTRIES {
        if entry.exe_names.iter().any(|&exe| exe == lower) {
            return ProcessMeta {
                group_key: entry.group_key.to_string(),
                display_name: entry.display_name.to_string(),
                desc_en: entry.desc_en.to_string(),
                desc_de: entry.desc_de.to_string(),
                category: entry.category,
                is_protected: protected,
                is_known_background_hog: entry.is_hog,
                windows_task_label_en: entry.win_task_en,
                windows_task_label_de: entry.win_task_de,
            };
        }
    }

    let stripped = trimmed
        .strip_suffix(".exe")
        .or_else(|| trimmed.strip_suffix(".EXE"))
        .unwrap_or(trimmed);
    let display = if let Some(first) = stripped.chars().next() {
        format!("{}{}", first.to_uppercase(), &stripped[first.len_utf8()..])
    } else {
        "Unknown".to_string()
    };

    let (desc_en, desc_de) = if protected {
        ("Protected Windows system process", "Geschützter Windows-Systemprozess")
    } else {
        ("Application process", "Anwendungsprozess")
    };

    ProcessMeta {
        group_key: format!("proc:{}", lower),
        display_name: display,
        desc_en: desc_en.to_string(),
        desc_de: desc_de.to_string(),
        category: if protected {
            AppCategory::WindowsSystem
        } else {
            AppCategory::Other
        },
        is_protected: protected,
        is_known_background_hog: false,
        windows_task_label_en: None,
        windows_task_label_de: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protected_list_matches_case_insensitively() {
        for name in [
            "svchost.exe",
            "SVCHOST.EXE",
            "Lsass.exe",
            "dwm.exe",
            "MsMpEng.exe",
            "csrss.exe",
            "explorer.exe",
            "System",
            "TiWorker.exe",
            "why-slow.exe",
        ] {
            assert!(is_protected_process(name), "{name} must be protected");
            assert!(classify_process(name).is_protected, "{name} meta must be protected");
        }
    }

    #[test]
    fn user_apps_are_grouped_and_not_protected() {
        let c1 = classify_process("chrome.exe");
        assert_eq!(c1.group_key, "chrome");
        assert_eq!(c1.display_name, "Google Chrome");
        assert!(!c1.is_protected);

        let s1 = classify_process("steam.exe");
        let s2 = classify_process("steamwebhelper.exe");
        assert_eq!(s1.group_key, s2.group_key);
        assert_eq!(s1.group_key, "steam");
        assert!(!s1.is_protected);

        let e1 = classify_process("msedge.exe");
        let e2 = classify_process("msedgewebview2.exe");
        assert_eq!(e1.group_key, e2.group_key);
    }
}
