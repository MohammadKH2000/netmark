use crate::config::{AppPaths, ALL_LTE_BANDS, CF_IP, GOOGLE_IP};
use crate::diagnostics::{
    self, QuickTestResultEvent, WifiCheckResultEvent, WifiScanOnlyResult,
};
use crate::history;
use crate::platform;
use crate::ubus::{self, UbusClient};
use bytes::Bytes;
use chrono::Local;
use futures_util::StreamExt;
use rand::Rng;
use reqwest::{Client, Proxy};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::{Duration, Instant};
use tokio::net::UdpSocket;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PingStats {
    pub sent: u32,
    pub received: u32,
    pub loss_pct: f64,
    pub min_ms: Option<u32>,
    pub avg_ms: Option<f64>,
    pub p95_ms: Option<u32>,
    pub max_ms: Option<u32>,
    pub jitter_ms: Option<f64>,
}

fn fmt_opt_f(v: Option<f64>, prec: usize) -> String {
    v.map(|x| format!("{x:.prec$}"))
        .unwrap_or_else(|| "—".to_string())
}

fn fmt_opt_u(v: Option<u32>) -> String {
    v.map(|x| x.to_string()).unwrap_or_else(|| "—".to_string())
}

pub fn summarize_rtts(rtts: &[u32], sent: u32) -> PingStats {
    let recv = rtts.len() as u32;
    let loss_pct = if sent > 0 {
        (((sent.saturating_sub(recv)) as f64) / (sent as f64) * 100.0 * 10.0).round() / 10.0
    } else {
        100.0
    };
    if rtts.is_empty() {
        return PingStats {
            sent,
            received: 0,
            loss_pct,
            ..Default::default()
        };
    }
    let min_ms = *rtts.iter().min().unwrap();
    let max_ms = *rtts.iter().max().unwrap();
    let sum: f64 = rtts.iter().map(|&x| x as f64).sum();
    let avg_ms = ((sum / rtts.len() as f64) * 10.0).round() / 10.0;
    let jitter_ms = if rtts.len() >= 2 {
        let diffs: f64 = rtts
            .windows(2)
            .map(|w| (w[1] as f64 - w[0] as f64).abs())
            .sum();
        ((diffs / (rtts.len() - 1) as f64) * 10.0).round() / 10.0
    } else {
        0.0
    };
    let mut sorted = rtts.to_vec();
    sorted.sort_unstable();
    let idx = ((0.95 * sorted.len() as f64).ceil() as usize)
        .saturating_sub(1)
        .min(sorted.len() - 1);
    PingStats {
        sent,
        received: recv,
        loss_pct,
        min_ms: Some(min_ms),
        avg_ms: Some(avg_ms),
        p95_ms: Some(sorted[idx]),
        max_ms: Some(max_ms),
        jitter_ms: Some(jitter_ms),
    }
}

pub async fn run_ping(host: &str, count: u32, timeout_ms: u32, cancel: &CancellationToken) -> PingStats {
    run_ping_spaced(host, count, timeout_ms, 120, cancel).await
}

pub async fn run_ping_spaced(
    host: &str,
    count: u32,
    timeout_ms: u32,
    interval_ms: u64,
    cancel: &CancellationToken,
) -> PingStats {
    let mut rtts = Vec::with_capacity(count as usize);
    let mut sent = 0u32;
    for i in 0..count {
        if cancel.is_cancelled() {
            break;
        }
        sent += 1;
        let t0 = Instant::now();
        if let Some(ms) = platform::ping_once_ms(host, timeout_ms).await {
            rtts.push(ms);
        }
        if i + 1 < count {
            let wait = Duration::from_millis(interval_ms).saturating_sub(t0.elapsed());
            if !wait.is_zero() {
                tokio::select! {
                    _ = cancel.cancelled() => break,
                    _ = tokio::time::sleep(wait) => {}
                }
            }
        }
    }
    summarize_rtts(&rtts, sent)
}

/// Native RFC 1035 UDP DNS A-record latency benchmark (cancellable, ignores stale txids).
pub async fn bench_dns(server: &str, samples: usize, cancel: &CancellationToken) -> Option<f64> {
    let addr = format!("{server}:53");
    let sock = UdpSocket::bind("0.0.0.0:0").await.ok()?;
    let mut times = Vec::with_capacity(samples);
    for _ in 0..samples {
        if cancel.is_cancelled() {
            break;
        }
        let (txid, query) = {
            let mut rng = rand::thread_rng();
            let id: u16 = rng.gen();
            let nonce: u32 = rng.gen_range(100_000..999_999);
            let q = build_dns_query(id, &format!("diag-{nonce}.google.com"));
            (id, q)
        };
        let t0 = Instant::now();
        if sock.send_to(&query, &addr).await.is_err() {
            continue;
        }
        let deadline = t0 + Duration::from_secs(2);
        let mut buf = [0u8; 512];
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            let got = tokio::select! {
                _ = cancel.cancelled() => return None,
                r = tokio::time::timeout(remaining, sock.recv_from(&mut buf)) => r,
            };
            match got {
                Ok(Ok((len, _))) => {
                    if len >= 12 && buf[0] == (txid >> 8) as u8 && buf[1] == (txid & 0xff) as u8 {
                        times.push(t0.elapsed().as_secs_f64() * 1000.0);
                        break;
                    }
                    // Stale packet from prior sample -> keep waiting until this sample's deadline.
                }
                _ => break,
            }
        }
    }
    if times.is_empty() {
        None
    } else {
        let avg = times.iter().sum::<f64>() / times.len() as f64;
        Some((avg * 10.0).round() / 10.0)
    }
}

fn build_dns_query(txid: u16, domain: &str) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(64);
    pkt.extend_from_slice(&txid.to_be_bytes());
    pkt.extend_from_slice(&[0x01, 0x00]); // RD=1
    pkt.extend_from_slice(&[0x00, 0x01]); // QDCOUNT=1
    pkt.extend_from_slice(&[0x00, 0x00, 0x00, 0x00, 0x00, 0x00]);
    for label in domain.split('.') {
        pkt.push(label.len() as u8);
        pkt.extend_from_slice(label.as_bytes());
    }
    pkt.push(0x00);
    pkt.extend_from_slice(&[0x00, 0x01]); // TYPE A
    pkt.extend_from_slice(&[0x00, 0x01]); // CLASS IN
    pkt
}

