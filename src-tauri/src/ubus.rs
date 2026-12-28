use crate::config::{validate_modem_ip, AppPaths, ModemSecrets};
use futures_util::{stream, StreamExt};
use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use thiserror::Error;
use tokio::sync::{Mutex, RwLock};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Error)]
pub enum UbusError {
    #[error("Auth required: {0}")]
    Auth(String),
    #[error("Network error: {0}")]
    Network(String),
    #[error("Modem RPC error: {0}")]
    Rpc(String),
}

impl UbusError {
    pub fn is_auth(&self) -> bool {
        matches!(self, UbusError::Auth(_))
    }

    pub fn is_transient(&self) -> bool {
        matches!(self, UbusError::Network(_))
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct TestConnectionResult {
    pub ok: bool,
    pub message: String,
    pub band: String,
    pub dl_bw: String,
    pub rsrp_dbm: Option<f64>,
    pub sinr_db: Option<f64>,
    pub latency_ms: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CellularRf {
    pub net_type: String,
    pub endc: String,
    pub serving_band: String,
    pub combo_band: String,
    pub dl_bw: String,
    pub arfcn: String,
    pub pci: String,
    pub ta: String,
    pub rsrp_dbm: Option<f64>,
    pub rsrq_db: Option<f64>,
    pub sinr_db: Option<f64>,
    pub sinr_source: String,
    pub cqi: Option<i64>,
    pub health_pct: u8,
    pub health_level: u8, // 0=red, 1=amber, 2=green
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CellLockState {
    pub state: String,
    pub bands_4g: Vec<String>,
    pub bands_5g: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModemSnapshot {
    pub status: Value,
    pub cell_list: Value,
    pub cell_reg: Value,
    pub dev_info: Value,
    pub cell_lock: Value,
    pub net_way: Value,
    pub ue: Value,
    pub wifi_ssid: Value,
    pub wifi_adv: Value,
    pub errors: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RouterClient {
    pub list: String,
    pub band: String,
    pub mac: String,
    pub ip: String,
    pub name: String,
    pub rssi_raw: String,
    pub rssi_chains: Vec<i32>,
    pub rssi_avg_dbm: Option<f64>,
    pub chain_spread_db: Option<i32>,
    pub std: String,
    pub dl_rate: Option<f64>,
    pub ul_rate: Option<f64>,
}

struct CachedSid {
    sid: Option<String>,
    ts: Option<Instant>,
    gen: u64,
}

#[derive(Clone)]
pub struct UbusClient {
    http: Client,
    secrets: Arc<RwLock<ModemSecrets>>,
    paths: AppPaths,
    session: Arc<Mutex<CachedSid>>,
    login_lock: Arc<Mutex<()>>,
}

impl UbusClient {
    pub fn new(secrets: Arc<RwLock<ModemSecrets>>, paths: AppPaths) -> Self {
        // Strictly bypass OS system proxy (e.g. 127.0.0.1:2080) for LAN modem traffic.
        let http = Client::builder()
            .no_proxy()
            .danger_accept_invalid_certs(true)
            .pool_max_idle_per_host(6)
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(10))
            .build()
            .expect("failed to build LAN reqwest client");
        Self {
            http,
            secrets,
            paths,
            session: Arc::new(Mutex::new(CachedSid { sid: None, ts: None, gen: 0 })),
            login_lock: Arc::new(Mutex::new(())),
        }
    }

    pub async fn reload_secrets_if_missing(&self) {
        let needs_reload = {
            let s = self.secrets.read().await;
            !s.has_credentials()
        };
        if needs_reload {
            let fresh = ModemSecrets::load(&self.paths);
            if fresh.has_credentials() {
                *self.secrets.write().await = fresh;
            }
        }
    }

    pub async fn modem_ip(&self) -> String {
        self.secrets.read().await.modem_ip.clone()
    }

    async fn ubus_url(&self) -> String {
        let ip = self.secrets.read().await.modem_ip.clone();
        format!("https://{ip}/ubus/")
    }

    pub async fn post_raw(&self, payload: &Value) -> Result<Value, UbusError> {
        let url = self.ubus_url().await;
        post_raw_url(&self.http, &url, payload).await
    }

    pub async fn login_fresh(&self) -> Result<String, UbusError> {
        self.reload_secrets_if_missing().await;
        let (user, pass) = {
            let s = self.secrets.read().await;
            (s.modem_user.clone(), s.modem_pass.clone())
        };
        if user.trim().is_empty() || pass.is_empty() {
            return Err(UbusError::Auth(
                "Modem login is not configured. Open Settings to add your modem credentials.".into(),
            ));
        }
        let payload = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "call",
            "params": [
                "00000000000000000000000000000000",
                "session",
                "login",
                { "username": user, "password": pass }
            ]
        });
        let resp = self.post_raw(&payload).await?;
        if let Some(arr) = resp.get("result").and_then(|v| v.as_array()) {
            if let Some(sid) = arr
                .get(1)
                .and_then(|v| v.get("ubus_rpc_session"))
                .and_then(|v| v.as_str())
            {
                return Ok(sid.to_string());
            }
        }
        Err(UbusError::Auth(
            "Router login failed (authentication rejected or unexpected response).".into(),
        ))
    }

    /// Returns `(sid, was_cached)` atomically; does NOT hold `session` lock across network login
    /// so `invalidate()` is always immediate even when the modem is offline.
    pub async fn get_sid_checked(&self, force: bool, failed_sid: Option<&str>) -> Result<(String, bool), UbusError> {
        {
            let guard = self.session.lock().await;
            let expired = guard
                .ts
                .map(|t| t.elapsed() > Duration::from_secs(200))
                .unwrap_or(true);
            if !force && !expired {
                if let Some(ref sid) = guard.sid {
                    return Ok((sid.clone(), true));
                }
            }
        }

        let _lg = self.login_lock.lock().await;
        let gen_before = {
            let guard = self.session.lock().await;
            let expired = guard
                .ts
                .map(|t| t.elapsed() > Duration::from_secs(200))
                .unwrap_or(true);
            let need_login = guard.sid.is_none()
                || expired
                || (force && (failed_sid.is_none() || guard.sid.as_deref() == failed_sid));
            if !need_login {
                return Ok((guard.sid.clone().unwrap_or_default(), true));
            }
            guard.gen
        };

        let new_sid = self.login_fresh().await?;
        let mut guard = self.session.lock().await;
        // Only cache if invalidate() wasn't called while login was in flight.
        if guard.gen == gen_before {
            guard.sid = Some(new_sid.clone());
            guard.ts = Some(Instant::now());
        }
        Ok((new_sid, false))
    }

    pub async fn get_sid(&self, force: bool, failed_sid: Option<&str>) -> Result<String, UbusError> {
        self.get_sid_checked(force, failed_sid).await.map(|(s, _)| s)
    }

    pub async fn invalidate(&self) {
        let mut guard = self.session.lock().await;
        guard.sid = None;
        guard.ts = None;
        guard.gen = guard.gen.wrapping_add(1);
    }

    pub async fn ubus_call(
        &self,
        sid: &str,
        obj: &str,
        method: &str,
        params: Option<Value>,
    ) -> Result<Value, UbusError> {
        let payload = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "call",
            "params": [sid, obj, method, params.unwrap_or_else(|| json!({}))]
        });
        let resp = self.post_raw(&payload).await?;
        parse_ubus_call_response(resp, obj, method)
    }

    pub async fn call_with_retry<T, F, Fut>(&self, op: F) -> Result<T, UbusError>
    where
        F: Fn(String) -> Fut,
        Fut: std::future::Future<Output = Result<T, UbusError>>,
    {
        let mut auth_retried = false;
        let mut net_attempt: u32 = 0;
        loop {
            let (sid, was_cached) = match self.get_sid_checked(false, None).await {
                Ok(pair) => pair,
                Err(e) if e.is_transient() && net_attempt < 2 => {
                    let delay = if net_attempt == 0 { 250 } else { 600 };
                    net_attempt += 1;
                    tokio::time::sleep(Duration::from_millis(delay)).await;
                    continue;
                }
                Err(e) => return Err(e),
            };
            match op(sid.clone()).await {
                Ok(val) => return Ok(val),
                Err(UbusError::Auth(msg)) => {
                    if !was_cached || auth_retried {
                        return Err(UbusError::Auth(msg));
                    }
                    auth_retried = true;
                    let _ = self.get_sid_checked(true, Some(&sid)).await?;
                }
                Err(e) if e.is_transient() && net_attempt < 2 => {
                    let delay = if net_attempt == 0 { 250 } else { 600 };
                    net_attempt += 1;
                    tokio::time::sleep(Duration::from_millis(delay)).await;
                }
                Err(e) => return Err(e),
            }
        }
    }

    pub async fn get_modem_snapshot(&self, include_wifi_cfg: bool) -> Result<ModemSnapshot, UbusError> {
        let client = self.clone();
        self.call_with_retry(move |sid| {
            let c = client.clone();
            async move { c.get_modem_snapshot_once(&sid, include_wifi_cfg).await }
        })
        .await
    }

    async fn get_modem_snapshot_once(
        &self,
        sid: &str,
        include_wifi_cfg: bool,
    ) -> Result<ModemSnapshot, UbusError> {
        let mut specs: Vec<(&'static str, &'static str, &'static str)> = vec![
            ("status_raw", "jytl_api", "get_status_info"),
            ("cell_list", "mtk.cell", "get_cellList_info"),
            ("cell_reg", "mtk.cell", "get_cellReg_info"),
            ("dev_info", "mtk.cell", "get_device_info"),
            ("cell_lock", "mtk.cell", "get_cellLock_info"),
            ("net_way", "mtk.cell", "get_netWay_info"),
            ("ue_raw", "jytl_api", "ue_get"),
        ];
        if include_wifi_cfg {
            specs.push(("wifi_ssid", "mtk.wifi", "get_ssidPage_info"));
            specs.push(("wifi_adv_raw", "mtk.wifi", "get_AdvancPage_info"));
        }
        let total = specs.len();

        // Throttle to 2 concurrent requests to avoid overwhelming embedded MT6890 uhttpd/rpcd,
        // and retry up to 2 times on transient ubus status 5 (NO_DATA) / 7 (TIMEOUT) or network blips.
        let futs: Vec<_> = specs
            .into_iter()
            .map(|(k, obj, meth)| {
                let c = self.clone();
                let s = sid.to_string();
                async move {
                    let backoff_ms = [150u64, 250u64];
                    let mut r = c.ubus_call(&s, obj, meth, None).await;
                    for &delay in &backoff_ms {
                        let retryable = match &r {
                            Err(UbusError::Rpc(m)) => {
                                m.contains("ubus status 5 ") || m.contains("ubus status 7 ")
                            }
                            Err(UbusError::Network(_)) => true,
                            _ => false,
                        };
                        if !retryable {
                            break;
                        }
                        tokio::time::sleep(Duration::from_millis(delay)).await;
                        r = c.ubus_call(&s, obj, meth, None).await;
                    }
                    (k, r)
                }
            })
            .collect();
        let results: Vec<(&'static str, Result<Value, UbusError>)> = stream::iter(futs)
            .buffer_unordered(2)
            .collect()
            .await;

        let mut map: BTreeMap<&'static str, Value> = BTreeMap::new();
        let mut errors: BTreeMap<String, String> = BTreeMap::new();
        let mut auth_err: Option<UbusError> = None;

        for (k, r) in results {
            match r {
                Ok(v) => {
                    map.insert(k, v);
                }
                Err(e @ UbusError::Auth(_)) => {
                    auth_err = Some(e);
                }
                Err(e) => {
                    errors.insert(k.to_string(), e.to_string());
                }
            }
        }

        if let Some(e) = auth_err {
            return Err(e);
        }

        if errors.len() >= total && map.is_empty() {
            self.invalidate().await;
            let first = errors
                .values()
                .next()
                .cloned()
                .unwrap_or_else(|| "All modem endpoints failed".into());
            return Err(UbusError::Network(format!("Modem unreachable: {first}")));
        }

        let take = |k: &str| map.get(k).cloned().unwrap_or(Value::Null);
        let status = take("status_raw").get("data").cloned().unwrap_or(Value::Null);
        let ue = take("ue_raw").get("data").cloned().unwrap_or(Value::Null);
        let wifi_adv = take("wifi_adv_raw").get("page_info").cloned().unwrap_or(Value::Null);

        Ok(ModemSnapshot {
            status,
            cell_list: take("cell_list"),
            cell_reg: take("cell_reg"),
            dev_info: take("dev_info"),
            cell_lock: take("cell_lock"),
            net_way: take("net_way"),
            ue,
            wifi_ssid: take("wifi_ssid"),
            wifi_adv,
            errors,
        })
    }

    pub async fn get_cellular_aim_rf(&self) -> Result<CellularRf, UbusError> {
        let client = self.clone();
        self.call_with_retry(move |sid| {
            let c = client.clone();
            async move {
                let (cl, cr, dv) = tokio::join!(
                    c.ubus_call(&sid, "mtk.cell", "get_cellList_info", None),
                    c.ubus_call(&sid, "mtk.cell", "get_cellReg_info", None),
                    c.ubus_call(&sid, "mtk.cell", "get_device_info", None),
                );
                let snap = ModemSnapshot {
                    cell_list: cl?,
                    cell_reg: cr?,
                    dev_info: dv?,
                    ..Default::default()
                };
                Ok(extract_cellular_rf(&snap))
            }
        })
        .await
    }

    pub async fn get_ue_data(&self) -> Result<Value, UbusError> {
        let client = self.clone();
        self.call_with_retry(move |sid| {
            let c = client.clone();
            async move {
                let raw = c.ubus_call(&sid, "jytl_api", "ue_get", None).await?;
                Ok(raw.get("data").cloned().unwrap_or(Value::Null))
            }
        })
        .await
    }

    pub async fn set_rat_mode(&self, sid: &str, rat_mode: &str) -> Result<Value, UbusError> {
        self.ubus_call(
            sid,
            "mtk.cell",
            "set_netWay_cfg",
            Some(json!({ "ratMode": rat_mode })),
        )
        .await
    }

    pub async fn set_band_lock(
        &self,
        sid: &str,
        state: &str,
        list_4g: &[String],
        list_5g: &[String],
    ) -> Result<Value, UbusError> {
        let payload = build_band_lock_payload(state, list_4g, list_5g);
        self.ubus_call(sid, "mtk.cell", "set_cellFreq_lock", Some(payload))
            .await
    }

    pub async fn wait_for_wan(
        &self,
        expected_bands: Option<&[String]>,
        max_wait_s: u64,
        include_wifi_cfg: bool,
        cancel: &CancellationToken,
    ) -> Option<ModemSnapshot> {
        let deadline = Instant::now() + Duration::from_secs(max_wait_s);
        tokio::select! {
            _ = cancel.cancelled() => return None,
            _ = tokio::time::sleep(Duration::from_secs(5)) => {}
        }
        while Instant::now() < deadline {
            if cancel.is_cancelled() {
                return None;
            }
            if let Ok(snap) = self.get_modem_snapshot(include_wifi_cfg).await {
                let wan_ok = snap
                    .status
                    .get("wanstat")
                    .and_then(|v| v.as_str())
                    .map(|s| s.starts_with("true"))
                    .unwrap_or(false);
                let serving_band = snap
                    .cell_list
                    .get("serving")
                    .and_then(|v| v.as_array())
                    .and_then(|a| a.first())
                    .and_then(|o| o.get("net_band"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if wan_ok && !serving_band.is_empty() {
                    if let Some(exp) = expected_bands {
                        if !exp.is_empty() && !exp.iter().any(|b| b.eq_ignore_ascii_case(serving_band)) {
                            tokio::select! {
                                _ = cancel.cancelled() => return None,
                                _ = tokio::time::sleep(Duration::from_secs(2)) => continue,
                            }
                        }
                    }
                    if crate::platform::ping_once_ms(crate::config::CF_IP, 1200)
                        .await
                        .is_some()
                    {
                        return Some(snap);
                    }
                }
            }
            tokio::select! {
                _ = cancel.cancelled() => return None,
                _ = tokio::time::sleep(Duration::from_secs(2)) => {}
            }
        }
        None
    }

    pub async fn set_wifi_5g(&self, action: &str) -> Result<Value, UbusError> {
        let client = self.clone();
        let act = action.to_string();
        self.call_with_retry(move |sid| {
            let c = client.clone();
            let a = act.clone();
            async move {
                c.ubus_call(
                    &sid,
                    "mtk.wifi",
                    "set_wifi_switch",
                    Some(json!({ "name": "5G", "action": a })),
                )
                .await
            }
        })
        .await
    }

    pub async fn get_wifi_adv_page(&self) -> Result<Value, UbusError> {
        let client = self.clone();
        self.call_with_retry(move |sid| {
            let c = client.clone();
            async move {
                let raw = c.ubus_call(&sid, "mtk.wifi", "get_AdvancPage_info", None).await?;
                Ok(raw.get("page_info").cloned().unwrap_or(Value::Null))
            }
        })
        .await
    }

    pub async fn set_wifi_2g_channel_raw(&self, ch: &str) -> Result<(), UbusError> {
        let sid = self.get_sid(true, None).await?;
        let raw = self.ubus_call(&sid, "mtk.wifi", "get_AdvancPage_info", None).await?;
        let adv = raw.get("page_info").cloned().unwrap_or(Value::Null);
        let g2 = adv
            .get("2.4G")
            .ok_or_else(|| UbusError::Rpc("Could not read current 2.4G Wi-Fi config; aborting.".into()))?;
        let g5 = adv
            .get("5G")
            .ok_or_else(|| UbusError::Rpc("Could not read current 5G Wi-Fi config; aborting.".into()))?;

        let str_or = |v: &Value, k: &str, d: &str| {
            v.get(k)
                .and_then(|x| {
                    if let Some(s) = x.as_str() {
                        Some(s.to_string())
                    } else if !x.is_null() {
                        Some(x.to_string())
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| d.to_string())
        };

        let payload = json!({
            "2.4G": {
                "wireless_mode": str_or(g2, "wireless_mode", "16"),
                "band_width": str_or(g2, "band_width", "0"),
                "channel": ch,
            },
            "5G": {
                "wireless_mode": str_or(g5, "wireless_mode", "17"),
                "band_width": str_or(g5, "band_width", "2"),
                "channel": str_or(g5, "channel", "0"),
            },
            "country_code": str_or(&adv, "country_code", "AE"),
            "trans_power": str_or(&adv, "trans_power", "2"),
            "isolate": str_or(&adv, "isolate", "0"),
            "wmm_state": str_or(&adv, "wmm_state", "1"),
        });

        match self.ubus_call(&sid, "mtk.wifi", "set_Advanc_cfgs", Some(payload)).await {
            Ok(_) => Ok(()),
            // Expected transient socket drop while Wi-Fi radio restarts.
            Err(UbusError::Network(_)) => Ok(()),
            Err(e) => Err(e),
        }
    }
}

async fn post_raw_url(http: &Client, url: &str, payload: &Value) -> Result<Value, UbusError> {
    let resp = http
        .post(url)
        .json(payload)
        .send()
        .await
        .map_err(|e| UbusError::Network(e.to_string()))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(UbusError::Rpc(format!("Router HTTP {status}")));
    }
    let text = resp
        .text()
        .await
        .map_err(|e| UbusError::Network(e.to_string()))?;
    if text.trim().is_empty() {
        return Err(UbusError::Rpc("Router returned empty response body".into()));
    }
    serde_json::from_str::<Value>(&text)
        .map_err(|e| UbusError::Rpc(format!("Invalid JSON from router: {e}")))
}

/// Strictly read-only probe for the Settings modal's "Test Connection" button.
/// Uses `.no_proxy()` directly and never mutates modem config or saved `secrets.json`.
pub async fn test_connection_readonly(
    modem_ip: &str,
    modem_user: &str,
    modem_pass: &str,
) -> TestConnectionResult {
    let t0 = Instant::now();
    let fail = |msg: String| TestConnectionResult {
        ok: false,
        message: msg,
        band: String::new(),
        dl_bw: String::new(),
        rsrp_dbm: None,
        sinr_db: None,
        latency_ms: t0.elapsed().as_millis() as u64,
    };

    let ip = match validate_modem_ip(modem_ip) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let user = modem_user.trim();
    if user.is_empty() || modem_pass.is_empty() {
        return fail("Username and password are required to test modem login.".into());
    }

    let http = match Client::builder()
        .no_proxy()
        .danger_accept_invalid_certs(true)
        .connect_timeout(Duration::from_secs(4))
        .timeout(Duration::from_secs(6))
        .build()
    {
        Ok(c) => c,
        Err(e) => return fail(format!("HTTP client error: {e}")),
    };

    let url = format!("https://{ip}/ubus/");
    let login_payload = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "call",
        "params": [
            "00000000000000000000000000000000",
            "session",
            "login",
            { "username": user, "password": modem_pass }
        ]
    });

    let login_resp = match post_raw_url(&http, &url, &login_payload).await {
        Ok(r) => r,
        Err(e) => return fail(e.to_string()),
    };
    let Some(sid) = login_resp
        .get("result")
        .and_then(|v| v.as_array())
        .and_then(|a| a.get(1))
        .and_then(|v| v.get("ubus_rpc_session"))
        .and_then(|v| v.as_str())
    else {
        return fail("Login rejected by modem (check username & password).".into());
    };

    let call = |obj: &str, method: &str| {
        let http_c = http.clone();
        let url_c = url.clone();
        let payload = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "call",
            "params": [sid, obj, method, {}]
        });
        let obj_s = obj.to_string();
        let meth_s = method.to_string();
        async move {
            let r = post_raw_url(&http_c, &url_c, &payload).await?;
            parse_ubus_call_response(r, &obj_s, &meth_s)
        }
    };

    let (cl, cr, dv) = tokio::join!(
        call("mtk.cell", "get_cellList_info"),
        call("mtk.cell", "get_cellReg_info"),
        call("mtk.cell", "get_device_info"),
    );

    let mut snap = ModemSnapshot::default();
    if let Ok(v) = cl {
        snap.cell_list = v;
    }
    if let Ok(v) = cr {
        snap.cell_reg = v;
    }
    if let Ok(v) = dv {
        snap.dev_info = v;
    }
    let rf = extract_cellular_rf(&snap);
    let latency_ms = t0.elapsed().as_millis() as u64;
    let band = if rf.combo_band.is_empty() {
        rf.serving_band.clone()
    } else {
        rf.combo_band.clone()
    };

    TestConnectionResult {
        ok: true,
        message: format!(
            "Authenticated on {ip} ({latency_ms} ms)"
        ),
        band,
        dl_bw: rf.dl_bw,
        rsrp_dbm: rf.rsrp_dbm,
        sinr_db: rf.sinr_db,
        latency_ms,
    }
}

pub fn parse_ubus_call_response(resp: Value, obj: &str, method: &str) -> Result<Value, UbusError> {
    if let Some(err) = resp.get("error") {
        if err.get("code").and_then(|c| c.as_i64()) == Some(-32002) {
            let msg = err
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("Access denied");
            return Err(UbusError::Auth(msg.to_string()));
        }
        return Err(UbusError::Rpc(format!("ubus error on {obj}.{method}: {err}")));
    }
    if let Some(arr) = resp.get("result").and_then(|v| v.as_array()) {
        if let Some(code) = arr.first().and_then(|v| v.as_i64()) {
            if code == 6 {
                return Err(UbusError::Auth(format!("ubus permission denied on {obj}.{method}")));
            }
            if code != 0 {
                return Err(UbusError::Rpc(format!("ubus status {code} on {obj}.{method}")));
            }
            if let Some(data) = arr.get(1) {
                if data.is_object() {
                    return Ok(data.clone());
                }
            }
            return Ok(json!({}));
        }
    }
    Ok(resp)
}

/// Firmware quirk (Jointelly MT6890 / JY_21H01_U1_v1.20): MUST keep dummy single-cell
/// fields (band/type/arfcn/pci) present so the ubus RPC schema parser accepts the payload
/// even in "FULL" and "multi_band" modes.
pub fn build_band_lock_payload(state: &str, list_4g: &[String], list_5g: &[String]) -> Value {
    json!({
        "band": "B1",
        "type": "LTE",
        "arfcn": "100",
        "pci": "203",
        "state": state,
        "multi_band": {
            "list_3G": [],
            "list_4G": list_4g,
            "list_5G": list_5g,
        }
    })
}

pub fn parse_num(val: Option<&Value>) -> Option<f64> {
    static RE_NUM: OnceLock<Regex> = OnceLock::new();
    let v = val?;
    if let Some(n) = v.as_f64() {
        return Some(n);
    }
    let s = v.as_str()?.trim();
    if s.is_empty() || matches!(s, "--" | "N/A" | "null" | "None") {
        return None;
    }
    RE_NUM
        .get_or_init(|| Regex::new(r"-?\d+(?:\.\d+)?").unwrap())
        .find(s)?
        .as_str()
        .parse::<f64>()
        .ok()
}

fn val_str(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn first_non_empty(vals: &[Option<&Value>]) -> String {
    for v in vals {
        let s = val_str(*v);
        if !s.is_empty() {
            return s;
        }
    }
    String::new()
}

/// Extract verified cellular RF telemetry from Jointelly MT6890 snapshot.
/// Firmware note (JY_21H01_U1_v1.20): `get_cellList_info.ss_sinr` is CORRUPTED
/// (mirrors an offset LTE RSSI). True live SINR comes from `get_cellReg_info -> signal.LTE.qr_sinr`
/// (0.25 dB res) or `get_device_info -> LTE.sinr` (1 dB res).
pub fn extract_cellular_rf(snap: &ModemSnapshot) -> CellularRf {
    let serving = snap
        .cell_list
        .get("serving")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first());
    let reg_lte = snap.cell_reg.get("signal").and_then(|s| s.get("LTE"));
    let reg_nr = snap.cell_reg.get("signal").and_then(|s| s.get("NR"));
    let dev = &snap.dev_info;
    let dev_lte = dev.get("LTE");
    let dev_nr = dev.get("NR");

    // MT6890 stores primary component carrier dl_bw/arfcn/pci inside dev_info.LTE.pcc.<cell_key>
    let pcc = dev_lte
        .and_then(|l| l.get("pcc"))
        .and_then(|p| p.as_object())
        .and_then(|m| m.values().next());

    let net_type = first_non_empty(&[
        serving.and_then(|s| s.get("net_type")),
        dev.get("PS_eAct"),
    ]);
    let endc = {
        let e = val_str(serving.and_then(|s| s.get("endc")));
        if e.is_empty() { "0".to_string() } else { e }
    };
    let serving_band = val_str(serving.and_then(|s| s.get("net_band")));
    let combo_band = {
        let c = val_str(dev.get("combo_band"));
        if !c.is_empty() { c } else { serving_band.clone() }
    };
    let dl_bw = first_non_empty(&[
        pcc.and_then(|p| p.get("dl_bw")),
        dev_lte.and_then(|l| l.get("dl_bw")),
        serving.and_then(|s| s.get("band_width")),
    ]);
    let arfcn = first_non_empty(&[
        serving.and_then(|s| s.get("arfcn")),
        serving.and_then(|s| s.get("earfcn")),
        pcc.and_then(|p| p.get("arfcn")),
    ]);
    let pci = first_non_empty(&[
        serving.and_then(|s| s.get("pci")),
        pcc.and_then(|p| p.get("pci")),
    ]);
    let ta = val_str(serving.and_then(|s| s.get("ta")));

    let nt_up = net_type.to_uppercase();
    let is_nr_sa = nt_up.contains("NR") || nt_up.contains("5G");

    let (rsrp_dbm, rsrq_db) = if is_nr_sa {
        let rp = parse_num(reg_nr.and_then(|n| n.get("qr_rsrp")))
            .or_else(|| parse_num(dev_nr.and_then(|n| n.get("rsrp"))))
            .or_else(|| parse_num(serving.and_then(|s| s.get("ss_rsrp"))));
        let rq = parse_num(reg_nr.and_then(|n| n.get("qr_rsrq")))
            .or_else(|| parse_num(dev_nr.and_then(|n| n.get("rsrq"))))
            .or_else(|| parse_num(serving.and_then(|s| s.get("ss_rsrq"))));
        (rp, rq)
    } else {
        let rp = parse_num(reg_lte.and_then(|l| l.get("qr_rsrp")))
            .or_else(|| parse_num(serving.and_then(|s| s.get("ss_rsrp"))))
            .or_else(|| parse_num(dev_lte.and_then(|l| l.get("rsrp"))));
        let rq = parse_num(reg_lte.and_then(|l| l.get("qr_rsrq")))
            .or_else(|| parse_num(serving.and_then(|s| s.get("ss_rsrq"))))
            .or_else(|| parse_num(dev_lte.and_then(|l| l.get("rsrq"))));
        (rp, rq)
    };

    // Guard NR zero-placeholder (qr_sinr == 0 && qr_rsrp == 0) & strictly avoid cell_list.ss_sinr.
    let (sinr_db, sinr_source) = if is_nr_sa {
        let nr_qr_s = parse_num(reg_nr.and_then(|n| n.get("qr_sinr")));
        let nr_qr_r = parse_num(reg_nr.and_then(|n| n.get("qr_rsrp")));
        if let Some(v) = nr_qr_s.filter(|&s| !(s == 0.0 && nr_qr_r == Some(0.0))) {
            (Some(v), "cellReg_nr".to_string())
        } else if let Some(v) = parse_num(dev_nr.and_then(|n| n.get("sinr"))) {
            (Some(v), "devInfo_nr".to_string())
        } else {
            (None, String::new())
        }
    } else if let Some(v) = parse_num(reg_lte.and_then(|l| l.get("qr_sinr"))).filter(|&s| {
        let rp = parse_num(reg_lte.and_then(|l| l.get("qr_rsrp")));
        !(s == 0.0 && rp == Some(0.0))
    }) {
        (Some(v), "cellReg".to_string())
    } else if let Some(v) = parse_num(dev_lte.and_then(|l| l.get("sinr"))) {
        (Some(v), "devInfo".to_string())
    } else {
        (None, String::new())
    };

    let cqi = parse_num(dev_lte.and_then(|l| l.get("cqi")))
        .or_else(|| parse_num(dev_nr.and_then(|n| n.get("cqi"))))
        .map(|x| x.round() as i64);

    let (health_pct, health_level) = score_cellular_health(rsrp_dbm, rsrq_db, sinr_db);

    CellularRf {
        net_type,
        endc,
        serving_band,
        combo_band,
        dl_bw,
        arfcn,
        pci,
        ta,
        rsrp_dbm,
        rsrq_db,
        sinr_db,
        sinr_source,
        cqi,
        health_pct,
        health_level,
    }
}

pub fn score_cellular_health(rsrp: Option<f64>, rsrq: Option<f64>, sinr: Option<f64>) -> (u8, u8) {
    let mut scores = Vec::new();
    let mut levels = Vec::new();
    if let Some(v) = rsrp {
        scores.push(((v + 120.0) / 45.0 * 100.0).clamp(4.0, 100.0) as u8);
        levels.push(if v >= -92.0 { 2 } else if v >= -102.0 { 1 } else { 0 });
    }
    if let Some(v) = rsrq {
        scores.push(((v + 20.0) / 17.0 * 100.0).clamp(4.0, 100.0) as u8);
        levels.push(if v >= -10.0 { 2 } else if v >= -15.0 { 1 } else { 0 });
    }
    if let Some(v) = sinr {
        scores.push(((v + 5.0) / 30.0 * 100.0).clamp(4.0, 100.0) as u8);
        levels.push(if v >= 10.0 { 2 } else if v >= 0.0 { 1 } else { 0 });
    }
    if scores.is_empty() {
        return (0, 0);
    }
    (
        *scores.iter().min().unwrap(),
        *levels.iter().min().unwrap(),
    )
}

pub fn parse_cell_lock_state(cell_lock: &Value) -> CellLockState {
    let mb = cell_lock.get("multi_band");
    let st = mb.and_then(|m| m.get("state"));
    let state_4g = st.and_then(|s| s.get("state_4G")).and_then(|v| v.as_str()).unwrap_or("");
    let state_5g = st.and_then(|s| s.get("state_5G")).and_then(|v| v.as_str()).unwrap_or("");

    let read_list = |key: &str| -> Vec<String> {
        mb.and_then(|m| m.get(key))
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(|s| s.trim().to_uppercase()))
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    };

