use crate::adb::AdbPhoneInfo;
use crate::config::{canonical_band_list, AppPaths, AppSettings, ModemSecrets, ModemsStore};
use crate::diagnostics::{DiagnosticVerdict, QuickTestResultEvent, WifiScanOnlyResult};
use crate::monitor::LagMonitorState;
use crate::platform::PcLinkInfo;
use crate::ubus::{CellLockState, CellularRf, RouterClient, UbusClient};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::menu::{CheckMenuItem, MenuItem};
use tauri::Wry;
use tokio::sync::{Mutex, Notify, RwLock};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetryPayload {
    pub status: String, // "connected" | "no_wan" | "auth_required" | "offline"
    pub error_msg: Option<String>,
    pub updated_at: String,
    pub rf: CellularRf,
    pub rat_mode: String,
    pub rat_label: String,
    pub lock: CellLockState,
    pub lock_display: String,
    pub has_modem_state: bool,
    pub wanstat: String,
    pub pc_link: PcLinkInfo,
    pub pc_router_rssi_dbm: Option<f64>,
    pub phone: AdbPhoneInfo,
    pub wifi_2g_channel: String,
    pub wifi_5g_state: String,
    pub clients: Vec<RouterClient>,
    pub partial_errors: BTreeMap<String, String>,
    pub modem_ip: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PingSampleEvent {
    pub gw_ms: Option<u32>,
    pub wan_ms: Option<u32>,
    pub target: String,
    pub paused: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct AimUpdateEvent {
    pub kind: String, // "wifi" | "phone" | "cell" | "error" | "disconnected"
    pub message: Option<String>,
    pub client_label: Option<String>,
    pub client_rssi: Option<i32>,
    pub client_speed: Option<String>,
    pub router_rssi: Option<f64>,
    pub chains: Vec<i32>,
    pub chains_raw: Option<String>,
    pub asym_db: Option<f64>,
    pub spread_db: Option<i32>,
    pub peak_router: Option<f64>,
    pub peak_client: Option<i32>,
    pub cell_rf: Option<CellularRf>,
    pub peak_rsrp: Option<f64>,
    pub peak_sinr: Option<f64>,
    pub color: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BusyStateEvent {
    pub busy: bool,
    pub label: String,
    pub color: String,
    pub mode: String,
    pub can_stop: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppWatchEvent {
    pub enabled: bool,
    pub label: String,
    pub active: bool,
    pub restore_in_s: Option<u64>,
}

#[derive(Debug, Clone, Default)]
pub struct AppWatchMachine {
    pub was_running: bool,
    pub prev_config: Option<(String, String, Vec<String>, Vec<String>)>,
    pub restore_deadline: Option<Instant>,
}

#[derive(Debug, PartialEq)]
pub enum AppWatchTransition {
    None,
    SwitchToTarget {
        saved_label: String,
    },
    Restore {
        rat: String,
        state: String,
        b4: Vec<String>,
        b5: Vec<String>,
        label: String,
    },
    UpdateLabel {
        label: String,
        active: bool,
        restore_in_s: Option<u64>,
    },
}

impl AppWatchMachine {
    pub fn cancel_override(&mut self) {
        self.prev_config = None;
        self.restore_deadline = None;
    }

    pub fn reset(&mut self) {
        self.was_running = false;
        self.prev_config = None;
        self.restore_deadline = None;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        running: bool,
        now: Instant,
        busy: bool,
        has_modem_state: bool,
        cur_rat: &str,
        cur_lock_state: &str,
        cur_bands: &[String],
        cur_bands_5g: &[String],
        target_rat: &str,
        target_bands_str: &str,
        cooldown_s: u64,
    ) -> AppWatchTransition {
        if busy || !has_modem_state {
            return AppWatchTransition::None;
        }
        let target_bands = canonical_band_list(target_bands_str);
        let cur_sorted = canonical_band_list(&cur_bands.join(","));

        if running {
            self.restore_deadline = None;
            if !self.was_running {
                self.was_running = true;
                let already_on_target = cur_rat == target_rat
                    && cur_bands_5g.is_empty()
                    && cur_sorted == target_bands
                    && (target_bands.is_empty() == cur_lock_state.eq_ignore_ascii_case("FULL"));
                if !already_on_target {
                    let prev_lbl = if cur_bands.is_empty() {
                        "FULL".to_string()
                    } else {
                        cur_bands.join(",")
                    };
                    self.prev_config = Some((
                        cur_rat.to_string(),
                        cur_lock_state.to_string(),
                        cur_bands.to_vec(),
                        cur_bands_5g.to_vec(),
                    ));
                    return AppWatchTransition::SwitchToTarget {
                        saved_label: prev_lbl,
                    };
                }
            }
            return AppWatchTransition::UpdateLabel {
                label: "Active".into(),
                active: true,
                restore_in_s: None,
            };
        }

        if self.was_running {
            self.was_running = false;
            if self.prev_config.is_some() {
                if cooldown_s == 0 {
                    if let Some((rat, state, b4, b5)) = self.prev_config.take() {
                        let bands_s = if b4.is_empty() {
                            "FULL".to_string()
                        } else {
                            b4.join(",")
                        };
                        return AppWatchTransition::Restore {
                            rat,
                            state,
                            b4,
                            b5,
                            label: format!("Previous ({bands_s})"),
                        };
                    }
                }
                self.restore_deadline = Some(now + Duration::from_secs(cooldown_s));
                return AppWatchTransition::UpdateLabel {
                    label: format!("Restore in {cooldown_s}s"),
                    active: false,
                    restore_in_s: Some(cooldown_s),
                };
            }
            return AppWatchTransition::UpdateLabel {
                label: String::new(),
                active: false,
                restore_in_s: None,
            };
        }

        if let Some(deadline) = self.restore_deadline {
            if now < deadline {
                let rem = (deadline - now).as_secs();
                return AppWatchTransition::UpdateLabel {
                    label: format!("Restore in {rem}s"),
                    active: false,
                    restore_in_s: Some(rem),
                };
            }
            self.restore_deadline = None;
            if let Some((rat, state, b4, b5)) = self.prev_config.take() {
                let bands_s = if b4.is_empty() {
                    "FULL".to_string()
                } else {
                    b4.join(",")
                };
                return AppWatchTransition::Restore {
                    rat,
                    state,
                    b4,
                    b5,
                    label: format!("Previous ({bands_s})"),
                };
            }
            return AppWatchTransition::UpdateLabel {
                label: String::new(),
                active: false,
                restore_in_s: None,
            };
        }

        AppWatchTransition::None
    }
}

#[derive(Default)]
pub struct AimPeaks {
    pub source_key: Option<(String, String)>,
    pub router_rssi: Option<f64>,
    pub client_rssi: Option<i32>,
    pub rsrp: Option<f64>,
    pub sinr: Option<f64>,
}

impl AimPeaks {
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[derive(Default)]
pub struct CachedModemState {
    pub has_state: bool,
    pub cur_rat: String,
    pub cur_lock_state: String,
    pub cur_bands: Vec<String>,
    pub cur_bands_5g: Vec<String>,
    pub cur_link_type: String,
    pub cur_is_usb_tether: bool,
    pub last_refresh_err: String,
    pub last_snap_err_sig: String,
    pub partial_err_streak: u32,
    pub last_telemetry: Option<TelemetryPayload>,
    pub refresh_epoch: u64,
    pub refresh_in_flight: bool,
    pub refresh_queued: bool,
    pub refresh_queued_loud: bool,
}

#[derive(Default)]
pub struct RuntimeFlags {
    pub busy: bool,
    pub active_mode: String,
    pub active_cancel: Option<CancellationToken>,
}

pub struct TrayHandles {
    pub lag_monitor_item: CheckMenuItem<Wry>,
    pub app_watch_item: Option<CheckMenuItem<Wry>>,
    pub busy_items: Vec<MenuItem<Wry>>,
    pub last_icon_sig: Option<(String, u8)>,
}

pub struct AppState {
    pub paths: AppPaths,
    pub modems: Arc<RwLock<ModemsStore>>,
    pub secrets: Arc<RwLock<ModemSecrets>>,
    pub settings: Arc<RwLock<AppSettings>>,
    pub ubus: UbusClient,
    pub cached: Arc<Mutex<CachedModemState>>,
    pub flags: Arc<Mutex<RuntimeFlags>>,
    pub aim_peaks: Arc<Mutex<AimPeaks>>,
    pub app_watch: Arc<Mutex<AppWatchMachine>>,
    pub lag_monitor: Arc<Mutex<LagMonitorState>>,
    pub last_wifi_scan: Arc<Mutex<Option<WifiScanOnlyResult>>>,
    pub last_quick_result: Arc<Mutex<Option<QuickTestResultEvent>>>,
    pub last_verdicts: Arc<Mutex<Vec<DiagnosticVerdict>>>,
    pub last_pc_link: Arc<Mutex<Option<PcLinkInfo>>>,
    pub last_gateway_ip: Arc<Mutex<Option<String>>>,
    pub logs: Arc<Mutex<VecDeque<String>>>,
    pub last_busy: Arc<Mutex<BusyStateEvent>>,
    pub last_app_watch: Arc<Mutex<AppWatchEvent>>,
    pub tray_handles: Arc<Mutex<Option<TrayHandles>>>,
    // Lock-free atomics for sync Win32 callbacks (zero block_on deadlock risk!)
    pub window_visible: AtomicBool,
    pub aim_active: AtomicBool,
    pub really_quit: AtomicBool,
    pub tray_available: AtomicBool,
    pub sweep_active: AtomicBool,
    pub sweep_done: Arc<Notify>,
    pub shutdown: CancellationToken,
}

impl AppState {
    pub fn new(start_minimized: bool) -> Self {
        let paths = AppPaths::resolve();
        let (store, _migrated) = ModemsStore::load(&paths);
        let active_secrets = store.effective_active_secrets();
        let modems = Arc::new(RwLock::new(store));
        let secrets = Arc::new(RwLock::new(active_secrets));
        let settings_val = AppSettings::load(&paths);
        let watch_enabled = settings_val.app_watch_enabled && !settings_val.app_watch_process.is_empty();
        let settings = Arc::new(RwLock::new(settings_val));
        let ubus = UbusClient::new(secrets.clone(), paths.clone());
        Self {
            paths,
            modems,
            secrets,
            settings,
            ubus,
            cached: Arc::new(Mutex::new(CachedModemState {
                cur_rat: "3".to_string(),
                cur_lock_state: "FULL".to_string(),
                cur_link_type: "wifi".to_string(),
                ..Default::default()
            })),
            flags: Arc::new(Mutex::new(RuntimeFlags::default())),
            aim_peaks: Arc::new(Mutex::new(AimPeaks::default())),
            app_watch: Arc::new(Mutex::new(AppWatchMachine::default())),
            lag_monitor: Arc::new(Mutex::new(LagMonitorState::default())),
            last_wifi_scan: Arc::new(Mutex::new(None)),
            last_quick_result: Arc::new(Mutex::new(None)),
            last_verdicts: Arc::new(Mutex::new(Vec::new())),
            last_pc_link: Arc::new(Mutex::new(None)),
            last_gateway_ip: Arc::new(Mutex::new(None)),
            logs: Arc::new(Mutex::new(VecDeque::with_capacity(400))),
            last_busy: Arc::new(Mutex::new(BusyStateEvent {
                busy: false,
                label: "Ready".into(),
                color: "#3fb950".into(),
                mode: String::new(),
                can_stop: false,
            })),
            last_app_watch: Arc::new(Mutex::new(AppWatchEvent {
                enabled: watch_enabled,
                label: String::new(),
                active: false,
                restore_in_s: None,
            })),
            tray_handles: Arc::new(Mutex::new(None)),
            window_visible: AtomicBool::new(!start_minimized),
            aim_active: AtomicBool::new(false),
            really_quit: AtomicBool::new(false),
            tray_available: AtomicBool::new(false),
            sweep_active: AtomicBool::new(false),
            sweep_done: Arc::new(Notify::new()),
            shutdown: CancellationToken::new(),
        }
    }
}
