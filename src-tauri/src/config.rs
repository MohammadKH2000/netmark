use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

static TMP_SEQ: AtomicU64 = AtomicU64::new(1);
static FILE_WRITE_LOCK: Mutex<()> = Mutex::new(());

pub const ALL_LTE_BANDS: &[&str] = &["B1", "B3", "B7", "B8", "B20", "B28", "B38", "B40", "B41", "B42"];
pub const CF_IP: &str = "1.1.1.1";
pub const GOOGLE_IP: &str = "8.8.8.8";
pub const DEFAULT_SECONDARY_PING_LABEL: &str = "Google DNS";
pub const DEFAULT_SECONDARY_PING_IP: &str = "8.8.8.8";
pub const VALID_TELEMETRY_IDS: &[&str] = &["cellular", "mode_lock", "pc_link", "modem_wifi"];
pub const VALID_SECTION_IDS: &[&str] = &["telemetry", "live_ping", "bands", "controls", "log"];

fn default_telemetry_order() -> Vec<String> {
    VALID_TELEMETRY_IDS.iter().map(|s| (*s).to_string()).collect()
}

fn default_section_order() -> Vec<String> {
    VALID_SECTION_IDS.iter().map(|s| (*s).to_string()).collect()
}

fn sanitize_order(raw: Vec<String>, valid: &[&str]) -> Vec<String> {
    let mut out = Vec::with_capacity(valid.len());
    for id in raw {
        if valid.contains(&id.as_str()) && !out.contains(&id) {
            out.push(id);
        }
    }
    for &id in valid {
        if !out.iter().any(|x| x == id) {
            out.push(id.to_string());
        }
    }
    out
}

fn sanitize_hidden(raw: Vec<String>, valid: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    for id in raw {
        if valid.contains(&id.as_str()) && !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

pub fn rat_label(rat: &str) -> String {
    match rat {
        "3" => "4G Only".to_string(),
        "5" => "4G / 3G".to_string(),
        "15" => "5G SA".to_string(),
        "19" => "5G NSA".to_string(),
        "21" => "5G / 4G / 3G Auto".to_string(),
        "" | "?" => "—".to_string(),
        other => format!("Mode {other}"),
    }
}

/// Normalize a comma-separated band list (or "FULL") into a deduplicated, numerically sorted Vec.
pub fn canonical_band_list(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("FULL") {
        return Vec::new();
    }
    let mut out: Vec<String> = trimmed
        .split(',')
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty() && s != "FULL")
        .collect();
    out.sort_by(|a, b| {
        let na: u32 = a.chars().filter(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0);
        let nb: u32 = b.chars().filter(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0);
        na.cmp(&nb).then_with(|| a.cmp(b))
    });
    out.dedup();
    out
}

pub fn normalize_bands_string(raw: &str) -> String {
    let list = canonical_band_list(raw);
    if list.is_empty() {
        "FULL".to_string()
    } else {
        list.join(",")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomPreset {
    pub id: String,
    pub name: String,
    pub rat: String,
    pub bands: String,
}

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub secrets_json: PathBuf,
    pub settings_json: PathBuf,
    pub history_json: PathBuf,
    pub history_jsonl: PathBuf,
    pub history_csv: PathBuf,
}

impl AppPaths {
    pub fn resolve() -> Self {
        let data_dir = if cfg!(debug_assertions) {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| PathBuf::from("."))
        } else if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                if is_dir_writable(dir) {
                    dir.to_path_buf()
                } else {
                    fallback_config_dir()
                }
            } else {
                fallback_config_dir()
            }
        } else {
            fallback_config_dir()
        };

        let _ = fs::create_dir_all(&data_dir);
        Self {
            secrets_json: data_dir.join("secrets.json"),
            settings_json: data_dir.join("settings.json"),
            history_json: data_dir.join("runs_history.json"),
            history_jsonl: data_dir.join("runs_history.jsonl"),
            history_csv: data_dir.join("runs_history.csv"),
            data_dir,
        }
    }
}

