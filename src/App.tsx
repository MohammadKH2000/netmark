import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  Usb,
  Gauge,
  Wifi,
  Crosshair,
  Radar,
  TableProperties,
  Square,
  FolderOpen,
  ExternalLink,
  RotateCcw,
  Wrench,
} from "lucide-react";
import type {
  AimUpdateEvent,
  AppSettings,
  AppWatchEvent,
  BusyStateEvent,
  CustomPreset,
  FontSizeMode,
  HistoryPayload,
  InitPayload,
  PingSampleEvent,
  SaveAllSettingsResult,
  SecretsPublicInfo,
  SectionCardId,
  TelemetryCardId,
  TelemetryPayload,
  ThemeMode,
} from "./types";
import { I18nProvider, useI18n } from "./i18n";
import { BidiText } from "./utils/bidi";
import { usePointerSort } from "./hooks/usePointerSort";
import { Tip } from "./components/Tooltip";
import { CardChrome } from "./components/CardChrome";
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

const DEFAULT_TELEMETRY_ORDER: TelemetryCardId[] = ["cellular", "mode_lock", "pc_link", "modem_wifi"];
const DEFAULT_SECTION_ORDER: SectionCardId[] = ["telemetry", "live_ping", "bands", "controls", "log"];

const DEFAULT_SETTINGS: AppSettings = {
  language: "en",
  theme: "system",
  font_size: "default",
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
  section_order: DEFAULT_SECTION_ORDER,
  hidden_sections: [],
};

const DEFAULT_BUSY: BusyStateEvent = {
  busy: false,
  label: "Connecting...",
  color: "#d29922",
  mode: "",
  can_stop: false,
};

