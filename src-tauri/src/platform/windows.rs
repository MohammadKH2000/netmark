use super::{
    parse_netsh_interfaces, parse_netsh_scan, PcLinkInfo, WifiInterfaceInfo, WifiScanResult,
    WlanEventItem, WlanEventsSummary,
};
use serde_json::Value;
use std::ffi::OsStr;
use std::net::{Ipv4Addr, ToSocketAddrs};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::process::Command;
use std::str::FromStr;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetBestRoute, IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho, ICMP_ECHO_REPLY, MIB_IPFORWARDROW,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_EXPAND_SZ, REG_SZ,
};

pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const RUN_REG_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_REG_NAME: &str = "NetMark";
const LEGACY_RUN_REG_NAME: &str = "ModemControl";

static PC_LINK_CACHE: OnceLock<Mutex<Option<(Instant, PcLinkInfo)>>> = OnceLock::new();

fn wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

fn utf16_cstr_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// Native Win32 ICMP Echo (no ping.exe subprocess, no administrator rights required).
pub async fn ping_once_ms(host: &str, timeout_ms: u32) -> Option<u32> {
    let host = host.to_string();
    tokio::task::spawn_blocking(move || ping_once_ms_sync(&host, timeout_ms))
        .await
        .ok()
        .flatten()
}

fn resolve_ipv4(host: &str) -> Option<Ipv4Addr> {
    if let Ok(addr) = Ipv4Addr::from_str(host) {
        return Some(addr);
    }
    (host, 0)
        .to_socket_addrs()
        .ok()?
        .find_map(|sa| match sa {
            std::net::SocketAddr::V4(v4) => Some(*v4.ip()),
            _ => None,
        })
}

fn ping_once_ms_sync(host: &str, timeout_ms: u32) -> Option<u32> {
    let addr = resolve_ipv4(host)?;
    let dest_ip = u32::from_ne_bytes(addr.octets());
    unsafe {
        let handle = IcmpCreateFile();
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            return None;
        }
        let send_data = [0x4du8; 32];
        // 8-byte aligned buffer so ICMP_ECHO_REPLY reads never violate alignment rules.
        let byte_len = std::mem::size_of::<ICMP_ECHO_REPLY>() + send_data.len() + 64;
        let mut reply_buf = vec![0u64; byte_len.div_ceil(8)];
        let count = IcmpSendEcho(
            handle,
            dest_ip,
            send_data.as_ptr() as *const _,
            send_data.len() as u16,
            std::ptr::null(),
            reply_buf.as_mut_ptr() as *mut _,
            (reply_buf.len() * 8) as u32,
            timeout_ms,
        );
        IcmpCloseHandle(handle);
        if count == 0 {
            return None;
        }
        let reply: ICMP_ECHO_REPLY =
            std::ptr::read_unaligned(reply_buf.as_ptr() as *const ICMP_ECHO_REPLY);
        // IP_SUCCESS == 0
        if reply.Status == 0 {
            Some(reply.RoundTripTime)
        } else {
            None
        }
    }
}

/// Native Win32 ToolHelp32 process check (instant, zero tasklist.exe spawning).
pub async fn is_process_running(exe_name: &str) -> Option<bool> {
    let target = exe_name.to_lowercase();
    tokio::task::spawn_blocking(move || unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = false;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let name = utf16_cstr_to_string(&entry.szExeFile).to_lowercase();
                if name == target {
                    found = true;
                    break;
                }
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
        Some(found)
    })
    .await
    .ok()
    .flatten()
}

pub fn get_startup_enabled() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let exe_low = exe.display().to_string().to_lowercase();
    unsafe {
        let subkey = wide_null(RUN_REG_KEY);
        let val_name = wide_null(RUN_REG_NAME);
        let mut hkey: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return false;
        }
        let mut size: u32 = 0;
        let mut reg_type: u32 = 0;
        let rc = RegQueryValueExW(
            hkey,
            val_name.as_ptr(),
            std::ptr::null_mut(),
            &mut reg_type,
            std::ptr::null_mut(),
            &mut size,
        );
        if rc != 0 || size == 0 || (reg_type != REG_SZ && reg_type != REG_EXPAND_SZ) {
            RegCloseKey(hkey);
            return false;
        }
        let mut buf: Vec<u16> = vec![0; (size as usize / 2) + 1];
        let rc2 = RegQueryValueExW(
            hkey,
            val_name.as_ptr(),
            std::ptr::null_mut(),
            &mut reg_type,
            buf.as_mut_ptr() as *mut u8,
            &mut size,
        );
        RegCloseKey(hkey);
        if rc2 != 0 {
            return false;
        }
        let val = utf16_cstr_to_string(&buf).to_lowercase();
        val.contains(&exe_low)
    }
}