fn fallback_config_dir() -> PathBuf {
    ProjectDirs::from("io.github", "mohammadkh2000", "jointelly-mt6890-control")
        .map(|d| d.config_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."))
}

fn is_dir_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(
        ".mc_write_probe_{}_{}",
        std::process::id(),
        TMP_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    match OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(mut f) => {
            let _ = f.flush();
            drop(f);
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

pub fn make_unique_tmp_path(target: &Path) -> PathBuf {
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".to_string());
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    target.with_file_name(format!("{name}.{}.{seq}.tmp", std::process::id()))
}

pub fn rename_with_retry(src: &Path, dst: &Path) -> std::io::Result<()> {
    let delays_ms = [25u64, 50, 100, 150];
    let mut last_err = None;
    for attempt in 0..=delays_ms.len() {
        match fs::rename(src, dst) {
            Ok(()) => return Ok(()),
            Err(e) => {
                // Retry on PermissionDenied or Windows sharing violation (32) / access denied (5)
                let retryable = e.kind() == std::io::ErrorKind::PermissionDenied
                    || matches!(e.raw_os_error(), Some(5) | Some(32));
                last_err = Some(e);
                if !retryable || attempt >= delays_ms.len() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(delays_ms[attempt]));
            }
        }
    }
    Err(last_err.unwrap_or_else(|| std::io::Error::other("rename failed")))
}

pub fn atomic_write_text(path: &Path, text: &str) -> std::io::Result<()> {
    let _guard = FILE_WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = make_unique_tmp_path(path);
    let res = (|| -> std::io::Result<()> {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        drop(f);
        rename_with_retry(&tmp, path)?;
        Ok(())
    })();
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res
}

pub fn validate_modem_ip(raw: &str) -> Result<String, String> {
    let mut s = raw.trim();
    if let Some(rest) = s.strip_prefix("https://").or_else(|| s.strip_prefix("http://")) {
        s = rest;
    }
    s = s.trim_end_matches('/');
    if s.is_empty() {
        return Err("IP address or hostname cannot be empty.".to_string());
    }
    if s.contains('/')
        || s.contains('?')
        || s.contains('#')
        || s.contains('@')
        || s.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err("Must be a valid IPv4/IPv6 address or hostname without paths.".to_string());
    }
    if s.parse::<IpAddr>().is_ok() {
        return Ok(s.to_string());
    }
    // Strict hostname check (RFC 1123 subset)
    let valid_host = s.len() <= 253
        && s.split('.').all(|lbl| {
            !lbl.is_empty()
                && lbl.len() <= 63
                && !lbl.starts_with('-')
                && !lbl.ends_with('-')
                && lbl.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        });
    if valid_host {
        Ok(s.to_string())
    } else {
        Err(format!("Invalid IP address or hostname: '{raw}'"))
    }
}

pub fn validate_proxy_url(raw: &str) -> Result<String, String> {
    let s = raw.trim();
    if s.is_empty() {
        return Ok(String::new());
    }
    let lower = s.to_lowercase();
    if !(lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("socks5://")
        || lower.starts_with("socks5h://"))
    {
        return Err("Proxy URL must start with http://, https://, or socks5:// (or be empty).".to_string());
    }
    reqwest::Url::parse(s)
        .map(|_| s.to_string())
        .map_err(|e| format!("Invalid proxy URL: {e}"))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModemSecrets {
    #[serde(rename = "MODEM_IP", default = "default_modem_ip")]
    pub modem_ip: String,
    #[serde(rename = "MODEM_USER", default)]
    pub modem_user: String,
    #[serde(rename = "MODEM_PASS", default)]
    pub modem_pass: String,
    #[serde(rename = "MODEM_PROXY", default)]
    pub modem_proxy: String,
}

fn default_modem_ip() -> String {
    "192.168.70.1".to_string()
}

impl Default for ModemSecrets {
    fn default() -> Self {
        Self {
            modem_ip: default_modem_ip(),
            modem_user: String::new(),
            modem_pass: String::new(),
            modem_proxy: String::new(),
        }
    }
}

impl ModemSecrets {
    pub fn load(paths: &AppPaths) -> Self {
        let mut cfg = Self::default();
        if let Ok(raw) = fs::read_to_string(&paths.secrets_json) {
            if let Ok(parsed) = serde_json::from_str::<ModemSecrets>(&raw) {
                if let Ok(ip) = validate_modem_ip(&parsed.modem_ip) {
                    cfg.modem_ip = ip;
                }
                cfg.modem_user = parsed.modem_user;
                cfg.modem_pass = parsed.modem_pass;
                if let Ok(px) = validate_proxy_url(&parsed.modem_proxy) {
                    cfg.modem_proxy = px;
                }
            }
        }
        // Env vars take highest priority
        if let Ok(v) = std::env::var("MODEM_IP") {
            if let Ok(ip) = validate_modem_ip(&v) {
                cfg.modem_ip = ip;
            }
        }
        if let Ok(v) = std::env::var("MODEM_USER") {
            if !v.is_empty() {
                cfg.modem_user = v;
            }
        }
        if let Ok(v) = std::env::var("MODEM_PASS") {
            if !v.is_empty() {
                cfg.modem_pass = v;
            }
        }
        if let Ok(v) = std::env::var("MODEM_PROXY") {
            if let Ok(px) = validate_proxy_url(&v) {
                cfg.modem_proxy = px;
            }
        }
        cfg
    }

    /// Save secrets atomically, restricting file permissions BEFORE writing plaintext bytes.
    /// Returns optional non-fatal warning string if OS ACL command reported a warning.
    pub fn save(&self, paths: &AppPaths) -> Result<Option<String>, String> {
        let ip = validate_modem_ip(&self.modem_ip)?;
        let px = validate_proxy_url(&self.modem_proxy)?;
        let normalized = ModemSecrets {
            modem_ip: ip,
            modem_user: self.modem_user.trim().to_string(),
            modem_pass: self.modem_pass.clone(),
            modem_proxy: px,
        };
        let json = serde_json::to_string_pretty(&normalized).map_err(|e| e.to_string())?;

        let _guard = FILE_WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(parent) = paths.secrets_json.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let tmp = make_unique_tmp_path(&paths.secrets_json);

        // Create empty temp file first with strict permissions before writing plaintext secrets.
        let mut f = {
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(&tmp)
                    .map_err(|e| e.to_string())?
            }
            #[cfg(not(unix))]
            {
                OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&tmp)
                    .map_err(|e| e.to_string())?
            }
        };

        let acl_warn = restrict_file_permissions(&tmp);
        if let Err(e) = f
            .write_all(json.as_bytes())
            .and_then(|_| f.sync_all())
            .and_then(|_| {
                drop(f);
                rename_with_retry(&tmp, &paths.secrets_json)
            })
        {
            let _ = fs::remove_file(&tmp);
            return Err(e.to_string());
        }
        Ok(acl_warn)
    }

    pub fn has_credentials(&self) -> bool {
        !self.modem_user.trim().is_empty() && !self.modem_pass.is_empty()
    }
}

