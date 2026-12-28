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
    pub async fn get_default_gateway_ip() -> Option<String> { None }
    pub fn open_folder(_path: &Path) -> Result<(), String> { Err("Unsupported OS".into()) }
}
#[cfg(not(any(windows, target_os = "linux")))]
pub use fallback::*;

/// Parse Linux `/proc/net/route` content to extract the IPv4 default gateway (destination `00000000`).
pub fn parse_proc_net_route(content: &str) -> Option<String> {
    let mut best: Option<(u32, String)> = None;
    for line in content.lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 8 {
            continue;
        }
        let dest = cols[1];
        let gw_hex = cols[2];
        let metric = cols[6].parse::<u32>().unwrap_or(u32::MAX);
        if dest != "00000000" || gw_hex == "00000000" || gw_hex.len() != 8 {
            continue;
        }
        if let Ok(raw) = u32::from_str_radix(gw_hex, 16) {
            let bytes = raw.to_le_bytes();
            let ip = format!("{}.{}.{}.{}", bytes[0], bytes[1], bytes[2], bytes[3]);
            if ip != "0.0.0.0" && best.as_ref().map(|(m, _)| metric < *m).unwrap_or(true) {
                best = Some((metric, ip));
            }
        }
    }
    best.map(|(_, ip)| ip)
}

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

    build_wifi_scan_result(bssids, active_bssid, active_channel)
}

