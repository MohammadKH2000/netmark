<p align="center">
  <strong>English</strong> ·
  <a href="README.fa.md">فارسی</a> ·
  <a href="README.ar.md">العربية</a> ·
  <a href="README.zh.md">简体中文</a> ·
  <a href="README.ru.md">Русский</a>
</p>

# NetMark

[![Version](https://img.shields.io/badge/version-v1.0.0-1f6feb?style=flat-square)](https://github.com/MohammadKH2000/netmark/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-3fb950?style=flat-square)](LICENSE)
[![Stack](https://img.shields.io/badge/Rust%20%2B%20Tauri%20v2-orange?style=flat-square)](https://v2.tauri.app)
[![Platforms](https://img.shields.io/badge/Windows%20%7C%20Linux-6e7681?style=flat-square)](#download--quick-start)

Lightweight cross-platform **Wi-Fi & network diagnostics** utility with optional **multi-modem control** (full native support for **Jointelly MT6890** 5G/4G modems, plus extensible profiles for generic routers and future models). Works out of the box with any router or ISP.

## Features

- **Plain-English Verdicts:** Automatic detection of your router, clear severity cards, and actionable fix hints for crowded channels, weak signal, packet loss, and lag under load.
- **Visual 2.4 / 5 GHz Channel Map:** See nearby network overlap at a glance, spot your current channel vs. the cleanest recommended channel, and rescan in one click.
- **Quick Speed & Split-Hop Tests:** Measure local vs. internet latency, DNS responsiveness, download/upload speed, and delay under load (`A+` to `F`).
- **On-Demand Silent Lag Monitor:** Toggle background recording (no popup notifications) to capture drops, spikes, and Wi-Fi disconnects with likely cause (`Local Wi-Fi` vs. `ISP / Tower`) inside **History → Incidents**.
- **Sanitized Share Report:** Copy a concise diagnostic summary with IPs, MACs, Wi-Fi names, and credentials automatically removed.
- **Optional Multi-Modem Module:** Save, edit, delete, and switch between multiple modem/router profiles. Full cellular signal, band mixer, presets, app auto-band watcher, router clients, and Wi-Fi controls are included for **Jointelly MT6890**.
- **Polished UI:** **System / Dark / Light** themes, **Compact / Normal / Large** text sizes, collapsible Activity Log, optional **Show technical details** toggle, and **5 languages** (`EN / FA / AR / ZH / RU`).

## Download & Quick Start

1. Download from [**Releases**](https://github.com/MohammadKH2000/netmark/releases): Windows portable `.exe` / installer, or Linux `.deb` / `.AppImage` (verify with `SHA256SUMS.txt`).
2. Launch **NetMark** — **Overview**, **Wi-Fi**, and **History** work immediately with any router.
3. Optional: open **Modem** or **Settings → Saved Modems** to add a modem profile (credentials stay local on your computer with restricted user-only permissions).

> **Notes:** Unsigned Windows builds may show SmartScreen (**More info → Run anyway**). Windows 11 nearby Wi-Fi channel scanning requires **Location Services** enabled.

## Shortcuts

`F5` / `Ctrl+R` Refresh · `Ctrl+P` Live Ping · `Ctrl+M` Signal Finder · `Ctrl+H` History · `Esc` Close modal

## Build From Source

Requires Rust (stable), Node.js 22+, `pnpm` (Linux also needs `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev`).

```bash
pnpm install --frozen-lockfile && pnpm tauri build
```

## License

[MIT](LICENSE)
