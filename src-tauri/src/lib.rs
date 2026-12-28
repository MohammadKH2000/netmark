#![recursion_limit = "512"]

pub mod adb;
pub mod config;
pub mod diagnostics;
pub mod history;
pub mod modem;
pub mod monitor;
pub mod network;
pub mod platform;
pub mod state;
pub mod tray;
pub mod ubus;

use crate::config::{
    rat_label, validate_modem_ip, validate_proxy_url, AppSettings, ModemDriverKind,
    ModemProfileInput, SecretsPublicInfo,
};
use crate::diagnostics::{
    DiagnosticVerdict, QuickTestResultEvent, WifiScanOnlyResult,
};
use crate::history::HistoryPayload;
use crate::modem::DriverMeta;
use crate::monitor::LagIncident;
use crate::platform::PcLinkInfo;
use crate::state::{
    AimUpdateEvent, AppState, AppWatchEvent, AppWatchTransition, BusyStateEvent, PingSampleEvent,
    TelemetryPayload, TrayHandles,
};
use crate::ubus::TestConnectionResult;
use chrono::Local;
use serde::Serialize;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::window::Color;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, Theme, WebviewUrl, WebviewWindowBuilder, WindowEvent, Wry};
use tauri_plugin_opener::OpenerExt;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Serialize)]
pub struct InitPayload {
    pub settings: AppSettings,
    pub startup_enabled: bool,
    pub secrets_info: SecretsPublicInfo,
    pub drivers: Vec<DriverMeta>,
    pub pc_link: Option<PcLinkInfo>,
    pub gateway_ip: Option<String>,
    pub telemetry: Option<TelemetryPayload>,
    pub last_wifi_scan: Option<WifiScanOnlyResult>,
    pub last_quick_result: Option<QuickTestResultEvent>,
    pub verdicts: Vec<DiagnosticVerdict>,
    pub incidents_count: usize,
    pub busy: BusyStateEvent,
    pub app_watch_state: AppWatchEvent,
    pub aim_active: bool,
    pub logs: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SaveAllSettingsResult {
    pub settings: AppSettings,
    pub secrets_info: SecretsPublicInfo,
}

struct BlipFallbackFields<'a> {
    rf: &'a mut ubus::CellularRf,
    clients: &'a mut Vec<ubus::RouterClient>,
    pc_router_rssi_dbm: &'a mut Option<f64>,
    wanstat: &'a mut String,
    wan_down: &'a mut bool,
    wifi_2g_channel: &'a mut String,
    wifi_5g_state: &'a mut String,
}

/// On a single-poll transient partial error during silent 5s refresh, preserve
/// last-known values for endpoints that failed so the UI doesn't flash `?` or
/// momentarily disable band controls. Persistent errors (streak >= 2) or manual
/// refreshes always surface immediately.
fn merge_silent_blip_fallback(
    prev: &TelemetryPayload,
    errors: &std::collections::BTreeMap<String, String>,
    cur: &mut BlipFallbackFields<'_>,
) {
    if prev.status != "connected" && prev.status != "no_wan" {
        return;
    }
    if errors.contains_key("status_raw") {
        *cur.wanstat = prev.wanstat.clone();
        *cur.wan_down = prev.status == "no_wan";
    }
    if errors.contains_key("wifi_adv_raw") && *cur.wifi_2g_channel == "?" {
        *cur.wifi_2g_channel = prev.wifi_2g_channel.clone();
    }
    if errors.contains_key("wifi_ssid") && *cur.wifi_5g_state == "?" {
        *cur.wifi_5g_state = prev.wifi_5g_state.clone();
    }
    if errors.contains_key("ue_raw") && cur.clients.is_empty() {
        *cur.clients = prev.clients.clone();
        if cur.pc_router_rssi_dbm.is_none() {
            *cur.pc_router_rssi_dbm = prev.pc_router_rssi_dbm;
        }
    }
    let cell_errored = errors.contains_key("cell_list")
        || errors.contains_key("cell_reg")
        || errors.contains_key("dev_info");
    if cell_errored {
        if cur.rf.combo_band.is_empty() {
            cur.rf.combo_band = prev.rf.combo_band.clone();
            cur.rf.serving_band = prev.rf.serving_band.clone();
        }
        if cur.rf.dl_bw.is_empty() {
            cur.rf.dl_bw = prev.rf.dl_bw.clone();
        }
        if cur.rf.arfcn.is_empty() {
            cur.rf.arfcn = prev.rf.arfcn.clone();
        }
        if cur.rf.pci.is_empty() {
            cur.rf.pci = prev.rf.pci.clone();
        }
        if cur.rf.ta.is_empty() {
            cur.rf.ta = prev.rf.ta.clone();
        }
        if cur.rf.rsrp_dbm.is_none() {
            cur.rf.rsrp_dbm = prev.rf.rsrp_dbm;
        }
        if cur.rf.rsrq_db.is_none() {
            cur.rf.rsrq_db = prev.rf.rsrq_db;
        }
        if cur.rf.sinr_db.is_none() {
            cur.rf.sinr_db = prev.rf.sinr_db;
            cur.rf.sinr_source = prev.rf.sinr_source.clone();
        }
        if cur.rf.cqi.is_none() {
            cur.rf.cqi = prev.rf.cqi;
        }
        let (pct, lvl) = ubus::score_cellular_health(cur.rf.rsrp_dbm, cur.rf.rsrq_db, cur.rf.sinr_db);
        cur.rf.health_pct = pct;
        cur.rf.health_level = lvl;
    }
}

fn emit_log(app: &AppHandle, st: &Arc<AppState>, msg: impl Into<String>) {
    let text = msg.into();
    let ts = Local::now().format("%H:%M:%S").to_string();
    let line = format!("[{ts}] {text}");
    let st_c = st.clone();
    let line_c = line.clone();
    tauri::async_runtime::spawn(async move {
        let mut logs = st_c.logs.lock().await;
        if logs.len() >= 400 {
            logs.pop_front();
        }
        logs.push_back(line_c);
    });
    let _ = app.emit("log-line", line);
}

fn emit_aim_state(app: &AppHandle, st: &Arc<AppState>, active: bool) {
    st.aim_active.store(active, Ordering::Release);
    let _ = app.emit("aim-state", serde_json::json!({ "active": active }));
}

async fn emit_app_watch_state(app: &AppHandle, st: &Arc<AppState>, ev: AppWatchEvent) {
    *st.last_app_watch.lock().await = ev.clone();
    if let Some(ref th) = *st.tray_handles.lock().await {
        if let Some(ref item) = th.app_watch_item {
            let _ = item.set_checked(ev.enabled);
        }
    }
    let _ = app.emit("app-watch-update", &ev);
}

async fn emit_busy_state(
    app: &AppHandle,
    st: &Arc<AppState>,
    busy: bool,
    label: &str,
    color: &str,
    mode: &str,
    can_stop: bool,
) {
    let ev = BusyStateEvent {
        busy,
        label: label.to_string(),
        color: color.to_string(),
        mode: mode.to_string(),
        can_stop,
    };
    *st.last_busy.lock().await = ev.clone();
    if let Some(ref th) = *st.tray_handles.lock().await {
        for item in &th.busy_items {
            let _ = item.set_enabled(!busy);
        }
    }
    let _ = app.emit("busy-state", &ev);
}

async fn update_tray_icon(app: &AppHandle, st: &Arc<AppState>, color: &str, bars: u8, tooltip: &str) {
    let Some(tray) = app.tray_by_id("main-tray") else {
        return;
    };
    let sig = (color.to_string(), bars);
    let need_icon = {
        let mut guard = st.tray_handles.lock().await;
        if let Some(ref mut th) = *guard {
            if th.last_icon_sig.as_ref() == Some(&sig) {
                false
            } else {
                th.last_icon_sig = Some(sig);
                true
            }
        } else {
            true
        }
    };
    if need_icon {
        let _ = tray.set_icon(Some(tray::make_signal_icon(color, bars)));
    }
    let _ = tray.set_tooltip(Some(tooltip));
}

type BuiltTrayMenu = (Menu<Wry>, CheckMenuItem<Wry>, Option<CheckMenuItem<Wry>>, Vec<MenuItem<Wry>>);

fn build_tray_menu(
    app: &AppHandle,
    settings: &AppSettings,
    is_mt6890_active: bool,
    busy: bool,
) -> tauri::Result<BuiltTrayMenu> {
    let show_item = MenuItem::with_id(app, "show", "Open NetMark", true, None::<&str>)?;
    let refresh_item = MenuItem::with_id(app, "refresh", "Refresh Status", !busy, None::<&str>)?;
    let lag_monitor_item = CheckMenuItem::with_id(
        app,
        "lag_monitor",
        "Background Monitor",
        true,
        settings.lag_monitor_enabled,
        None::<&str>,
    )?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let tether_item = MenuItem::with_id(app, "tether", "Enable USB Phone Tether", !busy, None::<&str>)?;
    let webui_label = if is_mt6890_active {
        "Open Modem Web UI"
    } else {
        "Open Router Web UI"
    };
    let webui_item = MenuItem::with_id(app, "webui", webui_label, true, None::<&str>)?;
    let sep3 = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, "quit", "Quit NetMark", true, None::<&str>)?;

    let mut busy_items = vec![refresh_item.clone(), tether_item.clone()];
    let mut app_watch_opt: Option<CheckMenuItem<Wry>> = None;

    let menu = if is_mt6890_active {
        let p_auto4g = MenuItem::with_id(app, "preset_auto4g", "Auto 4G (FULL)", !busy, None::<&str>)?;
        let mut custom_items: Vec<MenuItem<Wry>> = Vec::with_capacity(settings.custom_presets.len());
        for p in &settings.custom_presets {
            let label = if p.rat == "3" {
                format!("{} ({})", p.name, p.bands)
            } else {
                format!("{} ({} · {})", p.name, rat_label(&p.rat), p.bands)
            };
            let item = MenuItem::with_id(app, format!("preset_custom:{}", p.id), label, !busy, None::<&str>)?;
            custom_items.push(item);
        }
        let sep2 = PredefinedMenuItem::separator(app)?;
        let has_watch_proc = !settings.app_watch_process.trim().is_empty();
        let watch_lbl = if has_watch_proc {
            format!("App Auto-Band ({})", settings.app_watch_process.trim())
        } else {
            "App Auto-Band (set in Settings)".to_string()
        };
        let app_watch_item = CheckMenuItem::with_id(
            app,
            "app_watch",
            watch_lbl,
            has_watch_proc,
            has_watch_proc && settings.app_watch_enabled,
            None::<&str>,
        )?;
        let mut refs: Vec<&dyn IsMenuItem<Wry>> =
            vec![&show_item, &refresh_item, &lag_monitor_item, &sep1, &p_auto4g];
        for ci in &custom_items {
            refs.push(ci);
        }
        refs.push(&sep2);
        refs.push(&tether_item);
        refs.push(&app_watch_item);
        refs.push(&webui_item);
        refs.push(&sep3);
        refs.push(&quit_item);
        let built = Menu::with_items(app, &refs)?;
        busy_items.push(p_auto4g);
        busy_items.extend(custom_items);
        app_watch_opt = Some(app_watch_item);
        built
    } else {
        Menu::with_items(
            app,
            &[
                &show_item,
                &refresh_item,
                &lag_monitor_item,
                &sep1,
                &tether_item,
                &webui_item,
                &sep3,
                &quit_item,
            ],
        )?
    };

    Ok((menu, lag_monitor_item, app_watch_opt, busy_items))
}

async fn rebuild_tray_menu(app: &AppHandle, st: &Arc<AppState>) {
    let Some(tray) = app.tray_by_id("main-tray") else {
        return;
    };
    let settings = st.settings.read().await.clone();
    let busy = st.flags.lock().await.busy;
    let is_mt6890_active = st
        .modems
        .read()
        .await
        .active_profile()
        .map(|p| p.driver == ModemDriverKind::JointellyMt6890)
        .unwrap_or(false);
    if let Ok((menu, lag_monitor_item, app_watch_item, busy_items)) =
        build_tray_menu(app, &settings, is_mt6890_active, busy)
    {
        if tray.set_menu(Some(menu)).is_ok() {
            let mut guard = st.tray_handles.lock().await;
            let last_sig = guard.as_ref().and_then(|g| g.last_icon_sig.clone());
            *guard = Some(TrayHandles {
                lag_monitor_item,
                app_watch_item,
                busy_items,
                last_icon_sig: last_sig,
            });
        }
    }
}

fn resolve_tauri_theme(theme_pref: &str) -> Option<Theme> {
    match theme_pref {
        "dark" => Some(Theme::Dark),
        "light" => Some(Theme::Light),
        _ => None, // Follow OS system theme
    }
}

fn sync_window_theme(app: &AppHandle, theme_pref: &str) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_theme(resolve_tauri_theme(theme_pref));
        if theme_pref == "light" {
            let _ = win.set_background_color(Some(Color(243, 246, 250, 255)));
        } else if theme_pref == "dark" {
            let _ = win.set_background_color(Some(Color(9, 13, 20, 255)));
        }
    }
}

fn show_or_create_main_window(app: &AppHandle, st: &Arc<AppState>) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        st.window_visible.store(true, Ordering::Release);
        return;
    }
    let theme_pref = st
        .settings
        .try_read()
        .map(|s| s.theme.clone())
        .unwrap_or_else(|_| "system".to_string());
    let mut builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("NetMark")
        .inner_size(1120.0, 820.0)
        .min_inner_size(860.0, 640.0)
        .center()
        .theme(resolve_tauri_theme(&theme_pref));
    if theme_pref == "light" {
        builder = builder.background_color(Color(243, 246, 250, 255));
    } else if theme_pref == "dark" {
        builder = builder.background_color(Color(9, 13, 20, 255));
    }
    match builder.build() {
        Ok(win) => {
            let _ = win.show();
            let _ = win.set_focus();
            st.window_visible.store(true, Ordering::Release);
        }
        Err(e) => {
            emit_log(app, st, format!("[ERROR] Could not create main window: {e}"));
        }
    }
}

fn hide_and_destroy_main_window(app: &AppHandle, st: &Arc<AppState>) {
    st.window_visible.store(false, Ordering::Release);
    emit_aim_state(app, st, false);
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.destroy();
    }
}

async fn graceful_quit(app: AppHandle, st: Arc<AppState>) {
    st.really_quit.store(true, Ordering::Release);
    st.shutdown.cancel();
    if let Some(c) = st.flags.lock().await.active_cancel.clone() {
        c.cancel();
    }
    if st.sweep_active.load(Ordering::Acquire) {
        emit_log(&app, &st, "Waiting for Band Sweep modem rollback before exit...");
        emit_busy_state(&app, &st, true, "Rolling back...", "#d29922", "sweep", false).await;
        let _ = tokio::time::timeout(Duration::from_secs(38), st.sweep_done.notified()).await;
    }
    app.exit(0);
}

