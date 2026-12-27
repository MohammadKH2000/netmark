export type Locale = "en" | "fa" | "ar" | "zh" | "ru";
export type ThemeMode = "system" | "dark" | "light";
export type FontSizeMode = "small" | "default" | "large";
export type TelemetryCardId = "cellular" | "mode_lock" | "pc_link" | "modem_wifi";
export type SectionCardId = "telemetry" | "live_ping" | "bands" | "controls" | "log";

export interface CustomPreset {
  id: string;
  name: string;
  rat: string;
  bands: string;
}

export interface AppSettings {
  language: Locale;
  theme: ThemeMode;
  font_size: FontSizeMode;
  auto_refresh: boolean;
  live_ping: boolean;
  ping_target: string; // "1.1.1.1" | "secondary"
  with_proxy: boolean;
  aim_target: string;
  custom_presets: CustomPreset[];
  app_watch_enabled: boolean;
  app_watch_process: string;
  app_watch_rat: string;
  app_watch_bands: string;
  app_watch_cooldown_s: number;
  secondary_ping_label: string;
  secondary_ping_ip: string;
  telemetry_order: TelemetryCardId[];
  hidden_telemetry: TelemetryCardId[];
  section_order: SectionCardId[];
  hidden_sections: SectionCardId[];
}

export interface SecretsPublicInfo {
  modem_ip: string;
  modem_user: string;
  has_password: boolean;
  modem_proxy: string;
  data_dir: string;
}

export interface TestConnectionResult {
  ok: boolean;
  message: string;
  band: string;
  dl_bw: string;
  rsrp_dbm: number | null;
  sinr_db: number | null;
  latency_ms: number;
}

export interface CellularRf {
  net_type: string;
  endc: string;
  serving_band: string;
  combo_band: string;
  dl_bw: string;
  arfcn: string;
  pci: string;
  ta: string;
  rsrp_dbm: number | null;
  rsrq_db: number | null;
  sinr_db: number | null;
  sinr_source: string;
  cqi: number | null;
  health_pct: number;
  health_level: number;
}

export interface CellLockState {
  state: string;
  bands_4g: string[];
  bands_5g: string[];
}

export interface PcLinkInfo {
  iface: string;
  desc: string;
  mac: string;
  speed: string;
  dns: string;
  ipv6: boolean | null;
  proxy_on: boolean;
  proxy: string;
  rx_err: number;
  tx_err: number;
  rx_disc: number;
  tx_disc: number;
  is_usb_tether: boolean;
  link_type: string;
}

export interface AdbPhoneInfo {
  connected: boolean;
  status_msg: string | null;
  model: string;
  sdk: number;
  mac: string;
  ip: string;
  ssid: string;
  rssi_dbm: number | null;
  speed: string;
  battery_pct: number | null;
  temp_c: number | null;
}

export interface RouterClient {
  list: string;
  band: string;
  mac: string;
  ip: string;
  name: string;
  rssi_raw: string;
  rssi_chains: number[];
  rssi_avg_dbm: number | null;
  chain_spread_db: number | null;
  std: string;
  dl_rate: number | null;
  ul_rate: number | null;
}

export interface TelemetryPayload {
  status: "connected" | "no_wan" | "auth_required" | "offline";
  error_msg: string | null;
  updated_at: string;
  rf: CellularRf;
  rat_mode: string;
  rat_label: string;
  lock: CellLockState;
  lock_display: string;
  has_modem_state: boolean;
  wanstat: string;
  pc_link: PcLinkInfo;
  pc_router_rssi_dbm: number | null;
  phone: AdbPhoneInfo;
  wifi_2g_channel: string;
  wifi_5g_state: string;
  clients: RouterClient[];
  partial_errors: Record<string, string>;
  modem_ip: string;
}

export interface PingSampleEvent {
  gw_ms: number | null;
  wan_ms: number | null;
  target: string;
  paused: boolean;
}

export interface AimUpdateEvent {
  kind: "wifi" | "phone" | "cell" | "error" | "disconnected";
  message: string | null;
  client_label: string | null;
  client_rssi: number | null;
  client_speed: string | null;
  router_rssi: number | null;
  chains: number[];
  chains_raw: string | null;
  asym_db: number | null;
  spread_db: number | null;
  peak_router: number | null;
  peak_client: number | null;
  cell_rf: CellularRf | null;
  peak_rsrp: number | null;
  peak_sinr: number | null;
  color: string;
}

export interface BusyStateEvent {
  busy: boolean;
  label: string;
  color: string;
  mode: string;
  can_stop: boolean;
}

export interface AppWatchEvent {
  enabled: boolean;
  label: string;
  active: boolean;
  restore_in_s: number | null;
}

export interface InitPayload {
  settings: AppSettings;
  startup_enabled: boolean;
  secrets_info: SecretsPublicInfo;
  telemetry: TelemetryPayload | null;
  busy: BusyStateEvent;
  app_watch_state: AppWatchEvent;
  aim_active: boolean;
  logs: string[];
}

export interface HistoryPayload {
  benchmarks: Record<string, unknown>[];
  wifi_checks: Record<string, unknown>[];
}

export interface SaveAllSettingsResult {
  settings: AppSettings;
  secrets_info: SecretsPublicInfo;
}