fn restrict_file_permissions(path: &Path) -> Option<String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(path) {
            let mut perms = meta.permissions();
            perms.set_mode(0o600);
            if let Err(e) = fs::set_permissions(path, perms) {
                return Some(format!("chmod 0600 warning: {e}"));
            }
        }
        None
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let user = std::env::var("USERNAME").unwrap_or_default();
        if user.is_empty() {
            return Some("USERNAME not set; could not restrict secrets.json ACL".to_string());
        }
        let domain = std::env::var("USERDOMAIN").unwrap_or_default();
        let principal = if !domain.is_empty() {
            format!("{domain}\\{user}")
        } else {
            user
        };
        let sys_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
        let icacls = PathBuf::from(sys_root).join("System32").join("icacls.exe");
        let exe = if icacls.is_file() {
            icacls
        } else {
            PathBuf::from("icacls.exe")
        };
        match std::process::Command::new(exe)
            .arg(path)
            .args(["/inheritance:r", "/grant:r", &format!("{principal}:(F)")])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            Ok(out) if out.status.success() => None,
            Ok(out) => Some(format!(
                "icacls ACL warning: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            )),
            Err(e) => Some(format!("icacls ACL warning: {e}")),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub language: String,
    pub theme: String,     // "system" | "dark" | "light"
    pub font_size: String, // "small" | "default" | "large"
    pub auto_refresh: bool,
    pub live_ping: bool,
    pub ping_target: String,
    pub with_proxy: bool,
    pub aim_target: String,
    pub custom_presets: Vec<CustomPreset>,
    pub app_watch_enabled: bool,
    pub app_watch_process: String,
    pub app_watch_rat: String,
    pub app_watch_bands: String,
    pub app_watch_cooldown_s: u64,
    pub secondary_ping_label: String,
    pub secondary_ping_ip: String,
    pub telemetry_order: Vec<String>,
    pub hidden_telemetry: Vec<String>,
    pub section_order: Vec<String>,
    pub hidden_sections: Vec<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: "en".to_string(),
            theme: "system".to_string(),
            font_size: "default".to_string(),
            auto_refresh: false,
            live_ping: false,
            ping_target: "1.1.1.1".to_string(),
            with_proxy: false,
            aim_target: "Auto".to_string(),
            custom_presets: Vec::new(),
            app_watch_enabled: false,
            app_watch_process: String::new(),
            app_watch_rat: "3".to_string(),
            app_watch_bands: "B1".to_string(),
            app_watch_cooldown_s: 120,
            secondary_ping_label: DEFAULT_SECONDARY_PING_LABEL.to_string(),
            secondary_ping_ip: DEFAULT_SECONDARY_PING_IP.to_string(),
            telemetry_order: default_telemetry_order(),
            hidden_telemetry: Vec::new(),
            section_order: default_section_order(),
            hidden_sections: Vec::new(),
        }
    }
}

