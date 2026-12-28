use super::{
    build_wifi_scan_result, merge_wifi_neighbors, parse_iw_link_and_info, parse_iw_scan_dump,
    parse_linux_wlan_journal, parse_nmcli_wifi_list, PcLinkInfo, WifiInterfaceInfo, WifiScanResult,
    WlanEventsSummary,
};
use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

static PC_LINK_CACHE: OnceLock<Mutex<Option<(Instant, PcLinkInfo)>>> = OnceLock::new();

fn find_bin(name: &str, extra_dirs: &[&str]) -> Option<PathBuf> {
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let cand = dir.join(name);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    for dir in extra_dirs {
        let cand = Path::new(dir).join(name);
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

async fn run_cmd_timeout(bin: &Path, args: &[&str], timeout_s: u64) -> Option<String> {
    let mut cmd = tokio::process::Command::new(bin);
    cmd.env("LC_ALL", "C").args(args).kill_on_drop(true);
    let out = tokio::time::timeout(Duration::from_secs(timeout_s), cmd.output())
        .await
        .ok()?
        .ok()?;
    if !out.status.success() && out.stdout.is_empty() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).to_string())
}

pub async fn ping_once_ms(host: &str, timeout_ms: u32) -> Option<u32> {
    static RE_TIME: OnceLock<Regex> = OnceLock::new();
    let ping = find_bin("ping", &["/usr/bin", "/bin"])?;
    let w = ((timeout_ms as f64) / 1000.0).ceil().max(1.0) as u32;
    let mut cmd = tokio::process::Command::new(ping);
    cmd.env("LC_ALL", "C")
        .args(["-c", "1", "-W", &w.to_string(), host])
        .kill_on_drop(true);
    let out = tokio::time::timeout(Duration::from_secs(w as u64 + 2), cmd.output())
        .await
        .ok()?
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let re = RE_TIME.get_or_init(|| Regex::new(r"time[=<]\s*(\d+(?:[.,]\d+)?)\s*ms").unwrap());
    let raw = re.captures(&text)?.get(1)?.as_str().replace(',', ".");
    raw.parse::<f64>().ok().map(|v| v.round() as u32)
}

pub async fn is_process_running(exe_name: &str) -> Option<bool> {
    let target_full = exe_name.to_lowercase();
    let target_stem = exe_name.trim_end_matches(".exe").to_lowercase();
    tokio::task::spawn_blocking(move || {
        let Ok(entries) = fs::read_dir("/proc") else {
            return None;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            if !name.to_string_lossy().chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            let p = entry.path();
            if let Ok(comm) = fs::read_to_string(p.join("comm")) {
                let c = comm.trim().to_lowercase();
                if c == target_stem || c == target_full {
                    return Some(true);
                }
            }
            // `/proc/<pid>/comm` truncates to 15 chars; also check argv[0] basename.
            if let Ok(cmdline) = fs::read(p.join("cmdline")) {
                if let Some(arg0) = cmdline.split(|&b| b == 0).next() {
                    let arg0_s = String::from_utf8_lossy(arg0);
                    let base = Path::new(arg0_s.as_ref())
                        .file_name()
                        .map(|s| s.to_string_lossy().to_lowercase())
                        .unwrap_or_default();
                    if !base.is_empty() && (base == target_stem || base == target_full) {
                        return Some(true);
                    }
                }
            }
        }
        Some(false)
    })
    .await
    .ok()
    .flatten()
}

fn persistent_exe_path() -> Result<PathBuf, String> {
    // Inside an AppImage, `current_exe()` points to ephemeral `/tmp/.mount_*`; use $APPIMAGE.
    if let Ok(appimage) = std::env::var("APPIMAGE") {
        let trimmed = appimage.trim();
        if !trimmed.is_empty() {
            return Ok(PathBuf::from(trimmed));
        }
    }
    std::env::current_exe().map_err(|e| e.to_string())
}

fn desktop_file_path() -> Option<PathBuf> {
    let home = std::env::var("HOME").ok()?;
    Some(Path::new(&home).join(".config/autostart/netmark.desktop"))
}

fn legacy_desktop_file_path() -> Option<PathBuf> {
    let home = std::env::var("HOME").ok()?;
    Some(Path::new(&home).join(".config/autostart/jointelly-mt6890-control.desktop"))
}

pub fn get_startup_enabled() -> bool {
    let Some(path) = desktop_file_path() else {
        return false;
    };
    let Ok(raw) = fs::read_to_string(&path) else {
        return false;
    };
    if let Ok(exe) = persistent_exe_path() {
        return raw.contains(&exe.display().to_string());
    }
    true
}

