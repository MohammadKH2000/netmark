use regex::Regex;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AdbPhoneInfo {
    pub connected: bool,
    pub status_msg: Option<String>,
    pub model: String,
    pub sdk: u32,
    pub mac: String,
    pub ip: String,
    pub ssid: String,
    pub rssi_dbm: Option<i32>,
    pub speed: String,
    pub battery_pct: Option<u32>,
    pub temp_c: Option<f64>,
}

fn re_cached(cell: &'static OnceLock<Regex>, pat: &'static str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pat).expect("valid static regex"))
}

pub fn find_adb_path() -> Option<PathBuf> {
    let exe_name = if cfg!(windows) { "adb.exe" } else { "adb" };
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let cand = dir.join(exe_name);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    #[cfg(windows)]
    {
        let fallback = PathBuf::from(r"C:\platform-tools\adb.exe");
        if fallback.is_file() {
            return Some(fallback);
        }
    }
    None
}

async fn run_adb_cmd_timeout(
    adb: &PathBuf,
    args: &[&str],
    timeout_s: u64,
    cancel: Option<&CancellationToken>,
) -> Result<(i32, String), String> {
    let mut cmd = tokio::process::Command::new(adb);
    cmd.args(args).kill_on_drop(true);
    #[cfg(windows)]
    {
        cmd.creation_flags(crate::platform::CREATE_NO_WINDOW);
    }

    let out = if let Some(tok) = cancel {
        tokio::select! {
            _ = tok.cancelled() => return Err("cancelled".into()),
            r = tokio::time::timeout(Duration::from_secs(timeout_s), cmd.output()) => {
                r.map_err(|_| format!("adb timed out after {timeout_s}s"))?.map_err(|e| e.to_string())?
            }
        }
    } else {
        tokio::time::timeout(Duration::from_secs(timeout_s), cmd.output())
            .await
            .map_err(|_| format!("adb timed out after {timeout_s}s"))?
            .map_err(|e| e.to_string())?
    };

    let mut text = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr);
    if !stderr.trim().is_empty() {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(stderr.trim());
    }
    Ok((out.status.code().unwrap_or(1), text.trim().to_string()))
}

