import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  Usb,
  Gauge,
  Wifi,
  Crosshair,
  Radar,
  Square,
  FolderOpen,
  ExternalLink,
  Share2,
  Check,
  Router,
  Plus,
  KeyRound,
  Settings,
  Laptop,
  Globe,
  RefreshCw,
} from "lucide-react";
import type {
  AimUpdateEvent,
  AppSettings,
  AppTab,
  AppWatchEvent,
  BusyStateEvent,
  CustomPreset,
  DiagnosticVerdict,
  DriverMeta,
  FontSizeMode,
  HistoryPayload,
  InitPayload,
  LagIncident,
  ModemProfileInput,
  PcLinkInfo,
  PingSampleEvent,
  QuickTestResultEvent,
  SecretsPublicInfo,
  TelemetryCardId,
  TelemetryPayload,
  ThemeMode,
  WifiCheckResultEvent,
  WifiScanOnlyResult,
} from "./types";
import { I18nProvider, useI18n } from "./i18n";
import { BidiText } from "./utils/bidi";
import { Tip } from "./components/Tooltip";
import { HeaderBar } from "./components/HeaderBar";
import { TelemetryCards } from "./components/TelemetryCards";
import { LivePingCard, type PingPoint } from "./components/LivePingCard";
import { BandControlCard } from "./components/BandControlCard";
import { AimModeBar } from "./components/AimModeBar";
import { LogConsole, type LogEntry } from "./components/LogConsole";
import { HistoryModal } from "./components/HistoryModal";
import { ClientsModal } from "./components/ClientsModal";
import { SettingsModal } from "./components/SettingsModal";
import { ConfirmModal } from "./components/ConfirmModal";
import { VerdictCards } from "./components/VerdictCards";
import { ChannelMapCard } from "./components/ChannelMapCard";

const DEFAULT_TELEMETRY_ORDER: TelemetryCardId[] = ["cellular", "mode_lock", "pc_link", "modem_wifi"];

const DEFAULT_SETTINGS: AppSettings = {
  language: "en",
  theme: "system",
  font_size: "default",
  active_tab: "overview",
  lag_monitor_enabled: false,
  show_technical_details: false,
  auto_refresh: false,
  live_ping: false,
  ping_target: "1.1.1.1",
  with_proxy: false,
  aim_target: "Auto",
  custom_presets: [],
  app_watch_enabled: false,
  app_watch_process: "",
  app_watch_rat: "3",
  app_watch_bands: "B1",
  app_watch_cooldown_s: 120,
  secondary_ping_label: "Google DNS",
  secondary_ping_ip: "8.8.8.8",
  telemetry_order: DEFAULT_TELEMETRY_ORDER,
  hidden_telemetry: [],
  section_order: ["telemetry", "live_ping", "bands", "controls", "log"],
  hidden_sections: [],
};

const DEFAULT_BUSY: BusyStateEvent = {
  busy: false,
  label: "Ready",
  color: "#3fb950",
  mode: "",
  can_stop: false,
};

const FALLBACK_SECRETS_INFO: SecretsPublicInfo = {
  modem_ip: "192.168.70.1",
  modem_user: "",
  has_password: false,
  modem_proxy: "",
  active_profile_id: null,
  active_driver: "jointelly_mt6890",
  profiles: [],
  data_dir: "",
};

const MAX_LOG_LINES = 800;

const FONT_ZOOM_MAP: Record<FontSizeMode, string> = {
  small: "1",
  default: "1.12",
  large: "1.22",
};

function invokeSafe(cmd: string, args?: Record<string, unknown>, onErr?: (msg: string) => void) {
  invoke(cmd, args).catch((e) => {
    const msg = String(e);
    console.error(`[invoke:${cmd}]`, e);
    onErr?.(msg);
  });
}

function useApplyAppearance(theme: ThemeMode, fontSize: FontSizeMode) {
  useEffect(() => {
    const root = document.documentElement;
    const mql = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => {
      const resolved = theme === "system" ? (mql.matches ? "dark" : "light") : theme;
      root.dataset.theme = resolved;
    };
    apply();
    if (theme === "system") {
      mql.addEventListener("change", apply);
      return () => mql.removeEventListener("change", apply);
    }
  }, [theme]);

  useEffect(() => {
    document.documentElement.style.zoom = FONT_ZOOM_MAP[fontSize] ?? "1";
  }, [fontSize]);
}