pub fn compute_bloat_delta(loaded_ms: Option<f64>, idle_ms: Option<f64>) -> Option<f64> {
    match (loaded_ms, idle_ms) {
        (Some(l), Some(i)) => Some((((l - i).max(0.0)) * 10.0).round() / 10.0),
        _ => None,
    }
}

pub fn grade_bufferbloat(dl_bloat: Option<f64>, ul_bloat: Option<f64>) -> &'static str {
    let worst = match (dl_bloat, ul_bloat) {
        (Some(a), Some(b)) => a.max(b),
        (Some(a), None) => a,
        (None, Some(b)) => b,
        (None, None) => return "N/A",
    };
    if worst <= 15.0 {
        "A+"
    } else if worst <= 35.0 {
        "A"
    } else if worst <= 75.0 {
        "B"
    } else if worst <= 150.0 {
        "C"
    } else if worst <= 300.0 {
        "D"
    } else {
        "F"
    }
}

fn build_speed_client(proxy_url: Option<&str>, duration_s: u64) -> Result<Client, String> {
    let mut b = Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(duration_s + 5));
    if let Some(p) = proxy_url {
        let proxy = Proxy::all(p).map_err(|e| format!("Invalid proxy URL {p}: {e}"))?;
        b = b.proxy(proxy);
    } else {
        b = b.no_proxy();
    }
    b.build().map_err(|e| e.to_string())
}

async fn run_dl_stream(client: Client, duration_s: u64, cancel: CancellationToken) -> f64 {
    let resp = tokio::select! {
        _ = cancel.cancelled() => return 0.0,
        r = client.get("https://speed.cloudflare.com/__down?bytes=50000000").send() => match r {
            Ok(resp) if resp.status().is_success() => resp,
            _ => return 0.0,
        }
    };

    // Start timer only after TCP+TLS+TTFB completes so handshake doesn't bias throughput.
    let started = Instant::now();
    let deadline = started + Duration::from_secs(duration_s);
    let mut total_bytes: u64 = 0;

    let mut stream = resp.bytes_stream();
    while Instant::now() < deadline {
        tokio::select! {
            _ = cancel.cancelled() => return 0.0,
            chunk = tokio::time::timeout(Duration::from_secs(3), stream.next()) => match chunk {
                Ok(Some(Ok(bytes))) => total_bytes += bytes.len() as u64,
                _ => break,
            }
        }
    }
    if total_bytes == 0 {
        return 0.0;
    }
    let elapsed = started.elapsed().as_secs_f64().max(0.1);
    (total_bytes as f64) * 8.0 / elapsed / 1_000_000.0
}

/// Server-ACKed fixed-size POST upload stream (explicit Content-Length, zero fake buffered Mbps).
async fn run_ul_stream(client: Client, duration_s: u64, cancel: CancellationToken) -> f64 {
    // 128 KB chunks ensure even slow ~0.5 Mbps cellular uplinks complete cleanly before deadline.
    const CHUNK_BYTES: usize = 128 * 1024;
    let payload = Bytes::from(vec![0x5au8; CHUNK_BYTES]);
    let deadline = Instant::now() + Duration::from_secs(duration_s);
    let mut started: Option<Instant> = None;
    let mut acked_bytes: u64 = 0;

    while Instant::now() < deadline && !cancel.is_cancelled() {
        let remain = deadline.saturating_duration_since(Instant::now()) + Duration::from_secs(3);
        let req_start = Instant::now();
        let req = client
            .post("https://speed.cloudflare.com/__up")
            .header("Content-Type", "application/octet-stream")
            .header("Content-Length", CHUNK_BYTES)
            .body(payload.clone())
            .send();

        let res = tokio::select! {
            _ = cancel.cancelled() => return 0.0,
            r = tokio::time::timeout(remain, req) => r,
        };

        match res {
            Ok(Ok(resp)) if resp.status().is_success() => {
                // Consume body briefly so keep-alive socket returns cleanly to the pool.
                let _ = resp.bytes().await;
                if started.is_none() {
                    // Start clock on first completed chunk warmup so TCP+TLS setup does not
                    // systematically deflate upload throughput on high-RTT cellular links.
                    started = Some(req_start);
                }
                acked_bytes += CHUNK_BYTES as u64;
            }
            _ => break,
        }
    }

    if acked_bytes == 0 {
        return 0.0;
    }
    let elapsed = started
        .map(|s| s.elapsed().as_secs_f64())
        .unwrap_or(duration_s as f64)
        .max(0.1);
    (acked_bytes as f64) * 8.0 / elapsed / 1_000_000.0
}

pub async fn run_load_phase(
    direction: &str,
    streams: usize,
    duration_s: u64,
    proxy_url: Option<&str>,
    gateway_ip: &str,
    measure_latency: bool,
    cancel: &CancellationToken,
) -> (f64, PingStats, PingStats) {
    let Ok(client) = build_speed_client(proxy_url, duration_s) else {
        return (0.0, PingStats::default(), PingStats::default());
    };
    let ping_count = duration_s.saturating_sub(1).clamp(4, 12) as u32;
    let load_window_ms = duration_s.saturating_sub(2).max(2) * 1000;
    let load_interval_ms = (load_window_ms / ping_count.max(1) as u64).max(350);

    let mut handles = Vec::with_capacity(streams);
    for _ in 0..streams {
        let c = client.clone();
        let cc = cancel.clone();
        if direction == "DL" {
            handles.push(tokio::spawn(run_dl_stream(c, duration_s, cc)));
        } else {
            handles.push(tokio::spawn(run_ul_stream(c, duration_s, cc)));
        }
    }

    let (gw_stats, cf_stats) = if measure_latency {
        let gw_ip = gateway_ip.to_string();
        let cc_gw = cancel.clone();
        let gw_task = tokio::spawn(async move {
            tokio::select! {
                _ = cc_gw.cancelled() => return PingStats::default(),
                _ = tokio::time::sleep(Duration::from_secs(1)) => {}
            }
            run_ping_spaced(&gw_ip, ping_count, 1200, load_interval_ms, &cc_gw).await
        });

        let cc_cf = cancel.clone();
        let cf_task = tokio::spawn(async move {
            tokio::select! {
                _ = cc_cf.cancelled() => return PingStats::default(),
                _ = tokio::time::sleep(Duration::from_secs(1)) => {}
            }
            run_ping_spaced(CF_IP, ping_count, 1200, load_interval_ms, &cc_cf).await
        });

        let mut total_mbps = 0.0f64;
        for h in handles {
            if let Ok(v) = h.await {
                total_mbps += v;
            }
        }
        return (
            (total_mbps * 100.0).round() / 100.0,
            gw_task.await.unwrap_or_default(),
            cf_task.await.unwrap_or_default(),
        );
    } else {
        (PingStats::default(), PingStats::default())
    };

    let mut total_mbps = 0.0f64;
    for h in handles {
        if let Ok(v) = h.await {
            total_mbps += v;
        }
    }
    ((total_mbps * 100.0).round() / 100.0, gw_stats, cf_stats)
}