async fn perform_refresh(app: AppHandle, st: Arc<AppState>, mut silent: bool) {
    loop {
        let epoch = {
            let mut c = st.cached.lock().await;
            if c.refresh_in_flight {
                c.refresh_queued = true;
                if !silent {
                    c.refresh_queued_loud = true;
                }
                return;
            }
            c.refresh_in_flight = true;
            c.refresh_epoch
        };

        if !silent {
            let is_busy = st.flags.lock().await.busy;
            if !is_busy {
                emit_busy_state(&app, &st, false, "Refreshing...", "#d29922", "", false).await;
            }
        }

        // Silent 5s refreshes use 20s cached PcLinkInfo to avoid spawning PowerShell constantly.
        let pc_age = if silent { 20 } else { 0 };
        let (active_driver, has_creds, modem_ip) = {
            let store = st.modems.read().await;
            let active = store.active_profile();
            let drv = active.map(|p| p.driver);
            let sec = st.secrets.read().await;
            (drv, sec.has_credentials(), sec.modem_ip.clone())
        };
        let can_poll_mt6890 = active_driver == Some(ModemDriverKind::JointellyMt6890) && has_creds;

        let (pc, gw_ip, phone) = tokio::join!(
            platform::get_pc_link_info_cached(pc_age),
            platform::get_default_gateway_ip(),
            adb::query_adb_phone_info(),
        );
        *st.last_pc_link.lock().await = Some(pc.clone());
        *st.last_gateway_ip.lock().await = gw_ip.clone();
        let _ = app.emit("pc-link-update", &pc);

        if !can_poll_mt6890 {
            let status_str = match active_driver {
                None => "not_configured",
                Some(ModemDriverKind::JointellyMt6890) => "auth_required",
                Some(ModemDriverKind::ZltX28) => "unsupported",
                Some(ModemDriverKind::GenericRouter) => "generic",
            };
            let payload = TelemetryPayload {
                status: status_str.to_string(),
                error_msg: None,
                updated_at: Local::now().format("%H:%M").to_string(),
                rf: Default::default(),
                rat_mode: "?".into(),
                rat_label: "—".into(),
                lock: Default::default(),
                lock_display: "—".into(),
                has_modem_state: false,
                wanstat: String::new(),
                pc_link: pc.clone(),
                pc_router_rssi_dbm: None,
                phone,
                wifi_2g_channel: "?".into(),
                wifi_5g_state: "?".into(),
                clients: Vec::new(),
                partial_errors: Default::default(),
                modem_ip: if active_driver.is_some() { modem_ip } else { gw_ip.unwrap_or_default() },
            };
            {
                let mut c = st.cached.lock().await;
                c.has_state = false;
                c.cur_link_type = pc.link_type.clone();
                c.cur_is_usb_tether = pc.is_usb_tether;
                c.last_telemetry = Some(payload.clone());
                c.refresh_in_flight = false;
            }
            let _ = app.emit("telemetry-update", &payload);
            let lag_on = st.settings.read().await.lag_monitor_enabled;
            if !lag_on {
                update_tray_icon(&app, &st, "#1f6feb", 3, "NetMark — Ready").await;
            }
            if !st.flags.lock().await.busy {
                emit_busy_state(&app, &st, false, "Ready", "#3fb950", "", false).await;
            }
            let next_loud = {
                let mut c = st.cached.lock().await;
                if c.refresh_queued {
                    c.refresh_queued = false;
                    let loud = c.refresh_queued_loud;
                    c.refresh_queued_loud = false;
                    Some(loud)
                } else {
                    None
                }
            };
            if let Some(loud) = next_loud {
                if !st.flags.lock().await.busy {
                    silent = !loud;
                    continue;
                }
            }
            break;
        }

        let snap_res = st.ubus.get_modem_snapshot(true).await;

        match snap_res {
            Ok(snap) => {
                let mut rf = ubus::extract_cellular_rf(&snap);
                let updated_at = Local::now().format("%H:%M").to_string();
                let mut clients = ubus::list_router_clients(&snap.ue);
                let mut pc_router_rssi_dbm = if pc.link_type == "wifi" && !pc.mac.is_empty() {
                    ubus::match_router_client(&snap.ue, &pc.mac, "").and_then(|c| c.rssi_avg_dbm)
                } else {
                    None
                };
                let mut wanstat = snap
                    .status
                    .get("wanstat")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let mut wan_down = !wanstat.is_empty() && !wanstat.to_lowercase().starts_with("true");

                let mut wifi_2g_channel = snap
                    .wifi_adv
                    .get("2.4G")
                    .and_then(|g| g.get("channel"))
                    .map(|v| v.as_str().map(|s| s.to_string()).unwrap_or_else(|| v.to_string()))
                    .unwrap_or_else(|| "?".to_string());
                let mut wifi_5g_state = snap
                    .wifi_ssid
                    .get("5G")
                    .and_then(|g| g.get("state"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("?")
                    .to_uppercase();

                let (payload_opt, warn_summary, icon_info) = {
                    let mut c = st.cached.lock().await;
                    let is_current = epoch == c.refresh_epoch;
                    c.last_refresh_err.clear();
                    c.cur_link_type = pc.link_type.clone();
                    c.cur_is_usb_tether = pc.is_usb_tether;

                    // Debounce single-poll transient partial errors during silent 5s refreshes.
                    let is_debounced_silent_blip = if !snap.errors.is_empty() {
                        c.partial_err_streak = c.partial_err_streak.saturating_add(1);
                        silent && c.partial_err_streak == 1
                    } else {
                        c.partial_err_streak = 0;
                        c.last_snap_err_sig.clear();
                        false
                    };

                    let has_nw = !snap.errors.contains_key("net_way") && snap.net_way.get("ratMode").is_some();
                    if has_nw && is_current {
                        c.cur_rat = snap
                            .net_way
                            .get("ratMode")
                            .map(|v| v.as_str().map(|s| s.to_string()).unwrap_or_else(|| v.to_string()))
                            .unwrap_or_else(|| "?".to_string());
                    }
                    let has_lk = !snap.errors.contains_key("cell_lock") && !snap.cell_lock.is_null();
                    if has_lk && is_current {
                        let parsed = ubus::parse_cell_lock_state(&snap.cell_lock);
                        c.cur_lock_state = parsed.state;
                        c.cur_bands = parsed.bands_4g;
                        c.cur_bands_5g = parsed.bands_5g;
                    }
                    if is_current {
                        if has_nw && has_lk {
                            c.has_state = c.cur_rat != "?";
                        } else if !is_debounced_silent_blip {
                            c.has_state = false;
                        }
                    }

                    if is_debounced_silent_blip && is_current {
                        if let Some(prev) = c.last_telemetry.as_ref() {
                            let mut cur = BlipFallbackFields {
                                rf: &mut rf,
                                clients: &mut clients,
                                pc_router_rssi_dbm: &mut pc_router_rssi_dbm,
                                wanstat: &mut wanstat,
                                wan_down: &mut wan_down,
                                wifi_2g_channel: &mut wifi_2g_channel,
                                wifi_5g_state: &mut wifi_5g_state,
                            };
                            merge_silent_blip_fallback(prev, &snap.errors, &mut cur);
                        }
                    }

                    let (warn, reported_errors) = if !snap.errors.is_empty() {
                        let sig = snap
                            .errors
                            .iter()
                            .map(|(k, v)| format!("{k}={v}"))
                            .collect::<Vec<_>>()
                            .join("|");
                        let should_report = !is_debounced_silent_blip;
                        let warn_opt = if should_report && (!silent || sig != c.last_snap_err_sig || c.partial_err_streak == 2) {
                            c.last_snap_err_sig = sig;
                            Some(
                                snap.errors
                                    .iter()
                                    .map(|(k, v)| format!("{k}: {v}"))
                                    .collect::<Vec<_>>()
                                    .join(", "),
                            )
                        } else {
                            None
                        };
                        let errs_out = if should_report {
                            snap.errors
                        } else {
                            Default::default()
                        };
                        (warn_opt, errs_out)
                    } else {
                        (None, snap.errors)
                    };

                    if is_current {
                        let lock = ubus::CellLockState {
                            state: c.cur_lock_state.clone(),
                            bands_4g: c.cur_bands.clone(),
                            bands_5g: c.cur_bands_5g.clone(),
                        };
                        let lock_display = if lock.bands_4g.is_empty() {
                            "FULL".to_string()
                        } else {
                            lock.bands_4g.join(",")
                        };
                        let payload = TelemetryPayload {
                            status: if wan_down { "no_wan" } else { "connected" }.to_string(),
                            error_msg: None,
                            updated_at: updated_at.clone(),
                            rf: rf.clone(),
                            rat_label: rat_label(&c.cur_rat),
                            rat_mode: c.cur_rat.clone(),
                            lock,
                            lock_display: lock_display.clone(),
                            has_modem_state: c.has_state,
                            wanstat,
                            pc_link: pc.clone(),
                            pc_router_rssi_dbm,
                            phone,
                            wifi_2g_channel,
                            wifi_5g_state,
                            clients: clients.clone(),
                            partial_errors: reported_errors,
                            modem_ip,
                        };
                        c.last_telemetry = Some(payload.clone());
                        let (icon_color, bars) = match rf.health_level {
                            2 => ("#3fb950", 3u8),
                            1 => ("#d29922", 2u8),
                            _ if rf.rsrp_dbm.is_some() || rf.sinr_db.is_some() => ("#f85149", 1u8),
                            _ => ("#6e7681", 0u8),
                        };
                        let rsrp_s = rf.rsrp_dbm.map(|v| format!("{v:.0} dBm")).unwrap_or_else(|| "—".into());
                        let sinr_s = rf.sinr_db.map(|v| format!("{v:+.1} dB")).unwrap_or_else(|| "—".into());
                        let wan_note = if wan_down { " | NO WAN" } else { "" };
                        let tip = format!(
                            "NetMark — {} ({rsrp_s}, SINR {sinr_s}){wan_note}\nLock: {lock_display} | Clients: {} | Updated {updated_at}",
                            if rf.combo_band.is_empty() { "?" } else { &rf.combo_band },
                            clients.len()
                        );
                        c.refresh_in_flight = false;
                        (Some(payload), warn, Some((icon_color, bars, tip, rsrp_s, sinr_s, lock_display, wan_note)))
                    } else {
                        c.refresh_in_flight = false;
                        (None, warn, None)
                    }
                };

                if let Some(w) = warn_summary {
                    emit_log(&app, &st, format!("[warn] Partial modem telemetry errors: {w}"));
                }

                if let (Some(payload), Some((icon_color, bars, tip, rsrp_s, sinr_s, lock_display, wan_note))) =
                    (payload_opt, icon_info)
                {
                    let _ = app.emit("telemetry-update", &payload);
                    let lag_on = st.settings.read().await.lag_monitor_enabled;
                    if !lag_on {
                        update_tray_icon(&app, &st, icon_color, bars, &tip).await;
                    }
                    if !st.flags.lock().await.busy {
                        if wan_down {
                            emit_busy_state(&app, &st, false, "No Cellular WAN", "#d29922", "", false).await;
                        } else {
                            emit_busy_state(&app, &st, false, "Connected", "#3fb950", "", false).await;
                        }
                    }
                    if !silent {
                        emit_log(
                            &app,
                            &st,
                            format!(
                                "Status: {} ({}/PCI {}) RSRP={rsrp_s} SINR={sinr_s} | {lock_display}{wan_note}",
                                if rf.combo_band.is_empty() { "?" } else { &rf.combo_band },
                                if rf.arfcn.is_empty() { "?" } else { &rf.arfcn },
                                if rf.pci.is_empty() { "?" } else { &rf.pci },
                            ),
                        );
                    }
                }
            }
            Err(err) => {
                let msg = err.to_string();
                let is_auth = err.is_auth();
                let (is_current, should_log) = {
                    let mut c = st.cached.lock().await;
                    let curr = epoch == c.refresh_epoch;
                    let changed = curr && c.last_refresh_err != msg;
                    if curr {
                        c.has_state = false;
                        c.partial_err_streak = 0;
                        c.last_refresh_err = msg.clone();
                        let payload = TelemetryPayload {
                            status: if is_auth { "auth_required" } else { "offline" }.to_string(),
                            error_msg: Some(msg.clone()),
                            updated_at: Local::now().format("%H:%M").to_string(),
                            rf: Default::default(),
                            rat_mode: "?".into(),
                            rat_label: "—".into(),
                            lock: Default::default(),
                            lock_display: "—".into(),
                            has_modem_state: false,
                            wanstat: String::new(),
                            pc_link: pc,
                            pc_router_rssi_dbm: None,
                            phone,
                            wifi_2g_channel: "?".into(),
                            wifi_5g_state: "?".into(),
                            clients: Vec::new(),
                            partial_errors: Default::default(),
                            modem_ip,
                        };
                        c.last_telemetry = Some(payload);
                    }
                    c.refresh_in_flight = false;
                    (curr, changed)
                };
                if should_log {
                    emit_log(&app, &st, format!("Refresh failed: {msg}"));
                }
                if is_current && !st.flags.lock().await.busy {
                    let maybe_payload = st.cached.lock().await.last_telemetry.clone();
                    if let Some(p) = maybe_payload {
                        let _ = app.emit("telemetry-update", &p);
                    }
                    // Keep header status calm for universal users; Modem tab shows auth/offline detail.
                    let lag_on = st.settings.read().await.lag_monitor_enabled;
                    emit_busy_state(&app, &st, false, "Ready", "#3fb950", "", false).await;
                    if !lag_on {
                        let tip = if is_auth {
                            "NetMark — Ready (Modem login needed)"
                        } else {
                            "NetMark — Ready"
                        };
                        update_tray_icon(&app, &st, "#1f6feb", 3, tip).await;
                    }
                }
            }
        }

        let next_loud = {
            let mut c = st.cached.lock().await;
            if c.refresh_queued {
                c.refresh_queued = false;
                let loud = c.refresh_queued_loud;
                c.refresh_queued_loud = false;
                Some(loud)
            } else {
                None
            }
        };
        if let Some(loud) = next_loud {
            if !st.flags.lock().await.busy {
                silent = !loud;
                continue;
            }
        }
        break;
    }
}

#[allow(clippy::too_many_arguments)]
async fn apply_preset_internal(
    app: AppHandle,
    st: Arc<AppState>,
    rat: String,
    bands: String,
    name: String,
    manual: bool,
    explicit_state: Option<String>,
    list_5g: Option<Vec<String>>,
) -> Result<(), String> {
    let cancel = CancellationToken::new();
    {
        let mut f = st.flags.lock().await;
        if f.busy {
            return Err("Another operation is currently running.".into());
        }
        f.busy = true;
        f.active_mode = "preset".into();
        f.active_cancel = Some(cancel.clone());
    }
    emit_aim_state(&app, &st, false);

    if manual {
        let mut aw = st.app_watch.lock().await;
        aw.cancel_override();
        let was_running = aw.was_running;
        drop(aw);
        let enabled = {
            let s = st.settings.read().await;
            s.app_watch_enabled && !s.app_watch_process.is_empty()
        };
        emit_app_watch_state(
            &app,
            &st,
            AppWatchEvent {
                enabled,
                label: if was_running { "Active".into() } else { String::new() },
                active: was_running,
                restore_in_s: None,
            },
        )
        .await;
    }

    st.cached.lock().await.refresh_epoch += 1;
    emit_busy_state(&app, &st, true, &format!("Applying {name}..."), "#d29922", "preset", false).await;

    let res = async {
        emit_log(&app, &st, format!("Applying band config: {name} (ratMode={rat}, bands={bands})..."));
        let sid = st.ubus.get_sid(true, None).await.map_err(|e| e.to_string())?;
        let b_list: Vec<String> = if bands.eq_ignore_ascii_case("FULL") {
            Vec::new()
        } else {
            bands
                .split(',')
                .map(|b| b.trim().to_uppercase())
                .filter(|b| !b.is_empty())
                .collect()
        };
        let state = explicit_state.unwrap_or_else(|| {
            if b_list.is_empty() { "FULL".into() } else { "multi_band".into() }
        });
        let b5 = list_5g.unwrap_or_default();

        let prev_lock = match st.ubus.ubus_call(&sid, "mtk.cell", "get_cellLock_info", None).await {
            Ok(v) => Some(ubus::parse_cell_lock_state(&v)),
            Err(e) => {
                emit_log(&app, &st, format!("[warn] Could not read previous band lock: {e}"));
                None
            }
        };

        st.ubus
            .set_band_lock(&sid, &state, &b_list, &b5)
            .await
            .map_err(|e| e.to_string())?;

        if let Err(e) = st.ubus.set_rat_mode(&sid, &rat).await {
            emit_log(&app, &st, format!("[ERROR] set_rat_mode({rat}) failed: {e}"));
            if let Some(orig) = prev_lock {
                if let Ok(rb_sid) = st.ubus.get_sid(true, None).await {
                    let _ = st
                        .ubus
                        .set_band_lock(&rb_sid, &orig.state, &orig.bands_4g, &orig.bands_5g)
                        .await;
                    emit_log(
                        &app,
                        &st,
                        format!("[ROLLBACK] Restored previous lock (state={}, 4G={:?}).", orig.state, orig.bands_4g),
                    );
                }
            }
            return Err(e.to_string());
        }

        let exp = if b_list.is_empty() { None } else { Some(b_list.as_slice()) };
        if let Some(snap) = st.ubus.wait_for_wan(exp, 30, false, &cancel).await {
            let rf = ubus::extract_cellular_rf(&snap);
            let rsrp_s = rf.rsrp_dbm.map(|v| format!("{v:.0}")).unwrap_or_else(|| "—".into());
            let rsrq_s = rf.rsrq_db.map(|v| format!("{v:.1}")).unwrap_or_else(|| "—".into());
            let sinr_s = rf.sinr_db.map(|v| format!("{v:+.1} dB")).unwrap_or_else(|| "—".into());
            emit_log(
                &app,
                &st,
                format!(
                    "[OK] {name} active -> {} (ARFCN {}/PCI {}) RSRP={rsrp_s}dBm RSRQ={rsrq_s}dB SINR={sinr_s}",
                    rf.combo_band, rf.arfcn, rf.pci
                ),
            );
        } else {
            emit_log(&app, &st, format!("[WARN] {name} applied, WAN not up within 30s. Try 'Auto (FULL)' to recover."));
        }
        Ok(())
    }
    .await;

    {
        let mut f = st.flags.lock().await;
        f.busy = false;
        f.active_mode.clear();
        f.active_cancel = None;
    }
    st.cached.lock().await.refresh_epoch += 1;

    match &res {
        Ok(()) => emit_busy_state(&app, &st, false, "Connected", "#3fb950", "", false).await,
        Err(e) => {
            emit_log(&app, &st, format!("[ERROR] {e}"));
            emit_busy_state(&app, &st, false, "Error", "#f85149", "", false).await;
        }
    }
    perform_refresh(app, st, true).await;
    res
}

async fn enable_phone_tether_internal(app: AppHandle, st: Arc<AppState>) -> Result<(), String> {
    let cancel = CancellationToken::new();
    {
        let mut f = st.flags.lock().await;
        if f.busy {
            return Err("Another operation is currently running.".into());
        }
        f.busy = true;
        f.active_mode = "tether".into();
        f.active_cancel = Some(cancel.clone());
    }
    emit_aim_state(&app, &st, false);
    emit_busy_state(&app, &st, true, "Enabling USB Tether...", "#d29922", "tether", false).await;

    let app_c = app.clone();
    let st_c = st.clone();
    let res = adb::enable_usb_tether(move |m| emit_log(&app_c, &st_c, m), &cancel).await;
    {
        let mut f = st.flags.lock().await;
        f.busy = false;
        f.active_mode.clear();
        f.active_cancel = None;
    }
    st.cached.lock().await.refresh_epoch += 1;
    match &res {
        Ok(()) => emit_busy_state(&app, &st, false, "Connected", "#3fb950", "", false).await,
        Err(e) => {
            emit_log(&app, &st, format!("[ERROR] {e}"));
            emit_busy_state(&app, &st, false, "Error", "#f85149", "", false).await;
        }
    }
    perform_refresh(app, st, true).await;
    res
}

#[tauri::command]
async fn get_init(state: State<'_, Arc<AppState>>) -> Result<InitPayload, String> {
    let settings = state.settings.read().await.clone();
    let store = state.modems.read().await.clone();
    let secrets = state.secrets.read().await.clone();
    let pc_link = state.last_pc_link.lock().await.clone();
    let gateway_ip = state.last_gateway_ip.lock().await.clone();
    let telemetry = state.cached.lock().await.last_telemetry.clone();
    let last_wifi_scan = state.last_wifi_scan.lock().await.clone();
    let last_quick_result = state.last_quick_result.lock().await.clone();
    let verdicts = state.last_verdicts.lock().await.clone();
    let busy = state.last_busy.lock().await.clone();
    let app_watch_state = state.last_app_watch.lock().await.clone();
    let logs = state.logs.lock().await.iter().cloned().collect();
    let aim_active = state.aim_active.load(Ordering::Acquire);
    let paths = state.paths.clone();
    let incidents_count = tokio::task::spawn_blocking(move || monitor::load_incidents(&paths).len())
        .await
        .unwrap_or(0);
    Ok(InitPayload {
        settings,
        startup_enabled: platform::get_startup_enabled(),
        secrets_info: SecretsPublicInfo::from_store(&store, &secrets, &state.paths),
        drivers: modem::available_drivers(),
        pc_link,
        gateway_ip,
        telemetry,
        last_wifi_scan,
        last_quick_result,
        verdicts,
        incidents_count,
        busy,
        app_watch_state,
        aim_active,
        logs,
    })
}

#[tauri::command]
async fn refresh_now(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let st = state.inner().clone();
    if st.flags.lock().await.busy {
        return Ok(());
    }
    tokio::spawn(async move {
        perform_refresh(app, st, false).await;
    });
    Ok(())
}

#[tauri::command]
async fn update_settings(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    mut settings: AppSettings,
) -> Result<AppSettings, String> {
    // Validate secondary ping IP explicitly before sanitizing so UI gets immediate feedback if invalid.
    let valid_sec_ip = validate_modem_ip(&settings.secondary_ping_ip)?;
    settings.secondary_ping_ip = valid_sec_ip;
    settings.sanitize();

    let (prev_watch, prev_proc, prev_presets, prev_lag) = {
        let cur = state.settings.read().await;
        (
            cur.app_watch_enabled,
            cur.app_watch_process.clone(),
            cur.custom_presets.clone(),
            cur.lag_monitor_enabled,
        )
    };
    *state.settings.write().await = settings.clone();
    let paths = state.paths.clone();
    let s_clone = settings.clone();
    tokio::task::spawn_blocking(move || s_clone.save(&paths))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;

    if prev_lag != settings.lag_monitor_enabled {
        sync_lag_monitor_state(&app, state.inner(), settings.lag_monitor_enabled).await;
    }

    if prev_watch != settings.app_watch_enabled || prev_proc != settings.app_watch_process {
        if !settings.app_watch_enabled || prev_proc != settings.app_watch_process {
            state.app_watch.lock().await.reset();
        }
        emit_app_watch_state(
            &app,
            state.inner(),
            AppWatchEvent {
                enabled: settings.app_watch_enabled && !settings.app_watch_process.is_empty(),
                label: String::new(),
                active: false,
                restore_in_s: None,
            },
        )
        .await;
    }

    if prev_presets != settings.custom_presets || prev_proc != settings.app_watch_process {
        rebuild_tray_menu(&app, state.inner()).await;
    }
    sync_window_theme(&app, &settings.theme);

    Ok(settings)
}

#[tauri::command]
async fn set_startup(enabled: bool) -> Result<bool, String> {
    platform::set_startup_enabled(enabled)?;
    Ok(platform::get_startup_enabled())
}

fn resolve_test_password(
    explicit_pass: Option<String>,
    store: &config::ModemsStore,
    active_secrets: &config::ModemSecrets,
    profile_id: Option<&str>,
    target_host: &str,
) -> Result<String, String> {
    if let Some(p) = explicit_pass.filter(|s| !s.is_empty()) {
        return Ok(p);
    }
    let normalized_target = validate_modem_ip(target_host).ok();
    if let Some(pid) = profile_id.filter(|s| !s.is_empty()) {
        if let Some(profile) = store.find_profile(pid) {
            if !profile.password.is_empty() {
                if normalized_target.as_deref() == Some(profile.host.as_str()) {
                    return Ok(profile.password.clone());
                }
                return Err(
                    "Host changed — enter the password for this address before testing connection."
                        .to_string(),
                );
            }
        }
        return Ok(String::new());
    }
    if !active_secrets.modem_pass.is_empty()
        && normalized_target.as_deref() == Some(active_secrets.modem_ip.as_str())
    {
        return Ok(active_secrets.modem_pass.clone());
    }
    Ok(String::new())
}

async fn reset_active_modem_runtime(
    app: &AppHandle,
    st: &Arc<AppState>,
    active_secrets: &config::ModemSecrets,
) {
    st.ubus.invalidate().await;
    {
        let mut c = st.cached.lock().await;
        c.refresh_epoch += 1;
        c.has_state = false;
        c.partial_err_streak = 0;
        c.last_snap_err_sig.clear();
        c.last_refresh_err.clear();
        c.last_telemetry = None;
    }
    st.app_watch.lock().await.reset();
    let watch_enabled = {
        let s = st.settings.read().await;
        s.app_watch_enabled && !s.app_watch_process.is_empty()
    };
    emit_app_watch_state(
        app,
        st,
        AppWatchEvent {
            enabled: watch_enabled,
            label: String::new(),
            active: false,
            restore_in_s: None,
        },
    )
    .await;
    if active_secrets.modem_proxy.is_empty() {
        let mut s = st.settings.write().await;
        if s.with_proxy {
            s.with_proxy = false;
            let s_copy = s.clone();
            let p_copy = st.paths.clone();
            let _ = tokio::task::spawn_blocking(move || s_copy.save(&p_copy)).await;
        }
    }
    rebuild_tray_menu(app, st).await;
}

#[tauri::command]
async fn test_modem_connection(
    state: State<'_, Arc<AppState>>,
    modem_ip: String,
    modem_user: String,
    modem_pass: Option<String>,
    driver: Option<ModemDriverKind>,
    profile_id: Option<String>,
) -> Result<TestConnectionResult, String> {
    let effective_driver = driver.unwrap_or(ModemDriverKind::JointellyMt6890);
    let effective_pass = if effective_driver == ModemDriverKind::JointellyMt6890 {
        let store = state.modems.read().await;
        let active_secrets = state.secrets.read().await;
        resolve_test_password(
            modem_pass,
            &store,
            &active_secrets,
            profile_id.as_deref(),
            &modem_ip,
        )?
    } else {
        modem_pass.unwrap_or_default()
    };
    Ok(modem::test_profile_connection(effective_driver, &modem_ip, &modem_user, &effective_pass).await)
}

#[tauri::command]
async fn save_modem_profile(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    profile: ModemProfileInput,
    set_active: bool,
) -> Result<SecretsPublicInfo, String> {
    let (store_copy, active_secrets, saved_name, active_changed) = {
        let mut store = state.modems.write().await;
        let prev_active = store
            .active_profile()
            .map(|p| (p.id.clone(), p.driver, p.host.clone()));
        let saved = store.upsert_profile(profile, set_active)?;
        let next_active = store
            .active_profile()
            .map(|p| (p.id.clone(), p.driver, p.host.clone()));
        (
            store.clone(),
            store.effective_active_secrets(),
            saved.name,
            prev_active != next_active,
        )
    };
    let paths = state.paths.clone();
    let to_save = store_copy.clone();
    let acl_warn = tokio::task::spawn_blocking(move || to_save.save(&paths))
        .await
        .map_err(|e| e.to_string())??;

    *state.secrets.write().await = active_secrets.clone();
    if active_changed {
        reset_active_modem_runtime(&app, state.inner(), &active_secrets).await;
    } else {
        state.ubus.invalidate().await;
        state.cached.lock().await.refresh_epoch += 1;
        state.cached.lock().await.has_state = false;
        if active_secrets.modem_proxy.is_empty() {
            let mut s = state.settings.write().await;
            if s.with_proxy {
                s.with_proxy = false;
                let s_copy = s.clone();
                let p_copy = state.paths.clone();
                let _ = tokio::task::spawn_blocking(move || s_copy.save(&p_copy)).await;
            }
        }
    }

    emit_log(&app, state.inner(), format!("Saved modem profile '{saved_name}'."));
    if let Some(w) = acl_warn {
        emit_log(&app, state.inner(), format!("[tech] {w}"));
    }

    let app2 = app.clone();
    let st2 = state.inner().clone();
    tokio::spawn(async move {
        perform_refresh(app2, st2, false).await;
    });
    Ok(SecretsPublicInfo::from_store(&store_copy, &active_secrets, &state.paths))
}

#[tauri::command]
async fn delete_modem_profile(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    profile_id: String,
) -> Result<SecretsPublicInfo, String> {
    let (store_copy, active_secrets, removed, deleted_was_active) = {
        let mut store = state.modems.write().await;
        let was_active = store.active_profile_id.as_deref() == Some(profile_id.as_str());
        let rem = store.delete_profile(&profile_id);
        (store.clone(), store.effective_active_secrets(), rem, rem && was_active)
    };
    if removed {
        let paths = state.paths.clone();
        let to_save = store_copy.clone();
        tokio::task::spawn_blocking(move || to_save.save(&paths))
            .await
            .map_err(|e| e.to_string())??;
        *state.secrets.write().await = active_secrets.clone();
        if deleted_was_active {
            reset_active_modem_runtime(&app, state.inner(), &active_secrets).await;
        }
        emit_log(&app, state.inner(), "Deleted saved modem profile.");
        if deleted_was_active {
            let app2 = app.clone();
            let st2 = state.inner().clone();
            tokio::spawn(async move {
                perform_refresh(app2, st2, true).await;
            });
        }
    }
    Ok(SecretsPublicInfo::from_store(&store_copy, &active_secrets, &state.paths))
}

#[tauri::command]
async fn set_active_modem_profile(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    profile_id: String,
) -> Result<SecretsPublicInfo, String> {
    let (store_copy, active_secrets, name) = {
        let mut store = state.modems.write().await;
        let Some(p) = store.find_profile(&profile_id) else {
            return Err("Modem profile not found.".into());
        };
        let nm = p.name.clone();
        store.active_profile_id = Some(profile_id);
        (store.clone(), store.effective_active_secrets(), nm)
    };
    let paths = state.paths.clone();
    let to_save = store_copy.clone();
    tokio::task::spawn_blocking(move || to_save.save(&paths))
        .await
        .map_err(|e| e.to_string())??;
    *state.secrets.write().await = active_secrets.clone();
    reset_active_modem_runtime(&app, state.inner(), &active_secrets).await;
    emit_log(&app, state.inner(), format!("Switched active modem to '{name}'."));
    let app2 = app.clone();
    let st2 = state.inner().clone();
    tokio::spawn(async move {
        perform_refresh(app2, st2, false).await;
    });
    Ok(SecretsPublicInfo::from_store(&store_copy, &active_secrets, &state.paths))
}

#[tauri::command]
async fn save_credentials(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    modem_ip: String,
    modem_user: String,
    modem_pass: Option<String>,
    modem_proxy: String,
) -> Result<SecretsPublicInfo, String> {
    let valid_ip = validate_modem_ip(&modem_ip)?;
    let valid_proxy = validate_proxy_url(&modem_proxy)?;
    let clean_user = modem_user.trim().to_string();
    let (store_copy, updated) = {
        let mut store = state.modems.write().await;
        if let Some(active) = store.active_profile_mut() {
            active.host = valid_ip;
            active.username = clean_user;
            if let Some(p) = modem_pass {
                if !p.is_empty() {
                    active.password = p;
                }
            }
            active.proxy_url = valid_proxy;
        } else {
            let p = config::ModemProfile {
                id: "default".to_string(),
                name: "Jointelly MT6890".to_string(),
                driver: ModemDriverKind::JointellyMt6890,
                host: valid_ip,
                username: clean_user,
                password: modem_pass.unwrap_or_default(),
                proxy_url: valid_proxy,
                enabled: true,
            };
            store.active_profile_id = Some(p.id.clone());
            store.profiles.push(p);
        }
        (store.clone(), store.effective_active_secrets())
    };

    let paths = state.paths.clone();
    let to_save = store_copy.clone();
    let acl_warn = tokio::task::spawn_blocking(move || to_save.save(&paths))
        .await
        .map_err(|e| e.to_string())??;

    *state.secrets.write().await = updated.clone();
    if updated.modem_proxy.is_empty() {
        let mut s = state.settings.write().await;
        if s.with_proxy {
            s.with_proxy = false;
            let s_copy = s.clone();
            let p_copy = state.paths.clone();
            let _ = tokio::task::spawn_blocking(move || s_copy.save(&p_copy)).await;
        }
    }
    state.ubus.invalidate().await;
    state.cached.lock().await.refresh_epoch += 1;

    emit_log(&app, state.inner(), "Saved modem login details locally.");
    if let Some(w) = acl_warn {
        emit_log(&app, state.inner(), format!("[tech] {w}"));
    }

    let app2 = app.clone();
    let st2 = state.inner().clone();
    tokio::spawn(async move {
        perform_refresh(app2, st2, false).await;
    });
    Ok(SecretsPublicInfo::from_store(&store_copy, &updated, &state.paths))
}

#[tauri::command]
async fn save_all_settings(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    mut settings: AppSettings,
    modem_ip: Option<String>,
    modem_user: Option<String>,
    modem_pass: Option<String>,
    modem_proxy: Option<String>,
) -> Result<SaveAllSettingsResult, String> {
    let valid_sec_ip = validate_modem_ip(&settings.secondary_ping_ip)?;
    settings.secondary_ping_ip = valid_sec_ip;

    let (store_copy, updated_secrets, cred_changed) = if let (Some(ip_raw), Some(user_raw), Some(proxy_raw)) =
        (modem_ip, modem_user, modem_proxy)
    {
        let valid_ip = validate_modem_ip(&ip_raw)?;
        let valid_proxy = validate_proxy_url(&proxy_raw)?;
        let clean_user = user_raw.trim().to_string();
        let new_pass = modem_pass.filter(|p| !p.is_empty());

        let mut store = state.modems.write().await;
        let cur = store.effective_active_secrets();
        let changed = cur.modem_ip != valid_ip
            || cur.modem_user != clean_user
            || cur.modem_proxy != valid_proxy
            || new_pass.is_some();
        if changed {
            if let Some(active) = store.active_profile_mut() {
                active.host = valid_ip;
                active.username = clean_user;
                if let Some(p) = new_pass {
                    active.password = p;
                }
                active.proxy_url = valid_proxy;
            } else {
                let p = config::ModemProfile {
                    id: "default".to_string(),
                    name: "Jointelly MT6890".to_string(),
                    driver: ModemDriverKind::JointellyMt6890,
                    host: valid_ip,
                    username: clean_user,
                    password: new_pass.unwrap_or_default(),
                    proxy_url: valid_proxy,
                    enabled: true,
                };
                store.active_profile_id = Some(p.id.clone());
                store.profiles.push(p);
            }
        }
        let eff = store.effective_active_secrets();
        (store.clone(), eff, changed)
    } else {
        let store = state.modems.read().await.clone();
        let eff = store.effective_active_secrets();
        (store, eff, false)
    };

    if updated_secrets.modem_proxy.is_empty() {
        settings.with_proxy = false;
    }
    settings.sanitize();

    if cred_changed {
        let paths = state.paths.clone();
        let to_save = store_copy.clone();
        let acl_warn = tokio::task::spawn_blocking(move || to_save.save(&paths))
            .await
            .map_err(|e| e.to_string())??;
        *state.secrets.write().await = updated_secrets.clone();
        state.ubus.invalidate().await;
        state.cached.lock().await.refresh_epoch += 1;
        emit_log(&app, state.inner(), "Saved modem login details locally.");
        if let Some(w) = acl_warn {
            emit_log(&app, state.inner(), format!("[tech] {w}"));
        }
    }

    let (prev_watch, prev_proc, prev_presets, prev_lag) = {
        let cur = state.settings.read().await;
        (
            cur.app_watch_enabled,
            cur.app_watch_process.clone(),
            cur.custom_presets.clone(),
            cur.lag_monitor_enabled,
        )
    };
    *state.settings.write().await = settings.clone();
    let paths = state.paths.clone();
    let s_clone = settings.clone();
    tokio::task::spawn_blocking(move || s_clone.save(&paths))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;

    if prev_lag != settings.lag_monitor_enabled {
        sync_lag_monitor_state(&app, state.inner(), settings.lag_monitor_enabled).await;
    }

    if prev_watch != settings.app_watch_enabled || prev_proc != settings.app_watch_process {
        if !settings.app_watch_enabled || prev_proc != settings.app_watch_process {
            state.app_watch.lock().await.reset();
        }
        emit_app_watch_state(
            &app,
            state.inner(),
            AppWatchEvent {
                enabled: settings.app_watch_enabled && !settings.app_watch_process.is_empty(),
                label: String::new(),
                active: false,
                restore_in_s: None,
            },
        )
        .await;
    }

    if prev_presets != settings.custom_presets || prev_proc != settings.app_watch_process {
        rebuild_tray_menu(&app, state.inner()).await;
    }
    sync_window_theme(&app, &settings.theme);

    if cred_changed {
        let app2 = app.clone();
        let st2 = state.inner().clone();
        tokio::spawn(async move {
            perform_refresh(app2, st2, false).await;
        });
    }

    Ok(SaveAllSettingsResult {
        settings,
        secrets_info: SecretsPublicInfo::from_store(&store_copy, &updated_secrets, &state.paths),
    })
}

#[tauri::command]
async fn apply_preset(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    rat: String,
    bands: String,
    name: String,
) -> Result<(), String> {
    let st = state.inner().clone();
    if st.flags.lock().await.busy {
        return Err("Another operation is currently running.".into());
    }
    tokio::spawn(async move {
        let _ = apply_preset_internal(app, st, rat, bands, name, true, None, None).await;
    });
    Ok(())
}

#[tauri::command]
async fn enable_phone_tether(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let st = state.inner().clone();
    if st.flags.lock().await.busy {
        return Err("Another operation is currently running.".into());
    }
    tokio::spawn(async move {
        let _ = enable_phone_tether_internal(app, st).await;
    });
    Ok(())
}

#[tauri::command]
async fn set_wifi_channel(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    channel: String,
) -> Result<(), String> {
    let st = state.inner().clone();
    {
        let mut f = st.flags.lock().await;
        if f.busy {
            return Err("Another operation is currently running.".into());
        }
        f.busy = true;
        f.active_mode = "wifi_ch".into();
    }
    emit_aim_state(&app, &st, false);
    st.cached.lock().await.refresh_epoch += 1;
    emit_busy_state(&app, &st, true, &format!("Setting Ch {channel}..."), "#d29922", "wifi_ch", false).await;

    tokio::spawn(async move {
        emit_log(&app, &st, format!("Setting modem 2.4 GHz channel -> {channel} (0=Auto)..."));
        if let Err(e) = st.ubus.set_wifi_2g_channel_raw(&channel).await {
            emit_log(&app, &st, format!("[ERROR] {e}"));
            let mut f = st.flags.lock().await;
            f.busy = false;
            f.active_mode.clear();
            drop(f);
            st.cached.lock().await.refresh_epoch += 1;
            emit_busy_state(&app, &st, false, "Error", "#f85149", "", false).await;
            return;
        }
        emit_log(&app, &st, "Wi-Fi radio restarting — waiting 12s for reconnect...");
        tokio::select! {
            _ = st.shutdown.cancelled() => {
                let mut f = st.flags.lock().await;
                f.busy = false;
                f.active_mode.clear();
                return;
            },
            _ = tokio::time::sleep(Duration::from_secs(12)) => {}
        }
        st.ubus.invalidate().await;
        match st.ubus.get_wifi_adv_page().await {
            Ok(adv) => {
                let actual = adv
                    .get("2.4G")
                    .and_then(|g| g.get("channel"))
                    .map(|v| v.as_str().map(|s| s.to_string()).unwrap_or_else(|| v.to_string()))
                    .unwrap_or_else(|| "?".to_string());
                if actual == channel {
                    emit_log(
                        &app,
                        &st,
                        format!(
                            "[OK] Verified 2.4 GHz channel is now {}.",
                            if actual == "0" { "Auto".into() } else { format!("Ch {actual}") }
                        ),
                    );
                } else {
                    emit_log(&app, &st, format!("[WARN] Requested Ch {channel}, but modem reports '{actual}'."));
                }
            }
            Err(e) => emit_log(&app, &st, format!("[WARN] Could not verify channel after reconnect: {e}")),
        }
        {
            let mut f = st.flags.lock().await;
            f.busy = false;
            f.active_mode.clear();
        }
        st.cached.lock().await.refresh_epoch += 1;
        emit_busy_state(&app, &st, false, "Connected", "#3fb950", "", false).await;
        perform_refresh(app, st, true).await;
    });
    Ok(())
}

#[tauri::command]
async fn set_wifi_5g(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    action: String,
) -> Result<(), String> {
    let st = state.inner().clone();
    {
        let mut f = st.flags.lock().await;
        if f.busy {
            return Err("Another operation is currently running.".into());
        }
        f.busy = true;
        f.active_mode = "wifi_5g".into();
    }
    emit_aim_state(&app, &st, false);
    st.cached.lock().await.refresh_epoch += 1;
    emit_busy_state(&app, &st, true, &format!("5 GHz {}...", action.to_uppercase()), "#d29922", "wifi_5g", false).await;

    tokio::spawn(async move {
        emit_log(&app, &st, format!("Switching modem 5 GHz Wi-Fi {}...", action.to_uppercase()));
        let ok = match st.ubus.set_wifi_5g(&action).await {
            Ok(res) => {
                emit_log(&app, &st, format!("[OK] 5 GHz Wi-Fi {}: {res}", action.to_uppercase()));
                true
            }
            Err(e) => {
                emit_log(&app, &st, format!("[ERROR] {e}"));
                false
            }
        };
        tokio::select! {
            _ = st.shutdown.cancelled() => {
                let mut f = st.flags.lock().await;
                f.busy = false;
                f.active_mode.clear();
                return;
            },
            _ = tokio::time::sleep(Duration::from_secs(2)) => {}
        }
        {
            let mut f = st.flags.lock().await;
            f.busy = false;
            f.active_mode.clear();
        }
        st.cached.lock().await.refresh_epoch += 1;
        if ok {
            emit_busy_state(&app, &st, false, "Connected", "#3fb950", "", false).await;
        } else {
            emit_busy_state(&app, &st, false, "Error", "#f85149", "", false).await;
        }
        perform_refresh(app, st, true).await;
    });
    Ok(())
}

async fn sync_lag_monitor_state(app: &AppHandle, st: &Arc<AppState>, enabled: bool) {
    if let Some(ref th) = *st.tray_handles.lock().await {
        let _ = th.lag_monitor_item.set_checked(enabled);
    }
    if !enabled {
        st.lag_monitor.lock().await.reset();
        update_tray_icon(app, st, "#1f6feb", 3, "NetMark — Ready").await;
    } else {
        update_tray_icon(app, st, "#2ea043", 3, "NetMark — Monitoring").await;
    }
    let _ = app.emit("lag-monitor-state", serde_json::json!({ "enabled": enabled }));
}

#[tauri::command]
async fn set_lag_monitor(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    enabled: bool,
) -> Result<bool, String> {
    let snapshot = {
        let mut s = state.settings.write().await;
        s.lag_monitor_enabled = enabled;
        s.clone()
    };
    let paths = state.paths.clone();
    tokio::task::spawn_blocking(move || snapshot.save(&paths))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    sync_lag_monitor_state(&app, state.inner(), enabled).await;
    emit_log(
        &app,
        state.inner(),
        if enabled {
            "Background lag monitor enabled (silent)."
        } else {
            "Background lag monitor stopped."
        },
    );
    Ok(enabled)
}

#[tauri::command]
async fn get_incidents(state: State<'_, Arc<AppState>>) -> Result<Vec<LagIncident>, String> {
    let paths = state.paths.clone();
    tokio::task::spawn_blocking(move || monitor::load_incidents(&paths))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn clear_incidents(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let paths = state.paths.clone();
    tokio::task::spawn_blocking(move || monitor::clear_incidents(&paths))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn run_wifi_scan_only(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<WifiScanOnlyResult, String> {
    let res = network::run_wifi_scan_only().await;
    *state.last_wifi_scan.lock().await = Some(res.clone());
    if !res.verdicts.is_empty() {
        *state.last_verdicts.lock().await = res.verdicts.clone();
        let _ = app.emit("verdicts-update", &res.verdicts);
    }
    let _ = app.emit("wifi-scan-result", &res);
    Ok(res)
}

#[tauri::command]
async fn get_shareable_report(
    state: State<'_, Arc<AppState>>,
    include_latest_wifi: bool,
    include_latest_bench: bool,
) -> Result<String, String> {
    let paths = state.paths.clone();
    let (hist, incidents) = tokio::task::spawn_blocking(move || {
        (history::load_history(&paths), monitor::load_incidents(&paths))
    })
    .await
    .map_err(|e| e.to_string())?;

    let pc = match state.last_pc_link.lock().await.clone() {
        Some(p) => p,
        None => platform::get_pc_link_info_cached(10).await,
    };
    let wf_ssid = state
        .last_wifi_scan
        .lock()
        .await
        .as_ref()
        .map(|s| s.interface.ssid.clone())
        .unwrap_or_default();
    let store = state.modems.read().await.clone();
    let mut secret_list: Vec<String> = Vec::new();
    if !wf_ssid.is_empty() {
        secret_list.push(wf_ssid);
    }
    for p in &store.profiles {
        if !p.username.is_empty() {
            secret_list.push(p.username.clone());
        }
        if !p.password.is_empty() {
            secret_list.push(p.password.clone());
        }
        if !p.proxy_url.is_empty() {
            secret_list.push(p.proxy_url.clone());
        }
        if !p.host.is_empty() {
            secret_list.push(p.host.clone());
        }
    }
    let secret_refs: Vec<&str> = secret_list.iter().map(|s| s.as_str()).collect();
    let latest_wifi = if include_latest_wifi {
        hist.wifi_checks.last()
    } else {
        None
    };
    let latest_bench = if include_latest_bench {
        hist.benchmarks.last()
    } else {
        None
    };
    let os_name = if cfg!(windows) {
        "Windows"
    } else if cfg!(target_os = "linux") {
        "Linux"
    } else {
        std::env::consts::OS
    };
    Ok(diagnostics::build_shareable_report(
        diagnostics::ShareableReportInput {
            app_version: env!("CARGO_PKG_VERSION"),
            os_name,
            link_type: &pc.link_type,
            link_speed: &pc.speed,
            latest_wifi,
            latest_bench,
            incidents: &incidents,
            sensitive_strings: &secret_refs,
        },
    ))
}

#[tauri::command]
async fn run_quick_test(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    note: String,
    with_proxy: bool,
) -> Result<(), String> {
    let st = state.inner().clone();
    let cancel = CancellationToken::new();
    {
        let mut f = st.flags.lock().await;
        if f.busy {
            return Err("Another operation is currently running.".into());
        }
        f.busy = true;
        f.active_mode = "quick".into();
        f.active_cancel = Some(cancel.clone());
    }
    emit_aim_state(&app, &st, false);
    emit_busy_state(&app, &st, true, "Running Quick Test...", "#d29922", "quick", true).await;
    let (proxy_url, can_modem, fallback_gw) = {
        let store = st.modems.read().await;
        let sec = st.secrets.read().await;
        let drv = store.active_profile().map(|p| p.driver);
        (
            sec.modem_proxy.clone(),
            drv == Some(ModemDriverKind::JointellyMt6890) && sec.has_credentials(),
            store.active_profile().map(|p| p.host.clone()),
        )
    };
    let (sec_label, sec_ip) = {
        let s = st.settings.read().await;
        (s.secondary_ping_label.clone(), s.secondary_ping_ip.clone())
    };

    tokio::spawn(async move {
        let app_c = app.clone();
        let st_c = st.clone();
        let ubus_opt = if can_modem { Some(&st.ubus) } else { None };
        let res = network::run_quick_test(
            ubus_opt,
            fallback_gw.as_deref(),
            &st.paths,
            if note.trim().is_empty() { "gui_quick" } else { note.trim() },
            &sec_label,
            &sec_ip,
            with_proxy && !proxy_url.is_empty(),
            &proxy_url,
            &cancel,
            move |m| emit_log(&app_c, &st_c, m),
        )
        .await;
        {
            let mut f = st.flags.lock().await;
            f.busy = false;
            f.active_mode.clear();
            f.active_cancel = None;
        }
        st.cached.lock().await.refresh_epoch += 1;
        match res {
            Ok(Some(ev)) => {
                *st.last_quick_result.lock().await = Some(ev.clone());
                *st.last_verdicts.lock().await = ev.verdicts.clone();
                let _ = app.emit("quick-test-result", &ev);
                let _ = app.emit("verdicts-update", &ev.verdicts);
                emit_busy_state(&app, &st, false, "Ready", "#3fb950", "", false).await;
            }
            Ok(None) => emit_busy_state(&app, &st, false, "Ready", "#3fb950", "", false).await,
            Err(e) => {
                emit_log(&app, &st, format!("[ERROR] {e}"));
                emit_busy_state(&app, &st, false, "Error", "#f85149", "", false).await;
            }
        }
        perform_refresh(app, st, true).await;
    });
    Ok(())
}

#[tauri::command]
async fn run_wifi_check(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let st = state.inner().clone();
    let cancel = CancellationToken::new();
    {
        let mut f = st.flags.lock().await;
        if f.busy {
            return Err("Another operation is currently running.".into());
        }
        f.busy = true;
        f.active_mode = "wifi".into();
        f.active_cancel = Some(cancel.clone());
    }
    emit_aim_state(&app, &st, false);
    emit_busy_state(&app, &st, true, "Running Wi-Fi Check...", "#d29922", "wifi", true).await;
    let (can_modem, fallback_gw) = {
        let store = st.modems.read().await;
        let sec = st.secrets.read().await;
        let drv = store.active_profile().map(|p| p.driver);
        (
            drv == Some(ModemDriverKind::JointellyMt6890) && sec.has_credentials(),
            store.active_profile().map(|p| p.host.clone()),
        )
    };

    tokio::spawn(async move {
        let app_c = app.clone();
        let st_c = st.clone();
        let ubus_opt = if can_modem { Some(&st.ubus) } else { None };
        let res = network::run_wifi_check(
            ubus_opt,
            fallback_gw.as_deref(),
            &st.paths,
            &cancel,
            move |m| emit_log(&app_c, &st_c, m),
        )
        .await;
        {
            let mut f = st.flags.lock().await;
            f.busy = false;
            f.active_mode.clear();
            f.active_cancel = None;
        }
        match res {
            Ok(Some(ev)) => {
                *st.last_wifi_scan.lock().await = Some(WifiScanOnlyResult {
                    timestamp: ev.timestamp.clone(),
                    interface: ev.interface.clone(),
                    channel_map: ev.channel_map.clone(),
                    verdicts: ev.verdicts.clone(),
                });
                *st.last_verdicts.lock().await = ev.verdicts.clone();
                let _ = app.emit("wifi-check-result", &ev);
                let _ = app.emit("verdicts-update", &ev.verdicts);
                emit_busy_state(&app, &st, false, "Ready", "#3fb950", "", false).await;
            }
            Ok(None) => emit_busy_state(&app, &st, false, "Ready", "#3fb950", "", false).await,
            Err(e) => {
                emit_log(&app, &st, format!("[ERROR] {e}"));
                emit_busy_state(&app, &st, false, "Error", "#f85149", "", false).await;
            }
        }
        perform_refresh(app, st, true).await;
    });
    Ok(())
}

#[tauri::command]
async fn run_band_sweep(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    with_proxy: bool,
) -> Result<(), String> {
    let st = state.inner().clone();
    let cancel = CancellationToken::new();
    {
        let mut f = st.flags.lock().await;
        if f.busy {
            return Err("Another operation is currently running.".into());
        }
        f.busy = true;
        f.active_mode = "sweep".into();
        f.active_cancel = Some(cancel.clone());
    }
    st.sweep_active.store(true, Ordering::Release);
    emit_aim_state(&app, &st, false);
    emit_busy_state(&app, &st, true, "Running Band Sweep...", "#d29922", "sweep", true).await;
    let proxy_url = st.secrets.read().await.modem_proxy.clone();
    let (sec_label, sec_ip) = {
        let s = st.settings.read().await;
        (s.secondary_ping_label.clone(), s.secondary_ping_ip.clone())
    };

    tokio::spawn(async move {
        let app_c = app.clone();
        let st_c = st.clone();
        let res = network::run_band_sweep(
            &st.ubus,
            &st.paths,
            "B42,B3,B7,B1",
            "gui_sweep",
            &sec_label,
            &sec_ip,
            with_proxy && !proxy_url.is_empty(),
            &proxy_url,
            &cancel,
            move |m| emit_log(&app_c, &st_c, m),
        )
        .await;
        st.sweep_active.store(false, Ordering::Release);
        st.sweep_done.notify_waiters();
        {
            let mut f = st.flags.lock().await;
            f.busy = false;
            f.active_mode.clear();
            f.active_cancel = None;
        }
        st.cached.lock().await.refresh_epoch += 1;
        match res {
            Ok(()) => emit_busy_state(&app, &st, false, "Connected", "#3fb950", "", false).await,
            Err(e) => {
                emit_log(&app, &st, format!("[ERROR] {e}"));
                emit_busy_state(&app, &st, false, "Error", "#f85149", "", false).await;
            }
        }
        if !st.really_quit.load(Ordering::Acquire) {
            perform_refresh(app, st, true).await;
        }
    });
    Ok(())
}

#[tauri::command]
async fn stop_active_task(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let cancel = state.flags.lock().await.active_cancel.clone();
    if let Some(c) = cancel {
        emit_log(&app, state.inner(), "Stopping active task & rolling back safely if sweeping...");
        c.cancel();
    }
    Ok(())
}

#[tauri::command]
async fn set_aim_mode(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    active: bool,
) -> Result<(), String> {
    if active && state.flags.lock().await.busy {
        emit_aim_state(&app, state.inner(), false);
        return Ok(());
    }
    state.aim_active.store(active, Ordering::Release);
    if active {
        state.aim_peaks.lock().await.reset();
        let tgt = state.settings.read().await.aim_target.clone();
        emit_log(&app, state.inner(), format!("Aim Mode ON (target={tgt})."));
    } else {
        let p = state.aim_peaks.lock().await;
        let mut parts = Vec::new();
        if p.router_rssi.is_some() || p.client_rssi.is_some() {
            parts.push(format!(
                "Peak Rtr={} dBm, Client={} dBm",
                p.router_rssi.map(|v| format!("{v:.1}")).unwrap_or_else(|| "—".into()),
                p.client_rssi.map(|v| v.to_string()).unwrap_or_else(|| "—".into()),
            ));
        }
        if p.rsrp.is_some() || p.sinr.is_some() {
            parts.push(format!(
                "Peak RSRP={} dBm, SINR={} dB",
                p.rsrp.map(|v| format!("{v:.0}")).unwrap_or_else(|| "—".into()),
                p.sinr.map(|v| format!("{v:+.1}")).unwrap_or_else(|| "—".into()),
            ));
        }
        if parts.is_empty() {
            emit_log(&app, state.inner(), "Aim Mode OFF.");
        } else {
            emit_log(&app, state.inner(), format!("Aim Mode OFF — {}.", parts.join("; ")));
        }
    }
    Ok(())
}

#[tauri::command]
async fn reset_aim_peak(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    state.aim_peaks.lock().await.reset();
    Ok(())
}

#[tauri::command]
async fn get_history(state: State<'_, Arc<AppState>>) -> Result<HistoryPayload, String> {
    let paths = state.paths.clone();
    tokio::task::spawn_blocking(move || history::load_history(&paths))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn open_data_folder(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    platform::open_folder(&state.paths.data_dir)
}

#[tauri::command]
async fn open_modem_webui(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let active_host = state
        .modems
        .read()
        .await
        .active_profile()
        .map(|p| p.host.clone());
    let ip = if let Some(h) = active_host {
        h
    } else {
        network::resolve_gateway_ip(None).await
    };
    let url = format!("https://{ip}");
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
async fn is_sweep_active(state: State<'_, Arc<AppState>>) -> Result<bool, String> {
    Ok(state.sweep_active.load(Ordering::Acquire))
}

#[tauri::command]
async fn quit_app(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let st = state.inner().clone();
    tokio::spawn(async move {
        graceful_quit(app, st).await;
    });
    Ok(())
}

fn spawn_background_loops(app: AppHandle, st: Arc<AppState>) {
    // 1. Auto 5s refresh loop
    {
        let app = app.clone();
        let st = st.clone();
        tauri::async_runtime::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(5));
            interval.tick().await;
            loop {
                tokio::select! {
                    _ = st.shutdown.cancelled() => break,
                    _ = interval.tick() => {
                        let auto_on = st.settings.read().await.auto_refresh;
                        let busy = st.flags.lock().await.busy;
                        let aim = st.aim_active.load(Ordering::Acquire);
                        if auto_on && !busy && !aim {
                            perform_refresh(app.clone(), st.clone(), true).await;
                        }
                    }
                }
            }
        });
    }

    // 2. Live Ping 2s loop
    {
        let app = app.clone();
        let st = st.clone();
        tauri::async_runtime::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(2));
            loop {
                tokio::select! {
                    _ = st.shutdown.cancelled() => break,
                    _ = interval.tick() => {
                        let (enabled, target, sec_ip) = {
                            let s = st.settings.read().await;
                            (s.live_ping, s.ping_target.clone(), s.secondary_ping_ip.clone())
                        };
                        if !enabled || !st.window_visible.load(Ordering::Acquire) {
                            continue;
                        }
                        let busy = st.flags.lock().await.busy;
                        let aim = st.aim_active.load(Ordering::Acquire);
                        if busy || aim {
                            let _ = app.emit("ping-sample", PingSampleEvent {
                                gw_ms: None,
                                wan_ms: None,
                                target,
                                paused: true,
                            });
                            continue;
                        }
                        let fallback_gw = st.modems.read().await.active_profile().map(|p| p.host.clone());
                        let gw_ip = network::resolve_gateway_ip(fallback_gw.as_deref()).await;
                        let wan_ip = if target == "1.1.1.1" {
                            config::CF_IP.to_string()
                        } else if !sec_ip.is_empty() {
                            sec_ip
                        } else {
                            config::DEFAULT_SECONDARY_PING_IP.to_string()
                        };
                        let (gw_ms, wan_ms) = tokio::join!(
                            platform::ping_once_ms(&gw_ip, 800),
                            platform::ping_once_ms(&wan_ip, 900),
                        );
                        let _ = app.emit("ping-sample", PingSampleEvent {
                            gw_ms,
                            wan_ms,
                            target,
                            paused: false,
                        });
                    }
                }
            }
        });
    }

    // 3. Aim Mode loop (1.5s Wi-Fi/Cellular, 2.0s USB Phone)
    {
        let app = app.clone();
        let st = st.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                if st.shutdown.is_cancelled() { break; }
                let active = st.aim_active.load(Ordering::Acquire);
                let visible = st.window_visible.load(Ordering::Acquire);
                let busy = st.flags.lock().await.busy;
                if !active || busy || !visible {
                    tokio::select! {
                        _ = st.shutdown.cancelled() => break,
                        _ = tokio::time::sleep(Duration::from_millis(250)) => continue,
                    }
                }
                let sel = st.settings.read().await.aim_target.clone();
                let prefer_phone = st.cached.lock().await.cur_is_usb_tether;
                let sleep_ms = poll_and_emit_aim(&app, &st, &sel, prefer_phone).await;
                tokio::select! {
                    _ = st.shutdown.cancelled() => break,
                    _ = tokio::time::sleep(Duration::from_millis(sleep_ms)) => {}
                }
            }
        });
    }

    // 4. Configurable App Auto-Band watcher (5s) with failure revert
    {
        let app = app.clone();
        let st = st.clone();
        tauri::async_runtime::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(5));
            loop {
                tokio::select! {
                    _ = st.shutdown.cancelled() => break,
                    _ = interval.tick() => {
                        let (enabled, proc_name, target_rat, target_bands, cooldown_s) = {
                            let s = st.settings.read().await;
                            (
                                s.app_watch_enabled,
                                s.app_watch_process.clone(),
                                s.app_watch_rat.clone(),
                                s.app_watch_bands.clone(),
                                s.app_watch_cooldown_s,
                            )
                        };
                        if !enabled || proc_name.trim().is_empty() { continue; }
                        let busy = st.flags.lock().await.busy;
                        if busy { continue; }
                        let Some(running) = platform::is_process_running(&proc_name).await else {
                            continue;
                        };
                        let (has_state, rat, lk_st, b4, b5) = {
                            let c = st.cached.lock().await;
                            (c.has_state, c.cur_rat.clone(), c.cur_lock_state.clone(), c.cur_bands.clone(), c.cur_bands_5g.clone())
                        };
                        let snapshot_before = st.app_watch.lock().await.clone();
                        let action = st.app_watch.lock().await.step(
                            running,
                            Instant::now(),
                            busy,
                            has_state,
                            &rat,
                            &lk_st,
                            &b4,
                            &b5,
                            &target_rat,
                            &target_bands,
                            cooldown_s,
                        );
                        match action {
                            AppWatchTransition::None => {}
                            AppWatchTransition::UpdateLabel { label, active, restore_in_s } => {
                                emit_app_watch_state(&app, &st, AppWatchEvent { enabled: true, label, active, restore_in_s }).await;
                            }
                            AppWatchTransition::SwitchToTarget { saved_label } => {
                                emit_log(
                                    &app,
                                    &st,
                                    format!("{proc_name} detected -> switching to {target_bands} (RAT {target_rat}); saved {saved_label} for restore."),
                                );
                                emit_app_watch_state(&app, &st, AppWatchEvent { enabled: true, label: "Active".into(), active: true, restore_in_s: None }).await;
                                let label = format!("Auto-Band ({proc_name})");
                                if let Err(e) = apply_preset_internal(app.clone(), st.clone(), target_rat, target_bands, label, false, None, None).await {
                                    emit_log(&app, &st, format!("[warn] App Auto-Band switch failed ({e}); will retry on next poll."));
                                    *st.app_watch.lock().await = snapshot_before;
                                    emit_app_watch_state(&app, &st, AppWatchEvent { enabled: true, label: String::new(), active: false, restore_in_s: None }).await;
                                }
                            }
                            AppWatchTransition::Restore { rat, state, b4, b5, label } => {
                                emit_log(&app, &st, format!("{cooldown_s}s cooldown elapsed -> restoring {label}."));
                                let bands_str = if b4.is_empty() { "FULL".into() } else { b4.join(",") };
                                match apply_preset_internal(app.clone(), st.clone(), rat.clone(), bands_str, label, false, Some(state.clone()), Some(b5.clone())).await {
                                    Ok(()) => {
                                        emit_app_watch_state(&app, &st, AppWatchEvent { enabled: true, label: String::new(), active: false, restore_in_s: None }).await;
                                    }
                                    Err(e) => {
                                        emit_log(&app, &st, format!("[warn] App Auto-Band restore failed ({e}); retrying in 15s."));
                                        let mut aw = st.app_watch.lock().await;
                                        aw.prev_config = Some((rat, state, b4, b5));
                                        aw.restore_deadline = Some(Instant::now() + Duration::from_secs(15));
                                        drop(aw);
                                        emit_app_watch_state(&app, &st, AppWatchEvent { enabled: true, label: "Restore in 15s".into(), active: false, restore_in_s: Some(15) }).await;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        });
    }

    // 5. On-demand Silent Lag Recorder (2s poll, zero OS popup notifications)
    {
        let app = app.clone();
        let st = st.clone();
        tauri::async_runtime::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(2));
            loop {
                tokio::select! {
                    _ = st.shutdown.cancelled() => break,
                    _ = interval.tick() => {
                        let enabled = st.settings.read().await.lag_monitor_enabled;
                        if !enabled {
                            continue;
                        }
                        if st.flags.lock().await.busy || st.aim_active.load(Ordering::Acquire) {
                            continue;
                        }
                        let fallback_gw = st.modems.read().await.active_profile().map(|p| p.host.clone());
                        let gw_ip = network::resolve_gateway_ip(fallback_gw.as_deref()).await;
                        let pc_link_now = platform::get_pc_link_info_cached(20).await;
                        let is_wifi_link = pc_link_now.link_type == "wifi" || pc_link_now.link_type == "unknown";
                        let (gw_ms, wan_ms, wf) = if is_wifi_link {
                            tokio::join!(
                                platform::ping_once_ms(&gw_ip, 800),
                                platform::ping_once_ms(config::CF_IP, 1000),
                                platform::get_wifi_interface_info(),
                            )
                        } else {
                            let (g, w) = tokio::join!(
                                platform::ping_once_ms(&gw_ip, 800),
                                platform::ping_once_ms(config::CF_IP, 1000),
                            );
                            (g, w, platform::WifiInterfaceInfo::default())
                        };
                        let sample = monitor::MonitorSample {
                            timestamp: monitor::now_iso_local(),
                            gw_ms,
                            wan_ms,
                            wifi_connected: is_wifi_link && wf.connected,
                            rssi_dbm: if is_wifi_link { wf.rssi_dbm } else { None },
                            is_wifi_link,
                        };
                        let (incidents, health) = {
                            let mut mon = st.lag_monitor.lock().await;
                            let inc = mon.push_sample(sample);
                            (inc, mon.health_status())
                        };
                        for inc in incidents {
                            let paths = st.paths.clone();
                            let inc_c = inc.clone();
                            let _ = tokio::task::spawn_blocking(move || {
                                monitor::append_incident(&paths, &inc_c);
                            })
                            .await;
                            let _ = app.emit("lag-incident", &inc);
                        }
                        let (color, bars, tip) = match health {
                            "fault" => ("#f85149", 1u8, "NetMark — Monitoring (Connection issue)"),
                            "warn" => ("#d29922", 2u8, "NetMark — Monitoring (Recent lag spike)"),
                            _ => ("#2ea043", 3u8, "NetMark — Monitoring (Healthy)"),
                        };
                        update_tray_icon(&app, &st, color, bars, tip).await;
                    }
                }
            }
        });
    }
}