pub fn set_startup_enabled(enabled: bool) -> Result<(), String> {
    let path = desktop_file_path().ok_or_else(|| "HOME not set".to_string())?;
    if let Some(legacy) = legacy_desktop_file_path() {
        if legacy.exists() {
            let _ = fs::remove_file(&legacy);
        }
    }
    if enabled {
        let exe = persistent_exe_path()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let content = format!(
            "[Desktop Entry]\nType=Application\nName=NetMark\nExec=\"{}\" --minimized\nX-GNOME-Autostart-enabled=true\n",
            exe.display()
        );
        fs::write(&path, content).map_err(|e| e.to_string())
    } else if path.exists() {
        fs::remove_file(&path).map_err(|e| e.to_string())
    } else {
        Ok(())
    }
}

async fn default_route_iface() -> Option<String> {
    static RE_DEV: OnceLock<Regex> = OnceLock::new();
    let ip_bin = find_bin("ip", &["/usr/sbin", "/sbin", "/usr/bin"])?;
    let out = run_cmd_timeout(&ip_bin, &["route", "get", "1.1.1.1"], 3).await?;
    RE_DEV
        .get_or_init(|| Regex::new(r"\bdev\s+(\S+)").unwrap())
        .captures(&out)?
        .get(1)
        .map(|m| m.as_str().to_string())
}

fn find_first_up_iface(wireless_only: bool) -> Option<String> {
    let entries = fs::read_dir("/sys/class/net").ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name == "lo" || name.starts_with("docker") || name.starts_with("veth") || name.starts_with("virbr") {
            continue;
        }
        let p = entry.path();
        if wireless_only && !p.join("wireless").exists() {
            continue;
        }
        let state = fs::read_to_string(p.join("operstate"))
            .map(|s| s.trim().to_lowercase())
            .unwrap_or_default();
        if state == "up" {
            return Some(name);
        }
    }
    None
}

fn read_sysfs_u64(path: &str) -> u64 {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(0)
}

fn read_iface_driver(iface: &str) -> String {
    fs::read_to_string(format!("/sys/class/net/{iface}/device/uevent"))
        .ok()
        .and_then(|s| {
            s.lines()
                .find_map(|l| l.strip_prefix("DRIVER=").map(|v| v.trim().to_string()))
        })
        .unwrap_or_default()
}

async fn read_dns_servers(iface: &str) -> String {
    if let Some(nmcli) = find_bin("nmcli", &["/usr/bin"]) {
        if let Some(out) = run_cmd_timeout(&nmcli, &["-t", "-f", "IP4.DNS", "dev", "show", iface], 3).await {
            let ips: Vec<String> = out
                .lines()
                .filter_map(|l| l.split_once(':').map(|(_, v)| v.trim().to_string()))
                .filter(|v| !v.is_empty())
                .collect();
            if !ips.is_empty() {
                return ips.join(",");
            }
        }
    }
    if let Some(resolvectl) = find_bin("resolvectl", &["/usr/bin"]) {
        if let Some(out) = run_cmd_timeout(&resolvectl, &["dns", iface], 3).await {
            if let Some((_, rest)) = out.split_once(':') {
                let ips: Vec<&str> = rest.split_whitespace().collect();
                if !ips.is_empty() {
                    return ips.join(",");
                }
            }
        }
    }
    fs::read_to_string("/etc/resolv.conf")
        .ok()
        .map(|raw| {
            raw.lines()
                .filter_map(|l| {
                    let t = l.trim();
                    t.strip_prefix("nameserver")
                        .map(|r| r.trim().to_string())
                })
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(",")
        })
        .unwrap_or_default()
}

async fn read_os_proxy() -> (bool, String) {
    if let Some(env_px) = ["https_proxy", "HTTPS_PROXY", "http_proxy", "HTTP_PROXY", "all_proxy", "ALL_PROXY"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.trim().is_empty()))
    {
        return (true, env_px);
    }
    if let Some(gs) = find_bin("gsettings", &["/usr/bin"]) {
        if let Some(mode) = run_cmd_timeout(&gs, &["get", "org.gnome.system.proxy", "mode"], 2).await {
            let m = mode.trim().trim_matches('\'');
            if m == "manual" {
                let host = run_cmd_timeout(&gs, &["get", "org.gnome.system.proxy.http", "host"], 2)
                    .await
                    .map(|s| s.trim().trim_matches('\'').to_string())
                    .unwrap_or_default();
                let port = run_cmd_timeout(&gs, &["get", "org.gnome.system.proxy.http", "port"], 2)
                    .await
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default();
                let summary = if !host.is_empty() && !port.is_empty() && port != "0" {
                    format!("{host}:{port}")
                } else {
                    "manual".to_string()
                };
                return (true, summary);
            }
        }
    }
    (false, String::new())
}