fn wifi_bw_label(code: &str) -> &str {
    match code {
        "0" => "20 MHz",
        "1" => "40 MHz",
        "2" => "20/40 MHz",
        "3" => "80 MHz",
        other => other,
    }
}

fn wifi_mode_label(code: &str) -> &str {
    match code {
        "0" => "11b/g",
        "1" => "11b",
        "4" => "11g",
        "6" => "11n",
        "9" => "11b/g/n",
        "14" => "11a/n/ac",
        "16" => "11b/g/n/ax (Wi-Fi 6)",
        "17" => "11a/n/ac/ax (Wi-Fi 6)",
        other => other,
    }
}

fn wifi_txpwr_label(code: &str) -> &str {
    match code {
        "0" => "Low (25%)",
        "1" => "Medium (50%)",
        "2" => "High (100%)",
        other => other,
    }
}

fn format_lock_desc(bands_4g: &[String]) -> String {
    if bands_4g.is_empty() {
        "FULL".to_string()
    } else {
        let inner = bands_4g
            .iter()
            .map(|b| format!("'{b}'"))
            .collect::<Vec<_>>()
            .join(", ");
        format!("4G:[{inner}]")
    }
}

#[allow(clippy::too_many_arguments)]
pub async fn run_full_measurement<F>(
    label: &str,
    note: &str,
    snap: &ubus::ModemSnapshot,
    gateway_ip: &str,
    secondary_label: &str,
    secondary_ip: &str,
    include_dns: bool,
    with_proxy: bool,
    proxy_url: &str,
    cancel: &CancellationToken,
    emit: &F,
) -> Value
where
    F: Fn(String) + Send + Sync,
{
    let pc = platform::get_pc_link_info().await;
    let wf = if pc.link_type == "wifi" {
        platform::get_wifi_interface_info().await
    } else {
        Default::default()
    };
    let scan = if wf.connected {
        platform::scan_wifi_networks(&wf.bssid, wf.channel).await
    } else {
        Default::default()
    };
    let wlan_ev = if wf.connected {
        platform::get_recent_wlan_events(24).await
    } else {
        Default::default()
    };
    let match_mac = if !wf.mac.is_empty() { &wf.mac } else { &pc.mac };
    let r_client = ubus::match_router_client(&snap.ue, match_mac, "");
    let router_clients = ubus::list_router_clients(&snap.ue).len();

    let rf = ubus::extract_cellular_rf(snap);
    let rat_mode = snap
        .net_way
        .get("ratMode")
        .map(|v| match v {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        })
        .unwrap_or_default();
    let lock = ubus::parse_cell_lock_state(&snap.cell_lock);
    let lock_desc = format_lock_desc(&lock.bands_4g);

    let gw_ping = run_ping(gateway_ip, 15, 1000, cancel).await;
    let cf_ping = run_ping(CF_IP, 15, 1500, cancel).await;
    let sec_ping = run_ping(secondary_ip, 12, 1500, cancel).await;

    let (dns_8888, dns_1111, dns_gw) = if include_dns && !cancel.is_cancelled() {
        emit("Checking DNS response speed...".into());
        (
            bench_dns(GOOGLE_IP, 4, cancel).await,
            bench_dns(CF_IP, 4, cancel).await,
            bench_dns(gateway_ip, 4, cancel).await,
        )
    } else {
        (None, None, None)
    };

    if cancel.is_cancelled() {
        return json!({
            "timestamp": Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
            "label": label,
            "note": note,
            "connected": false
        });
    }

    emit("Testing download & upload speed and lag under load...".into());
    let (dl_mbps, gw_dl_load, cf_dl_load) =
        run_load_phase("DL", 4, 8, None, gateway_ip, true, cancel).await;
    tokio::select! {
        _ = cancel.cancelled() => {}
        _ = tokio::time::sleep(Duration::from_secs(2)) => {}
    }
    let (ul_mbps, gw_ul_load, cf_ul_load) =
        run_load_phase("UL", 4, 8, None, gateway_ip, true, cancel).await;

    let (proxy_dl_mbps, proxy_ul_mbps) = if with_proxy && !proxy_url.is_empty() && !cancel.is_cancelled() {
        emit(format!("  [4/4] Measuring throughput through Custom Proxy ({proxy_url})..."));
        tokio::select! {
            _ = cancel.cancelled() => (None, None),
            _ = tokio::time::sleep(Duration::from_secs(1)) => {
                let (pdl, _, _) = run_load_phase("DL", 2, 6, Some(proxy_url), gateway_ip, false, cancel).await;
                let (pul, _, _) = run_load_phase("UL", 2, 6, Some(proxy_url), gateway_ip, false, cancel).await;
                (Some(pdl), Some(pul))
            }
        }
    } else {
        (None, None)
    };

    let dl_bloat = compute_bloat_delta(cf_dl_load.avg_ms, cf_ping.avg_ms);
    let ul_bloat = compute_bloat_delta(cf_ul_load.avg_ms, cf_ping.avg_ms);
    let gw_dl_bloat = compute_bloat_delta(gw_dl_load.avg_ms, gw_ping.avg_ms);
    let gw_ul_bloat = compute_bloat_delta(gw_ul_load.avg_ms, gw_ping.avg_ms);
    let bloat_grade = grade_bufferbloat(dl_bloat, ul_bloat);

    let r_rssi = r_client.as_ref().and_then(|c| c.rssi_avg_dbm);
    let asym = match (wf.rssi_dbm, r_rssi) {
        (Some(p), Some(r)) => Some(((p as f64 - r) * 10.0).round() / 10.0),
        _ => None,
    };

    let g2 = snap.wifi_adv.get("2.4G");
    let rec = json!({
        "timestamp": Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
        "label": label,
        "note": note,
        "connected": true,
        "link_type": pc.link_type,
        "pc_iface": pc.iface,
        "pc_link_speed": pc.speed,
        "pc_dns": pc.dns,
        "pc_ipv6": pc.ipv6,
        "pc_rx_errors": pc.rx_err,
        "pc_tx_errors": pc.tx_err,
        "is_usb_tether": pc.is_usb_tether,
        "wifi_band": wf.band,
        "wifi_channel": wf.channel,
        "wifi_radio": wf.radio_type,
        "wifi_rx_mbps": wf.rx_rate_mbps,
        "wifi_tx_mbps": wf.tx_rate_mbps,
        "wifi_signal_pct": wf.signal_pct,
        "wifi_pc_rssi_dbm": wf.rssi_dbm,
        "router_rssi_avg_dbm": r_rssi,
        "router_rssi_raw": r_client.as_ref().map(|c| c.rssi_raw.clone()).unwrap_or_default(),
        "wifi_asymmetry_db": asym,
        "router_chain_spread_db": r_client.as_ref().and_then(|c| c.chain_spread_db),
        "wifi_neighbor_aps": scan.neighbor_bssids,
        "wifi_overlap_aps": scan.competing_overlap_2g,
        "wifi_util_pct": scan.active_ch_util_pct,
        "wifi_cleanest_2g": scan.cleanest_2g_channels,
        "wifi_disc_24h": wlan_ev.disc,
        "wifi_fail_24h": wlan_ev.fail,
        "router_clients": router_clients,
        "router_2g_ch_cfg": g2.and_then(|x| x.get("channel")).cloned(),
        "router_2g_bw_cfg": g2.and_then(|x| x.get("band_width")).cloned(),
        "rat_mode": rat_mode,
        "lock_config": lock_desc,
        "net_type": rf.net_type,
        "serving_band": rf.serving_band,
        "combo_band": rf.combo_band,
        "dl_bw": rf.dl_bw,
        "arfcn": rf.arfcn,
        "pci": rf.pci,
        "ta": rf.ta,
        "endc_5g": rf.endc,
        "rsrp_dbm": rf.rsrp_dbm,
        "rsrq_db": rf.rsrq_db,
        "sinr_db": rf.sinr_db,
        "sinr_source": rf.sinr_source,
        "cqi": rf.cqi,
        "gw_avg_ms": gw_ping.avg_ms,
        "gw_max_ms": gw_ping.max_ms,
        "gw_jitter_ms": gw_ping.jitter_ms,
        "gw_loss_pct": gw_ping.loss_pct,
        "cf_idle_avg_ms": cf_ping.avg_ms,
        "cf_idle_p95_ms": cf_ping.p95_ms,
        "cf_idle_max_ms": cf_ping.max_ms,
        "cf_idle_jitter_ms": cf_ping.jitter_ms,
        "cf_idle_loss_pct": cf_ping.loss_pct,
        "secondary_ping_label": secondary_label,
        "secondary_ping_ip": secondary_ip,
        "secondary_avg_ms": sec_ping.avg_ms,
        "secondary_p95_ms": sec_ping.p95_ms,
        "secondary_max_ms": sec_ping.max_ms,
        "secondary_jitter_ms": sec_ping.jitter_ms,
        "secondary_loss_pct": sec_ping.loss_pct,
        "dns_8888_ms": dns_8888,
        "dns_1111_ms": dns_1111,
        "dns_gw_ms": dns_gw,
        "dl_mbps": dl_mbps,
        "ul_mbps": ul_mbps,
        "dl_loaded_avg_ms": cf_dl_load.avg_ms,
        "dl_loaded_max_ms": cf_dl_load.max_ms,
        "dl_loaded_jitter_ms": cf_dl_load.jitter_ms,
        "gw_dl_loaded_avg_ms": gw_dl_load.avg_ms,
        "gw_dl_loaded_jitter_ms": gw_dl_load.jitter_ms,
        "ul_loaded_avg_ms": cf_ul_load.avg_ms,
        "ul_loaded_max_ms": cf_ul_load.max_ms,
        "ul_loaded_jitter_ms": cf_ul_load.jitter_ms,
        "gw_ul_loaded_avg_ms": gw_ul_load.avg_ms,
        "gw_ul_loaded_jitter_ms": gw_ul_load.jitter_ms,
        "dl_bloat_ms": dl_bloat,
        "ul_bloat_ms": ul_bloat,
        "gw_dl_bloat_ms": gw_dl_bloat,
        "gw_ul_bloat_ms": gw_ul_bloat,
        "bloat_grade": bloat_grade,
        "proxy_dl_mbps": proxy_dl_mbps,
        "proxy_ul_mbps": proxy_ul_mbps,
    });

    emit(format!(
        "[OK] {} | {} ({}/PCI {}) | RSRP {} dBm · SINR {} dB · CQI {}",
        label,
        if rf.combo_band.is_empty() { "?" } else { &rf.combo_band },
        if rf.arfcn.is_empty() { "?" } else { &rf.arfcn },
        if rf.pci.is_empty() { "?" } else { &rf.pci },
        fmt_opt_f(rf.rsrp_dbm, 0),
        fmt_opt_f(rf.sinr_db, 1),
        rf.cqi.map(|c| c.to_string()).unwrap_or_else(|| "—".into()),
    ));
    emit(format!(
        "  Idle Ping    : GW {} ms (jit {}) | 1.1.1.1 {} ms ({}% loss) | {} {} ms",
        fmt_opt_f(gw_ping.avg_ms, 1),
        fmt_opt_f(gw_ping.jitter_ms, 1),
        fmt_opt_f(cf_ping.avg_ms, 1),
        cf_ping.loss_pct,
        secondary_label,
        fmt_opt_f(sec_ping.avg_ms, 1),
    ));
    emit(format!(
        "  Under DL Load: {:.2} Mbps | GW {} ms (+{} ms) | WAN {} ms (+{} ms, jit {} ms)",
        dl_mbps,
        fmt_opt_f(gw_dl_load.avg_ms, 1),
        fmt_opt_f(gw_dl_bloat, 0),
        fmt_opt_f(cf_dl_load.avg_ms, 1),
        fmt_opt_f(dl_bloat, 0),
        fmt_opt_f(cf_dl_load.jitter_ms, 1),
    ));
    emit(format!(
        "  Under UL Load: {:.2} Mbps | GW {} ms (+{} ms) | WAN {} ms (+{} ms, jit {} ms)",
        ul_mbps,
        fmt_opt_f(gw_ul_load.avg_ms, 1),
        fmt_opt_f(gw_ul_bloat, 0),
        fmt_opt_f(cf_ul_load.avg_ms, 1),
        fmt_opt_f(ul_bloat, 0),
        fmt_opt_f(cf_ul_load.jitter_ms, 1),
    ));
    emit(format!(
        "  Bloat Grade  : {} | Clients: {} | DNS (ms): 8.8.8.8={} / 1.1.1.1={} / Router={}",
        bloat_grade,
        router_clients,
        fmt_opt_f(dns_8888, 1),
        fmt_opt_f(dns_1111, 1),
        fmt_opt_f(dns_gw, 1),
    ));
    if let (Some(pdl), Some(pul)) = (proxy_dl_mbps, proxy_ul_mbps) {
        emit(format!("  Custom Proxy : DL {pdl:.2} Mbps | UL {pul:.2} Mbps"));
    }
    rec
}

