# why-slow

[![Latest Release](https://img.shields.io/github/v/release/Bl1tzK1ng/why-slow?style=flat-square&color=10b981)](https://github.com/Bl1tzK1ng/why-slow/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/Bl1tzK1ng/why-slow/total?style=flat-square&color=38bdf8)](https://github.com/Bl1tzK1ng/why-slow/releases)
[![License: MIT](https://img.shields.io/github/license/Bl1tzK1ng/why-slow?style=flat-square&color=6366f1)](LICENSE)
![Platform: Windows 10/11](https://img.shields.io/badge/platform-Windows%2010%20%2F%2011-0ea5e9?style=flat-square)
![Built with Rust](https://img.shields.io/badge/Rust-CLI%20%E2%80%A2%20GUI-f59e0b?style=flat-square)

> **Task Manager for normal humans.** Find out in ~1 second *why* your Windows PC or game is lagging — in plain language, with zero bloat and zero admin rights required.

![why-slow Critical Bottleneck Diagnosis](docs/screenshots/diagnosis-critical.jpg)
*Real-time bottleneck detection: catches exhausted RAM + swap thrashing, GPU thermal throttling, single-core CPU bottlenecks, and heavy background consumers with a one-click safe action.*

---

## Download & Trust

Download the latest release from **[GitHub Releases](https://github.com/Bl1tzK1ng/why-slow/releases/latest)**:
- **`why-slow-windows-x64.zip`** *(Recommended)* — Complete portable bundle (`why-slow-gui.exe`, `why-slow.exe`, `README.md`, `LICENSE`).
- **`why-slow-gui.exe`** — Standalone dark-mode Windows desktop app (no installer, no console window).
- **`why-slow.exe`** — Fast terminal CLI with color dashboard, `--watch`, `--json`, `--markdown`, `--copy`, and `--update`.

**Transparency & Security:**
- **100% Open Source & Reproducible:** Release archives, binaries, and `SHA256SUMS.txt` are compiled directly from this repository by [GitHub Actions](.github/workflows/release.yml) — never opaque local builds.
- **Zero Dependencies & Zero Admin:** Links only to built-in Windows OS DLLs (no Electron, no WebView2, no Python, no VC++ Redistributable), with embedded Windows `asInvoker` manifest and version metadata.
- **Update Check (No Self-Modifying Code):** Both apps check GitHub Releases on startup (`--no-update-check` to opt out) and open the official release page in your browser when you choose to update.

> **Windows SmartScreen / Antivirus Notice:** Because `why-slow` is a new, unsigned open-source hobby project without a paid EV code-signing certificate, Windows SmartScreen or Defender ML (`!ml`) heuristics may occasionally warn on brand-new releases until reputation builds. Every binary is compiled reproducibly by GitHub Actions (check `SHA256SUMS.txt`), or you can inspect the code and build locally anytime with `cargo build --release`.

---

## Screenshots

### Healthy Baseline & Diagnostics
![why-slow Smooth Baseline](docs/screenshots/diagnosis-smooth.jpg)

### Live Spike-Catcher (Catch Lag Spikes While Gaming)
![why-slow Live Spike-Catcher](docs/screenshots/spike-catcher-live.jpg)

### Grouped Top Resource Consumers
![why-slow Grouped Top Apps](docs/screenshots/top-apps-impact.jpg)

### Rotating Local Diagnostic Log
![why-slow Rotating Log Tab](docs/screenshots/log-tab.jpg)

<details>
<summary>More screenshots (Bottleneck, Minor Lag & Top Apps sorting views)</summary>

#### Bottleneck Detection (High CPU & Single-Core 100%)
![why-slow Bottleneck](docs/screenshots/diagnosis-bottleneck.jpg)

#### Minor Lag Detection (Swap Paging & Disk Saturation)
![why-slow Minor Lag](docs/screenshots/diagnosis-minor-lag.jpg)

#### Top Apps — Sorted by CPU / RAM / Disk / VRAM
![Top Apps CPU](docs/screenshots/top-apps-cpu.jpg)
![Top Apps RAM](docs/screenshots/top-apps-ram.jpg)
![Top Apps Disk](docs/screenshots/top-apps-disk.jpg)
![Top Apps VRAM](docs/screenshots/top-apps-vram.jpg)

</details>

---

## Why `why-slow` instead of Task Manager?

Task Manager throws 180 cryptic processes (`TiWorker.exe`, `MsMpEng.exe`, 30× `chrome.exe`) and raw percentages at you without telling you **what is actually causing stutter**.

`why-slow` measures real synchronized deltas across Windows subsystems and gives you a **0–100 Health Score** plus plain-language diagnoses:

- **Single-Core Bottleneck Detection:** Spots when one CPU core is pinned at 98–100% even though total CPU reads moderate.
- **Router / Wi-Fi vs. ISP Diagnostics:** Pings your local **Default Gateway** and **Internet (`1.1.1.1`, `8.8.8.8`)** in staggered round-robin bursts with confirmation checks — telling you cleanly whether your **own Wi-Fi/router** or your **ISP route** is lagging (without ICMP burst false positives).
- **Grouped & Translated Processes:** Merges `chrome.exe (28)` or `steam.exe + steamwebhelper.exe` into single human-readable rows with plain-language descriptions.
- **GPU & Thermal Checks:** Reads NVIDIA metrics (`nvidia-smi` load, VRAM, temp, power/thermal throttle flags) with a universal Windows PDH fallback for AMD/Intel GPUs.
- **Windows & Laptop Traps:** Catches active Power Saver plans, unplugged battery throttling, low `C:\` SSD free space, heavy paging/swap activity, active Windows Update/Defender scans, and Fast-Startup long kernel uptime.
- **Live Spike-Catcher (`--watch` / GUI Tab):** Runs silently while you game and automatically freezes the exact timestamp, metric peak, and top culprit whenever a CPU, Disk, RAM, or Ping spike happens.
- **Safe Actions & Privacy-Safe Reports:** Protected system processes (`System`, `lsass.exe`, `dwm.exe`, `svchost.exe`, `csrss.exe`, `MsMpEng.exe`, etc.) can never be terminated. One-click **Copy Report** automatically strips your Windows username, hostname, `C:\Users\...` paths, and local gateway IP before pasting to Discord or Reddit.

---

## Quick Usage

### 1. Desktop GUI (`why-slow-gui.exe`)
Double-click `why-slow-gui.exe` — no installer, no console window, auto-detects English or German (`EN / DE` toggle in the header).

Four tabs:
1. **Diagnosis:** Ranked findings with plain-language fixes + safe contextual actions + 6 live system cards.
2. **Top Apps:** Grouped resource consumers sortable by Impact, CPU, RAM, Disk, or VRAM, with live filtering and confirmation-gated closing for non-system apps.
3. **Spike-Catcher:** Live CPU / Disk / Ping area sparklines + automatic lag spike log.
4. **Log:** Rotating local diagnostic log (`%LOCALAPPDATA%\why-slow\logs\whyslow.log`) with category filters (`Network`, `Scans`, `Spikes`, `Warn/Err`) and anonymized clipboard export.

### 2. Terminal CLI (`why-slow.exe`)
Double-clicking `why-slow.exe` in Windows Explorer keeps the console open after the scan with an interactive menu (`[r]` Re-scan, `[w]` Live Spike-Catcher, `[c]` Copy Report, `[Enter]` Exit), whereas running from PowerShell, CMD, or scripts exits immediately (or pass `--no-pause`).

```powershell
# Full ~1.4s diagnostic dashboard (auto-detects Windows language: EN / DE)
.\why-slow.exe

# Fast ~0.6s scan in English
.\why-slow.exe --quick --lang en

# Live Spike-Catcher while gaming (captures spikes until Ctrl+C)
.\why-slow.exe --watch

# Copy anonymized Markdown report directly to clipboard for Discord / Reddit
.\why-slow.exe --copy

# Print anonymized JSON or Markdown to stdout
.\why-slow.exe --json
.\why-slow.exe --markdown

# Inspect the local rotating diagnostic log (or print its path)
.\why-slow.exe --show-log 30
.\why-slow.exe --log-path

# Check for updates and open the release page if a newer version is available
.\why-slow.exe --update
.\why-slow.exe --no-update-check
```

---

## Building from Source (Windows)

Requires Rust (`stable` toolchain, tested with `x86_64-pc-windows-gnu` and MSVC):

```powershell
.\build-release.ps1
```

This runs all workspace unit tests (`cargo test --workspace`), builds release binaries, and writes `why-slow-windows-x64.zip`, `why-slow.exe`, `why-slow-gui.exe`, and `SHA256SUMS.txt` into `dist\`.

---

## Privacy

- **100% local & offline diagnostics** (only optional ICMP ping echo checks to `1.1.1.1` / `8.8.8.8` and a read-only GitHub Releases version check unless `--no-update-check` is passed).
- **No telemetry, no analytics, no background service installed.**
- `--json`, `--markdown`, `--copy`, and GUI **Copy Report** / **Copy Log** automatically redact `%USERNAME%`, `%COMPUTERNAME%`, `C:\Users\<name>\`, and your LAN gateway IP.

## License

[MIT](LICENSE)
