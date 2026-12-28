use crate::config::{atomic_write_text, AppPaths};
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

const MAX_RING_SAMPLES: usize = 120;
const MAX_STORED_INCIDENTS: usize = 500;
static INCIDENT_SEQ: AtomicU64 = AtomicU64::new(1);
static INCIDENTS_FILE_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LagIncident {
    pub id: String,
    pub timestamp: String,
    /// "drop" | "spike" | "wifi_disconnect"
    pub kind: String,
    /// "local_wifi" | "local_lan" | "isp" | "unknown"
    pub cause: String,
    pub duration_s: u32,
    pub peak_ms: Option<u32>,
    pub baseline_ms: Option<f64>,
    pub gw_ms: Option<u32>,
    pub rssi_dbm: Option<i32>,
    pub rssi_delta_db: Option<i32>,
}

#[derive(Debug, Clone)]
pub struct MonitorSample {
    pub timestamp: String,
    pub gw_ms: Option<u32>,
    pub wan_ms: Option<u32>,
    pub wifi_connected: bool,
    pub rssi_dbm: Option<i32>,
    pub is_wifi_link: bool,
}

#[derive(Debug, Default)]
pub struct LagMonitorState {
    samples: VecDeque<MonitorSample>,
    /// Healthy WAN RTT samples only, so prolonged spikes cannot poison the rolling baseline.
    baseline_samples: VecDeque<u32>,
    was_wifi_connected: Option<bool>,
    last_is_wifi_link: bool,
    drop_streak: u32,
    drop_gw_failed: bool,
    drop_max_gw: Option<u32>,
    drop_start_rssi: Option<i32>,
    drop_min_rssi: Option<i32>,
    drop_start_ts: Option<String>,
    spike_streak: u32,
    spike_peak_ms: Option<u32>,
    spike_gw_failed: bool,
    spike_start_rssi: Option<i32>,
    spike_min_rssi: Option<i32>,
    spike_start_ts: Option<String>,
    spike_baseline: Option<f64>,
    spike_max_gw: Option<u32>,
    recent_incident_ticks: u32,
}

