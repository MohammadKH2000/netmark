use crate::config::{validate_modem_ip, ModemDriverKind};
use crate::platform;
use crate::ubus::{self, TestConnectionResult};
use serde::{Deserialize, Serialize};
use std::time::Instant;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverCapabilities {
    pub cellular_rf: bool,
    pub band_lock: bool,
    pub wifi_controls: bool,
    pub router_clients: bool,
    pub web_ui: bool,
    pub implemented: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverMeta {
    pub kind: ModemDriverKind,
    pub label: String,
    pub capabilities: DriverCapabilities,
}

pub fn available_drivers() -> Vec<DriverMeta> {
    vec![
        driver_meta(ModemDriverKind::JointellyMt6890),
        driver_meta(ModemDriverKind::GenericRouter),
        driver_meta(ModemDriverKind::ZltX28),
    ]
}

pub fn driver_meta(kind: ModemDriverKind) -> DriverMeta {
    let adapter = create_adapter(kind);
    DriverMeta {
        kind,
        label: adapter.label().to_string(),
        capabilities: adapter.capabilities(),
    }
}

/// Extensible adapter trait so new modem/router drivers (e.g. ZLT X28 or other
/// Web UI CPEs) can be added cleanly without altering profile storage or UI plumbing.
#[allow(async_fn_in_trait)]
pub trait ModemAdapter: Send + Sync {
    fn kind(&self) -> ModemDriverKind;
    fn label(&self) -> &'static str;
    fn capabilities(&self) -> DriverCapabilities;
    async fn test_connection(
        &self,
        host: &str,
        username: &str,
        password: &str,
    ) -> TestConnectionResult;
}

pub struct JointellyMt6890Adapter;

impl ModemAdapter for JointellyMt6890Adapter {
    fn kind(&self) -> ModemDriverKind {
        ModemDriverKind::JointellyMt6890
    }

    fn label(&self) -> &'static str {
        "Jointelly MT6890"
    }

    fn capabilities(&self) -> DriverCapabilities {
        DriverCapabilities {
            cellular_rf: true,
            band_lock: true,
            wifi_controls: true,
            router_clients: true,
            web_ui: true,
            implemented: true,
        }
    }

    async fn test_connection(
        &self,
        host: &str,
        username: &str,
        password: &str,
    ) -> TestConnectionResult {
        ubus::test_connection_readonly(host, username, password).await
    }
}

pub struct GenericRouterAdapter;

impl ModemAdapter for GenericRouterAdapter {
    fn kind(&self) -> ModemDriverKind {
        ModemDriverKind::GenericRouter
    }

    fn label(&self) -> &'static str {
        "Generic Router (Web UI)"
    }

    fn capabilities(&self) -> DriverCapabilities {
        DriverCapabilities {
            cellular_rf: false,
            band_lock: false,
            wifi_controls: false,
            router_clients: false,
            web_ui: true,
            implemented: true,
        }
    }

    async fn test_connection(
        &self,
        host: &str,
        _username: &str,
        _password: &str,
    ) -> TestConnectionResult {
        let t0 = Instant::now();
        let valid_host = match validate_modem_ip(host) {
            Ok(h) => h,
            Err(e) => {
                return TestConnectionResult {
                    ok: false,
                    message: e,
                    band: String::new(),
                    dl_bw: String::new(),
                    rsrp_dbm: None,
                    sinr_db: None,
                    latency_ms: t0.elapsed().as_millis() as u64,
                };
            }
        };
        let rtt = platform::ping_once_ms(&valid_host, 1500).await;
        let latency_ms = rtt.map(u64::from).unwrap_or_else(|| t0.elapsed().as_millis() as u64);
        match rtt {
            Some(ms) => TestConnectionResult {
                ok: true,
                message: format!("Router reachable at {valid_host} ({ms} ms)"),
                band: String::new(),
                dl_bw: String::new(),
                rsrp_dbm: None,
                sinr_db: None,
                latency_ms,
            },
            None => TestConnectionResult {
                ok: false,
                message: format!("Router did not respond to ping at {valid_host}."),
                band: String::new(),
                dl_bw: String::new(),
                rsrp_dbm: None,
                sinr_db: None,
                latency_ms,
            },
        }
    }
}

