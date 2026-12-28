use crate::monitor::LagIncident;
use crate::network::PingStats;
use crate::platform::{WifiInterfaceInfo, WifiScanResult, WlanEventsSummary};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

/// Localized key-based diagnostic verdict rendered by the frontend in all 5 languages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticVerdict {
    /// e.g. "wifi_solid", "channel_crowded", "weak_signal", "packet_loss",
    /// "bufferbloat_high", "isp_spike", "asym_high", "drops_frequent", "scan_unavailable"
    pub id: String,
    /// "good" | "warn" | "bad" | "info"
    pub severity: String,
    #[serde(default)]
    pub params: BTreeMap<String, String>,
}

impl DiagnosticVerdict {
    pub fn new(id: &str, severity: &str, pairs: &[(&str, String)]) -> Self {
        let mut params = BTreeMap::new();
        for (k, v) in pairs {
            params.insert((*k).to_string(), v.clone());
        }
        Self {
            id: id.to_string(),
            severity: severity.to_string(),
            params,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelBucket {
    pub channel: u32,
    pub band: String, // "2.4 GHz" | "5 GHz"
    pub ap_count: usize,
    pub overlap_pressure: usize,
    pub peak_signal_pct: Option<u32>,
    pub max_util_pct: Option<u32>,
    pub is_current: bool,
    pub is_recommended: bool,
    pub is_primary_2g: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChannelMapData {
    pub band_2g: Vec<ChannelBucket>,
    pub band_5g: Vec<ChannelBucket>,
    pub current_channel: Option<u32>,
    pub current_band: String,
    pub recommended_2g: Vec<u32>,
    pub recommended_5g: Vec<u32>,
    pub scan_available: bool,
    pub active_util_pct: Option<u32>,
    pub neighbor_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WifiScanOnlyResult {
    pub timestamp: String,
    pub interface: WifiInterfaceInfo,
    pub channel_map: ChannelMapData,
    pub verdicts: Vec<DiagnosticVerdict>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WifiCheckResultEvent {
    pub timestamp: String,
    pub interface: WifiInterfaceInfo,
    pub channel_map: ChannelMapData,
    pub gw_ping: PingStats,
    pub drops_24h: u32,
    pub fail_24h: u32,
    pub router_rssi_avg_dbm: Option<f64>,
    pub asym_db: Option<f64>,
    pub chain_spread_db: Option<i32>,
    pub verdicts: Vec<DiagnosticVerdict>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuickTestResultEvent {
    pub timestamp: String,
    pub note: String,
    pub dl_mbps: f64,
    pub ul_mbps: f64,
    pub gw_avg_ms: Option<f64>,
    pub wan_avg_ms: Option<f64>,
    pub dl_bloat_ms: Option<f64>,
    pub ul_bloat_ms: Option<f64>,
    pub bloat_grade: String,
    pub verdicts: Vec<DiagnosticVerdict>,
}

fn is_5g_channel(ch: u32, band: &str) -> bool {
    band.contains('5') || ch >= 36
}

/// Build structured 2.4 GHz (ch 1–13) and 5 GHz (active discovered) channel map buckets
/// with recommended cleanest channels.
pub fn build_channel_map(scan: &WifiScanResult, wf: &WifiInterfaceInfo) -> ChannelMapData {
    let cur_ch = if wf.connected { wf.channel } else { None };
    let cur_band = if !wf.band.is_empty() {
        wf.band.clone()
    } else if let Some(ch) = cur_ch {
        if ch <= 14 { "2.4 GHz".into() } else { "5 GHz".into() }
    } else {
        String::new()
    };
    let cur_is_2g = cur_ch.map(|c| c <= 14 && !cur_band.contains('5')).unwrap_or(false);
    let cur_is_5g = cur_ch.map(|c| c >= 36 || cur_band.contains('5')).unwrap_or(false);

    let mut rec_2g = scan.cleanest_2g_channels.clone();
    if rec_2g.is_empty() && scan.scan_available {
        rec_2g = vec![1, 6, 11];
    }
    let best_2g = rec_2g.first().copied();

    let mut band_2g = Vec::with_capacity(13);
    for ch in 1u32..=13 {
        let mut ap_count = 0usize;
        let mut overlap = 0usize;
        let mut peak_sig: Option<u32> = None;
        let mut max_util: Option<u32> = None;

        for n in &scan.neighbors {
            if let Some(nch) = n.channel {
                if (1..=14).contains(&nch) && !n.band.contains('5') {
                    let dist = (nch as i32 - ch as i32).unsigned_abs();
                    if nch == ch {
                        ap_count += 1;
                        if let Some(s) = n.signal_pct {
                            peak_sig = Some(peak_sig.map(|p| p.max(s)).unwrap_or(s));
                        }
                        if let Some(u) = n.util_pct {
                            max_util = Some(max_util.map(|p| p.max(u)).unwrap_or(u));
                        }
                    }
                    if dist <= 3 {
                        overlap += 1;
                    }
                }
            }
        }
        let is_current = cur_is_2g && cur_ch == Some(ch);
        if is_current && max_util.is_none() {
            max_util = scan.active_ch_util_pct;
        }
        band_2g.push(ChannelBucket {
            channel: ch,
            band: "2.4 GHz".to_string(),
            ap_count,
            overlap_pressure: overlap,
            peak_signal_pct: peak_sig,
            max_util_pct: max_util,
            is_current,
            is_recommended: best_2g == Some(ch),
            is_primary_2g: matches!(ch, 1 | 6 | 11),
        });
    }

    let mut set_5g: BTreeSet<u32> = BTreeSet::new();
    for ch in [36u32, 40, 44, 48, 149, 153, 157, 161] {
        set_5g.insert(ch);
    }
    if cur_is_5g {
        if let Some(ch) = cur_ch {
            set_5g.insert(ch);
        }
    }
    for n in &scan.neighbors {
        if let Some(ch) = n.channel {
            if is_5g_channel(ch, &n.band) && ch <= 196 {
                set_5g.insert(ch);
            }
        }
    }

    let mut scores_5g: Vec<(u32, u32)> = Vec::new();
    let mut band_5g = Vec::with_capacity(set_5g.len());
    for ch in set_5g {
        let mut ap_count = 0usize;
        let mut peak_sig: Option<u32> = None;
        let mut max_util: Option<u32> = None;
        let mut penalty = 0u32;

        for n in &scan.neighbors {
            if let Some(nch) = n.channel {
                if is_5g_channel(nch, &n.band) && nch == ch {
                    ap_count += 1;
                    let sig = n.signal_pct.unwrap_or(40);
                    penalty += sig;
                    peak_sig = Some(peak_sig.map(|p| p.max(sig)).unwrap_or(sig));
                    if let Some(u) = n.util_pct {
                        max_util = Some(max_util.map(|p| p.max(u)).unwrap_or(u));
                    }
                }
            }
        }
        let is_current = cur_is_5g && cur_ch == Some(ch);
        if is_current && max_util.is_none() {
            max_util = scan.active_ch_util_pct;
        }
        scores_5g.push((ch, penalty));
        band_5g.push(ChannelBucket {
            channel: ch,
            band: "5 GHz".to_string(),
            ap_count,
            overlap_pressure: ap_count,
            peak_signal_pct: peak_sig,
            max_util_pct: max_util,
            is_current,
            is_recommended: false,
            is_primary_2g: false,
        });
    }

    scores_5g.sort_by_key(|&(ch, pen)| (pen, ch));
    let recommended_5g: Vec<u32> = if scan.scan_available {
        scores_5g.iter().take(3).map(|&(ch, _)| ch).collect()
    } else {
        Vec::new()
    };
    if let Some(best_5g) = recommended_5g.first().copied() {
        for b in &mut band_5g {
            if b.channel == best_5g {
                b.is_recommended = true;
            }
        }
    }

    ChannelMapData {
        band_2g,
        band_5g,
        current_channel: cur_ch,
        current_band: cur_band,
        recommended_2g: rec_2g,
        recommended_5g,
        scan_available: scan.scan_available,
        active_util_pct: scan.active_ch_util_pct,
        neighbor_count: scan.neighbor_bssids,
    }
}

/// Evaluate plain-English Wi-Fi diagnostic verdicts (localized on the frontend via `id` + `params`).
pub fn evaluate_wifi_verdicts(
    wf: &WifiInterfaceInfo,
    scan: &WifiScanResult,
    ev: &WlanEventsSummary,
    gw_ping: Option<&PingStats>,
    asym_db: Option<f64>,
    chain_spread_db: Option<i32>,
) -> Vec<DiagnosticVerdict> {
    let mut out = Vec::new();
    if !wf.connected {
        return out;
    }

    // 1. Packet loss on local gateway hop
    if let Some(gw) = gw_ping {
        if gw.loss_pct >= 2.0 {
            out.push(DiagnosticVerdict::new(
                "packet_loss",
                if gw.loss_pct >= 10.0 { "bad" } else { "warn" },
                &[("loss", format!("{:.1}", gw.loss_pct))],
            ));
        }
    }

    // 2. Weak signal strength
    if let Some(rssi) = wf.rssi_dbm {
        if rssi <= -78 {
            out.push(DiagnosticVerdict::new(
                "weak_signal",
                if rssi <= -85 { "bad" } else { "warn" },
                &[("rssi", rssi.to_string())],
            ));
        }
    }

    // 3. Crowded 2.4 GHz channel with better non-overlapping recommendation
    if let Some(cur_ch) = wf.channel {
        let is_2g = cur_ch <= 14 && !wf.band.contains('5');
        let best_2g = scan.cleanest_2g_channels.first().copied();
        let crowded = scan.competing_overlap_2g >= 3
            || scan.active_ch_util_pct.map(|u| u >= 60).unwrap_or(false);
        if is_2g && scan.scan_available && crowded {
            if let Some(best) = best_2g {
                if best != cur_ch {
                    out.push(DiagnosticVerdict::new(
                        "channel_crowded",
                        "warn",
                        &[
                            ("ch", cur_ch.to_string()),
                            ("best", best.to_string()),
                            ("count", scan.competing_overlap_2g.to_string()),
                        ],
                    ));
                }
            }
        }
    }

    // 4. Frequent disconnects in last 24h
    if ev.disc >= 3 {
        out.push(DiagnosticVerdict::new(
            "drops_frequent",
            if ev.disc >= 6 { "bad" } else { "warn" },
            &[("count", ev.disc.to_string())],
        ));
    }

    // 5. Router/client RF asymmetry (when optional modem reports it)
    if let Some(asym) = asym_db {
        if asym.abs() > 10.0 {
            out.push(DiagnosticVerdict::new(
                "asym_high",
                "warn",
                &[("asym", format!("{asym:.1}"))],
            ));
        }
    }

    // 6. Router antenna chain imbalance
    if let Some(spread) = chain_spread_db {
        if spread > 10 {
            out.push(DiagnosticVerdict::new(
                "spread_high",
                "warn",
                &[("spread", spread.to_string())],
            ));
        }
    }

    // 7. Notice if OS scan returned 0 neighbors
    if !scan.scan_available && out.is_empty() {
        out.push(DiagnosticVerdict::new("scan_unavailable", "info", &[]));
    }

    // 8. All clear verdict
    if out.is_empty() {
        let gw_ms = gw_ping
            .and_then(|g| g.avg_ms)
            .map(|v| format!("{v:.0}"))
            .unwrap_or_else(|| "—".to_string());
        out.push(DiagnosticVerdict::new(
            "wifi_solid",
            "good",
            &[("gw_ms", gw_ms)],
        ));
    }

    out.truncate(3);
    out
}

/// Evaluate plain-English benchmark verdicts isolating local Wi-Fi vs ISP/bufferbloat.
pub fn evaluate_bench_verdicts(
    gw_ping: &PingStats,
    wan_ping: &PingStats,
    dl_bloat: Option<f64>,
    ul_bloat: Option<f64>,
    gw_dl_bloat: Option<f64>,
    gw_ul_bloat: Option<f64>,
    bloat_grade: &str,
) -> Vec<DiagnosticVerdict> {
    let mut out = Vec::new();

    if gw_ping.loss_pct >= 2.0 {
        out.push(DiagnosticVerdict::new(
            "packet_loss",
            if gw_ping.loss_pct >= 10.0 { "bad" } else { "warn" },
            &[("loss", format!("{:.1}", gw_ping.loss_pct))],
        ));
    } else if wan_ping.loss_pct >= 2.0 {
        out.push(DiagnosticVerdict::new(
            "isp_spike",
            if wan_ping.loss_pct >= 10.0 { "bad" } else { "warn" },
            &[("loss", format!("{:.1}", wan_ping.loss_pct))],
        ));
    }

    let worst_bloat = match (dl_bloat, ul_bloat) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };
    let worst_gw_bloat = match (gw_dl_bloat, gw_ul_bloat) {
        (Some(a), Some(b)) => a.max(b),
        (Some(a), None) => a,
        (None, Some(b)) => b,
        (None, None) => 0.0,
    };

    if let Some(bloat) = worst_bloat {
        if bloat > 120.0 {
            let id = if worst_gw_bloat <= 15.0 && gw_ping.avg_ms.unwrap_or(0.0) <= 10.0 {
                "isp_bloat_high"
            } else {
                "bufferbloat_high"
            };
            out.push(DiagnosticVerdict::new(
                id,
                if bloat > 250.0 { "bad" } else { "warn" },
                &[
                    ("bloat_ms", format!("{bloat:.0}")),
                    ("grade", bloat_grade.to_string()),
                ],
            ));
        }
    }

    if let (Some(gw_avg), Some(wan_jit)) = (gw_ping.avg_ms, wan_ping.jitter_ms) {
        if gw_avg <= 8.0 && gw_ping.loss_pct == 0.0 && wan_jit >= 25.0 && out.is_empty() {
            out.push(DiagnosticVerdict::new(
                "isp_jitter",
                "warn",
                &[
                    ("gw_ms", format!("{gw_avg:.0}")),
                    ("jit_ms", format!("{wan_jit:.0}")),
                ],
            ));
        }
    }

    if out.is_empty() {
        let gw_ms = gw_ping
            .avg_ms
            .map(|v| format!("{v:.0}"))
            .unwrap_or_else(|| "—".to_string());
        out.push(DiagnosticVerdict::new(
            "link_healthy",
            "good",
            &[
                ("gw_ms", gw_ms),
                ("grade", bloat_grade.to_string()),
            ],
        ));
    }

    out.truncate(3);
    out
}

/// Redact IPv4, IPv6, MAC addresses, URLs containing credentials/proxies, and any
/// explicitly provided sensitive strings (SSIDs, usernames, passwords, proxy URLs).
pub fn redact_sensitive_text(input: &str, extra_secrets: &[&str]) -> String {
    static RE_URL_AUTH: OnceLock<Regex> = OnceLock::new();
    static RE_MAC: OnceLock<Regex> = OnceLock::new();
    static RE_IPV6: OnceLock<Regex> = OnceLock::new();
    static RE_IPV4: OnceLock<Regex> = OnceLock::new();

    let mut out = input.to_string();
    for secret in extra_secrets {
        let trimmed = secret.trim();
        if !trimmed.is_empty() && trimmed.len() >= 2 {
            out = out.replace(trimmed, "[redacted]");
        }
    }

    let re_url = RE_URL_AUTH.get_or_init(|| {
        Regex::new(r"(?i)\b(?:https?|socks5h?)://[^\s)\]>]+").expect("valid regex")
    });
    out = re_url.replace_all(&out, "[redacted-url]").into_owned();

    let re_mac = RE_MAC.get_or_init(|| {
        Regex::new(r"(?i)\b[0-9a-f]{2}(?:[:-][0-9a-f]{2}){5}\b").expect("valid regex")
    });
    out = re_mac.replace_all(&out, "[redacted-mac]").into_owned();

    // Run IPv6 BEFORE IPv4 so IPv4-mapped IPv6 addresses (e.g. ::ffff:192.0.2.1)
    // collapse cleanly to [redacted-ipv6]. Requires either 8 colon-groups or `::`
    // so ISO timestamps like 23:59:44 are never falsely redacted.
    let re_v6 = RE_IPV6.get_or_init(|| {
        Regex::new(
            r"(?i)(?:(?:[0-9a-f]{1,4}:){7}[0-9a-f]{1,4}|(?:[0-9a-f]{1,4}:){1,6}:(?:\d{1,3}\.){3}\d{1,3}|::(?:[0-9a-f]{1,4}:){0,5}(?:\d{1,3}\.){3}\d{1,3}|(?:[0-9a-f]{1,4}:){1,6}(?::[0-9a-f]{1,4}){1,6}|(?:[0-9a-f]{1,4}:){1,7}:|::(?:[0-9a-f]{1,4}:){0,6}[0-9a-f]{1,4})(?:%[0-9a-z_.-]+)?",
        )
        .expect("valid regex")
    });
    out = re_v6.replace_all(&out, "[redacted-ipv6]").into_owned();

    // Strip ALL IPv4 addresses strictly so reports never leak any user/ISP/router IP.
    let re_v4 = RE_IPV4.get_or_init(|| {
        Regex::new(r"\b(?:\d{1,3}\.){3}\d{1,3}(?::\d+)?\b").expect("valid regex")
    });
    out = re_v4.replace_all(&out, "[redacted-ip]").into_owned();

    out
}

pub struct ShareableReportInput<'a> {
    pub app_version: &'a str,
    pub os_name: &'a str,
    pub link_type: &'a str,
    pub link_speed: &'a str,
    pub latest_wifi: Option<&'a Value>,
    pub latest_bench: Option<&'a Value>,
    pub incidents: &'a [LagIncident],
    pub sensitive_strings: &'a [&'a str],
}

fn fmt_val(v: Option<&Value>, suffix: &str) -> String {
    match v {
        Some(Value::Number(n)) => format!("{n}{suffix}"),
        Some(Value::String(s)) if !s.trim().is_empty() => format!("{s}{suffix}"),
        _ => "—".to_string(),
    }
}

/// Build a concise, privacy-safe Markdown diagnostic summary safe to paste into
/// support threads or GitHub issues (strips all IPs, MACs, SSIDs, usernames, passwords).
pub fn build_shareable_report(input: ShareableReportInput<'_>) -> String {
    let clean = |s: String| redact_sensitive_text(&s, input.sensitive_strings);
    let clean_val = |v: Option<&Value>, suffix: &str| clean(fmt_val(v, suffix));

    let mut lines: Vec<String> = Vec::new();
    lines.push(format!("### NetMark v{} Diagnostic Report", input.app_version));
    lines.push(format!(
        "- **OS:** {} · **Link:** {}{}",
        clean(input.os_name.to_string()),
        clean(if input.link_type.is_empty() { "unknown" } else { input.link_type }.to_string()),
        if input.link_speed.is_empty() {
            String::new()
        } else {
            format!(" ({})", clean(input.link_speed.to_string()))
        }
    ));

    if let Some(wf) = input.latest_wifi {
        lines.push(String::new());
        lines.push("**Latest Wi-Fi Check**".to_string());
        lines.push(format!(
            "- Channel: {} · Signal: {} · Rates (RX/TX): {}/{} Mbps",
            clean_val(wf.get("wifi_channel"), ""),
            clean_val(wf.get("wifi_pc_rssi_dbm"), " dBm"),
            clean_val(wf.get("wifi_rx_mbps"), ""),
            clean_val(wf.get("wifi_tx_mbps"), ""),
        ));
        lines.push(format!(
            "- Local Hop Ping: {} ms avg (jitter {} ms, loss {}%) · 24h Drops: {}",
            clean_val(wf.get("gw_avg_ms"), ""),
            clean_val(wf.get("gw_jitter_ms"), ""),
            clean_val(wf.get("gw_loss_pct"), ""),
            clean_val(wf.get("wifi_disc_24h"), ""),
        ));
        if wf.get("wifi_util_pct").is_some_and(|v| !v.is_null()) {
            lines.push(format!(
                "- Channel Utilization: {}",
                clean_val(wf.get("wifi_util_pct"), "%")
            ));
        }
    }

    if let Some(b) = input.latest_bench {
        lines.push(String::new());
        lines.push("**Latest Quick Benchmark**".to_string());
        lines.push(format!(
            "- Throughput: DL {} Mbps / UL {} Mbps · Bufferbloat Grade: {}",
            clean_val(b.get("dl_mbps"), ""),
            clean_val(b.get("ul_mbps"), ""),
            clean_val(b.get("bloat_grade"), ""),
        ));
        lines.push(format!(
            "- Idle Ping: Local {} ms / Internet {} ms ({}% loss)",
            clean_val(b.get("gw_avg_ms"), ""),
            clean_val(b.get("cf_idle_avg_ms"), ""),
            clean_val(b.get("cf_idle_loss_pct"), ""),
        ));
        lines.push(format!(
            "- Under Load Delta: DL +{} ms / UL +{} ms",
            clean_val(b.get("dl_bloat_ms"), ""),
            clean_val(b.get("ul_bloat_ms"), ""),
        ));
    }

    if !input.incidents.is_empty() {
        let drops = input.incidents.iter().filter(|i| i.kind == "drop").count();
        let spikes = input.incidents.iter().filter(|i| i.kind == "spike").count();
        let discs = input.incidents.iter().filter(|i| i.kind == "wifi_disconnect").count();
        let local = input.incidents.iter().filter(|i| i.cause == "local_wifi").count();
        let isp = input.incidents.iter().filter(|i| i.cause == "isp").count();
        lines.push(String::new());
        lines.push(format!(
            "**Recorded Incidents ({} total):** {} drops, {} spikes, {} disconnects (Local Wi-Fi: {}, ISP/Tower: {})",
            input.incidents.len(),
            drops,
            spikes,
            discs,
            local,
            isp
        ));
    }

    lines.push(String::new());
    lines.push("_Generated by NetMark (IPs, MACs, Wi-Fi names, and credentials automatically removed)_".to_string());

    // Final defense-in-depth pass: always strip URLs/MACs/IPv4/IPv6 and longer secrets
    // without letting 2–3 char secrets (e.g. "ms", "on", "5G") mangle boilerplate labels.
    let long_secrets: Vec<&str> = input
        .sensitive_strings
        .iter()
        .copied()
        .filter(|s| s.trim().chars().count() >= 4)
        .collect();
    let raw = lines.join("\n");
    redact_sensitive_text(&raw, &long_secrets)
}
