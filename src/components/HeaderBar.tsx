import {
  RefreshCw,
  Settings,
  Activity,
  Power,
  Radar,
  LayoutDashboard,
  Wifi,
  Clock,
  Router,
} from "lucide-react";
import type { AppTab, BusyStateEvent, PcLinkInfo, TelemetryPayload } from "../types";
import { useI18n } from "../i18n";
import { BidiText } from "../utils/bidi";
import { NetMarkLogo } from "./NetMarkLogo";
import { Tip } from "./Tooltip";

interface Props {
  activeTab: AppTab;
  busy: BusyStateEvent;
  pcLink: PcLinkInfo | null;
  telemetry: TelemetryPayload | null;
  startupEnabled: boolean;
  lagMonitorEnabled: boolean;
  livePing: boolean;
  autoRefresh: boolean;
  incidentsCount: number;
  onChangeTab: (tab: AppTab) => void;
  onToggleStartup: (v: boolean) => void;
  onToggleLagMonitor: (v: boolean) => void;
  onToggleLivePing: (v: boolean) => void;
  onToggleAuto: (v: boolean) => void;
  onRefresh: () => void;
  onOpenSettings: () => void;
}

function ToggleChip({
  checked,
  label,
  tipTitle,
  tipBody,
  tipShortcut,
  accentClass,
  onChange,
  icon,
}: {
  checked: boolean;
  label: string;
  tipTitle: string;
  tipBody: string;
  tipShortcut?: string;
  accentClass?: string;
  onChange: (v: boolean) => void;
  icon?: React.ReactNode;
}) {
  return (
    <Tip title={tipTitle} body={tipBody} shortcut={tipShortcut}>
      <button
        type="button"
        aria-pressed={checked}
        onClick={() => onChange(!checked)}
        className={`flex items-center gap-1.5 rounded-lg border px-2.5 py-1.5 text-[11px] font-medium transition-all cursor-pointer whitespace-nowrap ${
          checked
            ? accentClass ??
              "border-[#388bfd]/50 bg-[#1f6feb]/15 text-[var(--text-accent)] shadow-[0_0_0_1px_rgba(56,139,253,0.15)_inset]"
            : "border-[var(--border)] bg-[var(--bg-chip)] text-[var(--text-muted)] hover:border-[var(--border-strong)] hover:text-[var(--text-secondary)]"
        }`}
      >
        {icon}
        <span>
          <BidiText text={label} />
        </span>
      </button>
    </Tip>
  );
}