#[allow(clippy::too_many_arguments)]
pub async fn run_quick_test<F>(
    ubus: Option<&UbusClient>,
    fallback_gw: Option<&str>,
    paths: &AppPaths,
    note: &str,
    secondary_label: &str,
    secondary_ip: &str,
    with_proxy: bool,
    proxy_url: &str,
    cancel: &CancellationToken,
    emit: F,
) -> Result<Option<QuickTestResultEvent>, String>
where
    F: Fn(String) + Send + Sync,
{
    let gw = resolve_gateway_ip(fallback_gw).await;
    emit(format!("Starting Quick Test ({note})..."));
    emit(format!("[tech] Active gateway target: {gw}"));

    let snap = if let Some(client) = ubus {
        match client.get_modem_snapshot(true).await {
            Ok(s) => {
                if !s.errors.is_empty() {
                    emit(format!("[tech] Partial modem telemetry errors: {:?}", s.errors));
                }
                s
            }
            Err(e) => {
                emit(format!("[tech] Modem optional telemetry skipped: {e}"));
                ubus::ModemSnapshot::default()
            }
        }
    } else {
        ubus::ModemSnapshot::default()
    };

    emit(format!(
        "Measuring idle ping (Local router → Internet → {secondary_label})..."
    ));
    let rec = run_full_measurement(
        "quick",
        note,
        &snap,
        &gw,
        secondary_label,
        secondary_ip,
        true,
        with_proxy,
        proxy_url,
        cancel,
        &emit,
    )
    .await;
    if cancel.is_cancelled() {
        emit("Quick Test cancelled.".into());
        return Ok(None);
    }

    let gw_stats = PingStats {
        avg_ms: rec.get("gw_avg_ms").and_then(|v| v.as_f64()),
        max_ms: rec.get("gw_max_ms").and_then(|v| v.as_u64()).map(|v| v as u32),
        jitter_ms: rec.get("gw_jitter_ms").and_then(|v| v.as_f64()),
        loss_pct: rec.get("gw_loss_pct").and_then(|v| v.as_f64()).unwrap_or(0.0),
        ..Default::default()
    };
    let wan_stats = PingStats {
        avg_ms: rec.get("cf_idle_avg_ms").and_then(|v| v.as_f64()),
        max_ms: rec.get("cf_idle_max_ms").and_then(|v| v.as_u64()).map(|v| v as u32),
        jitter_ms: rec.get("cf_idle_jitter_ms").and_then(|v| v.as_f64()),
        loss_pct: rec.get("cf_idle_loss_pct").and_then(|v| v.as_f64()).unwrap_or(0.0),
        ..Default::default()
    };
    let dl_bloat = rec.get("dl_bloat_ms").and_then(|v| v.as_f64());
    let ul_bloat = rec.get("ul_bloat_ms").and_then(|v| v.as_f64());
    let gw_dl_bloat = rec.get("gw_dl_bloat_ms").and_then(|v| v.as_f64());
    let gw_ul_bloat = rec.get("gw_ul_bloat_ms").and_then(|v| v.as_f64());
    let bloat_grade = rec
        .get("bloat_grade")
        .and_then(|v| v.as_str())
        .unwrap_or("N/A")
        .to_string();
    let dl_mbps = rec.get("dl_mbps").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let ul_mbps = rec.get("ul_mbps").and_then(|v| v.as_f64()).unwrap_or(0.0);

    let verdicts = diagnostics::evaluate_bench_verdicts_full(
        &gw_stats,
        &wan_stats,
        Some(dl_mbps),
        Some(ul_mbps),
        dl_bloat,
        ul_bloat,
        gw_dl_bloat,
        gw_ul_bloat,
        &bloat_grade,
    );

    if let Some(warn) = history::append_benchmark_records(paths, std::slice::from_ref(&rec))? {
        emit(format!("[warn] {warn}"));
    }
    emit("[OK] Quick Test finished and saved to History.".into());
    emit(format!("[tech] Saved record to {}", paths.history_json.display()));

    Ok(Some(QuickTestResultEvent {
        timestamp: rec
            .get("timestamp")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string(),
        note: note.to_string(),
        dl_mbps,
        ul_mbps,
        gw_avg_ms: gw_stats.avg_ms,
        wan_avg_ms: wan_stats.avg_ms,
        dl_bloat_ms: dl_bloat,
        ul_bloat_ms: ul_bloat,
        bloat_grade,
        verdicts,
    }))
}

