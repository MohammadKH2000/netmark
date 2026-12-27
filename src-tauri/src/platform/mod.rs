use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PcLinkInfo {
    pub iface: String,
    pub desc: String,
    pub mac: String,
    pub speed: String,
    pub dns: String,
    pub ipv6: Option<bool>,
    pub proxy_on: bool,
    pub proxy: String,
    pub rx_err: u64,
    pub tx_err: u64,
    pub rx_disc: u64,
    pub tx_disc: u64,
    pub is_usb_tether: bool,
    pub link_type: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WifiInterfaceInfo {
    pub connected: bool,
    pub name: String,
    pub description: String,
    pub mac: String,
    pub ssid: String,
    pub bssid: String,
    pub band: String,
    pub channel: Option<u32>,
    pub radio_type: String,
    pub rx_rate_mbps: Option<f64>,
    pub tx_rate_mbps: Option<f64>,
    pub signal_pct: Option<u32>,
    pub rssi_dbm: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WifiNeighbor {
    pub ssid: String,
    pub bssid: String,
    pub signal_pct: Option<u32>,
    pub channel: Option<u32>,
    pub band: String,
    pub radio: String,
    pub util_pct: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WifiScanResult {
    pub scan_available: bool,
    pub total_bssids: usize,
    pub neighbor_bssids: usize,
    pub competing_same_ch: usize,
    pub competing_overlap_2g: usize,
    pub active_ch_util_pct: Option<u32>,
    pub cleanest_2g_channels: Vec<u32>,
    pub neighbors: Vec<WifiNeighbor>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WlanEventItem {
    pub time: String,
    pub id: i64,
    pub reason: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WlanEventsSummary {
    pub conn: u32,
    pub fail: u32,
    pub disc: u32,
    pub recent: Vec<WlanEventItem>,
}

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(not(any(windows, target_os = "linux")))]
mod fallback {
    use super::*;
    use std::path::Path;
    pub async fn ping_once_ms(_host: &str, _timeout_ms: u32) -> Option<u32> { None }
    pub async fn is_process_running(_exe_name: &str) -> Option<bool> { None }
    pub fn get_startup_enabled() -> bool { false }
    pub fn set_startup_enabled(_enabled: bool) -> Result<(), String> { Err("Unsupported OS".into()) }
    pub async fn get_pc_link_info() -> PcLinkInfo { PcLinkInfo { link_type: "unknown".into(), ..Default::default() } }
    pub async fn get_pc_link_info_cached(_max_age_s: u64) -> PcLinkInfo { get_pc_link_info().await }
    pub async fn get_wifi_interface_info() -> WifiInterfaceInfo { WifiInterfaceInfo::default() }
    pub async fn scan_wifi_networks(_active_bssid: &str, _active_channel: Option<u32>) -> WifiScanResult { WifiScanResult::default() }
    pub async fn get_recent_wlan_events(_hours: u32) -> WlanEventsSummary { WlanEventsSummary::default() }
    pub fn open_folder(_path: &Path) -> Result<(), String> { Err("Unsupported OS".into()) }
}
#[cfg(not(any(windows, target_os = "linux")))]
pub use fallback::*;

fn re_cached(cell: &'static OnceLock<Regex>, pat: &'static str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pat).expect("valid static regex"))
}

/// Parse `netsh wlan show interfaces` output into the connected adapter block.
pub fn parse_netsh_interfaces(out: &str) -> WifiInterfaceInfo {
    static RE_NAME: OnceLock<Regex> = OnceLock::new();
    static RE_CONN: OnceLock<Regex> = OnceLock::new();
    static RE_CH: OnceLock<Regex> = OnceLock::new();
    static RE_SIG: OnceLock<Regex> = OnceLock::new();
    static RE_RSSI: OnceLock<Regex> = OnceLock::new();
    static RE_ADAPTER: OnceLock<Regex> = OnceLock::new();
    static RE_DESC: OnceLock<Regex> = OnceLock::new();
    static RE_MAC: OnceLock<Regex> = OnceLock::new();
    static RE_SSID: OnceLock<Regex> = OnceLock::new();
    static RE_BSSID: OnceLock<Regex> = OnceLock::new();
    static RE_BAND: OnceLock<Regex> = OnceLock::new();
    static RE_RADIO: OnceLock<Regex> = OnceLock::new();
    static RE_RX: OnceLock<Regex> = OnceLock::new();
    static RE_TX: OnceLock<Regex> = OnceLock::new();
    static RE_NUM: OnceLock<Regex> = OnceLock::new();

    let re_name = re_cached(&RE_NAME, r"(?i)^\s*Name\s*:");
    let re_conn = re_cached(&RE_CONN, r"(?im)^\s*State\s*:\s*connected\b");

    let mut blocks: Vec<String> = Vec::new();
    let mut cur = String::new();
    for line in out.lines() {
        if re_name.is_match(line) && !cur.is_empty() {
            blocks.push(std::mem::take(&mut cur));
        }
        if re_name.is_match(line) || !cur.is_empty() {
            cur.push_str(line);
            cur.push('\n');
        }
    }
    if !cur.is_empty() {
        blocks.push(cur);
    }

    let Some(block) = blocks.iter().find(|b| re_conn.is_match(b)) else {
        return WifiInterfaceInfo::default();
    };

    let grab = |cell: &'static OnceLock<Regex>, pat: &'static str| -> String {
        re_cached(cell, pat)
            .captures(block)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().trim().to_string())
            .unwrap_or_default()
    };

    let re_num = re_cached(&RE_NUM, r"-?\d+(?:\.\d+)?");
    let parse_f = |s: &str| -> Option<f64> {
        re_num.find(s).and_then(|m| m.as_str().parse::<f64>().ok())
    };

    let ch_raw = grab(&RE_CH, r"(?im)^\s*Channel\s*:\s*(\d+)");
    let sig_raw = grab(&RE_SIG, r"(?im)^\s*Signal\s*:\s*(\d+)%");
    let rssi_raw = grab(&RE_RSSI, r"(?im)^\s*Rssi\s*:\s*(-?\d+)");

    WifiInterfaceInfo {
        connected: true,
        name: grab(&RE_ADAPTER, r"(?im)^\s*Name\s*:\s*([^\r\n]+)"),
        description: grab(&RE_DESC, r"(?im)^\s*Description\s*:\s*([^\r\n]+)"),
        mac: grab(&RE_MAC, r"(?im)^\s*Physical address\s*:\s*([^\r\n]+)").to_lowercase(),
        ssid: grab(&RE_SSID, r"(?im)^\s*SSID\s*:\s*([^\r\n]+)"),
        // Supports both Windows 10/Win11 <=23H2 ("BSSID") and Win11 24H2 ("AP BSSID").
        bssid: grab(&RE_BSSID, r"(?im)^\s*(?:AP\s+)?BSSID\s*:\s*([^\r\n]+)").to_lowercase(),
        band: grab(&RE_BAND, r"(?im)^\s*Band\s*:\s*([^\r\n]+)"),
        channel: ch_raw.parse().ok(),
        radio_type: grab(&RE_RADIO, r"(?im)^\s*Radio type\s*:\s*([^\r\n]+)"),
        rx_rate_mbps: parse_f(&grab(&RE_RX, r"(?im)Receive rate \(Mbps\)\s*:\s*([^\r\n]+)")),
        tx_rate_mbps: parse_f(&grab(&RE_TX, r"(?im)Transmit rate \(Mbps\)\s*:\s*([^\r\n]+)")),
        signal_pct: sig_raw.parse().ok(),
        rssi_dbm: rssi_raw.parse().ok(),
    }
}

pub fn parse_netsh_scan(out: &str, active_bssid: &str, active_channel: Option<u32>) -> WifiScanResult {
    static RE_SSID: OnceLock<Regex> = OnceLock::new();
    static RE_BSSID: OnceLock<Regex> = OnceLock::new();
    static RE_UTIL: OnceLock<Regex> = OnceLock::new();
    static RE_NUM: OnceLock<Regex> = OnceLock::new();
    static RE_CH_LINE: OnceLock<Regex> = OnceLock::new();

    let re_ssid = re_cached(&RE_SSID, r"^SSID\s+\d+\s*:\s*(.*)$");
    let re_bssid = re_cached(&RE_BSSID, r"^BSSID\s+\d+\s*:\s*([0-9a-fA-F:]+)$");
    let re_util = re_cached(&RE_UTIL, r"\((\d+)\s*%\)");
    let re_num = re_cached(&RE_NUM, r"\d+");
    let re_ch_line = re_cached(&RE_CH_LINE, r"^Channel\s*:");

    let mut bssids: Vec<WifiNeighbor> = Vec::new();
    let mut cur_ssid = String::new();

    for raw in out.lines() {
        let line = raw.trim();
        if let Some(c) = re_ssid.captures(line) {
            cur_ssid = c.get(1).map(|m| m.as_str().trim().to_string()).unwrap_or_default();
            continue;
        }
        if let Some(c) = re_bssid.captures(line) {
            let bssid = c.get(1).map(|m| m.as_str().to_lowercase()).unwrap_or_default();
            bssids.push(WifiNeighbor {
                ssid: cur_ssid.clone(),
                bssid,
                ..Default::default()
            });
            continue;
        }
        if let Some(cur) = bssids.last_mut() {
            if line.starts_with("Signal") {
                cur.signal_pct = re_num.find(line).and_then(|m| m.as_str().parse().ok());
            } else if line.starts_with("Channel Utilization") {
                cur.util_pct = re_util
                    .captures(line)
                    .and_then(|c| c.get(1))
                    .and_then(|m| m.as_str().parse().ok());
            } else if re_ch_line.is_match(line) {
                cur.channel = re_num.find(line).and_then(|m| m.as_str().parse().ok());
            } else if line.starts_with("Band") {
                if let Some((_, rest)) = line.split_once(':') {
                    cur.band = rest.trim().to_string();
                }
            } else if line.starts_with("Radio type") {
                if let Some((_, rest)) = line.split_once(':') {
                    cur.radio = rest.trim().to_string();
                }
            }
        }
    }

    let active_low = active_bssid.to_lowercase();
    let own_prefix = if active_low.is_ascii() && active_low.len() >= 8 {
        &active_low[3..8]
    } else {
        ""
    };

    let neighbors: Vec<WifiNeighbor> = bssids
        .iter()
        .filter(|b| {
            b.bssid != active_low
                && !(own_prefix.len() == 5
                    && b.bssid.is_ascii()
                    && b.bssid.len() >= 8
                    && &b.bssid[3..8] == own_prefix)
        })
        .cloned()
        .collect();

    let mut same_ch = 0usize;
    let mut overlap_ch = 0usize;
    if let Some(ach) = active_channel {
        if ach <= 14 {
            for n in &neighbors {
                if let Some(ch) = n.channel {
                    if (1..=14).contains(&ch) {
                        if ch == ach {
                            same_ch += 1;
                        }
                        if (ch as i32 - ach as i32).abs() <= 3 {
                            overlap_ch += 1;
                        }
                    }
                }
            }
        }
    }

    let (cleanest_2g_channels, scan_available) = if !neighbors.is_empty() {
        let mut scores: Vec<(u32, u32)> = [1u32, 6, 11]
            .iter()
            .map(|&cand| {
                let mut penalty = 0u32;
                for n in &neighbors {
                    if let Some(ch) = n.channel {
                        if (1..=14).contains(&ch) {
                            let dist = (ch as i32 - cand as i32).unsigned_abs();
                            if dist <= 3 {
                                let sig = n.signal_pct.unwrap_or(50);
                                penalty += sig * (4 - dist);
                            }
                        }
                    }
                }
                (cand, penalty)
            })
            .collect();
        scores.sort_by_key(|&(cand, pen)| (pen, cand));
        (scores.into_iter().map(|(c, _)| c).collect(), true)
    } else {
        (Vec::new(), false)
    };

    let active_ch_util_pct = bssids
        .iter()
        .find(|b| b.bssid == active_low && b.util_pct.is_some())
        .and_then(|b| b.util_pct);

    WifiScanResult {
        scan_available,
        total_bssids: bssids.len(),
        neighbor_bssids: neighbors.len(),
        competing_same_ch: same_ch,
        competing_overlap_2g: overlap_ch,
        active_ch_util_pct,
        cleanest_2g_channels,
        neighbors,
    }
}