const FALLBACK_SECRETS_INFO: SecretsPublicInfo = {
  modem_ip: "192.168.70.1",
  modem_user: "Admin",
  has_password: false,
  modem_proxy: "",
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

function sameArr<T>(a: T[], b: T[]): boolean {
  return a.length === b.length && a.every((v, i) => v === b[i]);
}

function AppShell() {
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const settingsRef = useRef<AppSettings>(DEFAULT_SETTINGS);
  const pingTargetRef = useRef<string>(DEFAULT_SETTINGS.ping_target);

  useApplyAppearance(settings.theme, settings.font_size);

  const [startupEnabled, setStartupEnabled] = useState(false);
  const [secretsInfo, setSecretsInfo] = useState<SecretsPublicInfo | null>(null);
  const [telemetry, setTelemetry] = useState<TelemetryPayload | null>(null);
  const [busy, setBusy] = useState<BusyStateEvent>(DEFAULT_BUSY);
  const [appWatchState, setAppWatchState] = useState<AppWatchEvent>({
    enabled: false,
    label: "",
    active: false,
    restore_in_s: null,
  });

  const [pingPoints, setPingPoints] = useState<PingPoint[]>([]);
  const [pingPaused, setPingPaused] = useState(false);

  const [aimActive, setAimActive] = useState(false);
  const [aimData, setAimData] = useState<AimUpdateEvent | null>(null);

  const [channel, setChannel] = useState("11");
  const lastSyncedCh = useRef<string | null>(null);
  const [quickTag, setQuickTag] = useState("");
  const [logs, setLogs] = useState<LogEntry[]>([]);
  const nextLogIdRef = useRef(1);

  const [showHistory, setShowHistory] = useState(false);
  const [historyLoading, setHistoryLoading] = useState(false);
  const [historyData, setHistoryData] = useState<HistoryPayload | null>(null);
  const [showClients, setShowClients] = useState(false);
  const [showSettings, setShowSettings] = useState(false);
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

  useEffect(() => {
    settingsRef.current = settings;
    pingTargetRef.current = settings.ping_target;
  }, [settings]);

  useEffect(() => {
    settingsSavingRef.current = settingsSaving;
  }, [settingsSaving]);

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

  const openHistory = useCallback(async () => {
    setShowHistory(true);
    setHistoryLoading(true);
    try {
      const data = await invoke<HistoryPayload>("get_history");
      setHistoryData(data);
    } catch (e) {
      console.error("[invoke:get_history]", e);
      appendLog(`[ERROR] Failed to load history: ${String(e)}`);
    } finally {
      setHistoryLoading(false);
    }
  }, [appendLog]);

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
        setSecretsInfo(init.secrets_info);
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
      listen<TelemetryPayload>("telemetry-update", (e) => {
        if (!mounted) return;
        gotLiveTelemetryRef.current = true;
        setTelemetry(e.payload);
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

  const anyModalOpen = showHistory || showClients || showSettings || confirmDlg !== null;

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        if (confirmDlg) {
          setConfirmDlg(null);
        } else if (showSettings) {
          if (!settingsSavingRef.current) setShowSettings(false);
        } else if (showClients) {
          setShowClients(false);
        } else if (showHistory) {
          setShowHistory(false);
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
        openHistory();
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
  }, [aimActive, anyModalOpen, busy.busy, confirmDlg, openHistory, pushSettingsSafe, showClients, showSettings, showHistory]);

  const hasProxy = Boolean(secretsInfo?.modem_proxy?.trim());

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

  const handleApplyBands = (rat: string, bands: string, label: string) => {
    if (busy.busy) return;
    setAimActive(false);
    setAimData(null);
    invokeSafe("apply_preset", { rat, bands, name: label }, (m) => appendLog(`[ERROR] ${m}`));
  };

  const handleSavePresets = (next: CustomPreset[]) => {
    pushSettingsSafe({ custom_presets: next });
  };

  const handleToggleAppWatch = () => {
    if (!settings.app_watch_process.trim()) {
      setShowSettings(true);
      return;
    }
    pushSettingsSafe({ app_watch_enabled: !settings.app_watch_enabled });
  };

  const handleSweep = (title: string, body: string, confirmLabel: string) => {
    if (busy.busy) return;
    setConfirmDlg({
      title,
      body,
      confirmLabel,
      onConfirm: () => {
        setConfirmDlg(null);
        setAimActive(false);
        setAimData(null);
        invokeSafe("run_band_sweep", { withProxy: hasProxy && settings.with_proxy }, (m) => appendLog(`[ERROR] ${m}`));
      },
    });
  };

  const handleToggleTelemetryCard = (id: TelemetryCardId) => {
    const cur = settingsRef.current.hidden_telemetry;
    const next = cur.includes(id) ? cur.filter((x) => x !== id) : [...cur, id];
    pushSettingsSafe({ hidden_telemetry: next });
  };

  const handleHideTelemetryCard = (id: TelemetryCardId) => {
    const cur = settingsRef.current.hidden_telemetry;
    if (!cur.includes(id)) pushSettingsSafe({ hidden_telemetry: [...cur, id] });
  };

  const handleToggleSectionCard = (id: SectionCardId) => {
    if (id === "live_ping") {
      pushSettingsSafe({ live_ping: !settingsRef.current.live_ping });
      return;
    }
    const cur = settingsRef.current.hidden_sections;
    const next = cur.includes(id) ? cur.filter((x) => x !== id) : [...cur, id];
    pushSettingsSafe({ hidden_sections: next });
  };

  const handleHideSectionCard = (id: SectionCardId) => {
    if (id === "live_ping") {
      pushSettingsSafe({ live_ping: false });
      return;
    }
    const cur = settingsRef.current.hidden_sections;
    if (!cur.includes(id)) pushSettingsSafe({ hidden_sections: [...cur, id] });
  };

  const handleResetLayout = () => {
    pushSettingsSafe({
      telemetry_order: DEFAULT_TELEMETRY_ORDER,
      hidden_telemetry: [],
      section_order: DEFAULT_SECTION_ORDER,
      hidden_sections: [],
    });
  };

  const chOptions = ["11", "1", "6", "0"];
  if (!chOptions.includes(channel) && channel !== "?") chOptions.push(channel);

  return (
    <I18nProvider locale={settings.language}>
      <AppView
        settings={settings}
        startupEnabled={startupEnabled}
        secretsInfo={secretsInfo}
        telemetry={telemetry}
        busy={busy}
        appWatchState={appWatchState}
        pingPoints={pingPoints}
        pingPaused={pingPaused}
        aimActive={aimActive}
        aimData={aimData}
        channel={channel}
        chOptions={chOptions}
        quickTag={quickTag}
        logs={logs}
        hasProxy={hasProxy}
        showHistory={showHistory}
        historyLoading={historyLoading}
        historyData={historyData}
        showClients={showClients}
        showSettings={showSettings}
        confirmDlg={confirmDlg}
        onSetStartup={async (v) => {
          try {
            const actual = await invoke<boolean>("set_startup", { enabled: v });
            setStartupEnabled(actual);
            appendLog(`[UI] Startup ${actual ? "enabled" : "disabled"}.`);
          } catch (e) {
            appendLog(`[ERROR] Could not update startup entry: ${String(e)}`);
          }
        }}
        onPushSettings={pushSettingsSafe}
        onRefresh={() => invokeSafe("refresh_now")}
        onOpenSettings={() => setShowSettings(true)}
        onOpenClients={() => setShowClients(true)}
        onOpenHistory={openHistory}
        onChangePingTarget={(tgt) => {
          setPingPoints([]);
          setPingPaused(false);
          pushSettingsSafe({ ping_target: tgt });
        }}
        onClearPing={() => setPingPoints([])}
        onToggleAppWatch={handleToggleAppWatch}
        onSavePresets={handleSavePresets}
        onApplyBands={handleApplyBands}
        onReorderTelemetry={(next) => pushSettingsSafe({ telemetry_order: next })}
        onToggleTelemetryCard={handleToggleTelemetryCard}
        onHideTelemetryCard={handleHideTelemetryCard}
        onReorderSections={(next) => pushSettingsSafe({ section_order: next })}
        onToggleSectionCard={handleToggleSectionCard}
        onHideSectionCard={handleHideSectionCard}
        onResetLayout={handleResetLayout}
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
        onSweep={handleSweep}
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
        onCloseHistory={() => setShowHistory(false)}
        onCloseClients={() => setShowClients(false)}
        onCloseSettings={() => setShowSettings(false)}
        onSavingSettingsChange={setSettingsSaving}
        onSaveAllSettings={async ({ credentials, settingsPatch }) => {
          const prevSecIp = settingsRef.current.secondary_ping_ip;
          const mergedSettings: AppSettings = { ...settingsRef.current, ...settingsPatch };
          const res = await invoke<SaveAllSettingsResult>("save_all_settings", {
            settings: mergedSettings,
            modemIp: credentials.modem_ip,
            modemUser: credentials.modem_user,
            modemPass: credentials.modem_pass ?? null,
            modemProxy: credentials.modem_proxy,
          });
          settingsRef.current = res.settings;
          pingTargetRef.current = res.settings.ping_target;
          setSettings(res.settings);
          setSecretsInfo(res.secrets_info);
          if (res.settings.ping_target !== "1.1.1.1" && res.settings.secondary_ping_ip !== prevSecIp) {
            setPingPoints([]);
          }
        }}
        onCloseConfirm={() => setConfirmDlg(null)}
      />
    </I18nProvider>
  );
}

interface ViewProps {
  settings: AppSettings;
  startupEnabled: boolean;
  secretsInfo: SecretsPublicInfo | null;
  telemetry: TelemetryPayload | null;
  busy: BusyStateEvent;
  appWatchState: AppWatchEvent;
  pingPoints: PingPoint[];
  pingPaused: boolean;
  aimActive: boolean;
  aimData: AimUpdateEvent | null;
  channel: string;
  chOptions: string[];
  quickTag: string;
  logs: LogEntry[];
  hasProxy: boolean;
  showHistory: boolean;
  historyLoading: boolean;
  historyData: HistoryPayload | null;
  showClients: boolean;
  showSettings: boolean;
  confirmDlg: {
    title: string;
    body: string;
    confirmLabel: string;
    danger?: boolean;
    onConfirm: () => void;
  } | null;
  onSetStartup: (v: boolean) => void;
  onPushSettings: (patch: Partial<AppSettings>) => void;
  onRefresh: () => void;
  onOpenSettings: () => void;
  onOpenClients: () => void;
  onOpenHistory: () => void;
  onChangePingTarget: (t: string) => void;
  onClearPing: () => void;
  onToggleAppWatch: () => void;
  onSavePresets: (next: CustomPreset[]) => void;
  onApplyBands: (rat: string, bands: string, label: string) => void;
  onReorderTelemetry: (next: TelemetryCardId[]) => void;
  onToggleTelemetryCard: (id: TelemetryCardId) => void;
  onHideTelemetryCard: (id: TelemetryCardId) => void;
  onReorderSections: (next: SectionCardId[]) => void;
  onToggleSectionCard: (id: SectionCardId) => void;
  onHideSectionCard: (id: SectionCardId) => void;
  onResetLayout: () => void;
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
  onCloseHistory: () => void;
  onCloseClients: () => void;
  onCloseSettings: () => void;
  onSavingSettingsChange: (saving: boolean) => void;
  onSaveAllSettings: (payload: {
    credentials: {
      modem_ip: string;
      modem_user: string;
      modem_pass?: string;
      modem_proxy: string;
    };
    settingsPatch: Partial<AppSettings>;
  }) => Promise<void>;
  onCloseConfirm: () => void;
}

function AppView(p: ViewProps) {
  const { t } = useI18n();
  const webUiUrl = p.telemetry?.modem_ip ? `https://${p.telemetry.modem_ip}` : "https://192.168.70.1";

  const visibleTelemetryCount = p.settings.telemetry_order.filter(
    (id) => !p.settings.hidden_telemetry.includes(id),
  ).length;

  const visibleSections = useMemo(
    () =>
      p.settings.section_order.filter((id) => {
        if (id === "telemetry") return visibleTelemetryCount > 0 && !p.settings.hidden_sections.includes("telemetry");
        if (id === "live_ping") return p.settings.live_ping;
        return !p.settings.hidden_sections.includes(id);
      }),
    [p.settings.section_order, p.settings.hidden_sections, p.settings.live_ping, visibleTelemetryCount],
  );

  const { draggingId, overId, registerItem, startDrag } = usePointerSort<SectionCardId>(
    visibleSections,
    (nextVisible) => {
      const nextFull: SectionCardId[] = [...nextVisible];
      for (const id of p.settings.section_order) {
        if (!nextFull.includes(id)) nextFull.push(id);
      }
      p.onReorderSections(nextFull);
    },
    "y",
  );

  const hasCustomOrder =
    !sameArr(p.settings.telemetry_order, DEFAULT_TELEMETRY_ORDER) ||
    !sameArr(p.settings.section_order, DEFAULT_SECTION_ORDER);

  const sectionDragCls = (id: SectionCardId) =>
    draggingId === id
      ? "card-dragging"
      : draggingId && overId === id
        ? "card-drop-target"
        : "";

  const renderSection = (id: SectionCardId) => {
    const dragCls = sectionDragCls(id);

    if (id === "telemetry") {
      return (
        <div key={id} ref={registerItem(id)} data-section-id={id} className={`shrink-0 ${dragCls}`}>
          <TelemetryCards
            telemetry={p.telemetry}
            order={p.settings.telemetry_order}
            hidden={p.settings.hidden_telemetry}
            onReorder={p.onReorderTelemetry}
            onHideCard={p.onHideTelemetryCard}
            onOpenClients={p.onOpenClients}
            onOpenSettings={p.onOpenSettings}
          />
        </div>
      );
    }

    if (id === "live_ping") {
      return (
        <div key={id} ref={registerItem(id)} data-section-id={id} className="shrink-0">
          <LivePingCard
            points={p.pingPoints}
            target={p.settings.ping_target}
            secondaryLabel={p.settings.secondary_ping_label}
            secondaryIp={p.settings.secondary_ping_ip}
            paused={p.pingPaused || p.busy.busy || p.aimActive}
            onChangeTarget={p.onChangePingTarget}
            onClear={p.onClearPing}
            onDragStart={(e) => startDrag(id, e)}
            onHide={() => p.onHideSectionCard(id)}
            dragClassName={dragCls}
          />
        </div>
      );
    }

    if (id === "bands") {
      return (
        <div key={id} ref={registerItem(id)} data-section-id={id} className="shrink-0">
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
            onDragStart={(e) => startDrag(id, e)}
            onHide={() => p.onHideSectionCard(id)}
            dragClassName={dragCls}
          />
        </div>
      );
    }

    if (id === "controls") {
      return (
        <section
          key={id}
          ref={registerItem(id)}
          data-section-id={id}
          className={`group/card glass-card rounded-xl px-3 py-2 flex flex-col gap-2 shrink-0 ${dragCls}`}
        >
          {/* Compact Card Header with Drag & Hide Chrome */}
          <div className="flex items-center justify-between gap-2">
            <span className="flex items-center gap-1.5 text-[10px] font-bold tracking-wider text-[var(--text-muted)] uppercase">
              <Wrench className="h-3 w-3 text-[var(--text-accent-icon)]" />
              {t("cardTools")}
            </span>
            <CardChrome
              onDragStart={(e) => startDrag(id, e)}
              onHide={() => p.onHideSectionCard(id)}
            />
          </div>

          {/* Row 1: USB Tether & Modem Wi-Fi */}
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex flex-wrap items-center gap-2">
              <Tip title={t("tipUsbTetherTitle")} body={t("tipUsbTetherBody")}>
                <button
                  type="button"
                  disabled={p.busy.busy}
                  onClick={p.onEnableTether}
                  className="flex items-center gap-1.5 rounded-lg bg-[#1f6feb] px-3 py-1.5 text-[12px] font-semibold text-white shadow-[0_1px_12px_rgba(31,111,235,0.35)] transition-all duration-150 active:scale-[0.97] hover:bg-[#388bfd] disabled:opacity-40 disabled:cursor-not-allowed cursor-pointer"
                >
                  <Usb className="h-3.5 w-3.5" />
                  <BidiText text={t("enableUsbTether")} />
                </button>
              </Tip>

              <div className="hidden sm:block h-5 w-px bg-[var(--divider)] mx-1" />

              <span className="text-[11px] text-[var(--text-muted)]">
                <BidiText text={t("ch24Label")} />
              </span>
              <Tip title={t("tipWifi2gChTitle")} body={t("tipWifi2gChBody")}>
                <select
                  value={p.channel}
                  disabled={p.busy.busy}
                  onChange={(e) => p.onSetChannel(e.target.value)}
                  aria-label={t("tipWifi2gChTitle")}
                  className="rounded-lg border border-[var(--border)] bg-[var(--bg-subtle)] px-2 py-1 text-[12px] text-[var(--text-primary)] outline-none focus:border-[#388bfd] disabled:opacity-40"
                >
                  {p.chOptions.map((c) => (
                    <option key={c} value={c}>
                      {c === "0" ? `\u20660\u2069 (${t("autoCh")})` : c}
                    </option>
                  ))}
                </select>
              </Tip>
              <Tip title={t("tipWifi2gChTitle")} body={t("tipWifi2gChBody")}>
                <button
                  type="button"
                  disabled={p.busy.busy}
                  onClick={p.onApplyChannel}
                  className="rounded-lg border border-[var(--border)] bg-[var(--bg-btn)] px-2.5 py-1.5 text-[11px] font-semibold text-[var(--text-primary)] transition-all duration-150 active:scale-[0.97] hover:bg-[var(--bg-btn-hover)] disabled:opacity-40 disabled:cursor-not-allowed cursor-pointer"
                >
                  {t("apply")}
                </button>
              </Tip>
            </div>

            <div className="flex items-center gap-2">
              <span className="text-[11px] text-[var(--text-muted)]">
                <BidiText text={t("wifi5gLabel")} />
              </span>
              <Tip title={t("tipWifi5gTitle")} body={t("tipWifi5gBody")}>
                <div className="flex rounded-lg border border-[var(--border)] bg-[var(--bg-inset)] p-0.5 text-[11px] font-semibold">
                  {(["up", "down"] as const).map((act) => {
                    const isActive =
                      (act === "up" && p.telemetry?.wifi_5g_state === "UP") ||
                      (act === "down" && p.telemetry?.wifi_5g_state === "DOWN");
                    return (
                      <button
                        key={act}
                        type="button"
                        disabled={p.busy.busy}
                        onClick={() => p.onSetWifi5g(act)}
                        className={`rounded-md px-2.5 py-0.5 transition-colors cursor-pointer disabled:opacity-40 ${
                          isActive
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
              </Tip>
            </div>
          </div>

          <div className="h-px w-full bg-[var(--divider)]" />

          {/* Row 2: Benchmarks & Diagnostics */}
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex flex-wrap items-center gap-1.5">
              <Tip title={t("tipQuickTestTitle")} body={t("tipQuickTestBody")}>
                <button
                  type="button"
                  disabled={p.busy.busy}
                  onClick={p.onQuickTest}
                  className="flex items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--bg-btn)] px-2.5 py-1.5 text-[11px] font-semibold text-[var(--text-primary)] transition-all duration-150 active:scale-[0.97] hover:border-[#388bfd]/50 hover:bg-[var(--bg-btn-hover)] disabled:opacity-40 disabled:cursor-not-allowed cursor-pointer"
                >
                  <Gauge className="h-3.5 w-3.5 text-[var(--text-accent-icon)]" />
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
                  className="w-28 rounded-lg border border-[var(--border)] bg-[var(--bg-input)] px-2 py-1 text-[11px] text-[var(--text-primary)] placeholder-[var(--text-faint)] outline-none focus:border-[#388bfd] disabled:opacity-40"
                />
              </Tip>

              <Tip
                title={t("tipCustomProxyTitle")}
                body={p.hasProxy ? t("tipCustomProxyBody") : t("tipCustomProxyDisabled")}
                detail={p.hasProxy ? p.secretsInfo?.modem_proxy : undefined}
              >
                <label
                  className={`flex items-center gap-1.5 px-1.5 text-[11px] select-none ${
                    p.hasProxy ? "text-[var(--text-muted)] cursor-pointer" : "text-[var(--text-faint)] cursor-not-allowed"
                  }`}
                >
                  <input
                    type="checkbox"
                    checked={p.hasProxy && p.settings.with_proxy}
                    disabled={p.busy.busy || !p.hasProxy}
                    onChange={(e) => p.onPushSettings({ with_proxy: e.target.checked })}
                    className="accent-[#1f6feb] rounded"
                  />
                  <span>
                    <BidiText text={t("customProxy")} />
                  </span>
                </label>
              </Tip>

              <Tip title={t("tipWifiCheckTitle")} body={t("tipWifiCheckBody")}>
                <button
                  type="button"
                  disabled={p.busy.busy}
                  onClick={p.onWifiCheck}
                  className="flex items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--bg-btn)] px-2.5 py-1.5 text-[11px] font-semibold text-[var(--text-primary)] transition-all duration-150 active:scale-[0.97] hover:bg-[var(--bg-btn-hover)] disabled:opacity-40 disabled:cursor-not-allowed cursor-pointer"
                >
                  <Wifi className="h-3.5 w-3.5 text-[var(--text-orange)]" />
                  {t("wifiCheck")}
                </button>
              </Tip>

              <Tip title={t("tipAimModeTitle")} body={t("tipAimModeBody")} shortcut="Ctrl+M">
                <button
                  type="button"
                  disabled={p.busy.busy}
                  onClick={p.onToggleAim}
                  className={`flex items-center gap-1.5 rounded-lg border px-2.5 py-1.5 text-[11px] font-semibold transition-all duration-150 active:scale-[0.97] disabled:opacity-40 disabled:cursor-not-allowed cursor-pointer ${
                    p.aimActive
                      ? "border-[#388bfd] bg-[#1f6feb] text-white shadow-[0_0_12px_rgba(31,111,235,0.4)]"
                      : "border-[var(--border)] bg-[var(--bg-btn)] text-[var(--text-primary)] hover:bg-[var(--bg-btn-hover)]"
                  }`}
                >
                  <Crosshair className="h-3.5 w-3.5" />
                  {t("aimLabel")}: {p.aimActive ? t("on") : t("off")}
                </button>
              </Tip>

              <Tip title={t("tipBandSweepTitle")} body={t("tipBandSweepBody")}>
                <button
                  type="button"
                  disabled={p.busy.busy}
                  onClick={() => p.onSweep(t("confirmSweepTitle"), t("confirmSweepBody"), t("startSweep"))}
                  className="flex items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--bg-btn)] px-2.5 py-1.5 text-[11px] font-semibold text-[var(--text-primary)] transition-all duration-150 active:scale-[0.97] hover:bg-[var(--bg-btn-hover)] disabled:opacity-40 disabled:cursor-not-allowed cursor-pointer"
                >
                  <Radar className="h-3.5 w-3.5 text-[var(--text-purple)]" />
                  {t("bandSweep")}
                </button>
              </Tip>

              <Tip title={t("tipHistoryTitle")} body={t("tipHistoryBody")} shortcut="Ctrl+H">
                <button
                  type="button"
                  onClick={p.onOpenHistory}
                  className="flex items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--bg-btn)] px-2.5 py-1.5 text-[11px] font-semibold text-[var(--text-primary)] transition-all duration-150 active:scale-[0.97] hover:bg-[var(--bg-btn-hover)] cursor-pointer"
                >
                  <TableProperties className="h-3.5 w-3.5 text-[var(--text-success)]" />
                  {t("history")}
                </button>
              </Tip>
            </div>

            <div className="flex items-center gap-1.5">
              <Tip title={t("tipStopTitle")} body={t("tipStopBody")}>
                <button
                  type="button"
                  disabled={!p.busy.can_stop}
                  onClick={p.onStop}
                  className="flex items-center gap-1 rounded-lg border border-[#f85149]/40 bg-[#f85149]/15 px-2.5 py-1.5 text-[11px] font-semibold text-[var(--text-danger)] transition-all duration-150 active:scale-[0.97] hover:bg-[#f85149]/25 disabled:border-[var(--border-subtle)] disabled:bg-[var(--bg-chip)] disabled:text-[var(--text-faint)] disabled:cursor-not-allowed cursor-pointer"
                >
                  <Square className="h-3 w-3 fill-current" />
                  {t("stop")}
                </button>
              </Tip>
              <Tip title={t("tipWebUiTitle")} body={t("tipWebUiBody")} detail={webUiUrl}>
                <button
                  type="button"
                  onClick={p.onOpenWebUi}
                  className="flex items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--bg-chip)] px-2.5 py-1.5 text-[11px] font-medium text-[var(--text-secondary)] transition-all duration-150 active:scale-[0.97] hover:bg-[var(--bg-chip-hover)] cursor-pointer"
                >
                  <ExternalLink className="h-3.5 w-3.5" />
                  {t("webUi")}
                </button>
              </Tip>
              <Tip title={t("tipFolderTitle")} body={t("tipFolderBody")} detail={p.secretsInfo?.data_dir || undefined}>
                <button
                  type="button"
                  onClick={p.onOpenFolder}
                  className="flex items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--bg-chip)] px-2.5 py-1.5 text-[11px] font-medium text-[var(--text-secondary)] transition-all duration-150 active:scale-[0.97] hover:bg-[var(--bg-chip-hover)] cursor-pointer"
                >
                  <FolderOpen className="h-3.5 w-3.5" />
                  {t("folder")}
                </button>
              </Tip>
            </div>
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
      );
    }

    return (
      <div key={id} ref={registerItem(id)} data-section-id={id} className="flex min-h-[180px] flex-1 flex-col">
        <LogConsole
          lines={p.logs}
          onClear={p.onClearLogs}
          onDragStart={(e) => startDrag(id, e)}
          onHide={() => p.onHideSectionCard(id)}
          dragClassName={dragCls}
        />
      </div>
    );
  };

  return (
    <div className="flex h-full flex-col bg-[var(--bg-app)] text-[var(--text-primary)]">
      <HeaderBar
        busy={p.busy}
        telemetry={p.telemetry}
        startupEnabled={p.startupEnabled}
        livePing={p.settings.live_ping}
        autoRefresh={p.settings.auto_refresh}
        hiddenTelemetry={p.settings.hidden_telemetry}
        hiddenSections={p.settings.hidden_sections}
        hasCustomOrder={hasCustomOrder}
        onToggleStartup={p.onSetStartup}
        onToggleLivePing={(v) => p.onPushSettings({ live_ping: v })}
        onToggleAuto={(v) => p.onPushSettings({ auto_refresh: v })}
        onToggleTelemetryCard={p.onToggleTelemetryCard}
        onToggleSectionCard={p.onToggleSectionCard}
        onResetLayout={p.onResetLayout}
        onRefresh={p.onRefresh}
        onOpenSettings={p.onOpenSettings}
      />

      <main className="flex min-h-0 flex-1 flex-col gap-2 px-3 py-2.5 overflow-y-auto">
        {visibleSections.length === 0 ? (
          <div className="glass-card m-auto flex flex-col items-center gap-3 rounded-2xl px-8 py-7 text-center">
            <p className="text-[13px] font-medium text-[var(--text-secondary)]">{t("allCardsHidden")}</p>
            <button
              type="button"
              onClick={p.onResetLayout}
              className="inline-flex items-center gap-1.5 rounded-lg bg-[#1f6feb] px-3.5 py-1.5 text-[12px] font-semibold text-white hover:bg-[#388bfd] cursor-pointer"
            >
              <RotateCcw className="h-3.5 w-3.5" />
              {t("restoreLayout")}
            </button>
          </div>
        ) : (
          visibleSections.map(renderSection)
        )}
      </main>

      {p.showHistory && (
        <HistoryModal
          data={p.historyData}
          loading={p.historyLoading}
          secondaryLabel={p.settings.secondary_ping_label}
          onRefresh={p.onOpenHistory}
          onClose={p.onCloseHistory}
        />
      )}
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
          info={p.secretsInfo ?? FALLBACK_SECRETS_INFO}
          settings={p.settings}
          onSavingChange={p.onSavingSettingsChange}
          onSave={p.onSaveAllSettings}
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