impl AppSettings {
    pub fn sanitize(&mut self) {
        self.language = match self.language.trim().to_lowercase().as_str() {
            "fa" => "fa".to_string(),
            "ar" => "ar".to_string(),
            "zh" | "zh-cn" | "zh_cn" | "zh-hans" => "zh".to_string(),
            "ru" | "ru-ru" | "ru_ru" => "ru".to_string(),
            _ => "en".to_string(),
        };
        self.theme = match self.theme.trim().to_lowercase().as_str() {
            "dark" => "dark".to_string(),
            "light" => "light".to_string(),
            _ => "system".to_string(),
        };
        self.font_size = match self.font_size.trim().to_lowercase().as_str() {
            "small" => "small".to_string(),
            "large" => "large".to_string(),
            _ => "default".to_string(),
        };
        self.telemetry_order = sanitize_order(std::mem::take(&mut self.telemetry_order), VALID_TELEMETRY_IDS);
        self.hidden_telemetry = sanitize_hidden(std::mem::take(&mut self.hidden_telemetry), VALID_TELEMETRY_IDS);
        self.section_order = sanitize_order(std::mem::take(&mut self.section_order), VALID_SECTION_IDS);
        // Live Ping visibility is governed by `live_ping` itself so it never conflicts with hidden_sections.
        self.hidden_sections = sanitize_hidden(std::mem::take(&mut self.hidden_sections), VALID_SECTION_IDS)
            .into_iter()
            .filter(|id| id != "live_ping")
            .collect();
        self.ping_target = if self.ping_target == "1.1.1.1" {
            "1.1.1.1".to_string()
        } else {
            "secondary".to_string()
        };
        self.app_watch_process = self.app_watch_process.trim().to_string();
        if self.app_watch_process.is_empty() {
            self.app_watch_enabled = false;
        }
        let rat = self.app_watch_rat.trim();
        self.app_watch_rat = if rat.is_empty() { "3".to_string() } else { rat.to_string() };
        self.app_watch_bands = normalize_bands_string(&self.app_watch_bands);
        self.app_watch_cooldown_s = self.app_watch_cooldown_s.min(3600);

        let lbl = self.secondary_ping_label.trim();
        self.secondary_ping_label = if lbl.is_empty() {
            DEFAULT_SECONDARY_PING_LABEL.to_string()
        } else {
            lbl.chars().take(24).collect()
        };
        self.secondary_ping_ip = match validate_modem_ip(&self.secondary_ping_ip) {
            Ok(valid) => valid,
            Err(_) => DEFAULT_SECONDARY_PING_IP.to_string(),
        };

        let mut clean_presets = Vec::new();
        for mut p in std::mem::take(&mut self.custom_presets) {
            p.id = p.id.trim().to_string();
            p.name = p.name.trim().chars().take(36).collect();
            p.rat = if p.rat.trim().is_empty() { "3".to_string() } else { p.rat.trim().to_string() };
            p.bands = normalize_bands_string(&p.bands);
            if !p.id.is_empty() && !p.name.is_empty() {
                clean_presets.push(p);
            }
        }
        self.custom_presets = clean_presets;
    }

    pub fn load(paths: &AppPaths) -> Self {
        if let Ok(raw) = fs::read_to_string(&paths.settings_json) {
            if let Ok(mut s) = serde_json::from_str::<AppSettings>(&raw) {
                s.sanitize();
                return s;
            }
        }
        Self::default()
    }

    pub fn save(&self, paths: &AppPaths) -> std::io::Result<()> {
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        atomic_write_text(&paths.settings_json, &json)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SecretsPublicInfo {
    pub modem_ip: String,
    pub modem_user: String,
    pub has_password: bool,
    pub modem_proxy: String,
    pub data_dir: String,
}

impl SecretsPublicInfo {
    pub fn from_secrets(s: &ModemSecrets, paths: &AppPaths) -> Self {
        Self {
            modem_ip: s.modem_ip.clone(),
            modem_user: s.modem_user.clone(),
            has_password: !s.modem_pass.is_empty(),
            modem_proxy: s.modem_proxy.clone(),
            data_dir: paths.data_dir.display().to_string(),
        }
    }
}