pub fn set_startup_enabled(enabled: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    unsafe {
        let subkey = wide_null(RUN_REG_KEY);
        let val_name = wide_null(RUN_REG_NAME);
        let mut hkey: HKEY = std::ptr::null_mut();
        let rc = RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_SET_VALUE, &mut hkey);
        if rc != 0 {
            return Err(format!("RegOpenKeyExW failed ({rc})"));
        }
        let result = if enabled {
            let cmd = format!("\"{}\" --minimized", exe.display());
            let wide = wide_null(&cmd);
            let bytes_len = (wide.len() * 2) as u32;
            let s_rc = RegSetValueExW(
                hkey,
                val_name.as_ptr(),
                0,
                REG_SZ,
                wide.as_ptr() as *const u8,
                bytes_len,
            );
            if s_rc == 0 {
                Ok(())
            } else {
                Err(format!("RegSetValueExW failed ({s_rc})"))
            }
        } else {
            let d_rc = RegDeleteValueW(hkey, val_name.as_ptr());
            if d_rc == 0 || d_rc == 2 {
                Ok(())
            } else {
                Err(format!("RegDeleteValueW failed ({d_rc})"))
            }
        };
        // Clean up legacy autostart key name when toggling NetMark autostart.
        let legacy_name = wide_null(LEGACY_RUN_REG_NAME);
        let _ = RegDeleteValueW(hkey, legacy_name.as_ptr());
        RegCloseKey(hkey);
        result
    }
}

async fn run_hidden_timeout(program: &str, args: &[&str], timeout_s: u64) -> Option<String> {
    let mut cmd = tokio::process::Command::new(program);
    cmd.args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .kill_on_drop(true);
    let out = tokio::time::timeout(Duration::from_secs(timeout_s), cmd.output())
        .await
        .ok()?
        .ok()?;
    if !out.status.success() && out.stdout.is_empty() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).to_string())
}

pub async fn get_pc_link_info_cached(max_age_s: u64) -> PcLinkInfo {
    if max_age_s > 0 {
        if let Some(m) = PC_LINK_CACHE.get() {
            if let Ok(guard) = m.lock() {
                if let Some((ts, ref info)) = *guard {
                    if ts.elapsed() < Duration::from_secs(max_age_s) {
                        return info.clone();
                    }
                }
            }
        }
    }
    let fresh = get_pc_link_info().await;
    if fresh.link_type != "unknown" {
        let cell = PC_LINK_CACHE.get_or_init(|| Mutex::new(None));
        if let Ok(mut guard) = cell.lock() {
            *guard = Some((Instant::now(), fresh.clone()));
        }
    }
    fresh
}

pub async fn get_pc_link_info() -> PcLinkInfo {
    let ps = concat!(
        "$up = @(Get-NetAdapter | Where-Object { $_.Status -eq 'Up' -and $_.InterfaceDescription -notmatch 'Hyper-V|Virtual|Loopback|TAP|TUN' });",
        "$upIdx = @($up | ForEach-Object { $_.ifIndex });",
        "$r = Get-NetRoute -DestinationPrefix '0.0.0.0/0' -ErrorAction SilentlyContinue | ",
        "  Where-Object { $upIdx -contains $_.InterfaceIndex } | Sort-Object { $_.RouteMetric + $_.InterfaceMetric } | Select-Object -First 1;",
        "if (-not $r) { $a = $up | Select-Object -First 1 } else { $a = $up | Where-Object { $_.ifIndex -eq $r.InterfaceIndex } | Select-Object -First 1 };",
        "$dns = if ($a) { (Get-DnsClientServerAddress -InterfaceIndex $a.ifIndex -AddressFamily IPv4 -ErrorAction SilentlyContinue).ServerAddresses -join ',' } else { '' };",
        "$v6 = if ($a) { (Get-NetAdapterBinding -Name $a.Name -ComponentID ms_tcpip6 -ErrorAction SilentlyContinue).Enabled } else { $null };",
        "$st = if ($a) { Get-NetAdapterStatistics -Name $a.Name -ErrorAction SilentlyContinue } else { $null };",
        "$px = Get-ItemProperty 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings' -ErrorAction SilentlyContinue;",
        "@{iface=if($a){$a.Name}else{''}; desc=if($a){$a.InterfaceDescription}else{''}; mac=if($a){$a.MacAddress}else{''}; speed=if($a){$a.LinkSpeed}else{''}; ",
        "  dns=$dns; ipv6=$v6; proxy_on=$px.ProxyEnable; proxy=$px.ProxyServer; ",
        "  rx_err=if($st){$st.ReceivedPacketErrors}else{0}; tx_err=if($st){$st.OutboundPacketErrors}else{0}; ",
        "  rx_disc=if($st){$st.ReceivedDiscardedPackets}else{0}; tx_disc=if($st){$st.OutboundDiscardedPackets}else{0}} | ConvertTo-Json -Compress"
    );
    let Some(raw) = run_hidden_timeout("powershell", &["-NoProfile", "-Command", ps], 10).await else {
        return PcLinkInfo {
            link_type: "unknown".into(),
            ..Default::default()
        };
    };
    let Ok(v) = serde_json::from_str::<Value>(raw.trim()) else {
        return PcLinkInfo {
            link_type: "unknown".into(),
            ..Default::default()
        };
    };

    let gs = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let gu = |k: &str| v.get(k).and_then(|x| x.as_u64()).unwrap_or(0);

    let iface = gs("iface");
    let desc = gs("desc");
    let iface_low = iface.to_lowercase();
    let desc_low = desc.to_lowercase();
    let is_usb_tether = ["rndis", "remote ndis", "usbncm", "internet sharing", "pdanet"]
        .iter()
        .any(|tok| desc_low.contains(tok));
    let link_type = if iface_low.contains("wi-fi")
        || iface_low.contains("wlan")
        || iface_low.contains("wifi")
        || desc_low.contains("wireless")
        || desc_low.contains("802.11")
    {
        "wifi"
    } else if !iface_low.is_empty() {
        "ethernet"
    } else {
        "unknown"
    };

    PcLinkInfo {
        iface,
        desc,
        mac: gs("mac"),
        speed: gs("speed"),
        dns: gs("dns"),
        ipv6: v.get("ipv6").and_then(|x| x.as_bool()),
        proxy_on: v.get("proxy_on").and_then(|x| x.as_i64()).unwrap_or(0) != 0,
        proxy: gs("proxy"),
        rx_err: gu("rx_err"),
        tx_err: gu("tx_err"),
        rx_disc: gu("rx_disc"),
        tx_disc: gu("tx_disc"),
        is_usb_tether,
        link_type: link_type.to_string(),
    }
}

