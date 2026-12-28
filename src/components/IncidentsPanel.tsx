import { Trash2, WifiOff, Zap, AlertTriangle } from "lucide-react";
import type { LagIncident } from "../types";
import { useI18n } from "../i18n";
import { BidiText } from "../utils/bidi";
import { Tip } from "./Tooltip";

interface Props {
  incidents: LagIncident[];
  onClear: () => void;
}

export function IncidentsPanel({ incidents, onClear }: Props) {
  const { t } = useI18n();

  const kindMeta = (kind: string) => {
    switch (kind) {
      case "drop":
        return {
          label: t("incDrop"),
          tip: t("tipIncKindDrop"),
          icon: <WifiOff className="h-3.5 w-3.5 text-[var(--text-danger)]" />,
          cls: "border-[#f85149]/35 bg-[#f85149]/10 text-[var(--text-danger)]",
        };
      case "wifi_disconnect":
        return {
          label: t("incDisconnect"),
          tip: t("tipIncKindDisconnect"),
          icon: <WifiOff className="h-3.5 w-3.5 text-[var(--text-danger)]" />,
          cls: "border-[#f85149]/35 bg-[#f85149]/10 text-[var(--text-danger)]",
        };
      default:
        return {
          label: t("incSpike"),
          tip: t("tipIncKindSpike"),
          icon: <Zap className="h-3.5 w-3.5 text-[var(--text-warn)]" />,
          cls: "border-[#d29922]/35 bg-[#d29922]/10 text-[var(--text-warn)]",
        };
    }
  };

  const causeMeta = (cause: string) => {
    switch (cause) {
      case "local_wifi":
        return {
          label: t("causeLocalWifi"),
          tip: t("tipIncCauseWifi"),
          cls: "bg-[#f0883e]/15 text-[var(--text-orange)] border-[#f0883e]/30",
        };
      case "local_lan":
        return {
          label: t("causeLocalLan"),
          tip: t("tipIncCauseWifi"),
          cls: "bg-[#f0883e]/15 text-[var(--text-orange)] border-[#f0883e]/30",
        };
      case "isp":
        return {
          label: t("causeIsp"),
          tip: t("tipIncCauseIsp"),
          cls: "bg-[#a371f7]/15 text-[var(--text-purple)] border-[#a371f7]/30",
        };
      default:
        return {
          label: t("causeUnknown"),
          tip: t("tipIncCauseUnknown"),
          cls: "bg-[var(--bg-chip)] text-[var(--text-muted)] border-[var(--border)]",
        };
    }
  };

  const sorted = [...incidents].reverse();

  return (
    <div className="flex flex-1 flex-col min-h-0 gap-2 p-3">
      <div className="flex flex-wrap items-center justify-between gap-2 shrink-0">
        <div className="flex items-center gap-2 text-[11px] text-[var(--text-muted)]">
          <AlertTriangle className="h-3.5 w-3.5 text-[var(--text-warn)]" />
          <BidiText text={t("monitorHint")} />
        </div>
        <Tip title={t("tipClearIncidentsTitle")} body={t("tipClearIncidentsBody")}>
          <button
            type="button"
            disabled={incidents.length === 0}
            onClick={onClear}
            className="flex items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--bg-chip)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-chip-hover)] disabled:opacity-40 cursor-pointer"
          >
            <Trash2 className="h-3 w-3" />
            {t("clearIncidents")}
          </button>
        </Tip>
      </div>

      {sorted.length === 0 ? (
        <div className="m-auto max-w-md text-center text-[12px] text-[var(--text-muted)] leading-relaxed">
          <BidiText text={t("incidentsEmpty")} />
        </div>
      ) : (
        <div className="flex-1 overflow-y-auto flex flex-col gap-1.5 pe-1">
          {sorted.map((inc) => {
            const km = kindMeta(inc.kind);
            const cm = causeMeta(inc.cause);
            return (
              <div
                key={inc.id}
                className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-section-box)] px-3 py-2 text-[11.5px]"
              >
                <div className="flex flex-wrap items-center gap-2 min-w-0">
                  {km.icon}
                  <Tip title={km.label} body={km.tip}>
                    <span className={`rounded-md border px-2 py-0.5 text-[10.5px] font-semibold cursor-help ${km.cls}`}>
                      {km.label}
                    </span>
                  </Tip>
                  <Tip title={cm.label} body={cm.tip}>
                    <span className={`rounded-md border px-2 py-0.5 text-[10px] font-semibold cursor-help ${cm.cls}`}>
                      {cm.label}
                    </span>
                  </Tip>
                  <span dir="ltr" className="font-mono-num text-[11px] text-[var(--text-muted)]">
                    {inc.timestamp.replace("T", " ").slice(0, 19)}
                  </span>
                </div>

                <div className="flex flex-wrap items-center gap-x-3 gap-y-0.5 text-[11px] text-[var(--text-secondary)]">
                  <Tip title={t("tipIncDurationTitle")} body={t("tipIncDurationBody")}>
                    <span className="cursor-help">
                      {t("incDuration")}:{" "}
                      <bdi dir="ltr" className="font-mono-num">
                        <strong>{inc.duration_s}s</strong>
                      </bdi>
                    </span>
                  </Tip>
                  {inc.peak_ms != null && (
                    <Tip title={t("tipIncPeakTitle")} body={t("tipIncPeakBody")}>
                      <span className="cursor-help">
                        {t("incPeak")}:{" "}
                        <bdi dir="ltr" className="font-mono-num">
                          <strong className="text-[var(--text-warn)]">{inc.peak_ms} ms</strong>
                        </bdi>
                      </span>
                    </Tip>
                  )}
                  {inc.baseline_ms != null && (
                    <Tip title={t("tipIncBaselineTitle")} body={t("tipIncBaselineBody")}>
                      <span className="text-[var(--text-dim)] cursor-help">
                        {t("incBaseline")}:{" "}
                        <bdi dir="ltr" className="font-mono-num">
                          {inc.baseline_ms.toFixed(0)} ms
                        </bdi>
                      </span>
                    </Tip>
                  )}
                  {inc.rssi_delta_db != null && (
                    <Tip title={t("tipIncRssiDeltaTitle")} body={t("tipIncRssiDeltaBody")}>
                      <span className="cursor-help">
                        {t("incRssiDelta")}:{" "}
                        <bdi dir="ltr" className="font-mono-num">
                          <strong className={inc.rssi_delta_db <= -8 ? "text-[var(--text-danger)]" : ""}>
                            {inc.rssi_delta_db >= 0 ? "+" : ""}
                            {inc.rssi_delta_db} dB
                          </strong>
                        </bdi>
                      </span>
                    </Tip>
                  )}
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