fn parse_mac_bytes(bssid: &str) -> Option<[u8; 6]> {
    let hex: String = bssid
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .collect();
    if hex.len() != 12 {
        return None;
    }
    let mut out = [0u8; 6];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

/// True if two BSSIDs belong to the same physical radio (virtual SSIDs typically
/// share bytes 0..5 with only the locally-administered bit 0x02 flipped on byte 0).
fn is_same_radio_bssid(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    if let (Some(ba), Some(bb)) = (parse_mac_bytes(a), parse_mac_bytes(b)) {
        (ba[0] & 0xFD) == (bb[0] & 0xFD) && ba[1..5] == bb[1..5]
    } else {
        false
    }
}

pub fn build_wifi_scan_result(
    bssids: Vec<WifiNeighbor>,
    active_bssid: &str,
    active_channel: Option<u32>,
) -> WifiScanResult {
    let active_low = active_bssid.to_lowercase();

    let neighbors: Vec<WifiNeighbor> = bssids
        .iter()
        .filter(|b| !is_same_radio_bssid(&b.bssid.to_lowercase(), &active_low))
        .cloned()
        .collect();

    let mut same_ch = 0usize;
    let mut overlap_ch = 0usize;
    if let Some(ach) = active_channel {
        if ach <= 14 {
            for n in &neighbors {
                if let Some(ch) = n.channel {
                    if (1..=14).contains(&ch) && !n.band.contains('5') {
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

    // A scan succeeded as long as the OS returned at least one BSSID (even just our own AP).
    let scan_available = !bssids.is_empty();
    let cleanest_2g_channels = if scan_available {
        let mut scores: Vec<(u32, u32, u8)> = [1u32, 6, 11]
            .iter()
            .map(|&cand| {
                let mut penalty = 0u32;
                for n in &neighbors {
                    if let Some(ch) = n.channel {
                        if (1..=14).contains(&ch) && !n.band.contains('5') {
                            let dist = (ch as i32 - cand as i32).unsigned_abs();
                            if dist <= 3 {
                                let sig = n.signal_pct.unwrap_or(50);
                                penalty += sig * (4 - dist);
                            }
                        }
                    }
                }
                // On ties, prefer the user's current non-overlapping channel so we never
                // tell someone on a quiet Ch 11 to switch to Ch 1.
                let prefer_current = if active_channel == Some(cand) { 0u8 } else { 1u8 };
                (cand, penalty, prefer_current)
            })
            .collect();
        scores.sort_by_key(|&(cand, pen, pref)| (pen, pref, cand));
        scores.into_iter().map(|(c, _, _)| c).collect()
    } else {
        Vec::new()
    };

    let active_ch_util_pct = bssids
        .iter()
        .find(|b| b.bssid.eq_ignore_ascii_case(&active_low) && b.util_pct.is_some())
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

pub fn freq_mhz_to_channel_and_band(freq_mhz: f64) -> (Option<u32>, String) {
    let f = freq_mhz.round() as i32;
    if (2412..=2472).contains(&f) {
        (Some(((f - 2407) / 5) as u32), "2.4 GHz".to_string())
    } else if f == 2484 {
        (Some(14), "2.4 GHz".to_string())
    } else if (5150..=5895).contains(&f) {
        (Some(((f - 5000) / 5) as u32), "5 GHz".to_string())
    } else if (5955..=7115).contains(&f) {
        (Some(((f - 5950) / 5) as u32), "6 GHz".to_string())
    } else {
        (None, String::new())
    }
}

pub fn rssi_dbm_to_pct(rssi_dbm: i32) -> u32 {
    ((rssi_dbm + 100) * 2).clamp(0, 100) as u32
}

/// Parse `iw dev <iface> link` + `iw dev <iface> info` output on Linux.
pub fn parse_iw_link_and_info(
    iface: &str,
    link_out: &str,
    info_out: &str,
    mac_fallback: &str,
    desc: &str,
) -> WifiInterfaceInfo {
    static RE_CONN: OnceLock<Regex> = OnceLock::new();
    static RE_SSID: OnceLock<Regex> = OnceLock::new();
    static RE_FREQ: OnceLock<Regex> = OnceLock::new();
    static RE_SIG: OnceLock<Regex> = OnceLock::new();
    static RE_RX: OnceLock<Regex> = OnceLock::new();
    static RE_TX: OnceLock<Regex> = OnceLock::new();
    static RE_ADDR: OnceLock<Regex> = OnceLock::new();
    static RE_CH: OnceLock<Regex> = OnceLock::new();

    let Some(bssid) = re_cached(&RE_CONN, r"(?im)^Connected to\s+([0-9a-fA-F:]{17})")
        .captures(link_out)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_lowercase())
    else {
        return WifiInterfaceInfo::default();
    };

    let ssid = re_cached(&RE_SSID, r"(?im)^\s*SSID:\s*(.+)$")
        .captures(link_out)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().trim().to_string())
        .unwrap_or_default();

    let freq_mhz = re_cached(&RE_FREQ, r"(?im)^\s*freq:\s*(\d+(?:\.\d+)?)")
        .captures(link_out)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<f64>().ok());

    let (freq_ch, freq_band) = freq_mhz
        .map(freq_mhz_to_channel_and_band)
        .unwrap_or((None, String::new()));

    let info_ch = re_cached(&RE_CH, r"(?im)^\s*channel\s+(\d+)\b")
        .captures(info_out)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<u32>().ok());
    let channel = info_ch.or(freq_ch);
    let band = if !freq_band.is_empty() {
        freq_band
    } else if let Some(ch) = channel {
        if ch <= 14 { "2.4 GHz".into() } else { "5 GHz".into() }
    } else {
        String::new()
    };

    let rssi_dbm = re_cached(&RE_SIG, r"(?im)^\s*signal:\s*(-?\d+)")
        .captures(link_out)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<i32>().ok());
    let signal_pct = rssi_dbm.map(rssi_dbm_to_pct);

    let rx_rate_mbps = re_cached(&RE_RX, r"(?im)^\s*rx bitrate:\s*(\d+(?:\.\d+)?)\s*MBit/s")
        .captures(link_out)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<f64>().ok());
    let tx_rate_mbps = re_cached(&RE_TX, r"(?im)^\s*tx bitrate:\s*(\d+(?:\.\d+)?)\s*MBit/s")
        .captures(link_out)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<f64>().ok());

    let radio_type = if link_out.contains("EHT-MCS") {
        "802.11be"
    } else if link_out.contains("HE-MCS") {
        "802.11ax"
    } else if link_out.contains("VHT-MCS") {
        "802.11ac"
    } else if link_out.contains("MCS") {
        "802.11n"
    } else if band == "5 GHz" {
        "802.11a"
    } else {
        "802.11g"
    }
    .to_string();

    let mac = re_cached(&RE_ADDR, r"(?im)^\s*addr\s+([0-9a-fA-F:]{17})")
        .captures(info_out)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| mac_fallback.to_lowercase());

    WifiInterfaceInfo {
        connected: true,
        name: iface.to_string(),
        description: desc.to_string(),
        mac,
        ssid,
        bssid,
        band,
        channel,
        radio_type,
        rx_rate_mbps,
        tx_rate_mbps,
        signal_pct,
        rssi_dbm,
    }
}