async fn poll_and_emit_aim(app: &AppHandle, st: &Arc<AppState>, sel: &str, prefer_phone: bool) -> u64 {
    if sel == "Modem Cellular" {
        match st.ubus.get_cellular_aim_rf().await {
            Ok(rf) => {
                let (pk_rsrp, pk_sinr) = {
                    let mut p = st.aim_peaks.lock().await;
                    let key = ("cell".to_string(), "modem".to_string());
                    if p.source_key.as_ref() != Some(&key) {
                        p.reset();
                        p.source_key = Some(key);
                    }
                    if let Some(v) = rf.rsrp_dbm {
                        if p.rsrp.map(|cur| v > cur).unwrap_or(true) { p.rsrp = Some(v); }
                    }
                    if let Some(v) = rf.sinr_db {
                        if p.sinr.map(|cur| v > cur).unwrap_or(true) { p.sinr = Some(v); }
                    }
                    (p.rsrp, p.sinr)
                };
                let color = match rf.health_level {
                    2 => "#3fb950",
                    1 => "#d29922",
                    _ => "#f85149",
                };
                let _ = app.emit("aim-update", AimUpdateEvent {
                    kind: "cell".into(),
                    message: None,
                    client_label: None, client_rssi: None, client_speed: None,
                    router_rssi: None, chains: Vec::new(), chains_raw: None,
                    asym_db: None, spread_db: None, peak_router: None, peak_client: None,
                    cell_rf: Some(rf), peak_rsrp: pk_rsrp, peak_sinr: pk_sinr,
                    color: color.into(),
                });
            }
            Err(e) => {
                let _ = app.emit("aim-update", AimUpdateEvent {
                    kind: "error".into(),
                    message: Some(e.to_string()),
                    client_label: None, client_rssi: None, client_speed: None,
                    router_rssi: None, chains: Vec::new(), chains_raw: None,
                    asym_db: None, spread_db: None, peak_router: None, peak_client: None,
                    cell_rf: None, peak_rsrp: None, peak_sinr: None, color: "#f85149".into(),
                });
            }
        }
        return 1500;
    }

    let use_phone_first = sel == "USB Phone" || (sel == "Auto" && prefer_phone);
    let can_modem = {
        let store = st.modems.read().await;
        let sec = st.secrets.read().await;
        store.active_profile().map(|p| p.driver) == Some(ModemDriverKind::JointellyMt6890)
            && sec.has_credentials()
    };
    let ue_fut = async {
        if can_modem {
            st.ubus.get_ue_data().await.ok()
        } else {
            None
        }
    };

    let (kind, phone_opt, wf_opt, ue_opt) = if use_phone_first {
        let (ue, ph) = tokio::join!(ue_fut, adb::query_adb_phone_info());
        ("phone", Some(ph), None, ue)
    } else {
        let (ue, wf) = tokio::join!(ue_fut, platform::get_wifi_interface_info());
        if sel == "Auto" && !wf.connected {
            let ph = adb::query_adb_phone_info().await;
            ("phone", Some(ph), None, ue)
        } else {
            ("wifi", None, Some(wf), ue)
        }
    };

    let ue = ue_opt.unwrap_or(serde_json::Value::Null);

    let (client_label, client_rssi, client_speed, rc, src_key, next_ms) = if kind == "phone" {
        let ph = phone_opt.unwrap_or_default();
        if !ph.connected {
            let _ = app.emit("aim-update", AimUpdateEvent {
                kind: "disconnected".into(),
                message: Some(ph.status_msg.unwrap_or_else(|| "No ADB phone detected.".into())),
                client_label: Some("USB Phone".into()), client_rssi: None, client_speed: None,
                router_rssi: None, chains: Vec::new(), chains_raw: None,
                asym_db: None, spread_db: None, peak_router: None, peak_client: None,
                cell_rf: None, peak_rsrp: None, peak_sinr: None, color: "#d29922".into(),
            });
            return 2000;
        }
        let rc = ubus::match_router_client(&ue, &ph.mac, &ph.ip);
        let key = ("phone".to_string(), if !ph.mac.is_empty() { ph.mac.clone() } else { ph.model.clone() });
        let spd = if ph.speed.is_empty() { None } else { Some(ph.speed) };
        (ph.model, ph.rssi_dbm, spd, rc, key, 2000u64)
    } else {
        let wf = wf_opt.unwrap_or_default();
        if !wf.connected {
            let _ = app.emit("aim-update", AimUpdateEvent {
                kind: "disconnected".into(),
                message: Some("PC Wi-Fi not connected (try 'USB Phone' or 'Modem Cellular').".into()),
                client_label: Some("PC Wi-Fi".into()), client_rssi: None, client_speed: None,
                router_rssi: None, chains: Vec::new(), chains_raw: None,
                asym_db: None, spread_db: None, peak_router: None, peak_client: None,
                cell_rf: None, peak_rsrp: None, peak_sinr: None, color: "#d29922".into(),
            });
            return 1500;
        }
        let rc = ubus::match_router_client(&ue, &wf.mac, "");
        let key = ("wifi".to_string(), if !wf.mac.is_empty() { wf.mac.clone() } else { wf.name.clone() });
        let spd = wf.rx_rate_mbps.map(|r| format!("{r:.0} Mbps"));
        ("PC".to_string(), wf.rssi_dbm, spd, rc, key, 1500u64)
    };

    let router_rssi = rc.as_ref().and_then(|c| c.rssi_avg_dbm);
    let chains = rc.as_ref().map(|c| c.rssi_chains.clone()).unwrap_or_default();
    let chains_raw = rc.as_ref().map(|c| c.rssi_raw.clone());
    let spread_db = rc.as_ref().and_then(|c| c.chain_spread_db);
    let asym_db = match (client_rssi, router_rssi) {
        (Some(c), Some(r)) => Some((((c as f64) - r) * 10.0).round() / 10.0),
        _ => None,
    };

    let (peak_router, peak_client) = {
        let mut p = st.aim_peaks.lock().await;
        if p.source_key.as_ref() != Some(&src_key) {
            p.reset();
            p.source_key = Some(src_key);
        }
        if let Some(r) = router_rssi {
            if p.router_rssi.map(|cur| r > cur).unwrap_or(true) { p.router_rssi = Some(r); }
        }
        if let Some(c) = client_rssi {
            if p.client_rssi.map(|cur| c > cur).unwrap_or(true) { p.client_rssi = Some(c); }
        }
        (p.router_rssi, p.client_rssi)
    };

    let color = match router_rssi.or_else(|| client_rssi.map(|v| v as f64)) {
        Some(r) if r >= -70.0 => "#3fb950",
        Some(r) if r >= -80.0 => "#d29922",
        _ => "#f85149",
    };

    let _ = app.emit("aim-update", AimUpdateEvent {
        kind: kind.into(),
        message: None,
        client_label: Some(client_label),
        client_rssi,
        client_speed,
        router_rssi,
        chains,
        chains_raw,
        asym_db,
        spread_db,
        peak_router,
        peak_client,
        cell_rf: None,
        peak_rsrp: None,
        peak_sinr: None,
        color: color.into(),
    });
    next_ms
}