pub async fn get_pc_link_info_cached(max_age_s: u64) -> PcLinkInfo {
    if max_age_s > 0 {
        if let Some(m) = PC_LINK_CACHE.get() {
            if let Ok(guard) = m.lock() {
                if let Some((ts, ref info)) = *guard {
                    if ts.elapsed() < Duration::from_secs(max_age_s) {
                        return info.clone();
                    }
                }
            }
        }
    }
    let fresh = get_pc_link_info().await;
    if fresh.link_type != "unknown" {
        let cell = PC_LINK_CACHE.get_or_init(|| Mutex::new(None));
        if let Ok(mut guard) = cell.lock() {
            *guard = Some((Instant::now(), fresh.clone()));
        }
    }
    fresh
}

pub async fn get_pc_link_info() -> PcLinkInfo {
    let iface = match default_route_iface().await {
        Some(i) if !i.is_empty() => i,
        _ => find_first_up_iface(false).unwrap_or_default(),
    };

    let (proxy_on, proxy) = read_os_proxy().await;
    if iface.is_empty() {
        return PcLinkInfo {
            link_type: "unknown".to_string(),
            proxy_on,
            proxy,
            ..Default::default()
        };
    }

    let is_wifi = Path::new(&format!("/sys/class/net/{iface}/wireless")).exists();
    let driver = read_iface_driver(&iface);
    let drv_low = driver.to_lowercase();
    // Exclude generic `enx*` (used by standard USB-to-Ethernet adapters too) unless backed by a phone-tether driver.
    let is_usb_tether = iface.starts_with("usb")
        || iface.starts_with("rndis")
        || ["rndis_host", "cdc_ncm", "ipheth"].contains(&drv_low.as_str());
    let link_type = if is_wifi { "wifi" } else { "ethernet" };

    let mac = fs::read_to_string(format!("/sys/class/net/{iface}/address"))
        .map(|s| s.trim().to_lowercase())
        .unwrap_or_default();

    let rx_err = read_sysfs_u64(&format!("/sys/class/net/{iface}/statistics/rx_errors"));
    let tx_err = read_sysfs_u64(&format!("/sys/class/net/{iface}/statistics/tx_errors"));
    let rx_disc = read_sysfs_u64(&format!("/sys/class/net/{iface}/statistics/rx_dropped"));
    let tx_disc = read_sysfs_u64(&format!("/sys/class/net/{iface}/statistics/tx_dropped"));

    let ipv6 = fs::read_to_string(format!("/proc/sys/net/ipv6/conf/{iface}/disable_ipv6"))
        .ok()
        .and_then(|s| match s.trim() {
            "0" => Some(true),
            "1" => Some(false),
            _ => None,
        });

    let speed = if is_wifi {
        let wf = get_wifi_interface_info_for(&iface).await;
        wf.rx_rate_mbps
            .or(wf.tx_rate_mbps)
            .map(|v| {
                if (v - v.round()).abs() < 0.05 {
                    format!("{v:.0} Mbps")
                } else {
                    format!("{v:.1} Mbps")
                }
            })
            .unwrap_or_default()
    } else {
        fs::read_to_string(format!("/sys/class/net/{iface}/speed"))
            .ok()
            .and_then(|s| s.trim().parse::<i64>().ok())
            .filter(|&v| v > 0)
            .map(|v| format!("{v} Mbps"))
            .unwrap_or_default()
    };

    let dns = read_dns_servers(&iface).await;

    PcLinkInfo {
        iface,
        desc: driver,
        mac,
        speed,
        dns,
        ipv6,
        proxy_on,
        proxy,
        rx_err,
        tx_err,
        rx_disc,
        tx_disc,
        is_usb_tether,
        link_type: link_type.to_string(),
    }
}

async fn active_wifi_iface() -> Option<String> {
    if let Some(def) = default_route_iface().await {
        if Path::new(&format!("/sys/class/net/{def}/wireless")).exists() {
            return Some(def);
        }
    }
    find_first_up_iface(true)
}