function AppShell() {
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const settingsRef = useRef<AppSettings>(DEFAULT_SETTINGS);
  const pingTargetRef = useRef<string>(DEFAULT_SETTINGS.ping_target);

  useApplyAppearance(settings.theme, settings.font_size);

  const [startupEnabled, setStartupEnabled] = useState(false);
  const [secretsInfo, setSecretsInfo] = useState<SecretsPublicInfo>(FALLBACK_SECRETS_INFO);
  const [drivers, setDrivers] = useState<DriverMeta[]>([]);
  const [pcLink, setPcLink] = useState<PcLinkInfo | null>(null);
  const [gatewayIp, setGatewayIp] = useState<string | null>(null);
  const [telemetry, setTelemetry] = useState<TelemetryPayload | null>(null);
  const [busy, setBusy] = useState<BusyStateEvent>(DEFAULT_BUSY);
  const [appWatchState, setAppWatchState] = useState<AppWatchEvent>({
    enabled: false,
    label: "",
    active: false,
    restore_in_s: null,
  });

  const [wifiScan, setWifiScan] = useState<WifiScanOnlyResult | null>(null);
  const [wifiCheckResult, setWifiCheckResult] = useState<WifiCheckResultEvent | null>(null);
  const [wifiScanning, setWifiScanning] = useState(false);
  const [quickResult, setQuickResult] = useState<QuickTestResultEvent | null>(null);
  const [verdicts, setVerdicts] = useState<DiagnosticVerdict[]>([]);
  const [incidents, setIncidents] = useState<LagIncident[]>([]);
  const [incidentsCount, setIncidentsCount] = useState(0);

  const [pingPoints, setPingPoints] = useState<PingPoint[]>([]);
  const [pingPaused, setPingPaused] = useState(false);

  const [aimActive, setAimActive] = useState(false);
  const [aimData, setAimData] = useState<AimUpdateEvent | null>(null);

  const [channel, setChannel] = useState("11");
  const lastSyncedCh = useRef<string | null>(null);
  const [quickTag, setQuickTag] = useState("");
  const [logs, setLogs] = useState<LogEntry[]>([]);
  const nextLogIdRef = useRef(1);

  const [historyLoading, setHistoryLoading] = useState(false);
  const [historyData, setHistoryData] = useState<HistoryPayload | null>(null);
  const [shareCopied, setShareCopied] = useState(false);
  const shareTimerRef = useRef<number | null>(null);

  const [showClients, setShowClients] = useState(false);
  const [showSettings, setShowSettings] = useState(false);
  const [settingsSection, setSettingsSection] = useState<"general" | "modems" | "automation" | undefined>(undefined);
  const [settingsSaving, setSettingsSaving] = useState(false);
  const [confirmDlg, setConfirmDlg] = useState<{
    title: string;
    body: string;
    confirmLabel: string;
    danger?: boolean;
    onConfirm: () => void;
  } | null>(null);

  const gotLiveTelemetryRef = useRef(false);
  const gotLiveBusyRef = useRef(false);
  const gotLiveWatchRef = useRef(false);
  const gotLiveAimRef = useRef(false);
  const settingsSavingRef = useRef(false);
  const autoScannedWifiRef = useRef(false);

  useEffect(() => {
    settingsRef.current = settings;
    pingTargetRef.current = settings.ping_target;
  }, [settings]);

  useEffect(() => {
    settingsSavingRef.current = settingsSaving;
  }, [settingsSaving]);

  useEffect(() => {
    return () => {
      if (shareTimerRef.current != null) window.clearTimeout(shareTimerRef.current);
    };
  }, []);

  const appendLog = useCallback((text: string) => {
    const id = nextLogIdRef.current++;
    setLogs((prev) => {
      const next = [...prev, { id, text }];
      return next.length > MAX_LOG_LINES ? next.slice(next.length - MAX_LOG_LINES) : next;
    });
  }, []);

  const pushSettings = useCallback(async (patch: Partial<AppSettings>): Promise<AppSettings> => {
    const next = { ...settingsRef.current, ...patch };
    if (patch.live_ping !== undefined) {
      setPingPaused(false);
      setPingPoints([]);
    }
    const saved = await invoke<AppSettings>("update_settings", { settings: next });
    settingsRef.current = saved;
    pingTargetRef.current = saved.ping_target;
    setSettings(saved);
    return saved;
  }, []);

  const pushSettingsSafe = useCallback(
    (patch: Partial<AppSettings>) => {
      pushSettings(patch).catch((e) => {
        console.error("[invoke:update_settings]", e);
        appendLog(`[ERROR] ${String(e)}`);
      });
    },
    [appendLog, pushSettings],
  );

  const refreshHistory = useCallback(async () => {
    setHistoryLoading(true);
    try {
      const [data, inc] = await Promise.all([
        invoke<HistoryPayload>("get_history"),
        invoke<LagIncident[]>("get_incidents"),
      ]);
      setHistoryData(data);
      setIncidents(inc);
      setIncidentsCount(inc.length);
    } catch (e) {
      appendLog(`[ERROR] Failed to load history: ${String(e)}`);
    } finally {
      setHistoryLoading(false);
    }
  }, [appendLog]);

  const handleWifiScanOnly = useCallback(async () => {
    setWifiScanning(true);
    try {
      const res = await invoke<WifiScanOnlyResult>("run_wifi_scan_only");
      setWifiScan(res);
      if (res.verdicts?.length) setVerdicts(res.verdicts);
    } catch (e) {
      appendLog(`[ERROR] Wi-Fi scan failed: ${String(e)}`);
    } finally {
      setWifiScanning(false);
    }
  }, [appendLog]);

  useEffect(() => {
    if (settings.active_tab === "history") {
      refreshHistory();
    } else if (settings.active_tab === "wifi" && !wifiScan && !autoScannedWifiRef.current) {
      autoScannedWifiRef.current = true;
      handleWifiScanOnly();
    }
  }, [settings.active_tab, wifiScan, refreshHistory, handleWifiScanOnly]);

  useEffect(() => {
    let mounted = true;
    invoke<InitPayload>("get_init")
      .then((init) => {
        if (!mounted) return;
        const mergedInit: AppSettings = { ...DEFAULT_SETTINGS, ...init.settings };
        settingsRef.current = mergedInit;
        pingTargetRef.current = mergedInit.ping_target;
        setSettings(mergedInit);
        setStartupEnabled(init.startup_enabled);
        setSecretsInfo(init.secrets_info ?? FALLBACK_SECRETS_INFO);
        setDrivers(init.drivers ?? []);
        if (init.pc_link) setPcLink(init.pc_link);
        if (init.gateway_ip) setGatewayIp(init.gateway_ip);
        if (init.last_wifi_scan) setWifiScan(init.last_wifi_scan);
        if (init.last_quick_result) setQuickResult(init.last_quick_result);
        if (Array.isArray(init.verdicts)) setVerdicts(init.verdicts);
        setIncidentsCount(init.incidents_count ?? 0);
        if (!gotLiveTelemetryRef.current && init.telemetry) {
          setTelemetry(init.telemetry);
          const ch = init.telemetry.wifi_2g_channel;
          if (ch && ch !== "?" && ch !== lastSyncedCh.current) {
            lastSyncedCh.current = ch;
            setChannel(ch);
          }
        }
        if (!gotLiveBusyRef.current) setBusy(init.busy);
        if (!gotLiveWatchRef.current && init.app_watch_state) setAppWatchState(init.app_watch_state);
        if (!gotLiveAimRef.current) setAimActive(Boolean(init.aim_active));
        if (Array.isArray(init.logs) && init.logs.length > 0) {
          setLogs((prev) => {
            const existing = new Set(prev.map((l) => l.text));
            const hydrated = init.logs
              .filter((line) => !existing.has(line))
              .map((text) => ({ id: nextLogIdRef.current++, text }));
            const merged = [...hydrated, ...prev];
            return merged.length > MAX_LOG_LINES ? merged.slice(merged.length - MAX_LOG_LINES) : merged;
          });
        }
      })
      .catch((e) => console.error("[invoke:get_init]", e));

    const unsubs: Promise<() => void>[] = [
      listen<PcLinkInfo>("pc-link-update", (e) => {
        if (mounted) setPcLink(e.payload);
      }),
      listen<TelemetryPayload>("telemetry-update", (e) => {
        if (!mounted) return;
        gotLiveTelemetryRef.current = true;
        setTelemetry(e.payload);
        if (e.payload.pc_link) setPcLink(e.payload.pc_link);
        const ch = e.payload.wifi_2g_channel;
        if (ch && ch !== "?" && ch !== lastSyncedCh.current) {
          lastSyncedCh.current = ch;
          setChannel(ch);
        }
      }),
      listen<BusyStateEvent>("busy-state", (e) => {
        if (!mounted) return;
        gotLiveBusyRef.current = true;
        setBusy(e.payload);
        if (e.payload.busy) {
          setAimActive(false);
          setAimData(null);
        }
      }),
      listen<{ active: boolean }>("aim-state", (e) => {
        if (!mounted) return;
        gotLiveAimRef.current = true;
        setAimActive(e.payload.active);
        if (!e.payload.active) setAimData(null);
      }),
      listen<{ enabled: boolean }>("lag-monitor-state", (e) => {
        if (!mounted) return;
        setSettings((prev) => {
          if (prev.lag_monitor_enabled === e.payload.enabled) return prev;
          const next = { ...prev, lag_monitor_enabled: e.payload.enabled };
          settingsRef.current = next;
          return next;
        });
      }),
      listen<LagIncident>("lag-incident", (e) => {
        if (!mounted) return;
        setIncidents((prev) => [...prev.slice(-499), e.payload]);
        setIncidentsCount((c) => Math.min(500, c + 1));
      }),
      listen<WifiScanOnlyResult>("wifi-scan-result", (e) => {
        if (!mounted) return;
        setWifiScan(e.payload);
      }),
      listen<WifiCheckResultEvent>("wifi-check-result", (e) => {
        if (!mounted) return;
        setWifiCheckResult(e.payload);
        setWifiScan({
          timestamp: e.payload.timestamp,
          interface: e.payload.interface,
          channel_map: e.payload.channel_map,
          verdicts: e.payload.verdicts,
        });
      }),
      listen<QuickTestResultEvent>("quick-test-result", (e) => {
        if (!mounted) return;
        setQuickResult(e.payload);
      }),
      listen<DiagnosticVerdict[]>("verdicts-update", (e) => {
        if (!mounted) return;
        setVerdicts(e.payload);
      }),
      listen<PingSampleEvent>("ping-sample", (e) => {
        if (!mounted) return;
        if (e.payload.target !== pingTargetRef.current) return;
        setPingPaused(e.payload.paused);
        if (!e.payload.paused) {
          setPingPoints((prev) => [...prev.slice(-59), { gw: e.payload.gw_ms, wan: e.payload.wan_ms }]);
        }
      }),
      listen<AimUpdateEvent>("aim-update", (e) => {
        if (!mounted) return;
        setAimData(e.payload);
      }),
      listen<AppWatchEvent>("app-watch-update", (e) => {
        if (!mounted) return;
        gotLiveWatchRef.current = true;
        setAppWatchState(e.payload);
        setSettings((prev) => {
          if (prev.app_watch_enabled === e.payload.enabled) return prev;
          const next = { ...prev, app_watch_enabled: e.payload.enabled };
          settingsRef.current = next;
          return next;
        });
      }),
      listen<string>("log-line", (e) => {
        if (!mounted) return;
        appendLog(e.payload);
      }),
    ];

    return () => {
      mounted = false;
      unsubs.forEach((p) => {
        p.then((fn) => fn()).catch(() => {});
      });
    };
  }, [appendLog]);

  const anyModalOpen = showClients || showSettings || confirmDlg !== null;

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        if (confirmDlg) {
          setConfirmDlg(null);
        } else if (showSettings) {
          if (!settingsSavingRef.current) setShowSettings(false);
        } else if (showClients) {
          setShowClients(false);
        }
        return;
      }
      if (anyModalOpen) return;
      if (
        e.target instanceof HTMLInputElement ||
        e.target instanceof HTMLTextAreaElement ||
        e.target instanceof HTMLSelectElement
      ) {
        return;
      }
      if (e.key === "F5" || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "r")) {
        e.preventDefault();
        invokeSafe("refresh_now");
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "h") {
        e.preventDefault();
        pushSettingsSafe({ active_tab: "history" });
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "p") {
        e.preventDefault();
        pushSettingsSafe({ live_ping: !settingsRef.current.live_ping });
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "m") {
        e.preventDefault();
        if (!busy.busy) {
          const next = !aimActive;
          setAimActive(next);
          if (!next) setAimData(null);
          invokeSafe("set_aim_mode", { active: next });
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [aimActive, anyModalOpen, busy.busy, confirmDlg, pushSettingsSafe, showClients, showSettings]);

  const openSettingsAt = (section?: "general" | "modems" | "automation") => {
    setSettingsSection(section);
    setShowSettings(true);
  };

  const handleShareReport = async () => {
    try {
      const text = await invoke<string>("get_shareable_report", {
        includeLatestWifi: true,
        includeLatestBench: true,
      });
      await navigator.clipboard.writeText(text);
      setShareCopied(true);
      if (shareTimerRef.current != null) window.clearTimeout(shareTimerRef.current);
      shareTimerRef.current = window.setTimeout(() => setShareCopied(false), 1800);
    } catch (e) {
      appendLog(`[ERROR] Failed to copy report: ${String(e)}`);
    }
  };

  const handleClearIncidents = async () => {
    try {
      await invoke("clear_incidents");
      setIncidents([]);
      setIncidentsCount(0);
    } catch (e) {
      appendLog(`[ERROR] Failed to clear incidents: ${String(e)}`);
    }
  };

  const hasProxy = Boolean(secretsInfo.modem_proxy?.trim());

  const handleToggleAim = () => {
    if (busy.busy) return;
    const next = !aimActive;
    setAimActive(next);
    if (!next) setAimData(null);
    invokeSafe("set_aim_mode", { active: next }, (m) => appendLog(`[ERROR] ${m}`));
  };

  const handleQuickTest = () => {
    if (busy.busy) return;
    setAimActive(false);
    setAimData(null);
    invokeSafe(
      "run_quick_test",
      { note: quickTag.trim() || "gui_quick", withProxy: hasProxy && settings.with_proxy },
      (m) => appendLog(`[ERROR] ${m}`),
    );
  };

  const handleSetActiveProfile = async (id: string) => {
    const info = await invoke<SecretsPublicInfo>("set_active_modem_profile", { profileId: id });
    setSecretsInfo(info);
    return info;
  };

  const handleSaveProfile = async (profile: ModemProfileInput, setActive: boolean) => {
    const info = await invoke<SecretsPublicInfo>("save_modem_profile", { profile, setActive });
    setSecretsInfo(info);
    return info;
  };

  const handleDeleteProfile = async (profileId: string) => {
    const info = await invoke<SecretsPublicInfo>("delete_modem_profile", { profileId });
    setSecretsInfo(info);
    return info;
  };

  const chOptions = ["1", "6", "11", "0"];
  if (!chOptions.includes(channel) && channel !== "?") chOptions.push(channel);

  return (
    <I18nProvider locale={settings.language}>
      <AppView
        settings={settings}
        startupEnabled={startupEnabled}
        secretsInfo={secretsInfo}
        drivers={drivers}
        pcLink={pcLink}
        gatewayIp={gatewayIp}
        telemetry={telemetry}
        busy={busy}
        appWatchState={appWatchState}
        wifiScan={wifiScan}
        wifiCheckResult={wifiCheckResult}
        wifiScanning={wifiScanning}
        quickResult={quickResult}
        verdicts={verdicts}
        incidents={incidents}
        incidentsCount={incidentsCount}
        pingPoints={pingPoints}
        pingPaused={pingPaused}
        aimActive={aimActive}
        aimData={aimData}
        channel={channel}
        chOptions={chOptions}
        quickTag={quickTag}
        logs={logs}
        hasProxy={hasProxy}
        historyLoading={historyLoading}
        historyData={historyData}
        shareCopied={shareCopied}
        showClients={showClients}
        showSettings={showSettings}
        settingsSection={settingsSection}
        confirmDlg={confirmDlg}
        onChangeTab={(tab) => pushSettingsSafe({ active_tab: tab })}
        onSetStartup={async (v) => {
          try {
            const actual = await invoke<boolean>("set_startup", { enabled: v });
            setStartupEnabled(actual);
            appendLog(`Startup ${actual ? "enabled" : "disabled"}.`);
          } catch (e) {
            appendLog(`[ERROR] Could not update startup entry: ${String(e)}`);
          }
        }}
        onToggleLagMonitor={async (v) => {
          try {
            const actual = await invoke<boolean>("set_lag_monitor", { enabled: v });
            setSettings((prev) => {
              const next = { ...prev, lag_monitor_enabled: actual };
              settingsRef.current = next;
              return next;
            });
          } catch (e) {
            appendLog(`[ERROR] Could not toggle monitor: ${String(e)}`);
          }
        }}
        onPushSettings={pushSettingsSafe}
        onRefresh={() => invokeSafe("refresh_now")}
        onOpenSettings={openSettingsAt}
        onOpenClients={() => setShowClients(true)}
        onRefreshHistory={refreshHistory}
        onClearIncidents={handleClearIncidents}
        onShareReport={handleShareReport}
        onRescanWifi={handleWifiScanOnly}
        onChangePingTarget={(tgt) => {
          setPingPoints([]);
          setPingPaused(false);
          pushSettingsSafe({ ping_target: tgt });
        }}
        onClearPing={() => setPingPoints([])}
        onToggleAppWatch={() => {
          if (!settings.app_watch_process.trim()) {
            openSettingsAt("automation");
            return;
          }
          pushSettingsSafe({ app_watch_enabled: !settings.app_watch_enabled });
        }}
        onSavePresets={(next: CustomPreset[]) => pushSettingsSafe({ custom_presets: next })}
        onApplyBands={(rat, bands, label) => {
          if (busy.busy) return;
          setAimActive(false);
          setAimData(null);
          invokeSafe("apply_preset", { rat, bands, name: label }, (m) => appendLog(`[ERROR] ${m}`));
        }}
        onReorderTelemetry={(next) => pushSettingsSafe({ telemetry_order: next })}
        onHideTelemetryCard={(id) => {
          const cur = settingsRef.current.hidden_telemetry;
          if (!cur.includes(id)) pushSettingsSafe({ hidden_telemetry: [...cur, id] });
        }}
        onEnableTether={() => {
          setAimActive(false);
          setAimData(null);
          invokeSafe("enable_phone_tether", undefined, (m) => appendLog(`[ERROR] ${m}`));
        }}
        onSetChannel={setChannel}
        onApplyChannel={() => {
          setAimActive(false);
          setAimData(null);
          lastSyncedCh.current = null;
          invokeSafe("set_wifi_channel", { channel }, (m) => appendLog(`[ERROR] ${m}`));
        }}
        onSetWifi5g={(act) => {
          setAimActive(false);
          setAimData(null);
          invokeSafe("set_wifi_5g", { action: act }, (m) => appendLog(`[ERROR] ${m}`));
        }}
        onSetQuickTag={setQuickTag}
        onQuickTest={handleQuickTest}
        onWifiCheck={() => {
          setAimActive(false);
          setAimData(null);
          invokeSafe("run_wifi_check", undefined, (m) => appendLog(`[ERROR] ${m}`));
        }}
        onToggleAim={handleToggleAim}
        onSweep={(title, body, confirmLabel) => {
          if (busy.busy) return;
          setConfirmDlg({
            title,
            body,
            confirmLabel,
            onConfirm: () => {
              setConfirmDlg(null);
              setAimActive(false);
              setAimData(null);
              invokeSafe("run_band_sweep", { withProxy: hasProxy && settings.with_proxy }, (m) =>
                appendLog(`[ERROR] ${m}`),
              );
            },
          });
        }}
        onStop={() => invokeSafe("stop_active_task", undefined, (m) => appendLog(`[ERROR] ${m}`))}
        onOpenWebUi={() => invokeSafe("open_modem_webui", undefined, (m) => appendLog(`[ERROR] ${m}`))}
        onOpenFolder={() => invokeSafe("open_data_folder", undefined, (m) => appendLog(`[ERROR] ${m}`))}
        onChangeAimTarget={(tgt) => {
          setAimData(null);
          pushSettingsSafe({ aim_target: tgt });
          invokeSafe("reset_aim_peak");
        }}
        onResetAimPeak={() => {
          setAimData(null);
          invokeSafe("reset_aim_peak");
        }}
        onClearLogs={() => setLogs([])}
        onCloseClients={() => setShowClients(false)}
        onCloseSettings={() => setShowSettings(false)}
        onSavingSettingsChange={setSettingsSaving}
        onSaveSettings={async (patch) => {
          const prevSecIp = settingsRef.current.secondary_ping_ip;
          const saved = await pushSettings(patch);
          if (saved.ping_target !== "1.1.1.1" && saved.secondary_ping_ip !== prevSecIp) {
            setPingPoints([]);
          }
        }}
        onSaveProfile={handleSaveProfile}
        onDeleteProfile={handleDeleteProfile}
        onSetActiveProfile={handleSetActiveProfile}
        onCloseConfirm={() => setConfirmDlg(null)}
      />
    </I18nProvider>
  );
}

