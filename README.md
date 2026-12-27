<p align="center">
  <strong>English</strong> ·
  <a href="README.fa.md">فارسی</a> ·
  <a href="README.ar.md">العربية</a> ·
  <a href="README.zh.md">简体中文</a> ·
  <a href="README.ru.md">Русский</a>
</p>

# Jointelly MT6890 Control

[![Version](https://img.shields.io/badge/version-v1.0.0-1f6feb?style=flat-square)](https://github.com/MohammadKH2000/jointelly-mt6890-control/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-3fb950?style=flat-square)](LICENSE)
[![Stack](https://img.shields.io/badge/Rust%20%2B%20Tauri%20v2-orange?style=flat-square)](https://v2.tauri.app)
[![Platforms](https://img.shields.io/badge/Windows%20%7C%20Linux-6e7681?style=flat-square)](#download--quick-start)

Lightweight native desktop control & RF diagnostics app (~6.8 MB binary, ~8 MB idle tray RAM) for **Jointelly MT6890** 5G/4G CPE modems. Separates local `PC ↔ Modem` issues from `Modem ↔ Internet` bottlenecks via stock OpenWrt `ubus` RPC.

## Features

- **True MT6890 RF Telemetry:** Live `RSRP`, `RSRQ`, true `SINR` (`0.25 dB` via `cellReg.qr_sinr` / `dev_info`, bypassing corrupted `ss_sinr`), `CQI`, `PCI`, `ARFCN`, `TA`, CA combo, and `dl_bw`.
- **Band Mixer & Custom Presets:** Toggle `FULL` or any LTE band (`B1/B3/B7/B8/B20/B28/B38/B40/B41/B42`) + RAT (`4G Only`, `4G/3G`, `5G NSA`, `5G SA`, `Auto`); save/apply custom presets from UI or System Tray.
- **App Auto-Band Watcher:** Optional 5 s process watcher — locks target RAT/bands when an app starts and restores your previous lock after cooldown.
- **Split-Hop Benchmarks & Band Sweep:** **Quick Test** measures idle ping (`GW`, `1.1.1.1`, custom target), uncached UDP DNS, 4-stream DL/UL + simultaneous `GW/WAN` bufferbloat (`A+..F`), and optional Custom Proxy. **Band Sweep** tests single bands + top CA combos with automatic rollback.
- **Aim Mode, Wi-Fi & ADB Tether:** 1.5–2 s live meter with Peak Hold (`PC Wi-Fi`, `USB Phone`, `Modem Cellular`), router per-chain RSSI, asymmetry/spread, 24 h WLAN drops, and 1-click Android USB tether (`rndis`).
- **Polished & Customizable UI:** Contextual hover guides, draggable/hideable dashboard cards, **System / Dark / Light** themes, **Compact / Normal / Large** text sizes, and **5 languages** (`EN / FA / AR / ZH / RU`).

## Download & Quick Start

1. Download from [**Releases**](https://github.com/MohammadKH2000/jointelly-mt6890-control/releases): Windows portable `.exe` / NSIS installer, or Linux `.deb` / `.AppImage` (verify with `SHA256SUMS.txt`).
2. Launch → click **Configure Modem Login** (or ⚙️) → enter modem LAN IP (default `192.168.70.1`), username, and password → **Test Connection** → **Save Settings**.
3. Credentials stay local in `secrets.json` (user-only ACL: `icacls` / `0600`). LAN `ubus` calls always use `.no_proxy()`.

> **Notes:** Unsigned Windows builds show SmartScreen (**More info → Run anyway**). Windows 11 neighbor Wi-Fi scan requires **Location Services** enabled.

## Shortcuts

`F5` / `Ctrl+R` Refresh · `Ctrl+P` Live Ping · `Ctrl+M` Aim Mode · `Ctrl+H` History · `Esc` Close modal

## Compatibility & Safety

- Verified on **Jointelly MT6890** (`JY_21H01_U1_v1.20`). Stock HTTPS `ubus` endpoints only — zero firmware flashing or NVRAM edits.
- Preserves required `set_cellFreq_lock` fields and bypasses corrupted `ss_sinr`. Other firmware? Open a [Firmware Report](.github/ISSUE_TEMPLATE/firmware-report.md).

## Build From Source

Requires Rust (stable), Node.js 22+, `pnpm` (Linux also needs `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev`).

```bash
pnpm install --frozen-lockfile && pnpm tauri build
```

## License

[MIT](LICENSE)