async fn get_wifi_interface_info_for(iface: &str) -> WifiInterfaceInfo {
    let mac = fs::read_to_string(format!("/sys/class/net/{iface}/address"))
        .map(|s| s.trim().to_lowercase())
        .unwrap_or_default();
    let desc = read_iface_driver(iface);

    if let Some(iw) = find_bin("iw", &["/usr/sbin", "/sbin", "/usr/bin"]) {
        let link_args = ["dev", iface, "link"];
        let info_args = ["dev", iface, "info"];
        let (link_opt, info_opt) = tokio::join!(
            run_cmd_timeout(&iw, &link_args, 4),
            run_cmd_timeout(&iw, &info_args, 4),
        );
        if let Some(link_out) = link_opt {
            let parsed = parse_iw_link_and_info(iface, &link_out, info_opt.as_deref().unwrap_or(""), &mac, &desc);
            if parsed.connected {
                return parsed;
            }
        }
    }

    // Fallback to nmcli if `iw` is unavailable.
    if let Some(nmcli) = find_bin("nmcli", &["/usr/bin"]) {
        if let Some(out) = run_cmd_timeout(
            &nmcli,
            &["-t", "-f", "IN-USE,BSSID,SSID,CHAN,FREQ,RATE,SIGNAL", "dev", "wifi", "list", "--rescan", "no"],
            5,
        )
        .await
        {
            for line in out.lines() {
                if !line.starts_with("*:") {
                    continue;
                }
                let parsed = parse_nmcli_wifi_list(line);
                if let Some(n) = parsed.into_iter().next() {
                    let rssi = n.signal_pct.map(|p| (p as i32 / 2) - 100);
                    return WifiInterfaceInfo {
                        connected: true,
                        name: iface.to_string(),
                        description: desc,
                        mac,
                        ssid: n.ssid,
                        bssid: n.bssid,
                        band: n.band,
                        channel: n.channel,
                        radio_type: String::new(),
                        rx_rate_mbps: None,
                        tx_rate_mbps: None,
                        signal_pct: n.signal_pct,
                        rssi_dbm: rssi,
                    };
                }
            }
        }
    }

    WifiInterfaceInfo::default()
}

pub async fn get_wifi_interface_info() -> WifiInterfaceInfo {
    let Some(iface) = active_wifi_iface().await else {
        return WifiInterfaceInfo::default();
    };
    get_wifi_interface_info_for(&iface).await
}

pub async fn scan_wifi_networks(active_bssid: &str, active_channel: Option<u32>) -> WifiScanResult {
    let iface = active_wifi_iface().await;
    let nmcli_fut = async {
        let nmcli = find_bin("nmcli", &["/usr/bin"])?;
        if let Some(out) = run_cmd_timeout(
            &nmcli,
            &["-t", "-f", "IN-USE,BSSID,SSID,CHAN,FREQ,RATE,SIGNAL", "dev", "wifi", "list", "--rescan", "auto"],
            8,
        )
        .await
        {
            let parsed = parse_nmcli_wifi_list(&out);
            if !parsed.is_empty() {
                return Some(parsed);
            }
        }
        run_cmd_timeout(
            &nmcli,
            &["-t", "-f", "IN-USE,BSSID,SSID,CHAN,FREQ,RATE,SIGNAL", "dev", "wifi", "list", "--rescan", "no"],
            4,
        )
        .await
        .map(|out| parse_nmcli_wifi_list(&out))
    };

    let iw_fut = async {
        let iface = iface.as_deref()?;
        let iw = find_bin("iw", &["/usr/sbin", "/sbin", "/usr/bin"])?;
        run_cmd_timeout(&iw, &["dev", iface, "scan", "dump"], 4)
            .await
            .map(|out| parse_iw_scan_dump(&out))
    };

    let (nm_res, iw_res) = tokio::join!(nmcli_fut, iw_fut);
    let merged = merge_wifi_neighbors(nm_res.unwrap_or_default(), iw_res.unwrap_or_default());
    build_wifi_scan_result(merged, active_bssid, active_channel)
}

pub async fn get_recent_wlan_events(hours: u32) -> WlanEventsSummary {
    let Some(jctl) = find_bin("journalctl", &["/usr/bin", "/bin"]) else {
        return WlanEventsSummary::default();
    };
    let since = format!("{hours} hours ago");
    run_cmd_timeout(
        &jctl,
        &["-u", "wpa_supplicant", "--since", &since, "--no-pager", "-o", "short-iso"],
        5,
    )
    .await
    .map(|out| parse_linux_wlan_journal(&out))
    .unwrap_or_default()
}

/// Zero-subprocess default gateway lookup via `/proc/net/route`.
pub async fn get_default_gateway_ip() -> Option<String> {
    tokio::task::spawn_blocking(|| {
        let raw = fs::read_to_string("/proc/net/route").ok()?;
        super::parse_proc_net_route(&raw)
    })
    .await
    .ok()
    .flatten()
}

pub fn open_folder(path: &Path) -> Result<(), String> {
    Command::new("xdg-open")
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}