interface ViewProps {
  settings: AppSettings;
  startupEnabled: boolean;
  secretsInfo: SecretsPublicInfo;
  drivers: DriverMeta[];
  pcLink: PcLinkInfo | null;
  gatewayIp: string | null;
  telemetry: TelemetryPayload | null;
  busy: BusyStateEvent;
  appWatchState: AppWatchEvent;
  wifiScan: WifiScanOnlyResult | null;
  wifiCheckResult: WifiCheckResultEvent | null;
  wifiScanning: boolean;
  quickResult: QuickTestResultEvent | null;
  verdicts: DiagnosticVerdict[];
  incidents: LagIncident[];
  incidentsCount: number;
  pingPoints: PingPoint[];
  pingPaused: boolean;
  aimActive: boolean;
  aimData: AimUpdateEvent | null;
  channel: string;
  chOptions: string[];
  quickTag: string;
  logs: LogEntry[];
  hasProxy: boolean;
  historyLoading: boolean;
  historyData: HistoryPayload | null;
  shareCopied: boolean;
  showClients: boolean;
  showSettings: boolean;
  settingsSection?: "general" | "modems" | "automation";
  confirmDlg: {
    title: string;
    body: string;
    confirmLabel: string;
    danger?: boolean;
    onConfirm: () => void;
  } | null;
  onChangeTab: (tab: AppTab) => void;
  onSetStartup: (v: boolean) => void;
  onToggleLagMonitor: (v: boolean) => void;
  onPushSettings: (patch: Partial<AppSettings>) => void;
  onRefresh: () => void;
  onOpenSettings: (section?: "general" | "modems" | "automation") => void;
  onOpenClients: () => void;
  onRefreshHistory: () => void;
  onClearIncidents: () => void;
  onShareReport: () => void;
  onRescanWifi: () => void;
  onChangePingTarget: (t: string) => void;
  onClearPing: () => void;
  onToggleAppWatch: () => void;
  onSavePresets: (next: CustomPreset[]) => void;
  onApplyBands: (rat: string, bands: string, label: string) => void;
  onReorderTelemetry: (next: TelemetryCardId[]) => void;
  onHideTelemetryCard: (id: TelemetryCardId) => void;
  onEnableTether: () => void;
  onSetChannel: (ch: string) => void;
  onApplyChannel: () => void;
  onSetWifi5g: (act: "up" | "down") => void;
  onSetQuickTag: (tag: string) => void;
  onQuickTest: () => void;
  onWifiCheck: () => void;
  onToggleAim: () => void;
  onSweep: (title: string, body: string, confirmLabel: string) => void;
  onStop: () => void;
  onOpenWebUi: () => void;
  onOpenFolder: () => void;
  onChangeAimTarget: (t: string) => void;
  onResetAimPeak: () => void;
  onClearLogs: () => void;
  onCloseClients: () => void;
  onCloseSettings: () => void;
  onSavingSettingsChange: (saving: boolean) => void;
  onSaveSettings: (patch: Partial<AppSettings>) => Promise<void>;
  onSaveProfile: (profile: ModemProfileInput, setActive: boolean) => Promise<SecretsPublicInfo>;
  onDeleteProfile: (profileId: string) => Promise<SecretsPublicInfo>;
  onSetActiveProfile: (profileId: string) => Promise<SecretsPublicInfo>;
  onCloseConfirm: () => void;
}