fn setup_tray(app: &AppHandle, st: Arc<AppState>) -> tauri::Result<()> {
    let (settings, is_mt6890_active) = tauri::async_runtime::block_on(async {
        let s = st.settings.read().await.clone();
        let mt = st
            .modems
            .read()
            .await
            .active_profile()
            .map(|p| p.driver == ModemDriverKind::JointellyMt6890)
            .unwrap_or(false);
        (s, mt)
    });
    let (menu, lag_monitor_item, app_watch_item, busy_items) =
        build_tray_menu(app, &settings, is_mt6890_active, false)?;

    let handles = TrayHandles {
        lag_monitor_item,
        app_watch_item,
        busy_items,
        last_icon_sig: Some(("#1f6feb".to_string(), 3)),
    };
    tauri::async_runtime::block_on(async {
        *st.tray_handles.lock().await = Some(handles);
    });

    let st_ev = st.clone();
    TrayIconBuilder::with_id("main-tray")
        .icon(tray::make_signal_icon("#1f6feb", 3))
        .tooltip("NetMark — Ready")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(move |tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                let app = tray.app_handle();
                if st_ev.window_visible.load(Ordering::Acquire) {
                    hide_and_destroy_main_window(app, &st_ev);
                } else {
                    show_or_create_main_window(app, &st_ev);
                }
            }
        })
        .on_menu_event(move |app, event| {
            let id = event.id().as_ref().to_string();
            let app_c = app.clone();
            let st_c = st.clone();
            if let Some(preset_id) = id.strip_prefix("preset_custom:") {
                let pid = preset_id.to_string();
                tauri::async_runtime::spawn(async move {
                    let found = st_c
                        .settings
                        .read()
                        .await
                        .custom_presets
                        .iter()
                        .find(|p| p.id == pid)
                        .cloned();
                    if let Some(p) = found {
                        let _ = apply_preset_internal(app_c, st_c, p.rat, p.bands, p.name, true, None, None).await;
                    }
                });
                return;
            }
            match id.as_str() {
                "show" => {
                    if st_c.window_visible.load(Ordering::Acquire) {
                        hide_and_destroy_main_window(app, &st_c);
                    } else {
                        show_or_create_main_window(app, &st_c);
                    }
                }
                "refresh" => {
                    tauri::async_runtime::spawn(async move {
                        if !st_c.flags.lock().await.busy {
                            perform_refresh(app_c, st_c, false).await;
                        }
                    });
                }
                "preset_auto4g" => {
                    tauri::async_runtime::spawn(async move {
                        let _ = apply_preset_internal(app_c, st_c, "3".into(), "FULL".into(), "Auto 4G (FULL)".into(), true, None, None).await;
                    });
                }
                "tether" => {
                    tauri::async_runtime::spawn(async move {
                        let _ = enable_phone_tether_internal(app_c, st_c).await;
                    });
                }
                "lag_monitor" => {
                    tauri::async_runtime::spawn(async move {
                        let (new_val, snapshot) = {
                            let mut s = st_c.settings.write().await;
                            s.lag_monitor_enabled = !s.lag_monitor_enabled;
                            (s.lag_monitor_enabled, s.clone())
                        };
                        let paths = st_c.paths.clone();
                        let _ = tokio::task::spawn_blocking(move || snapshot.save(&paths)).await;
                        sync_lag_monitor_state(&app_c, &st_c, new_val).await;
                    });
                }
                "app_watch" => {
                    tauri::async_runtime::spawn(async move {
                        let (new_val, snapshot) = {
                            let mut s = st_c.settings.write().await;
                            if s.app_watch_process.trim().is_empty() {
                                return;
                            }
                            s.app_watch_enabled = !s.app_watch_enabled;
                            (s.app_watch_enabled, s.clone())
                        };
                        let paths = st_c.paths.clone();
                        let _ = tokio::task::spawn_blocking(move || snapshot.save(&paths)).await;
                        if !new_val { st_c.app_watch.lock().await.reset(); }
                        emit_app_watch_state(&app_c, &st_c, AppWatchEvent {
                            enabled: new_val, label: String::new(), active: false, restore_in_s: None
                        }).await;
                    });
                }
                "webui" => {
                    tauri::async_runtime::spawn(async move {
                        let active_host = st_c
                            .modems
                            .read()
                            .await
                            .active_profile()
                            .map(|p| p.host.clone());
                        let ip = if let Some(h) = active_host {
                            h
                        } else {
                            network::resolve_gateway_ip(None).await
                        };
                        let _ = app_c.opener().open_url(format!("https://{ip}"), None::<&str>);
                    });
                }
                "quit" => {
                    tauri::async_runtime::spawn(async move {
                        graceful_quit(app_c, st_c).await;
                    });
                }
                _ => {}
            }
        })
        .build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let start_minimized = std::env::args().any(|a| a == "--minimized");
    let app_state = Arc::new(AppState::new(start_minimized));

    let state_for_setup = app_state.clone();
    let state_for_win = app_state.clone();
    let state_for_single = app_state.clone();
    let state_for_run = app_state.clone();

    let app = tauri::Builder::default()
        .manage(app_state)
        .plugin(
            tauri_plugin_opener::Builder::new()
                .open_js_links_on_click(false)
                .build(),
        )
        .plugin(tauri_plugin_single_instance::init(move |app, _args, _cwd| {
            show_or_create_main_window(app, &state_for_single);
        }))
        .on_window_event(move |window, event| match event {
            // Lock-free atomic checks inside Win32 WndProc (zero block_on deadlock hazard!).
            WindowEvent::CloseRequested { api, .. } => {
                let really_quit = state_for_win.really_quit.load(Ordering::Acquire);
                let has_tray = state_for_win.tray_available.load(Ordering::Acquire);
                if !really_quit && has_tray {
                    api.prevent_close();
                    hide_and_destroy_main_window(window.app_handle(), &state_for_win);
                }
            }
            WindowEvent::Resized(_) => {
                if let (Ok(vis), Ok(min)) = (window.is_visible(), window.is_minimized()) {
                    state_for_win.window_visible.store(vis && !min, Ordering::Release);
                }
            }
            _ => {}
        })
        .setup(move |app| {
            let handle = app.handle().clone();
            let tray_ok = setup_tray(&handle, state_for_setup.clone()).is_ok();
            state_for_setup.tray_available.store(tray_ok, Ordering::Release);

            if !start_minimized || !tray_ok {
                show_or_create_main_window(&handle, &state_for_setup);
            }

            spawn_background_loops(handle.clone(), state_for_setup.clone());

            let init_app = handle.clone();
            let init_st = state_for_setup.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_millis(200)).await;
                perform_refresh(init_app, init_st, start_minimized).await;
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_init,
            refresh_now,
            update_settings,
            set_startup,
            test_modem_connection,
            save_modem_profile,
            delete_modem_profile,
            set_active_modem_profile,
            save_credentials,
            save_all_settings,
            apply_preset,
            enable_phone_tether,
            set_wifi_channel,
            set_wifi_5g,
            run_quick_test,
            run_wifi_check,
            run_wifi_scan_only,
            run_band_sweep,
            stop_active_task,
            set_aim_mode,
            reset_aim_peak,
            set_lag_monitor,
            get_incidents,
            clear_incidents,
            get_shareable_report,
            get_history,
            open_data_folder,
            open_modem_webui,
            is_sweep_active,
            quit_app,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(move |_handle, event| {
        if let RunEvent::ExitRequested { code, api, .. } = event {
            // Keep tray app alive when the last WebView window is destroyed on hide (code == None).
            if code.is_none()
                && state_for_run.tray_available.load(Ordering::Acquire)
                && !state_for_run.really_quit.load(Ordering::Acquire)
            {
                api.prevent_exit();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{canonical_band_list, CustomPreset, ModemSecrets};
    use serde_json::json;

    #[test]
    fn band_lock_preserves_dummy_fields() {
        let p = ubus::build_band_lock_payload("multi_band", &["B42".into(), "B1".into()], &[]);
        assert_eq!(p["band"], "B1");
        assert_eq!(p["type"], "LTE");
        assert_eq!(p["arfcn"], "100");
        assert_eq!(p["pci"], "203");
        assert_eq!(p["state"], "multi_band");
        let full = ubus::build_band_lock_payload("FULL", &[], &[]);
        assert_eq!(full["band"], "B1");
        assert_eq!(full["type"], "LTE");
        assert_eq!(full["arfcn"], "100");
        assert_eq!(full["pci"], "203");
    }

    #[test]
    fn ubus_status_enforcement() {
        assert!(matches!(ubus::parse_ubus_call_response(json!({"result": [6]}), "a", "b"), Err(ubus::UbusError::Auth(_))));
        assert!(matches!(ubus::parse_ubus_call_response(json!({"result": [7]}), "a", "b"), Err(ubus::UbusError::Rpc(_))));
        assert_eq!(ubus::parse_ubus_call_response(json!({"result": [0]}), "a", "b").unwrap(), json!({}));
    }

    #[test]
    fn cellular_rf_extracts_arfcn_pcc_bw_and_ignores_corrupted_ss_sinr() {
        let snap = ubus::ModemSnapshot {
            cell_list: json!({
                "serving": [{ "net_type": "LTE", "net_band": "B1", "arfcn": "100", "pci": "7", "ss_sinr": "-14.5", "ss_rsrp": "-90", "ss_rsrq": "-11" }]
            }),
            cell_reg: json!({ "signal": { "LTE": { "qr_rsrp": "-87.5", "qr_rsrq": "-11.25", "qr_sinr": "6.75" } } }),
            dev_info: json!({
                "combo_band": "B1",
                "LTE": { "cqi": "7", "pcc": { "cell0": { "dl_bw": "20MHz", "arfcn": "100", "pci": "7" } } }
            }),
            ..Default::default()
        };
        let rf = ubus::extract_cellular_rf(&snap);
        assert_eq!(rf.sinr_db, Some(6.75));
        assert_eq!(rf.sinr_source, "cellReg");
        assert_eq!(rf.rsrp_dbm, Some(-87.5));
        assert_eq!(rf.arfcn, "100");
        assert_eq!(rf.dl_bw, "20MHz");
        assert_eq!(rf.pci, "7");
        assert_eq!(rf.cqi, Some(7));
    }

    #[test]
    fn validate_ip_and_proxy() {
        assert_eq!(validate_modem_ip("192.168.70.1").unwrap(), "192.168.70.1");
        assert_eq!(validate_modem_ip("https://192.168.70.1/").unwrap(), "192.168.70.1");
        assert_eq!(validate_modem_ip("8.8.8.8").unwrap(), "8.8.8.8");
        assert!(validate_modem_ip("192.168.70.1/ubus").is_err());
        assert!(validate_modem_ip("evil host").is_err());
        assert!(validate_proxy_url("").is_ok());
        assert!(validate_proxy_url("http://127.0.0.1:2080").is_ok());
        assert!(validate_proxy_url("socks5://127.0.0.1:1080").is_ok());
        assert!(validate_proxy_url("ftp://127.0.0.1:21").is_err());
    }

    #[test]
    fn secrets_and_settings_defaults_are_clean_and_generic() {
        let sec = ModemSecrets::default();
        assert_eq!(sec.modem_ip, "192.168.70.1");
        assert!(sec.modem_user.is_empty());
        assert!(sec.modem_pass.is_empty());
        assert!(sec.modem_proxy.is_empty());

        let mut cfg = AppSettings::default();
        assert_eq!(cfg.language, "en");
        assert!(!cfg.with_proxy);
        assert!(cfg.custom_presets.is_empty());
        assert!(!cfg.app_watch_enabled);
        assert!(cfg.app_watch_process.is_empty());
        assert_eq!(cfg.secondary_ping_label, "Google DNS");
        assert_eq!(cfg.secondary_ping_ip, "8.8.8.8");

        // Sanitization cleans invalid secondary IP, sorts preset bands, disables empty-process watcher
        cfg.language = "FA".into();
        cfg.app_watch_enabled = true;
        cfg.secondary_ping_ip = "not a host".into();
        cfg.custom_presets.push(CustomPreset {
            id: "p1".into(),
            name: "  My CA  ".into(),
            rat: "3".into(),
            bands: "b42, b1, B42".into(),
        });
        cfg.sanitize();
        assert_eq!(cfg.language, "fa");
        assert!(!cfg.app_watch_enabled);
        assert_eq!(cfg.secondary_ping_ip, "8.8.8.8");
        assert_eq!(cfg.custom_presets[0].name, "My CA");
        assert_eq!(cfg.custom_presets[0].bands, "B1,B42");
        assert_eq!(canonical_band_list("b42, b3, b1"), vec!["B1", "B3", "B42"]);
    }

    #[test]
    fn router_client_mac_first_and_rssi_filter() {
        let ue = json!({
            "ra0_list": [
                { "mac": "aa:aa:aa:aa:aa:01", "ip": "192.168.70.10", "rssi": "0 0 0 0", "name": "stale_ip" },
                { "mac": "bb:bb:bb:bb:bb:02", "ip": "192.168.70.10", "rssi": "-65 -68 -70 -66", "name": "real_mac" }
            ]
        });
        let m = ubus::match_router_client(&ue, "BB-BB-BB-BB-BB-02", "192.168.70.10").unwrap();
        assert_eq!(m.name, "real_mac");
        assert_eq!(m.rssi_avg_dbm, Some(-67.3));
        let m0 = ubus::match_router_client(&ue, "aa:aa:aa:aa:aa:01", "").unwrap();
        assert_eq!(m0.rssi_avg_dbm, None);
        assert!(m0.rssi_chains.is_empty());
    }

    #[test]
    fn multi_adapter_and_win10_bssid_netsh_parsing() {
        let out = "
    Name                   : Wi-Fi Builtin
    Description            : Intel Wireless
    Physical address       : 11:22:33:44:55:66
    State                  : disconnected

    Name                   : Wi-Fi USB
    Description            : TP-Link USB
    Physical address       : aa:bb:cc:dd:ee:ff
    State                  : connected
    SSID                   : HomeNet
    BSSID                  : e8:78:29:10:02:89
    Channel                : 11
    Receive rate (Mbps)    : 72
    Transmit rate (Mbps)   : 72
    Signal                 : 80%
    Rssi                   : -62
";
        let wf = platform::parse_netsh_interfaces(out);
        assert!(wf.connected);
        assert_eq!(wf.name, "Wi-Fi USB");
        assert_eq!(wf.mac, "aa:bb:cc:dd:ee:ff");
        assert_eq!(wf.bssid, "e8:78:29:10:02:89");
        assert_eq!(wf.rssi_dbm, Some(-62));
        assert_eq!(wf.channel, Some(11));
    }

    #[test]
    fn linux_iw_nmcli_and_journal_parsing() {
        let link = "Connected to e8:78:29:10:02:89 (on wlo1)\n\tSSID: HomeNet\n\tfreq: 2462.0\n\tsignal: -74 dBm\n\trx bitrate: 28.9 MBit/s MCS 9 short GI\n\ttx bitrate: 57.8 MBit/s MCS 3 short GI\n";
        let info = "Interface wlo1\n\taddr 24:77:03:c9:c8:74\n\tchannel 11 (2462 MHz), width: 20 MHz\n";
        let wf = platform::parse_iw_link_and_info("wlo1", link, info, "", "iwlwifi");
        assert!(wf.connected);
        assert_eq!(wf.bssid, "e8:78:29:10:02:89");
        assert_eq!(wf.mac, "24:77:03:c9:c8:74");
        assert_eq!(wf.channel, Some(11));
        assert_eq!(wf.band, "2.4 GHz");
        assert_eq!(wf.rssi_dbm, Some(-74));
        assert_eq!(wf.rx_rate_mbps, Some(28.9));
        assert_eq!(wf.tx_rate_mbps, Some(57.8));
        assert_eq!(wf.radio_type, "802.11n");

        let nm = "*:E8\\:78\\:29\\:10\\:02\\:89:HomeNet:11:2462 MHz:260 Mbit/s:50\n :AA\\:BB\\:CC\\:DD\\:EE\\:FF:Neighbor1:6:2437 MHz:130 Mbit/s:62\n";
        let iw_dump = "BSS e8:78:29:10:02:89(on wlo1) -- associated\n\tfreq: 2462.0\n\tsignal: -71.00 dBm\n\tSSID: HomeNet\n\tDS Parameter set: channel 11\n\t\t * channel utilization: 51/255\n";
        let merged = platform::merge_wifi_neighbors(
            platform::parse_nmcli_wifi_list(nm),
            platform::parse_iw_scan_dump(iw_dump),
        );
        let scan = platform::build_wifi_scan_result(merged, "e8:78:29:10:02:89", Some(11));
        assert!(scan.scan_available);
        assert_eq!(scan.neighbor_bssids, 1);
        assert_eq!(scan.active_ch_util_pct, Some(20));

        let j = "2026-12-27T17:39:03+03:30 host wpa_supplicant[953]: wlo1: CTRL-EVENT-CONNECTED - Connection to e8:78:29:10:02:89 completed\n2026-12-27T17:39:48+03:30 host wpa_supplicant[953]: wlo1: CTRL-EVENT-DISCONNECTED bssid=e8:78:29:10:02:89 reason=4 locally_generated=1\n";
        let ev = platform::parse_linux_wlan_journal(j);
        assert_eq!(ev.conn, 1);
        assert_eq!(ev.disc, 1);
        assert_eq!(ev.recent.len(), 1);
        assert!(ev.recent[0].reason.contains("inactivity"));
    }

    #[test]
    fn atomic_write_overwrites_cleanly() {
        let tmp_dir = std::env::temp_dir().join(format!("mc_atomic_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp_dir);
        let target = tmp_dir.join("sample.json");
        config::atomic_write_text(&target, "{\"v\":1}").unwrap();
        config::atomic_write_text(&target, "{\"v\":2}").unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "{\"v\":2}");
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn kitkat_adb_parsing_and_bufferbloat_grades() {
        let out = "MODEL=M2101K6G\nSDK=33\nmWifiInfo SSID: <unknown>, BSSID: 02:00:00:00:00:00, MAC: 02:00:00:00:00:00, Supplicant state: DISCONNECTED, RSSI: -127\nmWifiInfo SSID: \"HomeAP\", BSSID: e8:78:29:10:02:89, MAC: 12:34:56:78:9a:bc, Supplicant state: COMPLETED, RSSI: -74, Link speed: 43Mbps, IP: /192.168.70.55\n  level: 85\n  temperature: 342\n";
        let ph = adb::parse_adb_shell_output(0, out);
        assert!(ph.connected);
        assert_eq!(ph.mac, "12:34:56:78:9a:bc");
        assert_eq!(ph.ip, "192.168.70.55");
        assert_eq!(ph.ssid, "HomeAP");
        assert_eq!(ph.rssi_dbm, Some(-74));
        assert_eq!(ph.battery_pct, Some(85));
        assert_eq!(ph.temp_c, Some(34.2));

        assert_eq!(network::grade_bufferbloat(Some(10.0), Some(12.0)), "A+");
        assert_eq!(network::grade_bufferbloat(Some(30.0), Some(20.0)), "A");
        assert_eq!(network::grade_bufferbloat(Some(60.0), Some(20.0)), "B");
        assert_eq!(network::grade_bufferbloat(Some(140.0), Some(20.0)), "C");
        assert_eq!(network::grade_bufferbloat(Some(250.0), Some(20.0)), "D");
        assert_eq!(network::grade_bufferbloat(Some(350.0), Some(20.0)), "F");
    }

    #[test]
    fn app_watch_state_machine_transitions() {
        let mut aw = state::AppWatchMachine::default();
        let t0 = Instant::now();
        // Ignores when modem state unknown
        assert_eq!(
            aw.step(true, t0, false, false, "3", "FULL", &[], &[], "3", "B1,B3", 90),
            AppWatchTransition::None
        );
        // Switches to configured target bands & saves prior config
        let tr = aw.step(
            true,
            t0,
            false,
            true,
            "3",
            "multi_band",
            &["B42".into(), "B1".into()],
            &["N78".into()],
            "3",
            "B1,B3",
            90,
        );
        assert!(matches!(tr, AppWatchTransition::SwitchToTarget { .. }));
        // Process exits -> starts configured 90s cooldown
        let tr2 = aw.step(
            false,
            t0 + Duration::from_secs(10),
            false,
            true,
            "3",
            "multi_band",
            &["B1".into(), "B3".into()],
            &[],
            "3",
            "B1,B3",
            90,
        );
        assert!(matches!(
            tr2,
            AppWatchTransition::UpdateLabel { restore_in_s: Some(90), .. }
        ));
        // Cooldown expires -> restores original config
        let tr3 = aw.step(
            false,
            t0 + Duration::from_secs(101),
            false,
            true,
            "3",
            "multi_band",
            &["B1".into(), "B3".into()],
            &[],
            "3",
            "B1,B3",
            90,
        );
        assert!(matches!(tr3, AppWatchTransition::Restore { .. }));

        // Already on target -> stays Active without triggering switch
        let tr4 = aw.step(
            true,
            t0 + Duration::from_secs(110),
            false,
            true,
            "3",
            "multi_band",
            &["B3".into(), "B1".into()],
            &[],
            "3",
            "B1,B3",
            60,
        );
        assert!(matches!(tr4, AppWatchTransition::UpdateLabel { active: true, .. }));
        // Relaunch during cooldown cancels pending restore
        let mut aw2 = state::AppWatchMachine::default();
        let s1 = aw2.step(true, t0, false, true, "3", "FULL", &[], &[], "3", "B1", 60);
        assert!(matches!(s1, AppWatchTransition::SwitchToTarget { .. }));
        let s2 = aw2.step(false, t0 + Duration::from_secs(5), false, true, "3", "multi_band", &["B1".into()], &[], "3", "B1", 60);
        assert!(matches!(s2, AppWatchTransition::UpdateLabel { restore_in_s: Some(60), .. }));
        let s3 = aw2.step(true, t0 + Duration::from_secs(20), false, true, "3", "multi_band", &["B1".into()], &[], "3", "B1", 60);
        assert!(matches!(s3, AppWatchTransition::UpdateLabel { active: true, restore_in_s: None, .. }));
        assert!(aw2.restore_deadline.is_none());
        // Zero cooldown restores immediately on exit
        let mut aw3 = state::AppWatchMachine::default();
        let _ = aw3.step(true, t0, false, true, "3", "FULL", &[], &[], "3", "B1", 0);
        let z2 = aw3.step(false, t0 + Duration::from_secs(5), false, true, "3", "multi_band", &["B1".into()], &[], "3", "B1", 0);
        assert!(matches!(z2, AppWatchTransition::Restore { .. }));

        aw.cancel_override();
        assert!(aw.prev_config.is_none() && aw.restore_deadline.is_none());
    }

    #[test]
    fn silent_one_poll_blip_preserves_prior_fields() {
        let prev = TelemetryPayload {
            status: "connected".into(),
            error_msg: None,
            updated_at: "12:00".into(),
            rf: ubus::CellularRf {
                combo_band: "B42+B1".into(),
                serving_band: "B42".into(),
                dl_bw: "20MHz".into(),
                arfcn: "42590".into(),
                pci: "12".into(),
                ta: "5".into(),
                rsrp_dbm: Some(-88.0),
                rsrq_db: Some(-10.0),
                sinr_db: Some(14.5),
                sinr_source: "cellReg".into(),
                cqi: Some(11),
                health_pct: 70,
                health_level: 2,
                ..Default::default()
            },
            rat_mode: "3".into(),
            rat_label: "4G Only".into(),
            lock: Default::default(),
            lock_display: "FULL".into(),
            has_modem_state: true,
            wanstat: "true".into(),
            pc_link: Default::default(),
            pc_router_rssi_dbm: Some(-65.0),
            phone: Default::default(),
            wifi_2g_channel: "11".into(),
            wifi_5g_state: "UP".into(),
            clients: vec![ubus::RouterClient {
                band: "2.4G".into(),
                mac: "aa:bb:cc:dd:ee:ff".into(),
                ..Default::default()
            }],
            partial_errors: Default::default(),
            modem_ip: "192.168.70.1".into(),
        };

        let mut errs = std::collections::BTreeMap::new();
        errs.insert("cell_reg".into(), "ubus status 5".into());
        errs.insert("wifi_adv_raw".into(), "ubus status 5".into());
        errs.insert("ue_raw".into(), "ubus status 5".into());

        let mut rf = ubus::CellularRf {
            combo_band: "B42+B1".into(),
            rsrp_dbm: Some(-89.0),
            sinr_db: None,
            ..Default::default()
        };
        let mut clients = Vec::new();
        let mut rssi = None;
        let mut wanstat = "true".into();
        let mut wan_down = false;
        let mut ch = "?".into();
        let mut w5 = "UP".into();

        let mut cur = BlipFallbackFields {
            rf: &mut rf,
            clients: &mut clients,
            pc_router_rssi_dbm: &mut rssi,
            wanstat: &mut wanstat,
            wan_down: &mut wan_down,
            wifi_2g_channel: &mut ch,
            wifi_5g_state: &mut w5,
        };
        merge_silent_blip_fallback(&prev, &errs, &mut cur);

        assert_eq!(rf.rsrp_dbm, Some(-89.0)); // fresh value kept
        assert_eq!(rf.sinr_db, Some(14.5)); // missing value preserved from prior poll
        assert_eq!(ch, "11");
        assert_eq!(clients.len(), 1);
        assert_eq!(rssi, Some(-65.0));
    }

    #[test]
    fn settings_appearance_and_layout_sanitize() {
        let mut s = config::AppSettings {
            language: "ZH-CN".into(),
            theme: "LIGHT".into(),
            font_size: "invalid".into(),
            telemetry_order: vec!["modem_wifi".into(), "bogus".into(), "modem_wifi".into()],
            hidden_telemetry: vec!["pc_link".into(), "pc_link".into(), "bogus".into()],
            section_order: vec!["log".into(), "bands".into()],
            hidden_sections: vec!["controls".into(), "live_ping".into(), "bogus".into()],
            ..Default::default()
        };
        s.sanitize();
        assert_eq!(s.language, "zh");
        s.language = "AR".into();
        s.sanitize();
        assert_eq!(s.language, "ar");
        s.language = "RU".into();
        s.sanitize();
        assert_eq!(s.language, "ru");
        assert_eq!(s.theme, "light");
        assert_eq!(s.font_size, "default");
        assert_eq!(s.telemetry_order, vec!["modem_wifi", "cellular", "mode_lock", "pc_link"]);
        assert_eq!(s.hidden_telemetry, vec!["pc_link"]);
        assert_eq!(s.section_order, vec!["log", "bands", "telemetry", "live_ping", "controls"]);
        assert_eq!(s.hidden_sections, vec!["controls"]);
    }

    #[tokio::test]
    async fn test_connection_rejects_bad_inputs_without_network() {
        let r1 = ubus::test_connection_readonly("bad host/path", "Admin", "pw").await;
        assert!(!r1.ok);
        let r2 = ubus::test_connection_readonly("192.168.70.1", "", "pw").await;
        assert!(!r2.ok);
        let r3 = ubus::test_connection_readonly("192.168.70.1", "Admin", "").await;
        assert!(!r3.ok);
    }

    #[test]
    fn proc_net_route_parses_lowest_metric_default_gateway() {
        let sample = "\
Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT
eth0\t00000000\t0146A8C0\t0003\t0\t0\t200\t00000000\t0\t0\t0
wlo1\t00000000\t0101A8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0
wlo1\t0001A8C0\t00000000\t0001\t0\t0\t100\t00FFFFFF\t0\t0\t0
";
        assert_eq!(platform::parse_proc_net_route(sample).as_deref(), Some("192.168.1.1"));
        assert_eq!(platform::parse_proc_net_route("Iface\tDestination\n"), None);
    }

    #[test]
    fn verdicts_and_channel_map_recommendations() {
        let wf = platform::WifiInterfaceInfo {
            connected: true,
            band: "2.4 GHz".into(),
            channel: Some(6),
            rssi_dbm: Some(-81),
            ..Default::default()
        };
        let scan = platform::build_wifi_scan_result(
            vec![
                platform::WifiNeighbor { bssid: "11:22:33:44:55:01".into(), channel: Some(6), signal_pct: Some(85), band: "2.4 GHz".into(), ..Default::default() },
                platform::WifiNeighbor { bssid: "11:22:33:44:55:02".into(), channel: Some(6), signal_pct: Some(75), band: "2.4 GHz".into(), ..Default::default() },
                platform::WifiNeighbor { bssid: "11:22:33:44:55:03".into(), channel: Some(5), signal_pct: Some(65), band: "2.4 GHz".into(), ..Default::default() },
                platform::WifiNeighbor { bssid: "11:22:33:44:55:04".into(), channel: Some(1), signal_pct: Some(40), band: "2.4 GHz".into(), ..Default::default() },
                platform::WifiNeighbor { bssid: "aa:bb:cc:dd:ee:05".into(), channel: Some(36), signal_pct: Some(70), band: "5 GHz".into(), ..Default::default() },
            ],
            "ff:ee:dd:cc:bb:aa",
            Some(6),
        );
        let cmap = diagnostics::build_channel_map(&scan, &wf);
        assert_eq!(cmap.band_2g.len(), 13);
        assert!(cmap.band_2g.iter().find(|b| b.channel == 6).unwrap().is_current);
        assert_eq!(cmap.recommended_2g.first().copied(), Some(11));
        assert!(cmap.band_2g.iter().find(|b| b.channel == 11).unwrap().is_recommended);
        assert!(cmap.band_5g.iter().any(|b| b.channel == 36 && b.ap_count == 1));

        let ev = platform::WlanEventsSummary { disc: 4, ..Default::default() };
        let verdicts = diagnostics::evaluate_wifi_verdicts(&wf, &scan, &ev, None, None, None);
        assert!(verdicts.iter().any(|v| v.id == "weak_signal"));
        assert!(verdicts.iter().any(|v| v.id == "channel_crowded"));
        assert!(verdicts.iter().any(|v| v.id == "drops_frequent"));

        let gw = network::PingStats { avg_ms: Some(3.0), loss_pct: 0.0, ..Default::default() };
        let wan = network::PingStats { avg_ms: Some(45.0), loss_pct: 0.0, jitter_ms: Some(6.0), ..Default::default() };
        let bv = diagnostics::evaluate_bench_verdicts(&gw, &wan, Some(180.0), Some(40.0), Some(4.0), Some(4.0), "D");
        assert!(bv.iter().any(|v| v.id == "isp_bloat_high"));

        // D1: 0 overlapping neighbors on Ch 11 with high airtime must emit `channel_busy`, NEVER `channel_crowded`
        let wf11 = platform::WifiInterfaceInfo {
            connected: true,
            band: "2.4 GHz".into(),
            channel: Some(11),
            rssi_dbm: Some(-62),
            ..Default::default()
        };
        let mut scan_busy = platform::build_wifi_scan_result(
            vec![platform::WifiNeighbor {
                bssid: "e8:78:29:10:02:89".into(),
                channel: Some(11),
                signal_pct: Some(78),
                band: "2.4 GHz".into(),
                util_pct: Some(72),
                ..Default::default()
            }],
            "e8:78:29:10:02:89",
            Some(11),
        );
        // D4: own AP alone means scan_available == true AND tie-break keeps current Ch 11!
        assert!(scan_busy.scan_available);
        assert_eq!(scan_busy.neighbor_bssids, 0);
        assert_eq!(scan_busy.cleanest_2g_channels.first().copied(), Some(11));
        scan_busy.active_ch_util_pct = Some(72);
        let v_busy = diagnostics::evaluate_wifi_verdicts(&wf11, &scan_busy, &platform::WlanEventsSummary::default(), None, None, None);
        assert!(!v_busy.iter().any(|v| v.id == "channel_crowded"));
        assert!(v_busy.iter().any(|v| v.id == "channel_busy"));

        // D3: no ping + clean scan => wifi_scan_clean (never "steady — ms")
        scan_busy.active_ch_util_pct = Some(20);
        let v_clean = diagnostics::evaluate_wifi_verdicts(&wf11, &scan_busy, &platform::WlanEventsSummary::default(), None, None, None);
        assert_eq!(v_clean[0].id, "wifi_scan_clean");

        // D6: BSSID with different 1st octet must NOT be hidden as own AP
        let scan_d6 = platform::build_wifi_scan_result(
            vec![
                platform::WifiNeighbor { bssid: "11:22:33:44:55:66".into(), channel: Some(11), band: "2.4 GHz".into(), ..Default::default() },
                platform::WifiNeighbor { bssid: "99:22:33:aa:bb:cc".into(), channel: Some(11), band: "2.4 GHz".into(), ..Default::default() },
            ],
            "11:22:33:44:55:66",
            Some(11),
        );
        assert_eq!(scan_d6.neighbor_bssids, 1);

        // D8 & D9: directional asymmetry + raw chains on spread_high
        let v_asym = diagnostics::evaluate_wifi_verdicts_detailed(
            &wf11,
            &scan_busy,
            &platform::WlanEventsSummary::default(),
            None,
            &diagnostics::WifiVerdictExtra {
                asym_db: Some(15.8),
                chain_spread_db: Some(12),
                router_rssi_avg_dbm: Some(-78.0),
                router_rssi_raw: "-72 / -84",
            },
        );
        assert!(v_asym.iter().any(|v| v.id == "asym_pc_tx_weak" && v.params.get("rtr_rssi").map(String::as_str) == Some("-78")));
        assert!(v_asym.iter().any(|v| v.id == "spread_high" && v.params.get("chains").map(String::as_str) == Some("-72 / -84")));

        // D5: bad verdict sorts ahead of warn even when pushed later
        let v_sort = diagnostics::evaluate_wifi_verdicts(
            &wf,
            &scan,
            &platform::WlanEventsSummary { disc: 9, ..Default::default() },
            Some(&network::PingStats { loss_pct: 4.0, avg_ms: Some(5.0), ..Default::default() }),
            Some(-19.0),
            None,
        );
        assert_eq!(v_sort[0].severity, "bad");
        assert!(v_sort.iter().any(|v| v.id == "drops_frequent"));

        // D2: Grade C (+100 ms), 0 Mbps, missing GW ping, and blocked ICMP must never falsely say healthy/ISP
        let bv_c = diagnostics::evaluate_bench_verdicts_full(&gw, &wan, Some(30.0), Some(10.0), Some(100.0), Some(20.0), None, None, "C");
        assert!(bv_c.iter().any(|v| v.id == "bufferbloat_high"));
        let bv_fail = diagnostics::evaluate_bench_verdicts_full(&gw, &wan, Some(0.0), Some(0.0), None, None, None, None, "N/A");
        assert!(bv_fail.iter().any(|v| v.id == "speedtest_failed"));
        assert!(!bv_fail.iter().any(|v| v.id == "link_healthy"));
        let gw_blk = network::PingStats { loss_pct: 100.0, ..Default::default() };
        let bv_blk = diagnostics::evaluate_bench_verdicts_full(&gw_blk, &wan, Some(30.0), Some(10.0), Some(10.0), Some(10.0), None, None, "A+");
        assert!(bv_blk.iter().any(|v| v.id == "gw_icmp_blocked"));
    }

    #[test]
    fn shareable_report_redacts_all_sensitive_fields() {
        let report = diagnostics::build_shareable_report(diagnostics::ShareableReportInput {
            app_version: "1.0.0",
            os_name: "Windows",
            link_type: "wifi",
            link_speed: "72 Mbps",
            latest_wifi: Some(&json!({
                "wifi_channel": 11,
                "wifi_pc_rssi_dbm": -64,
                "wifi_rx_mbps": 72,
                "wifi_tx_mbps": 72,
                "gw_avg_ms": 2.4,
                "gw_jitter_ms": 0.8,
                "gw_loss_pct": 0.0,
                "wifi_disc_24h": 0,
                "ssid": "SecretHomeWifi",
                "bssid": "e8:78:29:10:02:89"
            })),
            latest_bench: Some(&json!({
                "dl_mbps": 45.2,
                "ul_mbps": 18.4,
                "bloat_grade": "A",
                "gw_avg_ms": 2.1,
                "cf_idle_avg_ms": 42.0,
                "cf_idle_loss_pct": 0.0,
                "dl_bloat_ms": 18,
                "ul_bloat_ms": 24,
                "note": "proxy http://127.0.0.1:2080 192.168.70.1 aa:bb:cc:dd:ee:ff SecretPass123"
            })),
            incidents: &[],
            sensitive_strings: &["SecretHomeWifi", "SecretPass123", "http://127.0.0.1:2080"],
        });
        assert!(report.contains("NetMark v1.0.0"));
        assert!(!report.contains("192.168.70.1"));
        assert!(!report.contains("127.0.0.1:2080"));
        assert!(!report.contains("SecretHomeWifi"));
        assert!(!report.contains("SecretPass123"));
        assert!(!report.contains("e8:78:29:10:02:89"));
        assert!(!report.contains("aa:bb:cc:dd:ee:ff"));

        // IPv6 redaction must cover compressed/mapped/link-local forms while preserving ISO timestamps
        let mixed = "2026-12-27T23:59:44 | ::1 | fe80::1%eth0 | 2001:db8::1 | 2001:0db8:85a3:0000:0000:8a2e:0370:7334 | ::ffff:192.0.2.1";
        let scrubbed = diagnostics::redact_sensitive_text(mixed, &[]);
        assert!(scrubbed.contains("2026-12-27T23:59:44"), "timestamp falsely redacted: {scrubbed}");
        assert!(!scrubbed.contains("::1"), "loopback IPv6 leaked: {scrubbed}");
        assert!(!scrubbed.contains("fe80::1"), "link-local IPv6 leaked: {scrubbed}");
        assert!(!scrubbed.contains("2001:db8::1"), "compressed IPv6 leaked: {scrubbed}");
        assert!(!scrubbed.contains("8a2e:0370:7334"), "full IPv6 leaked: {scrubbed}");
        assert!(!scrubbed.contains("192.0.2.1"), "mapped IPv4-in-IPv6 leaked: {scrubbed}");

        // Short 2-char secrets must not mangle Markdown boilerplate labels ("ms", "DL", "on", "5G")
        let report_short = diagnostics::build_shareable_report(diagnostics::ShareableReportInput {
            app_version: "1.0.0",
            os_name: "Windows",
            link_type: "wifi",
            link_speed: "72 Mbps",
            latest_wifi: None,
            latest_bench: Some(&json!({
                "dl_mbps": 40.0,
                "ul_mbps": 10.0,
                "bloat_grade": "A",
                "gw_avg_ms": 2.0,
                "cf_idle_avg_ms": 35.0,
                "cf_idle_loss_pct": 0.0,
                "dl_bloat_ms": 12,
                "ul_bloat_ms": 14,
            })),
            incidents: &[],
            sensitive_strings: &["ms", "DL", "on", "5G"],
        });
        assert!(report_short.contains("DL 40"), "boilerplate corrupted: {report_short}");
        assert!(report_short.contains("ms / Internet"), "units corrupted: {report_short}");
    }

    #[test]
    fn sustained_lag_spike_does_not_poison_baseline_and_ids_are_unique() {
        let mut mon = monitor::LagMonitorState::default();
        for i in 0..8 {
            mon.push_sample(monitor::MonitorSample {
                timestamp: format!("2026-12-27T12:00:{i:02}"),
                gw_ms: Some(2),
                wan_ms: Some(30),
                wifi_connected: true,
                rssi_dbm: Some(-60),
                is_wifi_link: true,
            });
        }
        assert_eq!(mon.baseline_wan_ms(), Some(30.0));
        // 12 consecutive 300ms spike samples must NOT raise baseline or prematurely close spike
        for i in 0..12 {
            let emitted = mon.push_sample(monitor::MonitorSample {
                timestamp: format!("2026-12-27T12:01:{i:02}"),
                gw_ms: Some(2),
                wan_ms: Some(300),
                wifi_connected: true,
                rssi_dbm: Some(-60),
                is_wifi_link: true,
            });
            assert!(emitted.is_empty(), "spike falsely ended at sample {i}");
        }
        assert_eq!(mon.baseline_wan_ms(), Some(30.0));
        let inc_a = mon.push_sample(monitor::MonitorSample {
            timestamp: "2026-12-27T12:02:00".into(),
            gw_ms: Some(2),
            wan_ms: Some(31),
            wifi_connected: true,
            rssi_dbm: Some(-60),
            is_wifi_link: true,
        });
        assert_eq!(inc_a.len(), 1);
        assert_eq!(inc_a[0].duration_s, 24);
        assert_eq!(inc_a[0].baseline_ms, Some(30.0));

        // Second incident gets distinct timestamped ID
        mon.push_sample(monitor::MonitorSample {
            timestamp: "2026-12-27T12:02:02".into(),
            gw_ms: Some(2),
            wan_ms: Some(250),
            wifi_connected: true,
            rssi_dbm: Some(-60),
            is_wifi_link: true,
        });
        mon.push_sample(monitor::MonitorSample {
            timestamp: "2026-12-27T12:02:04".into(),
            gw_ms: Some(2),
            wan_ms: Some(260),
            wifi_connected: true,
            rssi_dbm: Some(-60),
            is_wifi_link: true,
        });
        let inc_b = mon.push_sample(monitor::MonitorSample {
            timestamp: "2026-12-27T12:02:06".into(),
            gw_ms: Some(2),
            wan_ms: Some(30),
            wifi_connected: true,
            rssi_dbm: Some(-60),
            is_wifi_link: true,
        });
        assert_eq!(inc_b.len(), 1);
        assert_ne!(inc_a[0].id, inc_b[0].id);
        assert!(inc_a[0].id.split('_').count() == 3);
    }

    #[test]
    fn test_password_reuse_requires_matching_host() {
        let mut store = config::ModemsStore::default();
        store.profiles.push(config::ModemProfile {
            id: "home".into(),
            name: "Home".into(),
            driver: config::ModemDriverKind::JointellyMt6890,
            host: "192.168.70.1".into(),
            username: "Admin".into(),
            password: "saved_secret".into(),
            proxy_url: String::new(),
            enabled: true,
        });
        store.active_profile_id = Some("home".into());
        let active = store.effective_active_secrets();

        assert_eq!(
            resolve_test_password(None, &store, &active, Some("home"), "192.168.70.1").unwrap(),
            "saved_secret"
        );
        assert!(
            resolve_test_password(None, &store, &active, Some("home"), "10.0.0.99").is_err(),
            "must refuse reusing stored password for a changed host"
        );
        assert_eq!(
            resolve_test_password(Some("new_pw".into()), &store, &active, Some("home"), "10.0.0.99").unwrap(),
            "new_pw"
        );
    }

    #[test]
    fn lag_monitor_classifies_drops_and_spikes() {
        let mut mon = monitor::LagMonitorState::default();
        for i in 0..8 {
            let emitted = mon.push_sample(monitor::MonitorSample {
                timestamp: format!("2026-12-27T12:00:{i:02}"),
                gw_ms: Some(2),
                wan_ms: Some(30),
                wifi_connected: true,
                rssi_dbm: Some(-60),
                is_wifi_link: true,
            });
            assert!(emitted.is_empty());
        }
        assert_eq!(mon.health_status(), "healthy");

        // 2-sample WAN spike while GW stays 2ms -> ISP spike
        assert!(mon.push_sample(monitor::MonitorSample {
            timestamp: "2026-12-27T12:00:10".into(),
            gw_ms: Some(2),
            wan_ms: Some(210),
            wifi_connected: true,
            rssi_dbm: Some(-60),
            is_wifi_link: true,
        }).is_empty());
        assert!(mon.push_sample(monitor::MonitorSample {
            timestamp: "2026-12-27T12:00:12".into(),
            gw_ms: Some(2),
            wan_ms: Some(250),
            wifi_connected: true,
            rssi_dbm: Some(-60),
            is_wifi_link: true,
        }).is_empty());
        let inc1 = mon.push_sample(monitor::MonitorSample {
            timestamp: "2026-12-27T12:00:14".into(),
            gw_ms: Some(2),
            wan_ms: Some(32),
            wifi_connected: true,
            rssi_dbm: Some(-60),
            is_wifi_link: true,
        });
        assert_eq!(inc1.len(), 1);
        assert_eq!(inc1[0].kind, "spike");
        assert_eq!(inc1[0].cause, "isp");
        assert_eq!(inc1[0].peak_ms, Some(250));

        // 2-sample drop with GW failure -> local_wifi drop recording WORST during-drop RSSI (-16 dB)
        assert!(mon.push_sample(monitor::MonitorSample {
            timestamp: "2026-12-27T12:00:16".into(),
            gw_ms: None,
            wan_ms: None,
            wifi_connected: true,
            rssi_dbm: Some(-75),
            is_wifi_link: true,
        }).is_empty());
        assert!(mon.push_sample(monitor::MonitorSample {
            timestamp: "2026-12-27T12:00:18".into(),
            gw_ms: None,
            wan_ms: None,
            wifi_connected: true,
            rssi_dbm: Some(-76),
            is_wifi_link: true,
        }).is_empty());
        let inc2 = mon.push_sample(monitor::MonitorSample {
            timestamp: "2026-12-27T12:00:20".into(),
            gw_ms: Some(3),
            wan_ms: Some(31),
            wifi_connected: true,
            rssi_dbm: Some(-61),
            is_wifi_link: true,
        });
        assert_eq!(inc2.len(), 1);
        assert_eq!(inc2[0].kind, "drop");
        assert_eq!(inc2[0].cause, "local_wifi");
        assert_eq!(inc2[0].rssi_delta_db, Some(-16));

        // Wi-Fi disconnect event
        let inc3 = mon.push_sample(monitor::MonitorSample {
            timestamp: "2026-12-27T12:00:22".into(),
            gw_ms: None,
            wan_ms: None,
            wifi_connected: false,
            rssi_dbm: None,
            is_wifi_link: true,
        });
        assert_eq!(inc3.len(), 1);
        assert_eq!(inc3[0].kind, "wifi_disconnect");
        assert_eq!(inc3[0].cause, "local_wifi");
    }

    #[test]
    fn legacy_secrets_migrates_to_multi_modem_store_and_crud_works() {
        let tmp_dir = std::env::temp_dir().join(format!("nm_modem_mig_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let paths = config::AppPaths {
            secrets_json: tmp_dir.join("secrets.json"),
            settings_json: tmp_dir.join("settings.json"),
            history_json: tmp_dir.join("runs_history.json"),
            history_jsonl: tmp_dir.join("runs_history.jsonl"),
            history_csv: tmp_dir.join("runs_history.csv"),
            incidents_jsonl: tmp_dir.join("incidents.jsonl"),
            data_dir: tmp_dir.clone(),
        };
        let legacy = r#"{"MODEM_IP":"192.168.70.1","MODEM_USER":"Admin","MODEM_PASS":"s3cret!","MODEM_PROXY":"http://127.0.0.1:2080"}"#;
        std::fs::write(&paths.secrets_json, legacy).unwrap();

        let (mut store, migrated) = config::ModemsStore::load(&paths);
        assert!(migrated);
        assert_eq!(store.profiles.len(), 1);
        assert_eq!(store.active_profile_id.as_deref(), Some("default"));
        assert_eq!(store.profiles[0].host, "192.168.70.1");
        assert_eq!(store.profiles[0].username, "Admin");
        assert_eq!(store.profiles[0].password, "s3cret!");
        assert_eq!(store.profiles[0].proxy_url, "http://127.0.0.1:2080");

        // Reloading should NOT re-migrate
        let (reloaded, migrated2) = config::ModemsStore::load(&paths);
        assert!(!migrated2);
        assert_eq!(reloaded.version, 2);
        assert_eq!(reloaded.profiles.len(), 1);

        // Add second modem profile (ZLT X28) and switch active
        let p2 = store
            .upsert_profile(
                config::ModemProfileInput {
                    id: None,
                    name: "Office ZLT".into(),
                    driver: config::ModemDriverKind::ZltX28,
                    host: "192.168.1.1".into(),
                    username: "admin".into(),
                    password: Some("pw2".into()),
                    clear_password: false,
                    proxy_url: String::new(),
                },
                true,
            )
            .unwrap();
        assert_eq!(store.profiles.len(), 2);
        assert_eq!(store.active_profile_id.as_deref(), Some(p2.id.as_str()));

        // Edit without passing password keeps saved password
        store
            .upsert_profile(
                config::ModemProfileInput {
                    id: Some(p2.id.clone()),
                    name: "Office ZLT 5G".into(),
                    driver: config::ModemDriverKind::ZltX28,
                    host: "192.168.1.1".into(),
                    username: "admin".into(),
                    password: None,
                    clear_password: false,
                    proxy_url: String::new(),
                },
                true,
            )
            .unwrap();
        assert_eq!(store.find_profile(&p2.id).unwrap().password, "pw2");
        assert_eq!(store.find_profile(&p2.id).unwrap().name, "Office ZLT 5G");

        // Delete active falls back to remaining profile
        assert!(store.delete_profile(&p2.id));
        assert_eq!(store.profiles.len(), 1);
        assert_eq!(store.active_profile_id.as_deref(), Some("default"));

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn legacy_directory_migration_copies_missing_files_only() {
        let base = std::env::temp_dir().join(format!("nm_dir_mig_{}", std::process::id()));
        let src = base.join("old");
        let dst = base.join("new");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&dst).unwrap();
        std::fs::write(src.join("secrets.json"), "{\"v\":1}").unwrap();
        std::fs::write(src.join("settings.json"), "{\"old\":true}").unwrap();
        std::fs::write(dst.join("settings.json"), "{\"new\":true}").unwrap();

        let copied = config::migrate_legacy_files(&src, &dst);
        assert_eq!(copied, vec!["secrets.json"]);
        assert_eq!(std::fs::read_to_string(dst.join("secrets.json")).unwrap(), "{\"v\":1}");
        assert_eq!(std::fs::read_to_string(dst.join("settings.json")).unwrap(), "{\"new\":true}");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    #[ignore = "Requires live Jointelly MT6890 on LAN + local secrets.json"]
    async fn live_readonly_smoke() {
        let paths = config::AppPaths::resolve();
        let secrets = Arc::new(tokio::sync::RwLock::new(config::ModemSecrets::load(&paths)));
        let ubus = ubus::UbusClient::new(secrets, paths);
        let snap = ubus.get_modem_snapshot(true).await.expect("snapshot failed");
        assert!(snap.errors.is_empty(), "partial errors: {:?}", snap.errors);
        let rf = ubus::extract_cellular_rf(&snap);
        assert!(rf.sinr_db.is_some(), "expected live SINR");
        let clients = ubus::list_router_clients(&snap.ue);
        let gw_ping = platform::ping_once_ms("192.168.70.1", 1000).await;
        let cf_ping = platform::ping_once_ms("1.1.1.1", 1200).await;
        let cancel = CancellationToken::new();
        let dns_ms = network::bench_dns("1.1.1.1", 2, &cancel).await;
        println!(
            "LIVE OK: band={} bw={} arfcn={} pci={} RSRP={:?} SINR={:?} ({}) clients={} gw_ping={:?}ms cf_ping={:?}ms dns={:?}ms",
            rf.combo_band, rf.dl_bw, rf.arfcn, rf.pci, rf.rsrp_dbm, rf.sinr_db, rf.sinr_source, clients.len(), gw_ping, cf_ping, dns_ms
        );
    }
}