impl LagMonitorState {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn health_status(&self) -> &'static str {
        let wifi_down = self.last_is_wifi_link && self.was_wifi_connected == Some(false);
        if self.drop_streak >= 2 || wifi_down {
            "fault"
        } else if self.spike_streak >= 2 || self.recent_incident_ticks > 0 {
            "warn"
        } else {
            "healthy"
        }
    }

    /// Rolling median of healthy WAN RTT samples (excluding active drop/spike streaks).
    pub fn baseline_wan_ms(&self) -> Option<f64> {
        let mut vals: Vec<u32> = self.baseline_samples.iter().copied().collect();
        if vals.len() < 4 {
            return None;
        }
        vals.sort_unstable();
        let mid = vals.len() / 2;
        if vals.len().is_multiple_of(2) {
            Some(((vals[mid - 1] + vals[mid]) as f64 / 2.0 * 10.0).round() / 10.0)
        } else {
            Some(vals[mid] as f64)
        }
    }

    fn classify_cause(
        gw_failed: bool,
        start_rssi: Option<i32>,
        worst_rssi: Option<i32>,
        worst_gw_ms: Option<u32>,
        is_wifi_link: bool,
    ) -> String {
        let rssi_drop = match (start_rssi, worst_rssi) {
            (Some(s), Some(c)) => s - c >= 8,
            _ => false,
        };
        if gw_failed || rssi_drop || worst_gw_ms.map(|g| g >= 60).unwrap_or(false) {
            if is_wifi_link {
                "local_wifi".to_string()
            } else {
                "local_lan".to_string()
            }
        } else if worst_gw_ms.is_some() {
            "isp".to_string()
        } else {
            "unknown".to_string()
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn make_incident(
        ts: String,
        kind: &str,
        cause: String,
        duration_s: u32,
        peak_ms: Option<u32>,
        baseline_ms: Option<f64>,
        gw_ms: Option<u32>,
        rssi_dbm: Option<i32>,
        start_rssi: Option<i32>,
    ) -> LagIncident {
        let ts_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let seq = INCIDENT_SEQ.fetch_add(1, Ordering::Relaxed);
        let rssi_delta_db = match (start_rssi, rssi_dbm) {
            (Some(s), Some(c)) => Some(c - s),
            _ => None,
        };
        LagIncident {
            id: format!("inc_{ts_ms:x}_{seq}"),
            timestamp: ts,
            kind: kind.to_string(),
            cause,
            duration_s,
            peak_ms,
            baseline_ms,
            gw_ms,
            rssi_dbm,
            rssi_delta_db,
        }
    }

    /// Push a 2-second sample and return any finalized incident(s).
    pub fn push_sample(&mut self, sample: MonitorSample) -> Vec<LagIncident> {
        let mut emitted = Vec::new();
        self.recent_incident_ticks = self.recent_incident_ticks.saturating_sub(1);

        // Compute baseline BEFORE adding this sample so spikes compare against prior baseline.
        let baseline = self.baseline_wan_ms();
        let spike_threshold = baseline
            .map(|b| (b * 3.0).max(80.0))
            .unwrap_or(150.0);

        self.last_is_wifi_link = sample.is_wifi_link;

        // 1. Detect Wi-Fi disconnect transition (only when monitoring a Wi-Fi link)
        if sample.is_wifi_link {
            if let Some(prev_conn) = self.was_wifi_connected {
                if prev_conn && !sample.wifi_connected {
                    let last_rssi = self.samples.back().and_then(|s| s.rssi_dbm);
                    emitted.push(Self::make_incident(
                        sample.timestamp.clone(),
                        "wifi_disconnect",
                        "local_wifi".to_string(),
                        2,
                        None,
                        baseline,
                        sample.gw_ms,
                        sample.rssi_dbm,
                        last_rssi,
                    ));
                    self.recent_incident_ticks = 15;
                }
            }
            self.was_wifi_connected = Some(sample.wifi_connected);
        } else {
            self.was_wifi_connected = None;
        }

        // 2. Detect full WAN drop (2+ consecutive failures)
        if sample.wan_ms.is_none() {
            if self.drop_streak == 0 {
                self.drop_start_ts = Some(sample.timestamp.clone());
                self.drop_start_rssi = self.samples.back().and_then(|s| s.rssi_dbm).or(sample.rssi_dbm);
                self.drop_min_rssi = sample.rssi_dbm;
                self.drop_gw_failed = false;
                self.drop_max_gw = sample.gw_ms;
            } else {
                if let Some(r) = sample.rssi_dbm {
                    self.drop_min_rssi = Some(self.drop_min_rssi.map(|m| m.min(r)).unwrap_or(r));
                }
                if let Some(g) = sample.gw_ms {
                    self.drop_max_gw = Some(self.drop_max_gw.map(|m| m.max(g)).unwrap_or(g));
                }
            }
            self.drop_streak += 1;
            if sample.gw_ms.is_none() {
                self.drop_gw_failed = true;
            }
            // If an active spike escalated into a full drop, emit it cleanly before clearing.
            if self.spike_streak >= 2 {
                let worst_rssi = self.spike_min_rssi.or(self.spike_start_rssi);
                let cause = Self::classify_cause(
                    self.spike_gw_failed,
                    self.spike_start_rssi,
                    worst_rssi,
                    self.spike_max_gw,
                    sample.is_wifi_link,
                );
                emitted.push(Self::make_incident(
                    self.spike_start_ts.take().unwrap_or_else(|| sample.timestamp.clone()),
                    "spike",
                    cause,
                    self.spike_streak * 2,
                    self.spike_peak_ms,
                    self.spike_baseline,
                    self.spike_max_gw,
                    worst_rssi,
                    self.spike_start_rssi,
                ));
            }
            self.spike_streak = 0;
            self.spike_peak_ms = None;
            self.spike_gw_failed = false;
            self.spike_start_ts = None;
            self.spike_start_rssi = None;
            self.spike_min_rssi = None;
            self.spike_baseline = None;
            self.spike_max_gw = None;
        } else {
            if self.drop_streak >= 2 {
                // Compare start RSSI against the WORST RSSI seen *during* the drop, not the recovered sample.
                let worst_rssi = self.drop_min_rssi.or(sample.rssi_dbm);
                let worst_gw = self.drop_max_gw.or(sample.gw_ms);
                let cause = Self::classify_cause(
                    self.drop_gw_failed,
                    self.drop_start_rssi,
                    worst_rssi,
                    worst_gw,
                    sample.is_wifi_link,
                );
                emitted.push(Self::make_incident(
                    self.drop_start_ts.take().unwrap_or_else(|| sample.timestamp.clone()),
                    "drop",
                    cause,
                    self.drop_streak * 2,
                    None,
                    baseline,
                    if self.drop_gw_failed { None } else { worst_gw },
                    worst_rssi,
                    self.drop_start_rssi,
                ));
                self.recent_incident_ticks = 15;
            }
            self.drop_streak = 0;
            self.drop_gw_failed = false;
            self.drop_max_gw = None;
            self.drop_start_ts = None;
            self.drop_start_rssi = None;
            self.drop_min_rssi = None;

            // 3. Detect lag spike (WAN RTT >= max(80ms, 3x baseline) for >= 2 consecutive samples)
            let wan_rtt = sample.wan_ms.unwrap_or(0);
            if baseline.is_some() && (wan_rtt as f64) >= spike_threshold {
                if self.spike_streak == 0 {
                    self.spike_start_ts = Some(sample.timestamp.clone());
                    self.spike_start_rssi = self.samples.back().and_then(|s| s.rssi_dbm).or(sample.rssi_dbm);
                    self.spike_min_rssi = sample.rssi_dbm;
                    self.spike_peak_ms = Some(wan_rtt);
                    self.spike_gw_failed = false;
                    self.spike_baseline = baseline;
                    self.spike_max_gw = sample.gw_ms;
                } else {
                    if let Some(r) = sample.rssi_dbm {
                        self.spike_min_rssi = Some(self.spike_min_rssi.map(|m| m.min(r)).unwrap_or(r));
                    }
                    if let Some(g) = sample.gw_ms {
                        self.spike_max_gw = Some(self.spike_max_gw.map(|m| m.max(g)).unwrap_or(g));
                    }
                }
                self.spike_streak += 1;
                self.spike_peak_ms = Some(self.spike_peak_ms.unwrap_or(wan_rtt).max(wan_rtt));
                if sample.gw_ms.is_none() || sample.gw_ms.map(|g| g >= 60).unwrap_or(false) {
                    self.spike_gw_failed = true;
                }
            } else {
                if self.spike_streak >= 2 {
                    let worst_rssi = self.spike_min_rssi.or(sample.rssi_dbm);
                    let cause = Self::classify_cause(
                        self.spike_gw_failed,
                        self.spike_start_rssi,
                        worst_rssi,
                        self.spike_max_gw,
                        sample.is_wifi_link,
                    );
                    emitted.push(Self::make_incident(
                        self.spike_start_ts.take().unwrap_or_else(|| sample.timestamp.clone()),
                        "spike",
                        cause,
                        self.spike_streak * 2,
                        self.spike_peak_ms,
                        self.spike_baseline,
                        self.spike_max_gw,
                        worst_rssi,
                        self.spike_start_rssi,
                    ));
                    self.recent_incident_ticks = 15;
                }
                self.spike_streak = 0;
                self.spike_peak_ms = None;
                self.spike_gw_failed = false;
                self.spike_start_ts = None;
                self.spike_start_rssi = None;
                self.spike_min_rssi = None;
                self.spike_baseline = None;
                self.spike_max_gw = None;
            }
        }

        // Track only non-anomalous WAN RTTs in the baseline ring so sustained spikes stay detected.
        if let Some(wan_rtt) = sample.wan_ms {
            let is_anomalous = baseline.is_some() && (wan_rtt as f64) >= spike_threshold;
            if !is_anomalous && self.drop_streak == 0 {
                if self.baseline_samples.len() >= MAX_RING_SAMPLES {
                    self.baseline_samples.pop_front();
                }
                self.baseline_samples.push_back(wan_rtt);
            }
        }

        if self.samples.len() >= MAX_RING_SAMPLES {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);

        emitted
    }

    pub fn sample_count(&self) -> usize {
        self.samples.len()
    }
}

fn load_incidents_unlocked(paths: &AppPaths) -> Vec<LagIncident> {
    let Ok(f) = fs::File::open(&paths.incidents_jsonl) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in BufReader::new(f).lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(item) = serde_json::from_str::<LagIncident>(trimmed) {
            out.push(item);
        }
    }
    if out.len() > MAX_STORED_INCIDENTS {
        let drop_n = out.len() - MAX_STORED_INCIDENTS;
        out.drain(0..drop_n);
    }
    out
}

