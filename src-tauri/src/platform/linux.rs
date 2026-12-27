use super::{PcLinkInfo, WifiInterfaceInfo, WifiScanResult, WlanEventsSummary};
use regex::Regex;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;

pub async fn ping_once_ms(host: &str, timeout_ms: u32) -> Option<u32> {
    static RE_TIME: OnceLock<Regex> = OnceLock::new();
    let w = ((timeout_ms as f64) / 1000.0).ceil().max(1.0) as u32;
    let mut cmd = tokio::process::Command::new("ping");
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
            if let Ok(comm) = fs::read_to_string(entry.path().join("comm")) {
                let c = comm.trim().to_lowercase();
                if c == target_stem || c == target_full {
                    return Some(true);
                }
            }
        }
        Some(false)
    })
    .await
    .ok()
    .flatten()
}

fn desktop_file_path() -> Option<std::path::PathBuf> {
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
    if let Ok(exe) = std::env::current_exe() {
        return raw.contains(&exe.display().to_string());
    }
    true
}

pub fn set_startup_enabled(enabled: bool) -> Result<(), String> {
    let path = desktop_file_path().ok_or_else(|| "HOME not set".to_string())?;
    if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let content = format!(
            "[Desktop Entry]\nType=Application\nName=Jointelly MT6890 Control\nExec=\"{}\" --minimized\nX-GNOME-Autostart-enabled=true\n",
            exe.display()
        );
        fs::write(&path, content).map_err(|e| e.to_string())
    } else if path.exists() {
        fs::remove_file(&path).map_err(|e| e.to_string())
    } else {
        Ok(())
    }
}

pub async fn get_pc_link_info_cached(_max_age_s: u64) -> PcLinkInfo {
    get_pc_link_info().await
}

pub async fn get_pc_link_info() -> PcLinkInfo {
    static RE_DEV: OnceLock<Regex> = OnceLock::new();
    let mut cmd = tokio::process::Command::new("ip");
    cmd.args(["route", "get", "1.1.1.1"]).kill_on_drop(true);
    let iface = tokio::time::timeout(Duration::from_secs(3), cmd.output())
        .await
        .ok()
        .and_then(|r| r.ok())
        .and_then(|o| {
            let s = String::from_utf8_lossy(&o.stdout);
            RE_DEV
                .get_or_init(|| Regex::new(r"\bdev\s+(\S+)").unwrap())
                .captures(&s)?
                .get(1)
                .map(|m| m.as_str().to_string())
        })
        .unwrap_or_default();

    let proxy = ["https_proxy", "HTTPS_PROXY", "http_proxy", "HTTP_PROXY"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
        .unwrap_or_default();

    let (is_wifi, is_usb_tether, mac, link_type) = if iface.is_empty() {
        (false, false, String::new(), "unknown")
    } else {
        let wifi = Path::new(&format!("/sys/class/net/{iface}/wireless")).exists();
        let usb = iface.starts_with("usb") || iface.starts_with("enx");
        let mac = fs::read_to_string(format!("/sys/class/net/{iface}/address"))
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        (wifi, usb, mac, if wifi { "wifi" } else { "ethernet" })
    };
    let _ = is_wifi;

    PcLinkInfo {
        iface,
        mac,
        is_usb_tether,
        link_type: link_type.to_string(),
        proxy_on: !proxy.is_empty(),
        proxy,
        ..Default::default()
    }
}

pub async fn get_wifi_interface_info() -> WifiInterfaceInfo {
    WifiInterfaceInfo::default()
}

pub async fn scan_wifi_networks(_active_bssid: &str, _active_channel: Option<u32>) -> WifiScanResult {
    WifiScanResult::default()
}

pub async fn get_recent_wlan_events(_hours: u32) -> WlanEventsSummary {
    WlanEventsSummary::default()
}

pub fn open_folder(path: &Path) -> Result<(), String> {
    Command::new("xdg-open")
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}