    let bands_4g = if state_4g == "BAND" { read_list("4G") } else { Vec::new() };
    let bands_5g = if state_5g == "BAND" { read_list("5G") } else { Vec::new() };
    let state = if !bands_4g.is_empty() || !bands_5g.is_empty() {
        "multi_band".to_string()
    } else {
        "FULL".to_string()
    };
    CellLockState { state, bands_4g, bands_5g }
}

fn parse_router_client(list_key: &str, band: &str, client: &Value) -> RouterClient {
    static RE_INT: OnceLock<Regex> = OnceLock::new();
    let rssi_raw = val_str(client.get("rssi"));
    let re = RE_INT.get_or_init(|| Regex::new(r"-?\d+").unwrap());
    let rssi_chains: Vec<i32> = re
        .find_iter(&rssi_raw)
        .filter_map(|m| m.as_str().parse::<i32>().ok())
        .filter(|&x| (-120..0).contains(&x))
        .collect();
    let rssi_avg_dbm = if rssi_chains.is_empty() {
        None
    } else {
        let sum: i32 = rssi_chains.iter().sum();
        Some((sum as f64 / rssi_chains.len() as f64 * 10.0).round() / 10.0)
    };
    let chain_spread_db = if rssi_chains.len() >= 2 {
        Some(rssi_chains.iter().max().unwrap() - rssi_chains.iter().min().unwrap())
    } else {
        None
    };

    RouterClient {
        list: list_key.to_string(),
        band: band.to_string(),
        mac: val_str(client.get("mac")).to_lowercase(),
        ip: val_str(client.get("ip")),
        name: val_str(client.get("name")),
        rssi_raw,
        rssi_chains,
        rssi_avg_dbm,
        chain_spread_db,
        std: val_str(client.get("OperatingStandard")),
        dl_rate: parse_num(client.get("LastDataDownLinkRate")),
        ul_rate: parse_num(client.get("LastDataUpLinkRate")),
    }
}