pub fn load_incidents(paths: &AppPaths) -> Vec<LagIncident> {
    let _guard = INCIDENTS_FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    load_incidents_unlocked(paths)
}

pub fn append_incident(paths: &AppPaths, inc: &LagIncident) {
    let _guard = INCIDENTS_FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(parent) = paths.incidents_jsonl.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut existing_count = 0usize;
    if let Ok(f) = fs::File::open(&paths.incidents_jsonl) {
        existing_count = BufReader::new(f).lines().count();
    }
    if existing_count >= MAX_STORED_INCIDENTS + 50 {
        let mut items = load_incidents_unlocked(paths);
        items.push(inc.clone());
        if items.len() > MAX_STORED_INCIDENTS {
            let drain = items.len() - MAX_STORED_INCIDENTS;
            items.drain(0..drain);
        }
        let body = items
            .iter()
            .filter_map(|i| serde_json::to_string(i).ok())
            .collect::<Vec<_>>()
            .join("\n");
        let _ = atomic_write_text(&paths.incidents_jsonl, &format!("{body}\n"));
        return;
    }
    if let Ok(line) = serde_json::to_string(inc) {
        if let Ok(mut f) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&paths.incidents_jsonl)
        {
            let _ = writeln!(f, "{line}");
        }
    }
}

pub fn clear_incidents(paths: &AppPaths) -> Result<(), String> {
    let _guard = INCIDENTS_FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if paths.incidents_jsonl.exists() {
        fs::remove_file(&paths.incidents_jsonl).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn now_iso_local() -> String {
    Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}