export function HeaderBar({
  activeTab,
  busy,
  pcLink,
  telemetry,
  startupEnabled,
  lagMonitorEnabled,
  livePing,
  autoRefresh,
  incidentsCount,
  onChangeTab,
  onToggleStartup,
  onToggleLagMonitor,
  onToggleLivePing,
  onToggleAuto,
  onRefresh,
  onOpenSettings,
}: Props) {
  const { t } = useI18n();

  const isSpinning = busy.busy || busy.label.includes("Refreshing");
  const effectiveLink = pcLink ?? telemetry?.pc_link ?? null;

  // Calm universal header status: never scare users with Auth Required / Modem Offline errors.
  const { statusText, statusColor } = (() => {
    if (busy.busy || busy.label === "Refreshing...") {
      switch (busy.label) {
        case "Refreshing...":
          return { statusText: t("refreshing"), statusColor: "#d29922" };
        case "Running Quick Test...":
          return { statusText: t("statusQuickTest"), statusColor: "#d29922" };
        case "Running Wi-Fi Check...":
          return { statusText: t("statusWifiCheck"), statusColor: "#d29922" };
        case "Running Band Sweep...":
          return { statusText: t("statusBandSweep"), statusColor: "#d29922" };
        case "Enabling USB Tether...":
          return { statusText: t("statusTether"), statusColor: "#d29922" };
        case "Rolling back...":
          return { statusText: t("statusRollback"), statusColor: "#d29922" };
        default:
          return { statusText: busy.label, statusColor: busy.color };
      }
    }
    if (busy.label === "Error" && !busy.busy) {
      return { statusText: t("error"), statusColor: "#f85149" };
    }
    if (telemetry?.status === "no_wan") {
      return { statusText: t("noWan"), statusColor: "#d29922" };
    }
    if (telemetry?.status === "connected") {
      return { statusText: t("connected"), statusColor: "#3fb950" };
    }
    if (effectiveLink && effectiveLink.link_type !== "unknown") {
      const linkName = effectiveLink.is_usb_tether
        ? "USB"
        : effectiveLink.link_type === "wifi"
          ? "Wi-Fi"
          : "Ethernet";
      const spd = effectiveLink.speed ? ` · ${effectiveLink.speed}` : "";
      return {
        statusText: `${linkName}${spd}`,
        statusColor: lagMonitorEnabled ? "#2ea043" : "#3fb950",
      };
    }
    return {
      statusText: lagMonitorEnabled ? t("monitoring") : t("ready"),
      statusColor: "#3fb950",
    };
  })();

  const pillDetail = [
    telemetry?.status === "no_wan"
      ? t("noWan")
      : telemetry?.status === "connected" && statusText !== t("connected")
        ? t("connected")
        : "",
    lagMonitorEnabled ? t("monitoring") : "",
    telemetry?.updated_at ? telemetry.updated_at.slice(0, 8) : "",
  ]
    .filter(Boolean)
    .join(" · ");

  const tabs: {
    id: AppTab;
    label: string;
    icon: React.ReactNode;
    badge?: number;
    tipTitle: string;
    tipBody: string;
    tipDetail?: string;
  }[] = [
    {
      id: "overview",
      label: t("tabOverview"),
      icon: <LayoutDashboard className="h-3.5 w-3.5" />,
      tipTitle: t("tipTabOverviewTitle"),
      tipBody: t("tipTabOverviewBody"),
    },
    {
      id: "wifi",
      label: t("tabWifi"),
      icon: <Wifi className="h-3.5 w-3.5" />,
      tipTitle: t("tipTabWifiTitle"),
      tipBody: t("tipTabWifiBody"),
    },
    {
      id: "history",
      label: t("tabHistory"),
      icon: <Clock className="h-3.5 w-3.5" />,
      badge: incidentsCount > 0 ? incidentsCount : undefined,
      tipTitle: t("tipTabHistoryTitle"),
      tipBody: t("tipTabHistoryBody"),
      tipDetail:
        incidentsCount > 0
          ? t("tipTabHistoryIncidents").replace("{count}", String(incidentsCount))
          : undefined,
    },
    {
      id: "modem",
      label: t("tabModem"),
      icon: <Router className="h-3.5 w-3.5" />,
      tipTitle: t("tipTabModemTitle"),
      tipBody: t("tipTabModemBody"),
    },
  ];

  return (
    <header className="relative z-30 flex shrink-0 flex-col border-b border-[var(--border-subtle)] bg-[var(--bg-header)] backdrop-blur-md">
      <div className="flex flex-wrap items-center justify-between gap-2 px-3.5 py-2">
        <div className="flex items-center gap-2.5 min-w-0">
          <NetMarkLogo className="h-7 w-7 shrink-0 drop-shadow-[0_2px_10px_rgba(31,111,235,0.42)]" />
          <div className="flex items-center gap-2.5 min-w-0">
            <h1 className="text-[15px] font-semibold tracking-tight text-[var(--text-strong)] whitespace-nowrap">
              <BidiText text={t("headerTitle")} />
            </h1>
            <Tip title={t("tipStatusPillTitle")} body={t("tipStatusPillBody")} detail={pillDetail || undefined}>
              <span
                className="inline-flex max-w-[220px] items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--bg-pill)] px-2.5 py-0.5 text-[11px] font-medium whitespace-nowrap"
                style={{ color: statusColor }}
              >
                <span
                  className={`h-1.5 w-1.5 shrink-0 rounded-full ${isSpinning || lagMonitorEnabled ? "animate-pulse" : ""}`}
                  style={{ backgroundColor: statusColor, boxShadow: `0 0 8px ${statusColor}` }}
                />
                <span className="truncate">
                  <BidiText text={statusText} />
                </span>
              </span>
            </Tip>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-1.5 shrink-0">
          <ToggleChip
            checked={startupEnabled}
            label={t("startup")}
            tipTitle={t("tipStartupTitle")}
            tipBody={t("tipStartupBody")}
            onChange={onToggleStartup}
            icon={<Power className="h-3 w-3" />}
          />
          <ToggleChip
            checked={lagMonitorEnabled}
            label={t("monitor")}
            tipTitle={t("tipMonitorTitle")}
            tipBody={t("tipMonitorBody")}
            accentClass="border-[#3fb950]/50 bg-[#2ea043]/15 text-[var(--text-success)] shadow-[0_0_0_1px_rgba(63,185,80,0.18)_inset]"
            onChange={onToggleLagMonitor}
            icon={<Radar className="h-3 w-3" />}
          />
          <ToggleChip
            checked={livePing}
            label={t("livePing")}
            tipTitle={t("tipLivePingTitle")}
            tipBody={t("tipLivePingBody")}
            tipShortcut="Ctrl+P"
            onChange={onToggleLivePing}
            icon={<Activity className="h-3 w-3" />}
          />
          {activeTab === "modem" && (
            <ToggleChip
              checked={autoRefresh}
              label={t("auto5s")}
              tipTitle={t("tipAuto5sTitle")}
              tipBody={t("tipAuto5sBody")}
              onChange={onToggleAuto}
            />
          )}
          <Tip title={t("tipRefreshTitle")} body={t("tipRefreshBody")} shortcut="F5 / Ctrl+R">
            <button
              type="button"
              onClick={onRefresh}
              disabled={busy.busy}
              className="flex items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--bg-btn)] px-2.5 py-1.5 text-[11px] font-semibold text-[var(--text-primary)] transition-all hover:border-[var(--border-strong)] hover:bg-[var(--bg-btn-hover)] disabled:opacity-40 disabled:cursor-not-allowed cursor-pointer"
            >
              <RefreshCw className={`h-3.5 w-3.5 ${isSpinning ? "animate-spin" : ""}`} />
              <span>{t("refresh")}</span>
            </button>
          </Tip>
          <Tip title={t("tipSettingsTitle")} body={t("tipSettingsBody")}>
            <button
              type="button"
              onClick={onOpenSettings}
              aria-label={t("settings")}
              className="flex h-7 w-7 items-center justify-center rounded-lg border border-[var(--border)] bg-[var(--bg-chip)] text-[var(--text-muted)] transition-all hover:border-[var(--border-strong)] hover:bg-[var(--bg-chip-hover)] hover:text-[var(--text-strong)] cursor-pointer"
            >
              <Settings className="h-3.5 w-3.5" />
            </button>
          </Tip>
        </div>
      </div>

      {/* Full-width horizontal main navigation tabs separating sections cleanly */}
      <nav
        aria-label="Main navigation"
        className="grid grid-cols-4 border-t border-[var(--border-subtle)] bg-[var(--bg-header)]"
      >
        {tabs.map((tab, idx) => {
          const active = activeTab === tab.id;
          return (
            <Tip
              key={tab.id}
              as="div"
              className="flex min-w-0"
              title={tab.tipTitle}
              body={tab.tipBody}
              detail={tab.tipDetail}
            >
              <button
                type="button"
                aria-current={active ? "page" : undefined}
                onClick={() => onChangeTab(tab.id)}
                className={`relative flex w-full items-center justify-center gap-2 px-3 py-2 text-[12px] font-semibold transition-colors cursor-pointer whitespace-nowrap ${
                  idx > 0 ? "border-s border-[var(--border-subtle)]" : ""
                } ${
                  active
                    ? "bg-[#1f6feb]/10 text-[var(--text-strong)]"
                    : "text-[var(--text-muted)] hover:bg-[var(--bg-chip-hover)] hover:text-[var(--text-primary)]"
                }`}
              >
                <span className={active ? "text-[var(--text-accent)]" : ""}>{tab.icon}</span>
                <span>
                  <BidiText text={tab.label} />
                </span>
                {tab.badge != null && (
                  <span
                    dir="ltr"
                    className={`rounded-full px-1.5 py-0 font-mono-num text-[9.5px] font-bold ${
                      active
                        ? "bg-[#d29922]/25 text-[var(--text-warn)]"
                        : "bg-[#d29922]/20 text-[var(--text-warn)]"
                    }`}
                  >
                    {tab.badge}
                  </span>
                )}
                <span
                  aria-hidden="true"
                  className={`absolute inset-x-0 bottom-0 h-[2.5px] transition-opacity ${
                    active ? "bg-[#388bfd] opacity-100" : "opacity-0"
                  }`}
                />
              </button>
            </Tip>
          );
        })}
      </nav>
    </header>
  );
}