pub async fn resolve_gateway_ip(fallback: Option<&str>) -> String {
    if let Some(gw) = platform::get_default_gateway_ip().await {
        if !gw.is_empty() {
            return gw;
        }
    }
    if let Some(fb) = fallback {
        let trimmed = fb.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    CF_IP.to_string()
}

pub async fn run_wifi_scan_only() -> WifiScanOnlyResult {
    let wf = platform::get_wifi_interface_info().await;
    let scan = if wf.connected {
        platform::scan_wifi_networks(&wf.bssid, wf.channel).await
    } else {
        Default::default()
    };
    let channel_map = diagnostics::build_channel_map(&scan, &wf);
    let ev = if wf.connected {
        platform::get_recent_wlan_events(24).await
    } else {
        Default::default()
    };
    let verdicts = diagnostics::evaluate_wifi_verdicts(&wf, &scan, &ev, None, None, None);
    WifiScanOnlyResult {
        timestamp: Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
        interface: wf,
        channel_map,
        verdicts,
    }
}

pub async fn run_wifi_check<F>(
    ubus: Option<&UbusClient>,
    fallback_gw: Option<&str>,
    paths: &AppPaths,
    cancel: &CancellationToken,
    emit: F,
) -> Result<Option<WifiCheckResultEvent>, String>
where
    F: Fn(String) + Send + Sync,
{
    let gw_ip = resolve_gateway_ip(fallback_gw).await;
    emit("Scanning active Wi-Fi connection & nearby channels...".into());
    let pc = platform::get_pc_link_info().await;
    let wf = platform::get_wifi_interface_info().await;
    if !wf.connected {
        let hint = if pc.is_usb_tether {
            " (USB phone tether active — switch Signal Finder to USB Phone)"
        } else {
            ""
        };
        emit(format!(
            "Wi-Fi is currently not connected. Active link: {} ({}){hint}",
            pc.iface, pc.link_type
        ));
        return Ok(None);
    }
    let scan = platform::scan_wifi_networks(&wf.bssid, wf.channel).await;

    emit("Checking recent Wi-Fi disconnects (24h)...".into());
    let ev = platform::get_recent_wlan_events(24).await;

    let mut r_client = None;
    let mut wifi_adv = Value::Null;
    if let Some(client) = ubus {
        emit("[tech] Querying optional modem Wi-Fi telemetry...".into());
        match client.get_modem_snapshot(true).await {
            Ok(snap) => {
                if !snap.errors.is_empty() {
                    emit(format!("[tech] Partial modem telemetry errors: {:?}", snap.errors));
                }
                let mac = if !wf.mac.is_empty() { &wf.mac } else { &pc.mac };
                r_client = ubus::match_router_client(&snap.ue, mac, "");
                wifi_adv = snap.wifi_adv;
            }
            Err(e) => emit(format!("[tech] Optional modem Wi-Fi query skipped: {e}")),
        }
    }

    if cancel.is_cancelled() {
        emit("Wi-Fi Check cancelled.".into());
        return Ok(None);
    }

    emit("Checking local router response (20 pings)...".into());
    emit(format!("[tech] Gateway target: {gw_ip}"));
    let gw = run_ping(&gw_ip, 20, 1000, cancel).await;
    if cancel.is_cancelled() {
        emit("Wi-Fi Check cancelled.".into());
        return Ok(None);
    }

    let pc_rssi = wf.rssi_dbm;
    let r_rssi = r_client.as_ref().and_then(|c| c.rssi_avg_dbm);
    let asym = match (pc_rssi, r_rssi) {
        (Some(p), Some(r)) => Some(((p as f64 - r) * 10.0).round() / 10.0),
        _ => None,
    };
    let spread = r_client.as_ref().and_then(|c| c.chain_spread_db);
    let r_raw = r_client
        .as_ref()
        .map(|c| c.rssi_raw.as_str())
        .unwrap_or("");
    let channel_map = diagnostics::build_channel_map(&scan, &wf);
    let verdicts = diagnostics::evaluate_wifi_verdicts_detailed(
        &wf,
        &scan,
        &ev,
        Some(&gw),
        &diagnostics::WifiVerdictExtra {
            asym_db: asym,
            chain_spread_db: spread,
            router_rssi_avg_dbm: r_rssi,
            router_rssi_raw: r_raw,
        },
    );

    emit(format!(
        "[OK] Wi-Fi Check: {} · Ch {} · {} dBm · RX/TX {}/{} Mbps",
        if wf.band.is_empty() { "Wi-Fi" } else { &wf.band },
        fmt_opt_u(wf.channel),
        pc_rssi.map(|x| x.to_string()).unwrap_or_else(|| "—".into()),
        fmt_opt_f(wf.rx_rate_mbps, 0),
        fmt_opt_f(wf.tx_rate_mbps, 0),
    ));
    emit(format!(
        "  Local Ping: {} ms avg (jitter {} ms, loss {}%) · 24h drops: {}",
        fmt_opt_f(gw.avg_ms, 1),
        fmt_opt_f(gw.jitter_ms, 1),
        gw.loss_pct,
        ev.disc,
    ));
    if scan.scan_available {
        emit(format!(
            "  Nearby networks: {} · Same ch: {} · Overlap: {} · Cleanest 2.4 GHz: {:?}",
            scan.neighbor_bssids,
            scan.competing_same_ch,
            scan.competing_overlap_2g,
            scan.cleanest_2g_channels
        ));
    } else {
        emit("  Nearby scan unavailable (check OS Wi-Fi / Location permissions).".into());
    }
    emit(format!("[tech] Adapter: {} ({})", wf.description, wf.name));
    emit(format!("[tech] BSSID: {} | Packet Errors RX={} TX={} Drop={} / {}",
        if wf.bssid.is_empty() { "?" } else { &wf.bssid },
        pc.rx_err, pc.tx_err, pc.rx_disc, pc.tx_disc
    ));
    if let Some(rc) = &r_client {
        emit(format!(
            "[tech] Router RSSI: {} dBm avg (chains: {}) | Rate: {}/{} Mbps | Asym={} dB | Spread={} dB",
            fmt_opt_f(rc.rssi_avg_dbm, 1),
            rc.rssi_raw,
            fmt_opt_f(rc.dl_rate, 0),
            fmt_opt_f(rc.ul_rate, 0),
            fmt_opt_f(asym, 1),
            spread.map(|x| x.to_string()).unwrap_or_else(|| "—".into()),
        ));
    }
    if let Some(g2) = wifi_adv.get("2.4G") {
        let ch_raw = g2.get("channel").and_then(|v| v.as_str()).unwrap_or("?");
        let ch_lbl = if ch_raw == "0" { "Auto".to_string() } else { format!("Ch {ch_raw}") };
        let bw = wifi_bw_label(g2.get("band_width").and_then(|v| v.as_str()).unwrap_or("?"));
        let md = wifi_mode_label(g2.get("wireless_mode").and_then(|v| v.as_str()).unwrap_or("?"));
        let pw = wifi_txpwr_label(wifi_adv.get("trans_power").and_then(|v| v.as_str()).unwrap_or("?"));
        let wmm = if wifi_adv.get("wmm_state").and_then(|v| v.as_str()) == Some("1") { "ON" } else { "OFF" };
        emit(format!("[tech] Modem 2.4G Cfg: {ch_lbl} | BW={bw} | Mode={md} | TXPower={pw} | WMM={wmm}"));
    }
    for item in &ev.recent {
        emit(format!("[tech] WLAN Event: {} | {} | {}", item.time, item.id, item.reason));
    }

    let ts = Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    let rec = json!({
        "timestamp": ts,
        "label": "wifi_check",
        "link_type": "wifi",
        "wifi_channel": wf.channel,
        "wifi_rx_mbps": wf.rx_rate_mbps,
        "wifi_tx_mbps": wf.tx_rate_mbps,
        "wifi_pc_rssi_dbm": pc_rssi,
        "router_rssi_avg_dbm": r_rssi,
        "router_rssi_raw": r_client.as_ref().map(|c| c.rssi_raw.clone()).unwrap_or_default(),
        "wifi_asymmetry_db": asym,
        "router_chain_spread_db": spread,
        "wifi_util_pct": scan.active_ch_util_pct,
        "wifi_scan_available": scan.scan_available,
        "wifi_disc_24h": ev.disc,
        "wifi_fail_24h": ev.fail,
        "wifi_recent_events": ev.recent,
        "gw_avg_ms": gw.avg_ms,
        "gw_max_ms": gw.max_ms,
        "gw_jitter_ms": gw.jitter_ms,
        "gw_loss_pct": gw.loss_pct,
    });
    history::append_jsonl(paths, &rec);

    Ok(Some(WifiCheckResultEvent {
        timestamp: ts,
        interface: wf,
        channel_map,
        gw_ping: gw,
        drops_24h: ev.disc,
        fail_24h: ev.fail,
        router_rssi_avg_dbm: r_rssi,
        asym_db: asym,
        chain_spread_db: spread,
        verdicts,
    }))
}

#[allow(clippy::too_many_arguments)]
pub async fn run_band_sweep<F>(
    ubus: &UbusClient,
    paths: &AppPaths,
    bands_arg: &str,
    note: &str,
    secondary_label: &str,
    secondary_ip: &str,
    with_proxy: bool,
    proxy_url: &str,
    cancel: &CancellationToken,
    emit: F,
) -> Result<(), String>
where
    F: Fn(String) + Send + Sync,
{
    let bands: Vec<String> = if bands_arg.eq_ignore_ascii_case("all") {
        ALL_LTE_BANDS.iter().map(|s| s.to_string()).collect()
    } else {
        bands_arg
            .split(',')
            .map(|s| s.trim().to_uppercase())
            .filter(|s| !s.is_empty())
            .collect()
    };

    let gw = ubus.modem_ip().await;
    let orig = ubus.get_modem_snapshot(true).await.map_err(|e| e.to_string())?;
    if orig.errors.contains_key("net_way")
        || orig.errors.contains_key("cell_lock")
        || orig.net_way.is_null()
        || orig.cell_lock.is_null()
    {
        return Err(format!(
            "Aborting sweep: could not read current RAT/band-lock state for safe rollback (errors={:?}).",
            orig.errors
        ));
    }
    let orig_rat = orig
        .net_way
        .get("ratMode")
        .map(|v| v.as_str().map(|s| s.to_string()).unwrap_or_else(|| v.to_string()))
        .unwrap_or_else(|| "21".to_string());
    let orig_lock = ubus::parse_cell_lock_state(&orig.cell_lock);

    emit(format!("=== Starting Band Sweep (note='{note}', bands={bands:?}) ==="));
    emit(format!(
        "Saved rollback state: ratMode={orig_rat}, state={}, 4G={:?}, 5G={:?}",
        orig_lock.state, orig_lock.bands_4g, orig_lock.bands_5g
    ));

    let rec0 = run_full_measurement(
        "sweep_baseline",
        note,
        &orig,
        &gw,
        secondary_label,
        secondary_ip,
        false,
        with_proxy,
        proxy_url,
        cancel,
        &emit,
    )
    .await;
    if !cancel.is_cancelled() {
        if let Err(e) = history::append_benchmark_records(paths, &[rec0]) {
            emit(format!("[warn] History save error: {e}"));
        }
    }

    for (lbl, rat) in [("sweep_4G_Only_FULL", "3"), ("sweep_5G_NSA_FULL", "19")] {
        if cancel.is_cancelled() {
            break;
        }
        emit(format!("Testing {lbl}..."));
        match ubus.get_sid(true, None).await {
            Ok(sid) => {
                if let Err(e) = ubus.set_band_lock(&sid, "FULL", &[], &[]).await {
                    emit(format!("[ERROR] {lbl}: set_band_lock failed: {e}"));
                    continue;
                }
                if let Err(e) = ubus.set_rat_mode(&sid, rat).await {
                    emit(format!("[ERROR] {lbl}: set_rat_mode failed: {e}"));
                    continue;
                }
            }
            Err(e) => {
                emit(format!("[ERROR] {lbl}: login failed: {e}"));
                continue;
            }
        }
        let rec = if let Some(snap) = ubus.wait_for_wan(None, 26, true, cancel).await {
            run_full_measurement(
                lbl,
                note,
                &snap,
                &gw,
                secondary_label,
                secondary_ip,
                false,
                with_proxy,
                proxy_url,
                cancel,
                &emit,
            )
            .await
        } else if cancel.is_cancelled() {
            break;
        } else {
            emit(format!("{lbl}: NO WAN"));
            json!({ "timestamp": Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(), "label": lbl, "note": note, "rat_mode": rat, "lock_config": "FULL", "connected": false })
        };
        if !cancel.is_cancelled() {
            if let Err(e) = history::append_benchmark_records(paths, &[rec]) {
                emit(format!("[warn] History save error: {e}"));
            }
        }
    }

    if !cancel.is_cancelled() {
        if let Ok(sid) = ubus.get_sid(true, None).await {
            if let Err(e) = ubus.set_rat_mode(&sid, "3").await {
                emit(format!("[warn] Failed setting 4G Only before single-band probes: {e}"));
            }
        }
        tokio::select! {
            _ = cancel.cancelled() => {}
            _ = tokio::time::sleep(Duration::from_secs(3)) => {}
        }
    }

    let mut working: Vec<Value> = Vec::new();
    for b in &bands {
        if cancel.is_cancelled() {
            break;
        }
        let lbl = format!("sweep_Band_{b}");
        emit(format!("Probing {lbl}..."));
        match ubus.get_sid(true, None).await {
            Ok(sid) => {
                if let Err(e) = ubus.set_band_lock(&sid, "multi_band", std::slice::from_ref(b), &[]).await {
                    emit(format!("[ERROR] {lbl}: set_band_lock failed: {e}"));
                    continue;
                }
            }
            Err(e) => {
                emit(format!("[ERROR] {lbl}: login failed: {e}"));
                continue;
            }
        }
        let rec = if let Some(snap) = ubus.wait_for_wan(Some(std::slice::from_ref(b)), 20, true, cancel).await {
            let r = run_full_measurement(
                &lbl,
                note,
                &snap,
                &gw,
                secondary_label,
                secondary_ip,
                false,
                with_proxy,
                proxy_url,
                cancel,
                &emit,
            )
            .await;
            working.push(r.clone());
            r
        } else if cancel.is_cancelled() {
            break;
        } else {
            emit(format!("{lbl}: NO SIGNAL / NO WAN"));
            json!({ "timestamp": Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(), "label": lbl, "note": note, "rat_mode": "3", "lock_config": format_lock_desc(std::slice::from_ref(b)), "connected": false })
        };
        if !cancel.is_cancelled() {
            if let Err(e) = history::append_benchmark_records(paths, &[rec]) {
                emit(format!("[warn] History save error: {e}"));
            }
        }
    }

    if !cancel.is_cancelled() && working.len() >= 2 {
        working.sort_by(|a, b| {
            let score = |r: &Value| -> f64 {
                r.get("dl_mbps").and_then(|v| v.as_f64()).unwrap_or(0.0)
                    + 1.5 * r.get("ul_mbps").and_then(|v| v.as_f64()).unwrap_or(0.0)
                    - 0.5 * r.get("cf_idle_avg_ms").and_then(|v| v.as_f64()).unwrap_or(100.0)
            };
            score(b).partial_cmp(&score(a)).unwrap_or(std::cmp::Ordering::Equal)
        });
        let mut top: Vec<String> = Vec::new();
        for r in &working {
            if let Some(sb) = r.get("serving_band").and_then(|v| v.as_str()) {
                if !sb.is_empty() && !top.iter().any(|x| x == sb) {
                    top.push(sb.to_string());
                }
            }
            if top.len() >= 3 {
                break;
            }
        }
        let mut combos: Vec<Vec<String>> = Vec::new();
        for i in 0..top.len() {
            for j in (i + 1)..top.len() {
                combos.push(vec![top[i].clone(), top[j].clone()]);
            }
        }
        if top.len() >= 3 {
            combos.push(top);
        }
        for combo in combos {
            if cancel.is_cancelled() {
                break;
            }
            let lbl = format!("sweep_CA_{}", combo.join("+"));
            emit(format!("Testing {lbl}..."));
            match ubus.get_sid(true, None).await {
                Ok(sid) => {
                    if let Err(e) = ubus.set_band_lock(&sid, "multi_band", &combo, &[]).await {
                        emit(format!("[ERROR] {lbl}: set_band_lock failed: {e}"));
                        continue;
                    }
                }
                Err(e) => {
                    emit(format!("[ERROR] {lbl}: login failed: {e}"));
                    continue;
                }
            }
            let rec = if let Some(snap) = ubus.wait_for_wan(Some(&combo), 24, true, cancel).await {
                run_full_measurement(
                    &lbl,
                    note,
                    &snap,
                    &gw,
                    secondary_label,
                    secondary_ip,
                    false,
                    with_proxy,
                    proxy_url,
                    cancel,
                    &emit,
                )
                .await
            } else if cancel.is_cancelled() {
                break;
            } else {
                emit(format!("{lbl}: NO WAN"));
                json!({ "timestamp": Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(), "label": lbl, "note": note, "rat_mode": "3", "lock_config": format_lock_desc(&combo), "connected": false })
            };
            if !cancel.is_cancelled() {
                if let Err(e) = history::append_benchmark_records(paths, &[rec]) {
                    emit(format!("[warn] History save error: {e}"));
                }
            }
        }
    }

    // Guaranteed rollback with retries (fresh uncancelled token) even when stopped early or quitting.
    emit(format!(
        "Restoring original modem state: ratMode={orig_rat}, state={}, 4G={:?}...",
        orig_lock.state, orig_lock.bands_4g
    ));
    let rb_cancel = CancellationToken::new();
    let mut rpc_ok = false;
    for attempt in 1..=3 {
        match ubus.get_sid(true, None).await {
            Ok(sid) => {
                let b_res = ubus
                    .set_band_lock(&sid, &orig_lock.state, &orig_lock.bands_4g, &orig_lock.bands_5g)
                    .await;
                let r_res = ubus.set_rat_mode(&sid, &orig_rat).await;
                if b_res.is_ok() && r_res.is_ok() {
                    rpc_ok = true;
                    break;
                }
                emit(format!("[warn] Rollback attempt {attempt}/3 error: lock={b_res:?} rat={r_res:?}"));
            }
            Err(e) => emit(format!("[warn] Rollback login attempt {attempt}/3 failed: {e}")),
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }

    if rpc_ok {
        let restored = ubus.wait_for_wan(None, 30, false, &rb_cancel).await.is_some();
        if restored {
            emit("[OK] Rollback WAN restored cleanly.".into());
        } else {
            emit("[WARN] Rollback applied, but WAN did not respond within 30s.".into());
        }
    } else {
        emit("[ERROR] Rollback RPCs failed after 3 attempts! Select 'Auto (FULL)' to recover.".into());
    }
    emit("=== Band Sweep complete. ===".into());
    Ok(())
}