/// Parse `iw dev <iface> scan dump` output (kernel BSS cache, no root required).
pub fn parse_iw_scan_dump(out: &str) -> Vec<WifiNeighbor> {
    static RE_BSS: OnceLock<Regex> = OnceLock::new();
    static RE_FREQ: OnceLock<Regex> = OnceLock::new();
    static RE_SIG: OnceLock<Regex> = OnceLock::new();
    static RE_SSID: OnceLock<Regex> = OnceLock::new();
    static RE_DS_CH: OnceLock<Regex> = OnceLock::new();
    static RE_UTIL: OnceLock<Regex> = OnceLock::new();

    let re_bss = re_cached(&RE_BSS, r"^BSS\s+([0-9a-fA-F:]{17})");
    let re_freq = re_cached(&RE_FREQ, r"^\s*freq:\s*(\d+(?:\.\d+)?)");
    let re_sig = re_cached(&RE_SIG, r"^\s*signal:\s*(-?\d+(?:\.\d+)?)");
    let re_ssid = re_cached(&RE_SSID, r"^\s*SSID:\s*(.*)$");
    let re_ds_ch = re_cached(&RE_DS_CH, r"^\s*DS Parameter set:\s*channel\s+(\d+)");
    let re_util = re_cached(&RE_UTIL, r"channel utilization:\s*(\d+)\s*/\s*255");

    let mut list: Vec<WifiNeighbor> = Vec::new();
    for line in out.lines() {
        if let Some(c) = re_bss.captures(line) {
            let bssid = c.get(1).map(|m| m.as_str().to_lowercase()).unwrap_or_default();
            list.push(WifiNeighbor {
                bssid,
                ..Default::default()
            });
            continue;
        }
        let Some(cur) = list.last_mut() else {
            continue;
        };
        if let Some(c) = re_freq.captures(line) {
            if let Some(f) = c.get(1).and_then(|m| m.as_str().parse::<f64>().ok()) {
                let (ch, band) = freq_mhz_to_channel_and_band(f);
                if cur.channel.is_none() {
                    cur.channel = ch;
                }
                if !band.is_empty() {
                    cur.band = band;
                }
            }
        } else if let Some(c) = re_sig.captures(line) {
            if let Some(dbm) = c.get(1).and_then(|m| m.as_str().parse::<f64>().ok()) {
                cur.signal_pct = Some(rssi_dbm_to_pct(dbm.round() as i32));
            }
        } else if let Some(c) = re_ssid.captures(line) {
            cur.ssid = c.get(1).map(|m| m.as_str().trim().to_string()).unwrap_or_default();
        } else if let Some(c) = re_ds_ch.captures(line) {
            if let Some(ch) = c.get(1).and_then(|m| m.as_str().parse::<u32>().ok()) {
                cur.channel = Some(ch);
            }
        } else if let Some(c) = re_util.captures(line) {
            if let Some(raw) = c.get(1).and_then(|m| m.as_str().parse::<u32>().ok()) {
                cur.util_pct = Some(((raw as f64 / 255.0) * 100.0).round().clamp(0.0, 100.0) as u32);
            }
        }
    }
    list
}

fn split_nmcli_escaped(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut escaped = false;
    for ch in line.chars() {
        if escaped {
            cur.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == ':' {
            fields.push(std::mem::take(&mut cur));
        } else {
            cur.push(ch);
        }
    }
    fields.push(cur);
    fields
}

/// Parse `nmcli -t -f IN-USE,BSSID,SSID,CHAN,FREQ,RATE,SIGNAL dev wifi list`.
pub fn parse_nmcli_wifi_list(out: &str) -> Vec<WifiNeighbor> {
    let mut list = Vec::new();
    for line in out.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let cols = split_nmcli_escaped(trimmed);
        if cols.len() < 7 {
            continue;
        }
        let bssid = cols[1].trim().to_lowercase();
        if bssid.len() != 17 {
            continue;
        }
        let ssid = cols[2].trim().to_string();
        let chan = cols[3].trim().parse::<u32>().ok();
        let freq_num = cols[4]
            .split_whitespace()
            .next()
            .and_then(|s| s.parse::<f64>().ok());
        let (freq_ch, band) = freq_num
            .map(freq_mhz_to_channel_and_band)
            .unwrap_or((None, String::new()));
        let signal_pct = cols[6].trim().parse::<u32>().ok();
        list.push(WifiNeighbor {
            ssid,
            bssid,
            signal_pct,
            channel: chan.or(freq_ch),
            band,
            radio: String::new(),
            util_pct: None,
        });
    }
    list
}