pub async fn get_wifi_interface_info() -> WifiInterfaceInfo {
    run_hidden_timeout("netsh", &["wlan", "show", "interfaces"], 8)
        .await
        .map(|out| parse_netsh_interfaces(&out))
        .unwrap_or_default()
}

pub async fn scan_wifi_networks(active_bssid: &str, active_channel: Option<u32>) -> WifiScanResult {
    run_hidden_timeout("netsh", &["wlan", "show", "networks", "mode=bssid"], 10)
        .await
        .map(|out| parse_netsh_scan(&out, active_bssid, active_channel))
        .unwrap_or_default()
}

pub async fn get_recent_wlan_events(hours: u32) -> WlanEventsSummary {
    let ps = format!(
        "$since = (Get-Date).AddHours(-{hours});\
         $ev = @(Get-WinEvent -FilterHashtable @{{LogName='Microsoft-Windows-WLAN-AutoConfig/Operational'; StartTime=$since}} -ErrorAction SilentlyContinue | Where-Object {{ $_.Id -in 8001,8002,8003 }});\
         $recent = @($ev | Where-Object {{ $_.Id -in 8002,8003 }} | Select-Object -First 3 | ForEach-Object {{ \
           $m = $_.Message; \
           $r = if ($m -match '(?:Failure )?Reason\\s*:\\s*([^\\r\\n]+)') {{ $Matches[1].Trim() }} else {{ '' }}; \
           @{{time=$_.TimeCreated.ToString('yyyy-MM-dd HH:mm:ss'); id=$_.Id; reason=$r}} \
         }});\
         @{{conn=@($ev|Where-Object{{$_.Id -eq 8001}}).Count; fail=@($ev|Where-Object{{$_.Id -eq 8002}}).Count; \
         disc=@($ev|Where-Object{{$_.Id -eq 8003}}).Count; recent=$recent}} | ConvertTo-Json -Depth 4 -Compress"
    );
    let Some(raw) = run_hidden_timeout("powershell", &["-NoProfile", "-Command", &ps], 10).await else {
        return WlanEventsSummary::default();
    };
    let Ok(v) = serde_json::from_str::<Value>(raw.trim()) else {
        return WlanEventsSummary::default();
    };
    let parse_item = |item: &Value| WlanEventItem {
        time: item.get("time").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        id: item.get("id").and_then(|x| x.as_i64()).unwrap_or(0),
        reason: item.get("reason").and_then(|x| x.as_str()).unwrap_or("").to_string(),
    };
    let recent = match v.get("recent") {
        Some(Value::Array(arr)) => arr.iter().map(parse_item).collect(),
        Some(obj @ Value::Object(_)) => vec![parse_item(obj)],
        _ => Vec::new(),
    };
    WlanEventsSummary {
        conn: v.get("conn").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
        fail: v.get("fail").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
        disc: v.get("disc").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
        recent,
    }
}

/// Native Win32 `GetBestRoute` default gateway lookup (zero subprocess).
pub async fn get_default_gateway_ip() -> Option<String> {
    tokio::task::spawn_blocking(get_default_gateway_ip_sync)
        .await
        .ok()
        .flatten()
}

fn get_default_gateway_ip_sync() -> Option<String> {
    // Route toward 1.1.1.1 yields the active OS default gateway next hop.
    let dest = u32::from_ne_bytes([1, 1, 1, 1]);
    let mut row: MIB_IPFORWARDROW = unsafe { std::mem::zeroed() };
    let rc = unsafe { GetBestRoute(dest, 0, &mut row) };
    if rc != 0 {
        return None;
    }
    let ip = Ipv4Addr::from(row.dwForwardNextHop.to_ne_bytes());
    if ip.is_unspecified() {
        None
    } else {
        Some(ip.to_string())
    }
}

pub fn open_folder(path: &Path) -> Result<(), String> {
    Command::new("explorer")
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}