pub fn list_router_clients(ue_data: &Value) -> Vec<RouterClient> {
    let map = [
        ("ra0_list", "2.4G"),
        ("ra1_list", "2.4G"),
        ("rai0_list", "5G"),
        ("rai1_list", "5G"),
        ("brlan_list", "LAN"),
    ];
    let mut out = Vec::new();
    for (key, band) in map {
        if let Some(arr) = ue_data.get(key).and_then(|v| v.as_array()) {
            for item in arr {
                out.push(parse_router_client(key, band, item));
            }
        }
    }
    out
}

pub fn match_router_client(ue_data: &Value, pc_mac: &str, client_ip: &str) -> Option<RouterClient> {
    let mut norm_mac = pc_mac.replace('-', ":").trim().to_lowercase();
    if matches!(norm_mac.as_str(), "" | "00:00:00:00:00:00" | "02:00:00:00:00:00") {
        norm_mac.clear();
    }
    let norm_ip = client_ip.trim();
    if norm_mac.is_empty() && norm_ip.is_empty() {
        return None;
    }
    let all = list_router_clients(ue_data);
    // MAC-first pass so a stale IP entry never overrides an exact MAC match.
    if !norm_mac.is_empty() {
        if let Some(found) = all.iter().find(|c| c.mac == norm_mac) {
            return Some(found.clone());
        }
    }
    if !norm_ip.is_empty() {
        if let Some(found) = all.iter().find(|c| c.ip == norm_ip) {
            return Some(found.clone());
        }
    }
    None
}