/// Merge two neighbor scans (e.g. `nmcli` + `iw scan dump`) by BSSID, preserving QBSS utilization.
pub fn merge_wifi_neighbors(primary: Vec<WifiNeighbor>, secondary: Vec<WifiNeighbor>) -> Vec<WifiNeighbor> {
    let mut out = primary;
    for item in secondary {
        if let Some(existing) = out.iter_mut().find(|x| x.bssid == item.bssid) {
            if existing.ssid.is_empty() {
                existing.ssid = item.ssid;
            }
            if existing.channel.is_none() {
                existing.channel = item.channel;
            }
            if existing.band.is_empty() {
                existing.band = item.band;
            }
            if existing.signal_pct.is_none() {
                existing.signal_pct = item.signal_pct;
            }
            if existing.util_pct.is_none() {
                existing.util_pct = item.util_pct;
            }
        } else {
            out.push(item);
        }
    }
    out
}

fn decode_ieee80211_reason(code: i64) -> &'static str {
    match code {
        1 => "Unspecified",
        2 => "Previous auth no longer valid",
        3 => "Station leaving (deauth)",
        4 => "Disassociated due to inactivity",
        6 => "Class 2 frame from non-authenticated STA",
        7 => "Class 3 frame from non-associated STA",
        8 => "Station leaving (disassoc)",
        15 => "4-way handshake timeout",
        _ => "",
    }
}

/// Parse `journalctl -u wpa_supplicant --since "24 hours ago" -o short-iso` output.
pub fn parse_linux_wlan_journal(out: &str) -> WlanEventsSummary {
    static RE_TS: OnceLock<Regex> = OnceLock::new();
    static RE_REASON: OnceLock<Regex> = OnceLock::new();

    let re_ts = re_cached(&RE_TS, r"^(\d{4}-\d{2}-\d{2})T(\d{2}:\d{2}:\d{2})");
    let re_reason = re_cached(&RE_REASON, r"\breason=(-?\d+)");

    let mut conn = 0u32;
    let mut fail = 0u32;
    let mut disc = 0u32;
    let mut events: Vec<WlanEventItem> = Vec::new();

    for line in out.lines() {
        let ts = re_ts
            .captures(line)
            .map(|c| format!("{} {}", &c[1], &c[2]))
            .unwrap_or_default();

        if line.contains("CTRL-EVENT-CONNECTED") {
            conn += 1;
        } else if line.contains("CTRL-EVENT-DISCONNECTED") {
            let code = re_reason
                .captures(line)
                .and_then(|c| c.get(1))
                .and_then(|m| m.as_str().parse::<i64>().ok())
                .unwrap_or(0);
            let local_leave = code == 3 && line.contains("locally_generated=1");
            if !local_leave {
                disc += 1;
            }
            let desc = decode_ieee80211_reason(code);
            let reason = if !desc.is_empty() {
                format!("reason={code} ({desc})")
            } else if code != 0 {
                format!("reason={code}")
            } else {
                "disconnected".to_string()
            };
            events.push(WlanEventItem {
                time: ts,
                id: code,
                reason,
            });
        } else if line.contains("CTRL-EVENT-ASSOC-REJECT")
            || line.contains("CTRL-EVENT-AUTH-REJECT")
            || line.contains("4WAY_HANDSHAKE")
            || line.contains("pre-shared key may be incorrect")
        {
            fail += 1;
            events.push(WlanEventItem {
                time: ts,
                id: -1,
                reason: "auth/assoc failure".to_string(),
            });
        }
    }

    // Keep the 3 most recent disconnect/failure events (newest first, matching Windows).
    events.reverse();
    events.truncate(3);

    WlanEventsSummary {
        conn,
        fail,
        disc,
        recent: events,
    }
}