pub fn parse_adb_shell_output(rc: i32, out: &str) -> AdbPhoneInfo {
    static RE_MODEL: OnceLock<Regex> = OnceLock::new();
    static RE_SDK: OnceLock<Regex> = OnceLock::new();
    static RE_MAC1: OnceLock<Regex> = OnceLock::new();
    static RE_MAC2: OnceLock<Regex> = OnceLock::new();
    static RE_MAC3: OnceLock<Regex> = OnceLock::new();
    static RE_MAC4: OnceLock<Regex> = OnceLock::new();
    static RE_IP1: OnceLock<Regex> = OnceLock::new();
    static RE_IP2: OnceLock<Regex> = OnceLock::new();
    static RE_IP3: OnceLock<Regex> = OnceLock::new();
    static RE_SSID: OnceLock<Regex> = OnceLock::new();
    static RE_RSSI: OnceLock<Regex> = OnceLock::new();
    static RE_SPD: OnceLock<Regex> = OnceLock::new();
    static RE_LVL: OnceLock<Regex> = OnceLock::new();
    static RE_TMP: OnceLock<Regex> = OnceLock::new();

    let low = out.to_lowercase();
    if rc != 0 || out.trim().is_empty() {
        let status_msg = if low.contains("unauthorized") {
            Some("ADB unauthorized (approve on phone)".to_string())
        } else if low.contains("more than one device") {
            Some("multiple ADB devices connected".to_string())
        } else if low.contains("offline") {
            Some("ADB device offline".to_string())
        } else {
            None
        };
        return AdbPhoneInfo { connected: false, status_msg, ..Default::default() };
    }
    if low.contains("no devices") || low.contains("device not found") {
        return AdbPhoneInfo::default();
    }
    if low.contains("device unauthorized") {
        return AdbPhoneInfo {
            connected: false,
            status_msg: Some("ADB unauthorized (approve on phone)".into()),
            ..Default::default()
        };
    }
    if low.contains("more than one device") {
        return AdbPhoneInfo {
            connected: false,
            status_msg: Some("multiple ADB devices connected".into()),
            ..Default::default()
        };
    }

    let model = re_cached(&RE_MODEL, r"MODEL=([^\r\n]+)")
        .captures(out)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().trim().to_string())
        .unwrap_or_else(|| "Android".to_string());
    let sdk = re_cached(&RE_SDK, r"SDK=(\d+)")
        .captures(out)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<u32>().ok())
        .unwrap_or(0);

    // Android 12+ outputs multiple DISCONNECTED mWifiInfo lines; select the COMPLETED one.
    let wifi_lines: Vec<&str> = out.lines().filter(|l| l.contains("mWifiInfo")).collect();
    let active_wifi_line = wifi_lines
        .iter()
        .copied()
        .find(|l| l.contains("COMPLETED"))
        .or_else(|| wifi_lines.first().copied())
        .unwrap_or("");

    let invalid_macs = ["", "00:00:00:00:00:00", "02:00:00:00:00:00"];
    let mac_candidates = [
        (&RE_MAC1, r"\bMAC:\s*([0-9a-fA-F]{2}(?::[0-9a-fA-F]{2}){5})", active_wifi_line),
        (&RE_MAC2, r"link/ether\s+([0-9a-fA-F]{2}(?::[0-9a-fA-F]{2}){5})", out),
        (&RE_MAC3, r"MAC=([0-9a-fA-F]{2}(?::[0-9a-fA-F]{2}){5})", out),
        (&RE_MAC4, r"wlan0\s+UP\s+\S+\s+\S+\s+([0-9a-fA-F]{2}(?::[0-9a-fA-F]{2}){5})", out),
    ];
    let mut mac = String::new();
    for (cell, pat, src) in mac_candidates {
        if let Some(m) = re_cached(cell, pat)
            .captures(src)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().to_lowercase())
        {
            if !invalid_macs.contains(&m.as_str()) {
                mac = m;
                break;
            }
        }
    }

    let ip_candidates = [
        (&RE_IP1, r"\bIP:\s*/?(\d+\.\d+\.\d+\.\d+)", active_wifi_line),
        (&RE_IP2, r"\binet\s+(\d+\.\d+\.\d+\.\d+)/", out),
        (&RE_IP3, r"wlan0\s+UP\s+(\d+\.\d+\.\d+\.\d+)/", out),
    ];
    let mut ip = String::new();
    for (cell, pat, src) in ip_candidates {
        if let Some(v) = re_cached(cell, pat)
            .captures(src)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().to_string())
        {
            if v != "0.0.0.0" {
                ip = v;
                break;
            }
        }
    }

    let ssid = re_cached(&RE_SSID, r"\bSSID:\s*([^,\r\n]+)")
        .captures(active_wifi_line)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().trim().trim_matches('"').to_string())
        .filter(|s| !s.contains("<unknown"))
        .unwrap_or_default();

    let rssi_dbm = re_cached(&RE_RSSI, r"\bRSSI:\s*(-?\d+)")
        .captures(active_wifi_line)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<i32>().ok())
        .filter(|&r| r > -127);

    let speed = re_cached(&RE_SPD, r"Link speed:\s*(-?\d+\s*(?:Mbps)?)")
        .captures(active_wifi_line)
        .and_then(|c| c.get(1))
        .map(|m| {
            let s = m.as_str().trim().to_string();
            if s.starts_with("-1") {
                String::new()
            } else if s.contains("Mbps") {
                s
            } else {
                format!("{s}Mbps")
            }
        })
        .unwrap_or_default();

    let battery_pct = re_cached(&RE_LVL, r"(?m)^\s*level:\s*(\d+)\b")
        .captures(out)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<u32>().ok());

    let temp_c = re_cached(&RE_TMP, r"(?m)^\s*temperature:\s*(-?\d+)\b")
        .captures(out)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<i32>().ok())
        .map(|t| ((t as f64) / 10.0 * 10.0).round() / 10.0);

    AdbPhoneInfo {
        connected: true,
        status_msg: None,
        model,
        sdk,
        mac,
        ip,
        ssid,
        rssi_dbm,
        speed,
        battery_pct,
        temp_c,
    }
}