pub struct ZltX28Adapter;

impl ModemAdapter for ZltX28Adapter {
    fn kind(&self) -> ModemDriverKind {
        ModemDriverKind::ZltX28
    }

    fn label(&self) -> &'static str {
        "ZLT X28 (Planned)"
    }

    fn capabilities(&self) -> DriverCapabilities {
        DriverCapabilities {
            cellular_rf: false,
            band_lock: false,
            wifi_controls: false,
            router_clients: false,
            web_ui: true,
            implemented: false,
        }
    }

    async fn test_connection(
        &self,
        host: &str,
        _username: &str,
        _password: &str,
    ) -> TestConnectionResult {
        let t0 = Instant::now();
        let valid_host = match validate_modem_ip(host) {
            Ok(h) => h,
            Err(e) => {
                return TestConnectionResult {
                    ok: false,
                    message: e,
                    band: String::new(),
                    dl_bw: String::new(),
                    rsrp_dbm: None,
                    sinr_db: None,
                    latency_ms: t0.elapsed().as_millis() as u64,
                };
            }
        };
        let rtt = platform::ping_once_ms(&valid_host, 1500).await;
        let latency_ms = rtt.map(u64::from).unwrap_or_else(|| t0.elapsed().as_millis() as u64);
        match rtt {
            Some(ms) => TestConnectionResult {
                ok: true,
                message: format!(
                    "Host reachable at {valid_host} ({ms} ms). ZLT X28 native control driver is planned for a future release."
                ),
                band: String::new(),
                dl_bw: String::new(),
                rsrp_dbm: None,
                sinr_db: None,
                latency_ms,
            },
            None => TestConnectionResult {
                ok: false,
                message: format!(
                    "ZLT X28 driver is not yet implemented and host {valid_host} did not respond to ping."
                ),
                band: String::new(),
                dl_bw: String::new(),
                rsrp_dbm: None,
                sinr_db: None,
                latency_ms,
            },
        }
    }
}

pub enum ModemAdapterKind {
    Jointelly(JointellyMt6890Adapter),
    Generic(GenericRouterAdapter),
    Zlt(ZltX28Adapter),
}

impl ModemAdapterKind {
    pub fn label(&self) -> &'static str {
        match self {
            ModemAdapterKind::Jointelly(a) => a.label(),
            ModemAdapterKind::Generic(a) => a.label(),
            ModemAdapterKind::Zlt(a) => a.label(),
        }
    }

    pub fn capabilities(&self) -> DriverCapabilities {
        match self {
            ModemAdapterKind::Jointelly(a) => a.capabilities(),
            ModemAdapterKind::Generic(a) => a.capabilities(),
            ModemAdapterKind::Zlt(a) => a.capabilities(),
        }
    }

    pub async fn test_connection(
        &self,
        host: &str,
        username: &str,
        password: &str,
    ) -> TestConnectionResult {
        match self {
            ModemAdapterKind::Jointelly(a) => a.test_connection(host, username, password).await,
            ModemAdapterKind::Generic(a) => a.test_connection(host, username, password).await,
            ModemAdapterKind::Zlt(a) => a.test_connection(host, username, password).await,
        }
    }
}

pub fn create_adapter(kind: ModemDriverKind) -> ModemAdapterKind {
    match kind {
        ModemDriverKind::JointellyMt6890 => ModemAdapterKind::Jointelly(JointellyMt6890Adapter),
        ModemDriverKind::GenericRouter => ModemAdapterKind::Generic(GenericRouterAdapter),
        ModemDriverKind::ZltX28 => ModemAdapterKind::Zlt(ZltX28Adapter),
    }
}

pub async fn test_profile_connection(
    kind: ModemDriverKind,
    host: &str,
    username: &str,
    password: &str,
) -> TestConnectionResult {
    create_adapter(kind)
        .test_connection(host, username, password)
        .await
}
