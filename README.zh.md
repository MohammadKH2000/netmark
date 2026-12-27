<p align="center">
  <a href="README.md">English</a> ·
  <a href="README.fa.md">فارسی</a> ·
  <a href="README.ar.md">العربية</a> ·
  <strong>简体中文</strong> ·
  <a href="README.ru.md">Русский</a>
</p>

# Jointelly MT6890 Control

[![Version](https://img.shields.io/badge/version-v1.0.0-1f6feb?style=flat-square)](https://github.com/MohammadKH2000/jointelly-mt6890-control/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-3fb950?style=flat-square)](LICENSE)
[![Stack](https://img.shields.io/badge/Rust%20%2B%20Tauri%20v2-orange?style=flat-square)](https://v2.tauri.app)
[![Platforms](https://img.shields.io/badge/Windows%20%7C%20Linux-6e7681?style=flat-square)](#下载与快速开始)

专为 **Jointelly MT6890** 5G/4G CPE 打造的轻量级原生桌面控制与射频诊断工具（约 6.8 MB 体积，托盘待机约 8 MB 内存）。通过原厂 OpenWrt `ubus` RPC 精准分离本地 `本机 ↔ 路由器` 故障与 `路由器 ↔ 运营商` 瓶颈。

## 核心功能

- **真实 MT6890 射频遥测：** 实时读取 `RSRP`、`RSRQ`、**真实 `SINR`**（来自 `cellReg.qr_sinr` / `dev_info`，`0.25 dB` 精度，绕过固件异常的 `ss_sinr`）、`CQI`、`PCI`、`ARFCN`、`TA`、CA 载波聚合与信道带宽。
- **锁频混合器与自定义预设：** 自由切换 `FULL` 或任意 LTE 频段（`B1/B3/B7/B8/B20/B28/B38/B40/B41/B42`）与制式（`仅 4G`、`4G/3G`、`5G NSA`、`5G SA`、`自动`），支持从界面或系统托盘一键切换自定义预设。
- **应用自动切频监控：** 可选 5 秒进程轮询——启动指定软件/游戏时自动锁定目标制式与频段，退出冷却后自动还原。
- **双跳测速与自动频段扫描：** **快速测速**测量空闲延迟（网关、`1.1.1.1`、自定义目标）、无缓存 UDP DNS、4 线程下行/上行 + 同步 `GW/WAN` 缓冲膨胀评级（`A+..F`）及可选代理测速；**频段扫描**自动遍历单频段与主流 CA 组合并保证自动回滚。
- **寻星校准、Wi-Fi 诊断与 ADB 共享：** 1.5–2 秒高频轮询 + 峰值保持（本机 Wi-Fi / USB 手机 / 蜂窝信号）、路由单天线 RSSI、收发不对称度、24h 断线统计，以及一键开启安卓 USB 网络共享（`rndis`）。
- **可定制界面与 5 国语言：** 全界面 GPU-Z 风格悬停提示、卡片拖拽排序与隐藏、**跟随系统 / 深色 / 浅色**主题、**紧凑 / 标准 / 大号**字号，内置 **EN / FA / AR / ZH / RU** 五语切换。

## 下载与快速开始

1. 前往 [**Releases**](https://github.com/MohammadKH2000/jointelly-mt6890-control/releases) 下载：Windows 单文件便携版 `.exe` / NSIS 安装包，或 Linux `.deb` / `.AppImage`（附 `SHA256SUMS.txt` 校验）。
2. 启动后点击 **Configure Modem Login**（或 ⚙️）→ 填写局域网 IP（默认 `192.168.70.1`）、用户名与密码 → **测试连接** → **保存设置**。
3. 凭据仅保存在本地 `secrets.json`（仅当前用户可读）；局域网 `ubus` 请求始终强制直连（`.no_proxy()`）。

> **提示：** 未签名开源二进制在 Windows 上可能触发 SmartScreen（点击 **更多信息 → 仍要运行**）。Windows 11 扫描周边 Wi-Fi 需开启系统**定位服务**。

## 快捷键

`F5` / `Ctrl+R` 刷新 · `Ctrl+P` 实时延迟 · `Ctrl+M` 寻星校准 · `Ctrl+H` 历史记录 · `Esc` 关闭弹窗

## 兼容性与安全性

- 已在 **Jointelly MT6890**（`JY_21H01_U1_v1.20`）验证。仅调用原厂 HTTPS `ubus` 接口，不刷写固件、不改动 NVRAM。
- 如遇其他固件差异，欢迎提交 [固件报告](.github/ISSUE_TEMPLATE/firmware-report.md)。

## 从源码构建

需要 Rust（stable）、Node.js 22+、`pnpm`（Linux 另需 `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev`）。

```bash
pnpm install --frozen-lockfile && pnpm tauri build
```

## 开源协议

[MIT](LICENSE)
