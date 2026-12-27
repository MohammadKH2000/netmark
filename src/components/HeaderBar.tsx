import { useEffect, useRef, useState } from "react";
import { RefreshCw, Settings, Signal, Activity, Power, LayoutGrid, RotateCcw } from "lucide-react";
import type { BusyStateEvent, SectionCardId, TelemetryCardId, TelemetryPayload } from "../types";
import { useI18n } from "../i18n";
import { BidiText } from "../utils/bidi";
import { Tip } from "./Tooltip";

interface Props {
  busy: BusyStateEvent;
  telemetry: TelemetryPayload | null;
  startupEnabled: boolean;
  livePing: boolean;
  autoRefresh: boolean;
  hiddenTelemetry: TelemetryCardId[];
  hiddenSections: SectionCardId[];
  hasCustomOrder: boolean;
  onToggleStartup: (v: boolean) => void;
  onToggleLivePing: (v: boolean) => void;
  onToggleAuto: (v: boolean) => void;
  onToggleTelemetryCard: (id: TelemetryCardId) => void;
  onToggleSectionCard: (id: SectionCardId) => void;
  onResetLayout: () => void;
  onRefresh: () => void;
  onOpenSettings: () => void;
}

function ToggleChip({
  checked,
  label,
  tipTitle,
  tipBody,
  tipShortcut,
  onChange,
  icon,
}: {
  checked: boolean;
  label: string;
  tipTitle: string;
  tipBody: string;
  tipShortcut?: string;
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
            ? "border-[#388bfd]/50 bg-[#1f6feb]/15 text-[var(--text-accent)] shadow-[0_0_0_1px_rgba(56,139,253,0.15)_inset]"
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
  busy,
  telemetry,
  startupEnabled,
  livePing,
  autoRefresh,
  hiddenTelemetry,
  hiddenSections,
  hasCustomOrder,
  onToggleStartup,
  onToggleLivePing,
  onToggleAuto,
  onToggleTelemetryCard,
  onToggleSectionCard,
  onResetLayout,
  onRefresh,
  onOpenSettings,
}: Props) {
  const { t } = useI18n();
  const [layoutOpen, setLayoutOpen] = useState(false);
  const layoutRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!layoutOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      if (layoutRef.current && !layoutRef.current.contains(e.target as Node)) {
        setLayoutOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        e.preventDefault();
        setLayoutOpen(false);
      }
    };
    window.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [layoutOpen]);

  const isSpinning = busy.busy || busy.label.includes("Refreshing");
  const isAuth = telemetry?.status === "auth_required" || busy.label === "Auth Required";
  const hiddenCount =
    hiddenTelemetry.length + hiddenSections.filter((s) => s !== "telemetry" && s !== "live_ping").length;

  const localizedStatus = (() => {
    switch (busy.label) {
      case "Connected":
        return t("connected");
      case "Connecting...":
        return t("connecting");
      case "Refreshing...":
        return t("refreshing");
      case "No Cellular WAN":
        return t("noWan");
      case "Auth Required":
        return t("authRequired");
      case "Modem Offline":
        return t("modemOffline");
      case "Error":
        return t("error");
      case "Running Quick Test...":
        return t("statusQuickTest");
      case "Running Wi-Fi Check...":
        return t("statusWifiCheck");
      case "Running Band Sweep...":
        return t("statusBandSweep");
      case "Enabling USB Tether...":
        return t("statusTether");
      case "Rolling back...":
        return t("statusRollback");
      default:
        return busy.label;
    }
  })();

  const pillDetail = [
    telemetry?.modem_ip ? telemetry.modem_ip : "",
    telemetry?.updated_at ? telemetry.updated_at.slice(0, 8) : "",
  ]
    .filter(Boolean)
    .join(" · ");

  const pillContent = (
    <>
      <span
        className={`h-1.5 w-1.5 shrink-0 rounded-full ${isSpinning ? "animate-pulse" : ""}`}
        style={{ backgroundColor: busy.color, boxShadow: `0 0 8px ${busy.color}` }}
      />
      <span className="truncate">{localizedStatus}</span>
    </>
  );

  const telemetryItems: { id: TelemetryCardId; label: string }[] = [
    { id: "cellular", label: t("cardCellular") },
    { id: "mode_lock", label: t("cardModeLock") },
    { id: "pc_link", label: t("cardPcLink") },
    { id: "modem_wifi", label: t("cardModemWifi") },
  ];

  const sectionItems: { id: SectionCardId; label: string }[] = [
    { id: "bands", label: t("cellularBands") },
    { id: "controls", label: t("cardTools") },
    { id: "live_ping", label: t("livePing") },
    { id: "log", label: t("liveLog") },
  ];

  return (
    <header className="relative z-30 flex shrink-0 flex-wrap items-center justify-between gap-2 px-3.5 py-2 border-b border-[var(--border-subtle)] bg-[var(--bg-header)] backdrop-blur-md">
      <div className="flex items-center gap-2.5 min-w-0">
        <div className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-gradient-to-br from-[#2f81f7] to-[#1158c7] shadow-[0_2px_12px_rgba(31,111,235,0.4)]">
          <Signal className="h-4 w-4 text-white" strokeWidth={2.4} />
        </div>
        <div className="flex items-center gap-2.5 min-w-0">
          <h1 className="text-[15px] font-semibold tracking-tight text-[var(--text-strong)] whitespace-nowrap">
            <BidiText text={t("headerTitle")} />
          </h1>
          <Tip title={t("tipStatusPillTitle")} body={t("tipStatusPillBody")} detail={pillDetail || undefined}>
            {isAuth ? (
              <button
                type="button"
                onClick={onOpenSettings}
                className="inline-flex max-w-[200px] items-center gap-1.5 rounded-full border border-[#d29922]/40 bg-[#d29922]/10 px-2.5 py-0.5 text-[11px] font-medium whitespace-nowrap transition-colors hover:bg-[#d29922]/20 cursor-pointer"
                style={{ color: busy.color }}
              >
                {pillContent}
              </button>
            ) : (
              <span
                className="inline-flex max-w-[200px] items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--bg-pill)] px-2.5 py-0.5 text-[11px] font-medium whitespace-nowrap transition-colors"
                style={{ color: busy.color }}
              >
                {pillContent}
              </span>
            )}
          </Tip>
        </div>
      </div>

      <div className="flex items-center gap-1.5 shrink-0">
        <ToggleChip
          checked={startupEnabled}
          label={t("startup")}
          tipTitle={t("tipStartupTitle")}
          tipBody={t("tipStartupBody")}
          onChange={onToggleStartup}
          icon={<Power className="h-3 w-3" />}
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
        <ToggleChip
          checked={autoRefresh}
          label={t("auto5s")}
          tipTitle={t("tipAuto5sTitle")}
          tipBody={t("tipAuto5sBody")}
          onChange={onToggleAuto}
        />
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

        {/* Dashboard Layout Customizer Popover */}
        <div ref={layoutRef} className="relative">
          <Tip title={t("tipLayoutTitle")} body={t("tipLayoutBody")}>
            <button
              type="button"
              aria-expanded={layoutOpen}
              aria-label={t("layoutBtn")}
              onClick={() => setLayoutOpen((v) => !v)}
              className={`relative flex items-center gap-1 rounded-lg border px-2 py-1.5 text-[11px] font-medium transition-all cursor-pointer ${
                layoutOpen || hiddenCount > 0
                  ? "border-[#388bfd]/50 bg-[#1f6feb]/15 text-[var(--text-accent)]"
                  : "border-[var(--border)] bg-[var(--bg-chip)] text-[var(--text-muted)] hover:border-[var(--border-strong)] hover:bg-[var(--bg-chip-hover)] hover:text-[var(--text-strong)]"
              }`}
            >
              <LayoutGrid className="h-3.5 w-3.5" />
              {hiddenCount > 0 && (
                <span dir="ltr" className="font-mono-num text-[9.5px] font-bold">
                  -{hiddenCount}
                </span>
              )}
            </button>
          </Tip>

          {layoutOpen && (
            <div
              style={{ boxShadow: "var(--popover-shadow)" }}
              className="animate-popover-in absolute end-0 top-full z-50 mt-1.5 w-[240px] rounded-xl border border-[var(--border)] bg-[var(--bg-popover)] p-2.5 backdrop-blur-md flex flex-col gap-2.5"
            >
              <div className="flex items-center justify-between gap-2">
                <span className="text-[11px] font-semibold text-[var(--text-strong)]">{t("layoutTitle")}</span>
                {(hiddenCount > 0 || hasCustomOrder) && (
                  <button
                    type="button"
                    onClick={() => {
                      onResetLayout();
                      setLayoutOpen(false);
                    }}
                    className="inline-flex items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-chip)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--text-accent)] hover:bg-[var(--bg-chip-hover)] cursor-pointer"
                  >
                    <RotateCcw className="h-2.5 w-2.5" />
                    {t("resetLayout")}
                  </button>
                )}
              </div>

              <div className="flex flex-col gap-1">
                <span className="text-[9.5px] font-bold tracking-wider uppercase text-[var(--text-dim)]">
                  {t("layoutTelemetryGroup")}
                </span>
                {telemetryItems.map((it) => {
                  const visible = !hiddenTelemetry.includes(it.id);
                  return (
                    <label
                      key={it.id}
                      className="flex items-center justify-between gap-2 rounded-lg px-2 py-1 text-[11.5px] text-[var(--text-primary)] hover:bg-[var(--bg-chip-hover)] cursor-pointer select-none"
                    >
                      <span>
                        <BidiText text={it.label} />
                      </span>
                      <input
                        type="checkbox"
                        checked={visible}
                        onChange={() => onToggleTelemetryCard(it.id)}
                        className="accent-[#1f6feb] rounded"
                      />
                    </label>
                  );
                })}
              </div>

              <div className="h-px bg-[var(--divider)]" />

              <div className="flex flex-col gap-1">
                <span className="text-[9.5px] font-bold tracking-wider uppercase text-[var(--text-dim)]">
                  {t("layoutSectionsGroup")}
                </span>
                {sectionItems.map((it) => {
                  const visible =
                    it.id === "live_ping" ? livePing : !hiddenSections.includes(it.id);
                  return (
                    <label
                      key={it.id}
                      className="flex items-center justify-between gap-2 rounded-lg px-2 py-1 text-[11.5px] text-[var(--text-primary)] hover:bg-[var(--bg-chip-hover)] cursor-pointer select-none"
                    >
                      <span>
                        <BidiText text={it.label} />
                      </span>
                      <input
                        type="checkbox"
                        checked={visible}
                        onChange={() =>
                          it.id === "live_ping"
                            ? onToggleLivePing(!livePing)
                            : onToggleSectionCard(it.id)
                        }
                        className="accent-[#1f6feb] rounded"
                      />
                    </label>
                  );
                })}
              </div>
            </div>
          )}
        </div>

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
    </header>
  );
}
