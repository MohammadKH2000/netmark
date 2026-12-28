import { RotateCcw } from "lucide-react";
import type { AimUpdateEvent } from "../types";
import { useI18n } from "../i18n";
import { BidiText } from "../utils/bidi";
import { Tip } from "./Tooltip";

interface Props {
  target: string;
  data: AimUpdateEvent | null;
  onChangeTarget: (t: string) => void;
  onResetPeak: () => void;
}

export function AimModeBar({ target, data, onChangeTarget, onResetPeak }: Props) {
  const { t, dir } = useI18n();
  const isCell = data?.kind === "cell" && data.cell_rf;
  const isErr = data?.kind === "error" || data?.kind === "disconnected";
  const color = data?.color || "#58a6ff";

  const targets = [
    { id: "Auto", label: t("aimAuto"), tipTitle: t("tipAimAutoTitle"), tipBody: t("tipAimAutoBody") },
    { id: "PC Wi-Fi", label: t("aimPcWifi"), tipTitle: t("tipAimPcWifiTitle"), tipBody: t("tipAimPcWifiBody") },
    { id: "USB Phone", label: t("aimUsbPhone"), tipTitle: t("tipAimUsbPhoneTitle"), tipBody: t("tipAimUsbPhoneBody") },
    { id: "Modem Cellular", label: t("aimCellular"), tipTitle: t("tipAimCellTitle"), tipBody: t("tipAimCellBody") },
  ];
  const localizedTarget = targets.find((x) => x.id === target)?.label ?? target;

  return (
    <div className="animate-slide-down mt-1 rounded-xl border border-[#388bfd]/30 bg-[var(--bg-aim-bar)] p-2.5 flex flex-wrap items-center gap-3">
      <div className="flex shrink-0 rounded-lg border border-[var(--border)] bg-[var(--bg-subtle)] p-0.5 text-[10px] font-semibold">
        {targets.map((item) => (
          <Tip key={item.id} title={item.tipTitle} body={item.tipBody}>
            <button
              type="button"
              onClick={() => onChangeTarget(item.id)}
              className={`rounded-md px-2 py-1 transition-colors cursor-pointer whitespace-nowrap ${
                target === item.id ? "bg-[#1f6feb] text-white" : "text-[var(--text-muted)] hover:text-[var(--text-primary)]"
              }`}
            >
              <BidiText text={item.label} />
            </button>
          </Tip>
        ))}
      </div>

      <div className="min-w-0 flex-1 text-[12px]">
        {!data ? (
          <div dir={dir} className="text-start text-[var(--text-accent-icon)]">
            <BidiText text={`${t("polling")} ${localizedTarget}...`} />
          </div>
        ) : isErr ? (
          <div dir="auto" className="font-mono-num text-start" style={{ color }}>
            {data.message}
          </div>
        ) : isCell && data.cell_rf ? (
          <div dir="ltr" className="flex flex-wrap items-center gap-x-3 gap-y-1 font-mono-num text-left">
            <span className="text-[var(--text-muted)]">
              [{data.cell_rf.combo_band || "?"} {data.cell_rf.dl_bw || ""} PCI {data.cell_rf.pci || "?"}]
            </span>
            <Tip title={t("tipRsrpTitle")} body={t("tipRsrpBody")} detail={t("tipRsrpDetail")}>
              <span style={{ color }} className="font-bold">
                RSRP {data.cell_rf.rsrp_dbm != null ? `${data.cell_rf.rsrp_dbm.toFixed(0)} dBm` : "—"}
                <span className="ml-1 text-[10px] font-normal text-[var(--text-muted)]">
                  ({t("peakShort")} {data.peak_rsrp != null ? data.peak_rsrp.toFixed(0) : "—"})
                </span>
              </span>
            </Tip>
            <Tip title={t("tipRsrqTitle")} body={t("tipRsrqBody")} detail={t("tipRsrqDetail")}>
              <span className="text-[var(--text-secondary)]">
                RSRQ {data.cell_rf.rsrq_db != null ? `${data.cell_rf.rsrq_db.toFixed(1)} dB` : "—"}
              </span>
            </Tip>
            <Tip title={t("tipSinrTitle")} body={t("tipSinrBody")} detail={t("tipSinrDetail")}>
              <span className="font-semibold text-[var(--text-primary)]">
                SINR{" "}
                {data.cell_rf.sinr_db != null
                  ? `${data.cell_rf.sinr_db >= 0 ? "+" : ""}${data.cell_rf.sinr_db.toFixed(1)} dB`
                  : "—"}
                <span className="ml-1 text-[10px] font-normal text-[var(--text-muted)]">
                  (Pk{" "}
                  {data.peak_sinr != null
                    ? `${data.peak_sinr >= 0 ? "+" : ""}${data.peak_sinr.toFixed(1)}`
                    : "—"}
                  )
                </span>
              </span>
            </Tip>
            {data.cell_rf.cqi != null && (
              <Tip title={t("tipCqiTitle")} body={t("tipCqiBody")} detail={t("tipCqiDetail")}>
                <span className="text-[var(--text-muted)]">CQI {data.cell_rf.cqi}</span>
              </Tip>
            )}
          </div>
        ) : (
          <div dir="ltr" className="flex flex-wrap items-center gap-x-3 gap-y-1 font-mono-num text-left">
            <Tip title={t("tipAimRtrTitle")} body={t("tipAimRtrBody")}>
              <span style={{ color }} className="font-bold">
                Rtr {data.router_rssi != null ? `${data.router_rssi.toFixed(1)} dBm` : "?"}
                <span className="ml-1 text-[10px] font-normal text-[var(--text-muted)]">
                  ({t("peakShort")} {data.peak_router != null ? data.peak_router.toFixed(1) : "?"}
                  {data.router_rssi != null && data.peak_router != null && data.router_rssi < data.peak_router
                    ? ` Δ${(data.router_rssi - data.peak_router).toFixed(1)}`
                    : ""}
                  )
                </span>
              </span>
            </Tip>
            <Tip title={t("tipAimClientTitle")} body={t("tipAimClientBody")}>
              <span className="text-[var(--text-secondary)]">
                {data.client_label}: {data.client_rssi != null ? `${data.client_rssi} dBm` : "?"}
                {data.client_speed ? ` (${data.client_speed})` : ""}
                <span className="ml-1 text-[10px] text-[var(--text-muted)]">
                  ({t("peakShort")} {data.peak_client != null ? data.peak_client : "?"})
                </span>
              </span>
            </Tip>
            {data.chains.length > 0 && (
              <Tip title={t("tipColPerChainTitle")} body={t("tipColPerChainBody")} detail={`[${data.chains_raw ?? ""}]`}>
                <span className="inline-flex items-center gap-0.5">
                  {data.chains.map((val, i) => {
                    const pct = Math.max(0, Math.min(100, ((val + 95) / 40) * 100));
                    const barH = Math.max(4, Math.round((pct / 100) * 16));
                    return (
                      <span
                        key={i}
                        className="flex h-4 w-1.5 items-end overflow-hidden rounded-[2px] bg-[var(--bg-bar-track)]"
                      >
                        <span
                          className="w-full rounded-t-[1px] transition-all duration-300"
                          style={{ height: `${barH}px`, backgroundColor: color }}
                        />
                      </span>
                    );
                  })}
                  <span className="ml-1 text-[10px] text-[var(--text-muted)]">[{data.chains_raw}]</span>
                </span>
              </Tip>
            )}
            <Tip title={t("tipAimAsymTitle")} body={t("tipAimAsymBody")}>
              <span
                className={`rounded px-1.5 py-0.5 text-[10px] font-semibold ${
                  data.asym_db != null && Math.abs(data.asym_db) > 10
                    ? "bg-[#d29922]/20 text-[var(--text-warn)]"
                    : "bg-[var(--bg-chip)] text-[var(--text-muted)]"
                }`}
              >
                {t("linkAsym")} {data.asym_db != null ? `${data.asym_db >= 0 ? "+" : ""}${data.asym_db.toFixed(1)}dB` : "—"}
              </span>
            </Tip>
            <Tip title={t("tipAimSpreadTitle")} body={t("tipAimSpreadBody")}>
              <span
                className={`rounded px-1.5 py-0.5 text-[10px] font-semibold ${
                  data.spread_db != null && data.spread_db > 10
                    ? "bg-[#d29922]/20 text-[var(--text-warn)]"
                    : "bg-[var(--bg-chip)] text-[var(--text-muted)]"
                }`}
              >
                {t("linkSpread")} {data.spread_db != null ? `${data.spread_db}dB` : "—"}
              </span>
            </Tip>
          </div>
        )}
      </div>

      <Tip title={t("tipAimResetTitle")} body={t("tipAimResetBody")}>
        <button
          type="button"
          onClick={onResetPeak}
          className="flex shrink-0 items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-chip)] px-2 py-1 text-[10px] font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-chip-hover)] cursor-pointer"
        >
          <RotateCcw className="h-3 w-3" />
          {t("resetPeak")}
        </button>
      </Tip>
    </div>
  );
}