function AppView(p: ViewProps) {
  const { t } = useI18n();
  const activeTab = p.settings.active_tab;
  const activeProfile =
    p.secretsInfo.profiles.find((pr) => pr.id === p.secretsInfo.active_profile_id) ?? null;
  const effectiveLink = p.pcLink ?? p.telemetry?.pc_link ?? null;
  const webUiUrl = activeProfile ? `https://${activeProfile.host}` : p.gatewayIp ? `https://${p.gatewayIp}` : "";

  const isMt6890Connected =
    activeProfile?.driver === "jointelly_mt6890" &&
    (p.telemetry?.status === "connected" || p.telemetry?.status === "no_wan");

  const latestWifi = (() => {
    if (p.wifiScan && p.wifiCheckResult) {
      return p.wifiScan.timestamp >= p.wifiCheckResult.timestamp ? p.wifiScan : p.wifiCheckResult;
    }
    return p.wifiCheckResult ?? p.wifiScan ?? null;
  })();
  const wfIface = latestWifi?.interface ?? null;

  return (
    <div className="flex h-full flex-col bg-[var(--bg-app)] text-[var(--text-primary)]">
      <HeaderBar
        activeTab={activeTab}
        busy={p.busy}
        pcLink={p.pcLink}
        telemetry={p.telemetry}
        startupEnabled={p.startupEnabled}
        lagMonitorEnabled={p.settings.lag_monitor_enabled}
        livePing={p.settings.live_ping}
        autoRefresh={p.settings.auto_refresh}
        incidentsCount={p.incidentsCount}
        onChangeTab={p.onChangeTab}
        onToggleStartup={p.onSetStartup}
        onToggleLagMonitor={p.onToggleLagMonitor}
        onToggleLivePing={(v) => p.onPushSettings({ live_ping: v })}
        onToggleAuto={(v) => p.onPushSettings({ auto_refresh: v })}
        onRefresh={p.onRefresh}
        onOpenSettings={() => p.onOpenSettings()}
      />

      <main className="flex min-h-0 flex-1 flex-col gap-2.5 px-3.5 py-2.5 overflow-y-auto">
        {/* ================= OVERVIEW TAB ================= */}
        {activeTab === "overview" && (
          <>
            {/* Compact Active Link Summary */}
            <div className="grid grid-cols-1 sm:grid-cols-3 gap-2 shrink-0">
              <section className="glass-card rounded-xl px-3.5 py-2.5 flex items-center gap-3 min-w-0">
                <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-[#3fb950]/12 text-[var(--text-success)]">
                  <Laptop className="h-4 w-4" />
                </div>
                <div className="min-w-0 flex-1">
                  <div className="text-[10px] font-bold tracking-wider uppercase text-[var(--text-muted)]">
                    {t("cardPcLink")}
                  </div>
                  <div className="text-[13.5px] font-bold text-[var(--text-strong)] truncate">
                    <bdi dir="ltr">
                      {effectiveLink?.is_usb_tether
                        ? t("usbTether")
                        : effectiveLink?.link_type === "wifi"
                          ? `Wi-Fi${effectiveLink.speed ? ` · ${effectiveLink.speed}` : ""}`
                          : effectiveLink?.link_type === "ethernet"
                            ? `Ethernet${effectiveLink.speed ? ` · ${effectiveLink.speed}` : ""}`
                            : "—"}
                    </bdi>
                  </div>
                  <div dir="ltr" className="text-[10.5px] text-[var(--text-dim)] truncate font-mono-num">
                    {effectiveLink?.iface || "—"}
                  </div>
                </div>
              </section>

              <section className="glass-card rounded-xl px-3.5 py-2.5 flex items-center gap-3 min-w-0">
                <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-[#1f6feb]/15 text-[var(--text-accent-icon)]">
                  <Globe className="h-4 w-4" />
                </div>
                <div className="min-w-0 flex-1">
                  <div className="text-[10px] font-bold tracking-wider uppercase text-[var(--text-muted)]">
                    {t("gatewayLabel")}
                  </div>
                  <div dir="ltr" className="text-[13.5px] font-bold text-[var(--text-strong)] font-mono-num truncate">
                    {p.gatewayIp || activeProfile?.host || "—"}
                  </div>
                  <div className="text-[10.5px] text-[var(--text-dim)] truncate">
                    {p.quickResult
                      ? `${p.quickResult.dl_mbps.toFixed(1)} / ${p.quickResult.ul_mbps.toFixed(1)} Mbps · ${p.quickResult.bloat_grade}`
                      : t("ready")}
                  </div>
                </div>
              </section>

              <section className="glass-card rounded-xl px-3.5 py-2.5 flex items-center justify-between gap-2 min-w-0">
                <div className="flex items-center gap-3 min-w-0">
                  <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-[#a371f7]/15 text-[var(--text-purple)]">
                    <Router className="h-4 w-4" />
                  </div>
                  <div className="min-w-0">
                    <div className="text-[10px] font-bold tracking-wider uppercase text-[var(--text-muted)]">
                      {t("tabModem")}
                    </div>
                    <div className="text-[13px] font-bold text-[var(--text-strong)] truncate">
                      {isMt6890Connected && p.telemetry?.rf.combo_band
                        ? p.telemetry.rf.combo_band
                        : activeProfile
                          ? activeProfile.name
                          : t("ready")}
                    </div>
                    <div className="text-[10.5px] text-[var(--text-dim)] truncate">
                      {isMt6890Connected
                        ? p.telemetry?.status === "no_wan"
                          ? t("noWan")
                          : `${p.telemetry?.rf.rsrp_dbm != null ? `${p.telemetry.rf.rsrp_dbm.toFixed(0)} dBm` : t("connected")}`
                        : activeProfile
                          ? (() => {
                              const dl =
                                activeProfile.driver === "jointelly_mt6890"
                                  ? t("driverJointelly")
                                  : activeProfile.driver === "generic_router"
                                    ? t("driverGeneric")
                                    : activeProfile.driver === "zlt_x28"
                                      ? t("driverZltX28")
                                      : activeProfile.driver_label;
                              return activeProfile.name.trim().toLowerCase() === dl.trim().toLowerCase()
                                ? activeProfile.host
                                : dl;
                            })()
                          : t("tabWifi")}
                    </div>
                  </div>
                </div>
                <button
                  type="button"
                  onClick={() => p.onChangeTab("modem")}
                  className="shrink-0 rounded-lg border border-[var(--border)] bg-[var(--bg-chip)] px-2 py-1 text-[10.5px] font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-chip-hover)] cursor-pointer"
                >
                  {t("tabModem")}
                </button>
              </section>
            </div>

            {/* Plain-English Verdicts */}
            <VerdictCards verdicts={p.verdicts} />

            {/* Live Dual-Hop Ping Sparkline */}
            {p.settings.live_ping && (
              <LivePingCard
                points={p.pingPoints}
                target={p.settings.ping_target}
                secondaryLabel={p.settings.secondary_ping_label}
                secondaryIp={p.settings.secondary_ping_ip}
                paused={p.pingPaused || p.busy.busy || p.aimActive}
                onChangeTarget={p.onChangePingTarget}
                onClear={p.onClearPing}
              />
            )}

            {/* Quick Test & Share Report Bar */}
            <section className="glass-card rounded-xl px-3.5 py-2.5 flex flex-col gap-2 shrink-0">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-2">
                  <Tip title={t("tipQuickTestTitle")} body={t("tipQuickTestBody")}>
                    <button
                      type="button"
                      disabled={p.busy.busy}
                      onClick={p.onQuickTest}
                      className="flex items-center gap-1.5 rounded-lg bg-[#1f6feb] px-3 py-1.5 text-[12px] font-semibold text-white shadow-[0_1px_12px_rgba(31,111,235,0.35)] hover:bg-[#388bfd] disabled:opacity-40 cursor-pointer"
                    >
                      <Gauge className="h-3.5 w-3.5" />
                      {t("quickTest")}
                    </button>
                  </Tip>

                  <Tip title={t("tipQuickTagTitle")} body={t("tipQuickTagBody")}>
                    <input
                      value={p.quickTag}
                      disabled={p.busy.busy}
                      onChange={(e) => p.onSetQuickTag(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter" && !p.busy.busy) {
                          e.preventDefault();
                          p.onQuickTest();
                        }
                      }}
                      placeholder={t("tagPlaceholder")}
                      className="w-32 rounded-lg border border-[var(--border)] bg-[var(--bg-input)] px-2.5 py-1 text-[11.5px] text-[var(--text-primary)] placeholder-[var(--text-faint)] outline-none focus:border-[#388bfd] disabled:opacity-40"
                    />
                  </Tip>

                  {p.hasProxy && (
                    <Tip title={t("tipCustomProxyTitle")} body={t("tipCustomProxyBody")}>
                      <label className="flex items-center gap-1.5 px-1 text-[11px] text-[var(--text-muted)] cursor-pointer select-none">
                        <input
                          type="checkbox"
                          checked={p.settings.with_proxy}
                          disabled={p.busy.busy}
                          onChange={(e) => p.onPushSettings({ with_proxy: e.target.checked })}
                          className="accent-[#1f6feb] rounded"
                        />
                        <span>
                          <BidiText text={t("customProxy")} />
                        </span>
                      </label>
                    </Tip>
                  )}

                  {p.busy.can_stop && (
                    <button
                      type="button"
                      onClick={p.onStop}
                      className="flex items-center gap-1 rounded-lg border border-[#f85149]/40 bg-[#f85149]/15 px-2.5 py-1.5 text-[11px] font-semibold text-[var(--text-danger)] hover:bg-[#f85149]/25 cursor-pointer"
                    >
                      <Square className="h-3 w-3 fill-current" />
                      {t("stop")}
                    </button>
                  )}
                </div>

                <div className="flex items-center gap-1.5">
                  <button
                    type="button"
                    onClick={p.onShareReport}
                    className="flex items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--bg-chip)] px-2.5 py-1.5 text-[11px] font-semibold text-[var(--text-secondary)] hover:bg-[var(--bg-chip-hover)] cursor-pointer"
                  >
                    {p.shareCopied ? (
                      <Check className="h-3.5 w-3.5 text-[var(--text-success)]" />
                    ) : (
                      <Share2 className="h-3.5 w-3.5 text-[var(--text-accent-icon)]" />
                    )}
                    {p.shareCopied ? t("reportCopied") : t("shareReport")}
                  </button>
                  <button
                    type="button"
                    onClick={p.onOpenFolder}
                    className="flex items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--bg-chip)] px-2.5 py-1.5 text-[11px] font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-chip-hover)] cursor-pointer"
                  >
                    <FolderOpen className="h-3.5 w-3.5" />
                    {t("folder")}
                  </button>
                </div>
              </div>

              {p.quickResult ? (
                <div
                  dir="ltr"
                  className="grid grid-cols-2 sm:grid-cols-5 gap-2 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-inset)] px-3 py-2 font-mono-num text-[11.5px]"
                >
                  <div>
                    <div className="text-[9.5px] uppercase text-[var(--text-dim)]">{t("dlLabel")}</div>
                    <div className="font-bold text-[var(--text-success)]">{p.quickResult.dl_mbps.toFixed(1)} Mbps</div>
                  </div>
                  <div>
                    <div className="text-[9.5px] uppercase text-[var(--text-dim)]">{t("ulLabel")}</div>
                    <div className="font-bold text-[var(--text-accent)]">{p.quickResult.ul_mbps.toFixed(1)} Mbps</div>
                  </div>
                  <div>
                    <div className="text-[9.5px] uppercase text-[var(--text-dim)]">{t("localLabel")}</div>
                    <div className="font-semibold text-[var(--text-primary)]">
                      {p.quickResult.gw_avg_ms != null ? `${p.quickResult.gw_avg_ms.toFixed(1)} ms` : "—"}
                    </div>
                  </div>
                  <div>
                    <div className="text-[9.5px] uppercase text-[var(--text-dim)]">{t("wanLabel")}</div>
                    <div className="font-semibold text-[var(--text-primary)]">
                      {p.quickResult.wan_avg_ms != null ? `${p.quickResult.wan_avg_ms.toFixed(1)} ms` : "—"}
                    </div>
                  </div>
                  <div>
                    <div className="text-[9.5px] uppercase text-[var(--text-dim)]">{t("colGrade")}</div>
                    <div className="font-bold text-[var(--text-strong)]">{p.quickResult.bloat_grade}</div>
                  </div>
                </div>
              ) : (
                <p className="text-[11px] text-[var(--text-muted)]">
                  <BidiText text={t("noQuickResult")} />
                </p>
              )}
            </section>

            {/* Collapsed-by-default Activity Log Drawer */}
            <LogConsole
              lines={p.logs}
              showTechnicalDetails={p.settings.show_technical_details}
              collapsible
              defaultCollapsed
              onClear={p.onClearLogs}
            />
          </>
        )}

        {/* ================= WI-FI TAB ================= */}
        {activeTab === "wifi" && (
          <>
            <ChannelMapCard
              data={p.wifiScan?.channel_map ?? null}
              connected={wfIface ? wfIface.connected : effectiveLink?.link_type === "wifi"}
              scanning={p.wifiScanning}
              onRescan={p.onRescanWifi}
            />

            {/* Wi-Fi Link Quality Metrics */}
            <section className="glass-card rounded-xl p-3 flex flex-col gap-2.5 shrink-0">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="flex items-center gap-1.5 text-[11px] font-bold tracking-wider uppercase text-[var(--text-strong)]">
                  <Wifi className="h-3.5 w-3.5 text-[var(--text-orange)]" />
                  {t("wifiLinkQuality")}
                </span>
                <div className="flex flex-wrap items-center gap-1.5">
                  <Tip title={t("tipWifiCheckTitle")} body={t("tipWifiCheckBody")}>
                    <button
                      type="button"
                      disabled={p.busy.busy}
                      onClick={p.onWifiCheck}
                      className="flex items-center gap-1.5 rounded-lg bg-[#1f6feb] px-3 py-1 text-[11px] font-semibold text-white hover:bg-[#388bfd] disabled:opacity-40 cursor-pointer"
                    >
                      <Wifi className="h-3.5 w-3.5" />
                      {t("wifiCheck")}
                    </button>
                  </Tip>
                  <Tip title={t("tipAimModeTitle")} body={t("tipAimModeBody")} shortcut="Ctrl+M">
                    <button
                      type="button"
                      disabled={p.busy.busy}
                      onClick={p.onToggleAim}
                      className={`flex items-center gap-1.5 rounded-lg border px-2.5 py-1 text-[11px] font-semibold cursor-pointer disabled:opacity-40 ${
                        p.aimActive
                          ? "border-[#388bfd] bg-[#1f6feb] text-white"
                          : "border-[var(--border)] bg-[var(--bg-btn)] text-[var(--text-primary)] hover:bg-[var(--bg-btn-hover)]"
                      }`}
                    >
                      <Crosshair className="h-3.5 w-3.5" />
                      {t("aimLabel")}: {p.aimActive ? t("on") : t("off")}
                    </button>
                  </Tip>
                  {p.busy.can_stop && (
                    <button
                      type="button"
                      onClick={p.onStop}
                      className="flex items-center gap-1 rounded-lg border border-[#f85149]/40 bg-[#f85149]/15 px-2.5 py-1 text-[11px] font-semibold text-[var(--text-danger)] cursor-pointer"
                    >
                      <Square className="h-3 w-3 fill-current" />
                      {t("stop")}
                    </button>
                  )}
                </div>
              </div>

              <div className="grid grid-cols-2 sm:grid-cols-4 lg:grid-cols-6 gap-2">
                <Tip title={t("tipColPcRssiTitle")} body={t("tipColPcRssiBody")}>
                  <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-inset)] px-2.5 py-2 cursor-help">
                    <div className="text-[9.5px] uppercase text-[var(--text-dim)]">{t("linkSignal")}</div>
                    <div dir="ltr" className="font-mono-num text-[13px] font-bold text-[var(--text-strong)]">
                      {wfIface?.rssi_dbm != null
                        ? `${wfIface.rssi_dbm} dBm`
                        : wfIface?.signal_pct != null
                          ? `${wfIface.signal_pct}%`
                          : "—"}
                    </div>
                  </div>
                </Tip>
                <Tip title={t("tipColRxTxTitle")} body={t("tipColRxTxBody")}>
                  <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-inset)] px-2.5 py-2 cursor-help">
                    <div className="text-[9.5px] uppercase text-[var(--text-dim)]">{t("linkRates")}</div>
                    <div dir="ltr" className="font-mono-num text-[13px] font-bold text-[var(--text-strong)]">
                      {wfIface?.rx_rate_mbps != null || wfIface?.tx_rate_mbps != null
                        ? `${wfIface?.rx_rate_mbps?.toFixed(0) ?? "—"}/${wfIface?.tx_rate_mbps?.toFixed(0) ?? "—"} Mbps`
                        : effectiveLink?.speed || "—"}
                    </div>
                  </div>
                </Tip>
                <Tip title={t("tipColChTitle")} body={t("tipColChBody")}>
                  <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-inset)] px-2.5 py-2 cursor-help">
                    <div className="text-[9.5px] uppercase text-[var(--text-dim)]">{t("linkChannel")}</div>
                    <div dir="ltr" className="font-mono-num text-[13px] font-bold text-[var(--text-strong)]">
                      {wfIface?.channel != null ? `Ch ${wfIface.channel}` : "—"}
                    </div>
                  </div>
                </Tip>
                <Tip title={t("tipColDropsTitle")} body={t("tipColDropsBody")}>
                  <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-inset)] px-2.5 py-2 cursor-help">
                    <div className="text-[9.5px] uppercase text-[var(--text-dim)]">{t("linkDrops24h")}</div>
                    <div dir="ltr" className="font-mono-num text-[13px] font-bold text-[var(--text-strong)]">
                      {p.wifiCheckResult != null ? p.wifiCheckResult.drops_24h : "—"}
                    </div>
                  </div>
                </Tip>
                {p.wifiCheckResult?.asym_db != null && (
                  <Tip title={t("tipAimAsymTitle")} body={t("tipAimAsymBody")}>
                    <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-inset)] px-2.5 py-2 cursor-help">
                      <div className="text-[9.5px] uppercase text-[var(--text-dim)]">{t("linkAsym")}</div>
                      <div
                        dir="ltr"
                        className={`font-mono-num text-[13px] font-bold ${
                          Math.abs(p.wifiCheckResult.asym_db) > 10
                            ? "text-[var(--text-warn)]"
                            : "text-[var(--text-strong)]"
                        }`}
                      >
                        {p.wifiCheckResult.asym_db >= 0 ? "+" : ""}
                        {p.wifiCheckResult.asym_db.toFixed(1)} dB
                      </div>
                    </div>
                  </Tip>
                )}
                {p.wifiCheckResult?.chain_spread_db != null && (
                  <Tip title={t("tipAimSpreadTitle")} body={t("tipAimSpreadBody")}>
                    <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-inset)] px-2.5 py-2 cursor-help">
                      <div className="text-[9.5px] uppercase text-[var(--text-dim)]">{t("linkSpread")}</div>
                      <div
                        dir="ltr"
                        className={`font-mono-num text-[13px] font-bold ${
                          p.wifiCheckResult.chain_spread_db > 10
                            ? "text-[var(--text-warn)]"
                            : "text-[var(--text-strong)]"
                        }`}
                      >
                        {p.wifiCheckResult.chain_spread_db} dB
                      </div>
                    </div>
                  </Tip>
                )}
              </div>

              {p.aimActive && (
                <AimModeBar
                  target={p.settings.aim_target}
                  data={p.aimData}
                  onChangeTarget={p.onChangeAimTarget}
                  onResetPeak={p.onResetAimPeak}
                />
              )}
            </section>

            <VerdictCards verdicts={latestWifi?.verdicts ?? []} />
          </>
        )}

        {/* ================= HISTORY TAB ================= */}
        {activeTab === "history" && (
          <HistoryModal
            inline
            data={p.historyData}
            incidents={p.incidents}
            loading={p.historyLoading}
            secondaryLabel={p.settings.secondary_ping_label}
            shareCopied={p.shareCopied}
            onRefresh={p.onRefreshHistory}
            onClearIncidents={p.onClearIncidents}
            onShareReport={p.onShareReport}
          />
        )}

        {/* ================= MODEM TAB (ALWAYS VISIBLE) ================= */}
        {activeTab === "modem" && (
          <>
            {/* Multi-Modem Profile Switcher Bar */}
            <section className="glass-card rounded-xl px-3.5 py-2 flex flex-wrap items-center justify-between gap-2 shrink-0">
              <div className="flex flex-wrap items-center gap-2 min-w-0">
                <Router className="h-4 w-4 text-[var(--text-accent-icon)] shrink-0" />
                <span className="text-[11px] font-semibold text-[var(--text-muted)]">
                  {t("switchModemLabel")}:
                </span>
                {p.secretsInfo.profiles.length > 0 ? (
                  <select
                    value={p.secretsInfo.active_profile_id ?? ""}
                    onChange={(e) => {
                      if (e.target.value) {
                        p.onSetActiveProfile(e.target.value).catch((err) => {
                          console.error("[set_active_modem_profile]", err);
                        });
                      }
                    }}
                    className="rounded-lg border border-[var(--border)] bg-[var(--bg-input)] px-2.5 py-1 text-[11.5px] font-medium text-[var(--text-primary)] outline-none focus:border-[#388bfd]"
                  >
                    {p.secretsInfo.profiles.map((pr) => {
                      const dl =
                        pr.driver === "jointelly_mt6890"
                          ? t("driverJointelly")
                          : pr.driver === "generic_router"
                            ? t("driverGeneric")
                            : pr.driver === "zlt_x28"
                              ? t("driverZltX28")
                              : pr.driver_label;
                      const label =
                        pr.name.trim().toLowerCase() === dl.trim().toLowerCase()
                          ? `${pr.name} (${pr.host})`
                          : `${pr.name} — ${dl} (${pr.host})`;
                      return (
                        <option key={pr.id} value={pr.id}>
                          {label}
                        </option>
                      );
                    })}
                  </select>
                ) : (
                  <span className="text-[11.5px] text-[var(--text-dim)]">{t("noModemsTitle")}</span>
                )}
                {activeProfile && (
                  <span
                    className={`rounded-full px-2 py-0.5 text-[10px] font-semibold ${
                      isMt6890Connected
                        ? "bg-[#3fb950]/15 text-[var(--text-success)]"
                        : p.telemetry?.status === "auth_required"
                          ? "bg-[#d29922]/15 text-[var(--text-warn)]"
                          : activeProfile.driver === "jointelly_mt6890"
                            ? p.telemetry == null
                              ? "bg-[#1f6feb]/15 text-[var(--text-accent)]"
                              : "bg-[#f85149]/15 text-[var(--text-danger)]"
                            : "bg-[#1f6feb]/15 text-[var(--text-accent)]"
                    }`}
                  >
                    {isMt6890Connected
                      ? p.telemetry?.status === "no_wan"
                        ? t("noWan")
                        : t("connected")
                      : p.telemetry?.status === "auth_required"
                        ? t("authRequired")
                        : activeProfile.driver === "jointelly_mt6890"
                          ? p.telemetry == null
                            ? t("connecting")
                            : t("modemOffline")
                          : activeProfile.driver === "generic_router"
                            ? t("driverGeneric")
                            : activeProfile.driver === "zlt_x28"
                              ? t("driverZltX28")
                              : activeProfile.driver_label}
                  </span>
                )}
              </div>

              <div className="flex items-center gap-1.5 shrink-0">
                <Tip title={t("tipManageModemsTitle")} body={t("tipManageModemsBody")}>
                  <button
                    type="button"
                    onClick={() => p.onOpenSettings("modems")}
                    className="inline-flex items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--bg-btn)] px-2.5 py-1 text-[11px] font-semibold text-[var(--text-primary)] hover:bg-[var(--bg-btn-hover)] cursor-pointer"
                  >
                    {p.secretsInfo.profiles.length === 0 ? (
                      <>
                        <Plus className="h-3 w-3" />
                        {t("addModem")}
                      </>
                    ) : (
                      <>
                        <Settings className="h-3 w-3" />
                        {t("manageModems")}
                      </>
                    )}
                  </button>
                </Tip>
                {webUiUrl && (
                  <Tip title={t("tipWebUiTitle")} body={t("tipWebUiBody")}>
                    <button
                      type="button"
                      onClick={p.onOpenWebUi}
                      className="inline-flex items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--bg-chip)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-chip-hover)] cursor-pointer"
                    >
                      <ExternalLink className="h-3 w-3" />
                      {t("webUi")}
                    </button>
                  </Tip>
                )}
              </div>
            </section>

            {/* Empty / Generic / Planned / Auth-Needed States */}
            {!activeProfile ? (
              <section className="glass-card rounded-2xl px-6 py-10 flex flex-col items-center text-center gap-3">
                <Router className="h-9 w-9 text-[var(--text-accent-icon)] opacity-80" />
                <h2 className="text-[15px] font-semibold text-[var(--text-strong)]">{t("noModemsTitle")}</h2>
                <p className="max-w-md text-[12px] text-[var(--text-muted)] leading-relaxed">
                  <BidiText text={t("noModemsBody")} />
                </p>
                <button
                  type="button"
                  onClick={() => p.onOpenSettings("modems")}
                  className="mt-1 inline-flex items-center gap-1.5 rounded-lg bg-[#1f6feb] px-4 py-2 text-[12px] font-semibold text-white hover:bg-[#388bfd] cursor-pointer"
                >
                  <Plus className="h-4 w-4" />
                  {t("addModem")}
                </button>
              </section>
            ) : activeProfile.driver === "generic_router" ? (
              <section className="glass-card rounded-2xl px-6 py-10 flex flex-col items-center text-center gap-3">
                <Globe className="h-9 w-9 text-[var(--text-accent-icon)] opacity-80" />
                <h2 className="text-[15px] font-semibold text-[var(--text-strong)]">{t("genericModemTitle")}</h2>
                <p className="max-w-md text-[12px] text-[var(--text-muted)] leading-relaxed">
                  <BidiText text={t("genericModemBody")} />
                </p>
                <div className="flex gap-2 mt-1">
                  <button
                    type="button"
                    onClick={p.onOpenWebUi}
                    className="inline-flex items-center gap-1.5 rounded-lg bg-[#1f6feb] px-4 py-2 text-[12px] font-semibold text-white hover:bg-[#388bfd] cursor-pointer"
                  >
                    <ExternalLink className="h-3.5 w-3.5" />
                    {t("webUi")}
                  </button>
                  <button
                    type="button"
                    onClick={() => p.onOpenSettings("modems")}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--bg-btn)] px-4 py-2 text-[12px] font-semibold text-[var(--text-primary)] hover:bg-[var(--bg-btn-hover)] cursor-pointer"
                  >
                    {t("manageModems")}
                  </button>
                </div>
              </section>
            ) : activeProfile.driver === "zlt_x28" ? (
              <section className="glass-card rounded-2xl px-6 py-10 flex flex-col items-center text-center gap-3">
                <Router className="h-9 w-9 text-[var(--text-purple)] opacity-80" />
                <h2 className="text-[15px] font-semibold text-[var(--text-strong)]">{t("plannedModemTitle")}</h2>
                <p className="max-w-md text-[12px] text-[var(--text-muted)] leading-relaxed">
                  <BidiText text={t("plannedModemBody")} />
                </p>
                <div className="flex gap-2 mt-1">
                  <button
                    type="button"
                    onClick={p.onOpenWebUi}
                    className="inline-flex items-center gap-1.5 rounded-lg bg-[#1f6feb] px-4 py-2 text-[12px] font-semibold text-white hover:bg-[#388bfd] cursor-pointer"
                  >
                    <ExternalLink className="h-3.5 w-3.5" />
                    {t("webUi")}
                  </button>
                  <button
                    type="button"
                    onClick={() => p.onOpenSettings("modems")}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--bg-btn)] px-4 py-2 text-[12px] font-semibold text-[var(--text-primary)] hover:bg-[var(--bg-btn-hover)] cursor-pointer"
                  >
                    {t("manageModems")}
                  </button>
                </div>
              </section>
            ) : (
              <>
                <TelemetryCards
                  telemetry={p.telemetry}
                  order={p.settings.telemetry_order}
                  hidden={p.settings.hidden_telemetry}
                  onReorder={p.onReorderTelemetry}
                  onHideCard={p.onHideTelemetryCard}
                  onOpenClients={p.onOpenClients}
                  onOpenSettings={() => p.onOpenSettings("modems")}
                />

                {!isMt6890Connected && (
                  <div className="glass-card rounded-xl px-4 py-3 flex flex-wrap items-center justify-between gap-2 border border-[#d29922]/30">
                    <div className="flex items-center gap-2 text-[12px] text-[var(--text-secondary)]">
                      <KeyRound className="h-4 w-4 text-[var(--text-warn)] shrink-0" />
                      <span>
                        {p.telemetry?.status === "auth_required"
                          ? t("tipConfigLoginBody")
                          : p.telemetry == null
                            ? t("connecting")
                            : t("unreachable")}
                      </span>
                    </div>
                    <div className="flex items-center gap-1.5">
                      <button
                        type="button"
                        onClick={p.onRefresh}
                        className="inline-flex items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--bg-btn)] px-2.5 py-1 text-[11px] font-semibold text-[var(--text-primary)] hover:bg-[var(--bg-btn-hover)] cursor-pointer"
                      >
                        <RefreshCw className="h-3 w-3" />
                        {t("refresh")}
                      </button>
                      <button
                        type="button"
                        onClick={() => p.onOpenSettings("modems")}
                        className="inline-flex items-center gap-1 rounded-lg bg-[#1f6feb] px-2.5 py-1 text-[11px] font-semibold text-white hover:bg-[#388bfd] cursor-pointer"
                      >
                        {t("configureLogin")}
                      </button>
                    </div>
                  </div>
                )}

                <BandControlCard
                  customPresets={p.settings.custom_presets}
                  telemetry={p.telemetry}
                  busy={p.busy.busy}
                  appWatchEnabled={p.settings.app_watch_enabled}
                  appWatchProcess={p.settings.app_watch_process}
                  appWatchBands={p.settings.app_watch_bands}
                  appWatchCooldownS={p.settings.app_watch_cooldown_s}
                  appWatchState={p.appWatchState}
                  onToggleAppWatch={p.onToggleAppWatch}
                  onSavePresets={p.onSavePresets}
                  onApplyBands={p.onApplyBands}
                />

                {/* Modem Hardware Controls */}
                <section className="glass-card rounded-xl px-3 py-2.5 flex flex-wrap items-center justify-between gap-2 shrink-0">
                  <div className="flex flex-wrap items-center gap-2">
                    <Tip title={t("tipUsbTetherTitle")} body={t("tipUsbTetherBody")}>
                      <button
                        type="button"
                        disabled={p.busy.busy}
                        onClick={p.onEnableTether}
                        className="flex items-center gap-1.5 rounded-lg bg-[#1f6feb] px-3 py-1.5 text-[11.5px] font-semibold text-white hover:bg-[#388bfd] disabled:opacity-40 cursor-pointer"
                      >
                        <Usb className="h-3.5 w-3.5" />
                        <BidiText text={t("enableUsbTether")} />
                      </button>
                    </Tip>

                    <span className="text-[11px] text-[var(--text-muted)]">
                      <BidiText text={t("ch24Label")} />
                    </span>
                    <select
                      value={p.channel}
                      disabled={p.busy.busy || !isMt6890Connected}
                      onChange={(e) => p.onSetChannel(e.target.value)}
                      className="rounded-lg border border-[var(--border)] bg-[var(--bg-subtle)] px-2 py-1 text-[11.5px] text-[var(--text-primary)] outline-none focus:border-[#388bfd] disabled:opacity-40"
                    >
                      {p.chOptions.map((c) => (
                        <option key={c} value={c}>
                          {c === "0" ? `0 (${t("autoCh")})` : c}
                        </option>
                      ))}
                    </select>
                    <button
                      type="button"
                      disabled={p.busy.busy || !isMt6890Connected}
                      onClick={p.onApplyChannel}
                      className="rounded-lg border border-[var(--border)] bg-[var(--bg-btn)] px-2.5 py-1 text-[11px] font-semibold text-[var(--text-primary)] hover:bg-[var(--bg-btn-hover)] disabled:opacity-40 cursor-pointer"
                    >
                      {t("apply")}
                    </button>

                    <div className="flex items-center gap-1.5 ms-2">
                      <span className="text-[11px] text-[var(--text-muted)]">
                        <BidiText text={t("wifi5gLabel")} />
                      </span>
                      <div className="flex rounded-lg border border-[var(--border)] bg-[var(--bg-inset)] p-0.5 text-[11px] font-semibold">
                        {(["up", "down"] as const).map((act) => {
                          const isAct =
                            (act === "up" && p.telemetry?.wifi_5g_state === "UP") ||
                            (act === "down" && p.telemetry?.wifi_5g_state === "DOWN");
                          return (
                            <button
                              key={act}
                              type="button"
                              disabled={p.busy.busy || !isMt6890Connected}
                              onClick={() => p.onSetWifi5g(act)}
                              className={`rounded-md px-2.5 py-0.5 cursor-pointer disabled:opacity-40 ${
                                isAct
                                  ? act === "up"
                                    ? "bg-[#238636] text-white"
                                    : "bg-[var(--bg-off-pill)] text-[var(--text-strong)]"
                                  : "text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                              }`}
                            >
                              {act === "up" ? t("on") : t("off")}
                            </button>
                          );
                        })}
                      </div>
                    </div>
                  </div>

                  <div className="flex items-center gap-1.5">
                    <Tip title={t("tipBandSweepTitle")} body={t("tipBandSweepBody")}>
                      <button
                        type="button"
                        disabled={p.busy.busy || !isMt6890Connected}
                        onClick={() => p.onSweep(t("confirmSweepTitle"), t("confirmSweepBody"), t("startSweep"))}
                        className="flex items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--bg-btn)] px-2.5 py-1.5 text-[11px] font-semibold text-[var(--text-primary)] hover:bg-[var(--bg-btn-hover)] disabled:opacity-40 cursor-pointer"
                      >
                        <Radar className="h-3.5 w-3.5 text-[var(--text-purple)]" />
                        {t("bandSweep")}
                      </button>
                    </Tip>
                    <Tip title={t("tipAimModeTitle")} body={t("tipAimModeBody")}>
                      <button
                        type="button"
                        disabled={p.busy.busy}
                        onClick={p.onToggleAim}
                        className={`flex items-center gap-1.5 rounded-lg border px-2.5 py-1.5 text-[11px] font-semibold cursor-pointer disabled:opacity-40 ${
                          p.aimActive
                            ? "border-[#388bfd] bg-[#1f6feb] text-white"
                            : "border-[var(--border)] bg-[var(--bg-btn)] text-[var(--text-primary)] hover:bg-[var(--bg-btn-hover)]"
                        }`}
                      >
                        <Crosshair className="h-3.5 w-3.5" />
                        {t("aimLabel")}
                      </button>
                    </Tip>
                    {p.busy.can_stop && (
                      <button
                        type="button"
                        onClick={p.onStop}
                        className="flex items-center gap-1 rounded-lg border border-[#f85149]/40 bg-[#f85149]/15 px-2.5 py-1.5 text-[11px] font-semibold text-[var(--text-danger)] cursor-pointer"
                      >
                        <Square className="h-3 w-3 fill-current" />
                        {t("stop")}
                      </button>
                    )}
                  </div>
                </section>

                {p.aimActive && (
                  <AimModeBar
                    target={p.settings.aim_target}
                    data={p.aimData}
                    onChangeTarget={p.onChangeAimTarget}
                    onResetPeak={p.onResetAimPeak}
                  />
                )}
              </>
            )}
          </>
        )}
      </main>

      {p.showClients && (
        <ClientsModal
          clients={p.telemetry?.clients ?? []}
          refreshing={p.busy.label.includes("Refreshing")}
          onRefresh={p.onRefresh}
          onClose={p.onCloseClients}
        />
      )}
      {p.showSettings && (
        <SettingsModal
          info={p.secretsInfo}
          drivers={p.drivers}
          settings={p.settings}
          initialSection={p.settingsSection}
          onSavingChange={p.onSavingSettingsChange}
          onSaveSettings={p.onSaveSettings}
          onSaveProfile={p.onSaveProfile}
          onDeleteProfile={p.onDeleteProfile}
          onSetActiveProfile={p.onSetActiveProfile}
          onClose={p.onCloseSettings}
        />
      )}
      {p.confirmDlg && (
        <ConfirmModal
          title={p.confirmDlg.title}
          body={p.confirmDlg.body}
          confirmLabel={p.confirmDlg.confirmLabel}
          danger={p.confirmDlg.danger}
          onConfirm={p.confirmDlg.onConfirm}
          onCancel={p.onCloseConfirm}
        />
      )}
    </div>
  );
}

export function App() {
  return <AppShell />;
}
