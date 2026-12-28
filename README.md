# why-slow

> **Task Manager for normal humans.** Find out in ~1 second *why* your Windows PC or game is lagging — in plain language, with zero bloat and zero admin rights required.

Built in **Rust** as two standalone Windows binaries sharing a single native diagnostic engine:
- **`why-slow.exe`** — Fast terminal CLI (`~0.9 MB`) with colored dashboard, live `--watch` Spike-Catcher, `--json`, `--markdown`, and `--copy`.
- **`why-slow-gui.exe`** — Standalone dark-mode desktop GUI (`~3.4 MB`, native OpenGL via `eframe`/`egui` — no WebView2, no Electron, no runtime dependencies).

---

## Why `why-slow` instead of Task Manager?

Task Manager throws 180 cryptic processes (`TiWorker.exe`, `MsMpEng.exe`, 30× `chrome.exe`) and raw percentages at you without telling you **what is actually causing stutter**.

`why-slow` measures real synchronized deltas across Windows subsystems and gives you a **0–100 Health Score** plus plain-language diagnoses:

- **Single-Core Bottleneck Detection:** Spots when one CPU core is pinned at 98% even though total CPU reads 15%.
- **Router / Wi-Fi vs. ISP Diagnostics:** Pings your local **Default Gateway** and **Internet (`1.1.1.1`, `8.8.8.8`)** simultaneously via native Win32 ICMP — instantly telling you whether your **own Wi-Fi/router** or your **ISP route** is lagging.
- **Grouped & Translated Processes:** Merges `chrome.exe (28)` or `steam.exe + steamwebhelper.exe` into single human-readable rows with plain-language explanations.
- **GPU & Thermal Checks:** Reads NVIDIA metrics (`nvidia-smi` load, VRAM, temp, power/thermal throttle flags) with a universal Windows PDH fallback for AMD/Intel GPUs.
- **Windows & Laptop Traps:** Catches active Power Saver plans, unplugged battery throttling, low `C:\` SSD free space, heavy paging/swap activity, active Windows Update/Defender scans, and Fast-Startup long kernel uptime.
- **Live Spike-Catcher (`--watch` / GUI Tab):** Runs silently while you game and automatically freezes the exact timestamp, metric peak, and top culprit whenever a CPU, Disk, RAM, or Ping spike happens.
- **Safe Actions & Privacy-Safe Reports:** Protected system processes (`System`, `lsass.exe`, `dwm.exe`, `svchost.exe`, `csrss.exe`, `MsMpEng.exe`, etc.) can never be terminated. One-click **Copy Report** automatically strips your Windows username, hostname, `C:\Users\...` paths, and local gateway IP before pasting to Discord or Reddit.

---

## Download & Auto-Updates

Download the latest standalone `.exe` files directly from **[GitHub Releases](https://github.com/lcandreas02-rgb/why-slow/releases)** (`why-slow-gui.exe` or `why-slow.exe`).

- Both apps automatically check GitHub Releases for newer versions on startup (single read-only request to `api.github.com` — zero user data sent; disable in CLI with `--no-update-check`).
- **GUI:** Shows an inline **Update Now** banner when a release is available, downloads the new binary, verifies its SHA-256 checksum against `SHA256SUMS.txt`, replaces itself safely, and relaunches.
- **CLI:** Run `why-slow --update` to self-update in place with SHA-256 verification.

---

## Quick Usage

### 1. Desktop GUI (`why-slow-gui.exe`)
Double-click `why-slow-gui.exe` — no installer, no console window, auto-detects English or German (`EN / DE` toggle in the header).

Four tabs:
1. **Diagnosis:** Ranked findings with plain-language fixes + safe contextual actions + 6 live system cards.
2. **Top Apps:** Grouped resource consumers sortable by Impact, CPU, RAM, Disk, or VRAM, with safe confirmation-gated closing for non-system apps.
3. **Spike-Catcher:** Live CPU / Disk / Ping sparklines + automatic lag spike log.
4. **Log:** Rotating local diagnostic log (`%LOCALAPPDATA%\why-slow\logs\whyslow.log`) with category filters (`Network`, `Scans`, `Spikes`, `Warn/Err`) and anonymized clipboard export.

### 2. Terminal CLI (`why-slow.exe`)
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

# Check for updates and self-update (or skip auto-check on startup)
.\why-slow.exe --update
.\why-slow.exe --no-update-check
```

---

## Building from Source (Windows)

Requires Rust (`stable` toolchain, tested with `x86_64-pc-windows-gnu`):

```powershell
.\build-release.ps1
```

This runs all workspace unit tests (`cargo test --workspace`), builds optimized release binaries (`opt-level = "s"`, LTO, stripped), and copies `why-slow.exe` and `why-slow-gui.exe` into `dist\`. Both executables depend solely on standard built-in Windows OS DLLs.

---

## Privacy

- **100% local & offline diagnostics** (only optional ICMP ping echo checks to `1.1.1.1` / `8.8.8.8` and a read-only GitHub Releases version check unless `--no-update-check` is passed).
- **No telemetry, no analytics, no background service installed.**
- `--json`, `--markdown`, `--copy`, and GUI **Copy Report** / **Copy Log** automatically redact `%USERNAME%`, `%COMPUTERNAME%`, `C:\Users\<name>\`, and your LAN gateway IP.

## License

[MIT](LICENSE)