pub async fn query_adb_phone_info() -> AdbPhoneInfo {
    let Some(adb) = find_adb_path() else {
        return AdbPhoneInfo::default();
    };
    // Avoid `grep -E` on Android 4.4 KitKat Toolbox; filter in Rust instead.
    let shell_cmd = concat!(
        "echo MODEL=$(getprop ro.product.model);",
        "echo SDK=$(getprop ro.build.version.sdk);",
        "echo MAC=$(cat /sys/class/net/wlan0/address 2>/dev/null);",
        "ip addr show wlan0 2>/dev/null;",
        "netcfg 2>/dev/null | grep wlan0;",
        "dumpsys wifi | grep mWifiInfo;",
        "dumpsys battery; true"
    );
    match run_adb_cmd_timeout(&adb, &["shell", shell_cmd], 6, None).await {
        Ok((rc, out)) => parse_adb_shell_output(rc, &out),
        Err(_) => AdbPhoneInfo::default(),
    }
}

pub async fn enable_usb_tether<F>(emit: F, cancel: &CancellationToken) -> Result<(), String>
where
    F: Fn(String) + Send + Sync,
{
    let adb = find_adb_path().ok_or_else(|| {
        if cfg!(windows) {
            "ADB not found (searched PATH and C:\\platform-tools\\adb.exe)".to_string()
        } else {
            "ADB not found in PATH (install android-tools-adb / platform-tools)".to_string()
        }
    })?;
    let ph = query_adb_phone_info().await;
    if !ph.connected {
        return Err(ph
            .status_msg
            .unwrap_or_else(|| "No ADB phone detected. Plug in USB and allow USB Debugging.".into()));
    }
    let model = ph.model;
    let sdk = ph.sdk;
    let cmd_res = if sdk >= 26 {
        emit(format!(
            "Enabling USB RNDIS tethering on {model} (Android SDK {sdk}) via setFunctions..."
        ));
        run_adb_cmd_timeout(&adb, &["shell", "svc", "usb", "setFunctions", "rndis"], 12, Some(cancel)).await
    } else {
        emit(format!(
            "Enabling USB RNDIS on {model} (legacy SDK {sdk}) via setFunction..."
        ));
        emit("Note: On Android 4.x–7.x, if internet doesn't route, toggle Settings -> Tethering -> USB tethering on the phone.".into());
        run_adb_cmd_timeout(&adb, &["shell", "svc", "usb", "setFunction", "rndis"], 12, Some(cancel)).await
    };

    // Switching USB mode tears down & re-enumerates ADB; treat transient disconnect/timeout as expected.
    match cmd_res {
        Ok((0, _)) => {}
        Ok((rc, out)) => emit(format!("[warn] USB mode switch exited ({rc}, often expected during re-enumeration): {out}")),
        Err(e) if e == "cancelled" => return Ok(()),
        Err(e) => emit(format!("[warn] USB mode switch interrupted (often expected during re-enumeration): {e}")),
    }

    tokio::select! {
        _ = cancel.cancelled() => return Ok(()),
        _ = tokio::time::sleep(Duration::from_secs(5)) => {}
    }

    match run_adb_cmd_timeout(
        &adb,
        &[
            "shell",
            "getprop sys.usb.state; ip -4 addr 2>/dev/null | grep -E 'rndis|usb0|ncm' || netcfg 2>/dev/null | grep rndis; true",
        ],
        8,
        Some(cancel),
    )
    .await
    {
        Ok((0, st)) => emit(format!("[OK] {model} USB Tether state:\n{st}")),
        Ok((_, st)) => emit(format!("[WARN] Could not verify USB tether state yet (phone may still be re-enumerating): {st}")),
        Err(e) if e == "cancelled" => return Ok(()),
        Err(e) => emit(format!("[WARN] Verification timed out (check PC link card): {e}")),
    }
    Ok(())
}
