import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { X, RefreshCw, Copy, Search, ArrowUp, ArrowDown, ArrowUpDown, Eraser, Share2, Check } from "lucide-react";
import type { HistoryPayload, LagIncident } from "../types";
import { useI18n } from "../i18n";
import { BidiText } from "../utils/bidi";
import { Tip, getUiZoom } from "./Tooltip";
import { IncidentsPanel } from "./IncidentsPanel";

interface Props {
  data: HistoryPayload | null;
  incidents?: LagIncident[];
  loading?: boolean;
  secondaryLabel: string;
  inline?: boolean;
  onRefresh: () => void;
  onClearIncidents?: () => void;
  onShareReport?: () => void;
  shareCopied?: boolean;
  onClose?: () => void;
}

type Rec = Record<string, unknown>;
type SortDir = "asc" | "desc";

const GRADE_RANK: Record<string, number> = {
  "A+": 6,
  A: 5,
  B: 4,
  C: 3,
  D: 2,
  F: 1,
};

function asNum(v: unknown): number | null {
  if (typeof v === "number" && Number.isFinite(v)) return v;
  if (typeof v === "string" && v.trim() !== "") {
    const m = v.match(/-?\d+(?:\.\d+)?/);
    if (m) return Number(m[0]);
  }
  return null;
}

function fmt(v: unknown, suffix = "", prec?: number, signed = false): string {
  if (v == null || typeof v === "boolean") return "—";
  const n = typeof v === "number" ? v : null;
  if (n != null && prec != null) {
    return `${signed && n >= 0 ? "+" : ""}${n.toFixed(prec)}${suffix}`;
  }
  return `${String(v)}${suffix}`;
}

function computeBloat(loaded: unknown, idle: unknown): number | null {
  const l = asNum(loaded);
  const i = asNum(idle);
  if (l == null || i == null) return null;
  return Math.max(0, Math.round((l - i) * 10) / 10);
}

function gradeOf(dl: number | null, ul: number | null): string {
  const vals = [dl, ul].filter((x): x is number => x != null);
  if (vals.length === 0) return "—";
  const w = Math.max(...vals);
  if (w <= 15) return "A+";
  if (w <= 35) return "A";
  if (w <= 75) return "B";
  if (w <= 150) return "C";
  if (w <= 300) return "D";
  return "F";
}

function gradeStr(r: Rec): string {
  if (r.label === "wifi_check") return "—";
  const raw = String(r.bloat_grade ?? "").trim();
  if (raw && raw !== "—") return raw;
  const dlb = asNum(r.dl_bloat_ms) ?? computeBloat(r.dl_loaded_avg_ms, r.cf_idle_avg_ms);
  const ulb = asNum(r.ul_bloat_ms) ?? computeBloat(r.ul_loaded_avg_ms, r.cf_idle_avg_ms);
  return gradeOf(dlb, ulb);
}

function gradeColor(g: string): string {
  if (g === "A+" || g === "A") return "bg-[#3fb950]/15 text-[var(--text-success)] border-[#3fb950]/30";
  if (g === "B" || g === "C") return "bg-[#d29922]/15 text-[var(--text-warn)] border-[#d29922]/30";
  if (g === "D" || g === "F") return "bg-[#f85149]/15 text-[var(--text-danger)] border-[#f85149]/30";
  return "bg-[var(--bg-chip)] text-[var(--text-muted)] border-[var(--border)]";
}

/** Backward-compatible secondary ping value reader (supports new secondary_avg_ms & legacy dota_eu_avg_ms). */
function getSecondaryAvg(r: Rec): number | null {
  return asNum(r.secondary_avg_ms) ?? asNum(r.dota_eu_avg_ms);
}

interface ColDef {
  key: string;
  label: string;
  tipTitle?: string;
  tipBody?: string;
  tipDetail?: string;
  getSortVal: (r: Rec) => number | string | null;
  getText: (r: Rec) => string;
  render: (r: Rec) => React.ReactNode;
  className?: string;
  ltr?: boolean;
}

export function HistoryModal({
  data,
  incidents = [],
  loading,
  secondaryLabel,
  inline = false,
  onRefresh,
  onClearIncidents,
  onShareReport,
  shareCopied = false,
  onClose,
}: Props) {
  const { t } = useI18n();
  const [view, setView] = useState<0 | 1 | 2 | 3>(0);
  const [search, setSearch] = useState("");
  const [sortKey, setSortKey] = useState<string>("timestamp");
  const [sortDir, setSortDir] = useState<SortDir>("desc");
  const [selected, setSelected] = useState<string[]>([]);
  const [copied, setCopied] = useState(false);
  const copyTimerRef = useRef<number | null>(null);
  const [rowTip, setRowTip] = useState<{ title: string; detail: string; cursorX: number; cursorY: number } | null>(null);
  const [rowTipPos, setRowTipPos] = useState<{ left: number; top: number; ready: boolean }>({
    left: 0,
    top: 0,
    ready: false,
  });
  const rowTipRef = useRef<HTMLDivElement | null>(null);
  const rowTipTimerRef = useRef<number | null>(null);
  const rowCursorRef = useRef<{ x: number; y: number }>({ x: 0, y: 0 });

  const clearRowTip = useCallback(() => {
    if (rowTipTimerRef.current != null) {
      window.clearTimeout(rowTipTimerRef.current);
      rowTipTimerRef.current = null;
    }
    setRowTip(null);
    setRowTipPos((p) => (p.ready || p.left !== 0 || p.top !== 0 ? { left: 0, top: 0, ready: false } : p));
  }, []);

  useEffect(() => {
    return () => {
      if (copyTimerRef.current != null) window.clearTimeout(copyTimerRef.current);
      if (rowTipTimerRef.current != null) window.clearTimeout(rowTipTimerRef.current);
    };
  }, []);

  useEffect(() => {
    clearRowTip();
  }, [view, search, sortKey, sortDir, data, clearRowTip]);

  useEffect(() => {
    if (!rowTip) return;
    const onResize = () => clearRowTip();
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, [rowTip, clearRowTip]);

  useLayoutEffect(() => {
    if (!rowTip || !rowTipRef.current) return;
    const z = getUiZoom();
    // Use offsetWidth/offsetHeight so CSS scale() in animate-tip-in never skews clamping.
    const tipW = rowTipRef.current.offsetWidth;
    const tipH = rowTipRef.current.offsetHeight;
    const margin = 10;
    const gap = 14;
    const vw = window.innerWidth / z;
    const vh = window.innerHeight / z;
    const cx = rowTip.cursorX / z;
    const cy = rowTip.cursorY / z;

    let left = cx + gap;
    if (left + tipW > vw - margin) {
      left = cx - tipW - gap;
    }
    left = Math.max(margin, Math.min(left, vw - tipW - margin));

    let top = cy + gap;
    if (top + tipH > vh - margin) {
      const above = cy - tipH - gap;
      if (above >= margin) {
        top = above;
      } else {
        top = Math.max(margin, vh - tipH - margin);
      }
    }
    top = Math.max(margin, top);
    setRowTipPos({ left: Math.round(left), top: Math.round(top), ready: true });
  }, [rowTip]);

  const rawRows = useMemo<(Rec & { __id: string })[]>(() => {
    const bench = data?.benchmarks ?? [];
    const wifi = data?.wifi_checks ?? [];
    const list = view === 1 ? wifi : view === 0 ? bench : view === 3 ? [] : [...bench, ...wifi];
    return list.map((r, i) => ({
      ...r,
      __id: `${String(r.timestamp ?? "")}|${String(r.label ?? "")}|${i}`,
    }));
  }, [data, view]);

  const secShort = useMemo(() => {
    const clean = secondaryLabel.trim();
    if (!clean) return "2nd Ping";
    return clean.length > 10 ? clean.slice(0, 10) : clean;
  }, [secondaryLabel]);

  const cols: ColDef[] = useMemo(() => {
    if (view === 1) {
      return [
        {
          key: "timestamp",
          label: t("colTime"),
          tipTitle: t("tipColTimeTitle"),
          tipBody: t("tipColTimeBody"),
          getSortVal: (r) => (r.timestamp ? String(r.timestamp) : null),
          getText: (r) => String(r.timestamp ?? "").slice(0, 19).replace("T", " "),
          render: (r) => String(r.timestamp ?? "").slice(0, 19).replace("T", " "),
          className: "font-mono-num",
          ltr: true,
        },
        {
          key: "wifi_channel",
          label: t("colCh"),
          tipTitle: t("tipColChTitle"),
          tipBody: t("tipColChBody"),
          getSortVal: (r) => asNum(r.wifi_channel),
          getText: (r) => fmt(r.wifi_channel),
          render: (r) => fmt(r.wifi_channel),
          className: "font-mono-num",
          ltr: true,
        },
        {
          key: "wifi_rx_mbps",
          label: t("colRxTx"),
          tipTitle: t("tipColRxTxTitle"),
          tipBody: t("tipColRxTxBody"),
          getSortVal: (r) => asNum(r.wifi_rx_mbps),
          getText: (r) => `${fmt(r.wifi_rx_mbps)}/${fmt(r.wifi_tx_mbps)}`,
          render: (r) => `${fmt(r.wifi_rx_mbps)}/${fmt(r.wifi_tx_mbps)}`,
          className: "font-mono-num",
          ltr: true,
        },
        {
          key: "wifi_pc_rssi_dbm",
          label: t("colPcRssi"),
          tipTitle: t("tipColPcRssiTitle"),
          tipBody: t("tipColPcRssiBody"),
          getSortVal: (r) => asNum(r.wifi_pc_rssi_dbm),
          getText: (r) => fmt(r.wifi_pc_rssi_dbm, " dBm"),
          render: (r) => fmt(r.wifi_pc_rssi_dbm, " dBm"),
          className: "font-mono-num",
          ltr: true,
        },
        {
          key: "router_rssi_avg_dbm",
          label: t("colRtrRssi"),
          tipTitle: t("tipRouterRssiTitle"),
          tipBody: t("tipRouterRssiBody"),
          getSortVal: (r) => asNum(r.router_rssi_avg_dbm),
          getText: (r) => fmt(r.router_rssi_avg_dbm, " dBm"),
          render: (r) => {
            const v = asNum(r.router_rssi_avg_dbm);
            const cls = v == null ? "" : v >= -70 ? "text-[var(--text-success)]" : v >= -80 ? "text-[var(--text-warn)]" : "text-[var(--text-danger)]";
            return <span className={cls}>{fmt(r.router_rssi_avg_dbm, " dBm")}</span>;
          },
          className: "font-mono-num",
          ltr: true,
        },
        {
          key: "wifi_asymmetry_db",
          label: t("colAsym"),
          tipTitle: t("tipAimAsymTitle"),
          tipBody: t("tipAimAsymBody"),
          getSortVal: (r) => asNum(r.wifi_asymmetry_db),
          getText: (r) => fmt(asNum(r.wifi_asymmetry_db), " dB", 1, true),
          render: (r) => {
            const v = asNum(r.wifi_asymmetry_db);
            return <span className={v != null && Math.abs(v) > 10 ? "text-[var(--text-warn)]" : ""}>{fmt(v, " dB", 1, true)}</span>;
          },
          className: "font-mono-num",
          ltr: true,
        },
        {
          key: "router_chain_spread_db",
          label: t("colSpread"),
          tipTitle: t("tipAimSpreadTitle"),
          tipBody: t("tipAimSpreadBody"),
          getSortVal: (r) => asNum(r.router_chain_spread_db),
          getText: (r) => fmt(r.router_chain_spread_db, " dB"),
          render: (r) => fmt(r.router_chain_spread_db, " dB"),
          className: "font-mono-num",
          ltr: true,
        },
        {
          key: "wifi_util_pct",
          label: t("colUtil"),
          tipTitle: t("tipColUtilTitle"),
          tipBody: t("tipColUtilBody"),
          getSortVal: (r) => asNum(r.wifi_util_pct),
          getText: (r) => fmt(r.wifi_util_pct, "%"),
          render: (r) => fmt(r.wifi_util_pct, "%"),
          className: "font-mono-num",
          ltr: true,
        },
        {
          key: "gw_avg_ms",
          label: t("colGwAvg"),
          tipTitle: t("tipPingGwTitle"),
          tipBody: t("tipPingGwBody"),
          getSortVal: (r) => asNum(r.gw_avg_ms),
          getText: (r) => fmt(r.gw_avg_ms, "ms"),
          render: (r) => fmt(r.gw_avg_ms, "ms"),
          className: "font-mono-num",
          ltr: true,
        },
        {
          key: "gw_jitter_ms",
          label: t("colGwJit"),
          tipTitle: t("tipColGwJitTitle"),
          tipBody: t("tipColGwJitBody"),
          getSortVal: (r) => asNum(r.gw_jitter_ms),
          getText: (r) => fmt(r.gw_jitter_ms, "ms"),
          render: (r) => fmt(r.gw_jitter_ms, "ms"),
          className: "font-mono-num",
          ltr: true,
        },
        {
          key: "gw_loss_pct",
          label: t("colLoss"),
          tipTitle: t("tipColLossTitle"),
          tipBody: t("tipColLossBody"),
          getSortVal: (r) => asNum(r.gw_loss_pct),
          getText: (r) => fmt(asNum(r.gw_loss_pct), "%"),
          render: (r) => {
            const v = asNum(r.gw_loss_pct);
            return <span className={v != null && v > 0 ? "text-[var(--text-danger)]" : ""}>{fmt(v, "%")}</span>;
          },
          className: "font-mono-num",
          ltr: true,
        },
        {
          key: "wifi_disc_24h",
          label: t("colDrops24h"),
          tipTitle: t("tipColDropsTitle"),
          tipBody: t("tipColDropsBody"),
          getSortVal: (r) => asNum(r.wifi_disc_24h),
          getText: (r) => fmt(r.wifi_disc_24h),
          render: (r) => fmt(r.wifi_disc_24h),
          className: "font-mono-num",
          ltr: true,
        },
      ];
    }

    const noteText = (r: Rec) => {
      const n = String(r.note ?? "");
      const l = String(r.label ?? "");
      if (l && n && l !== "quick" && l !== n) return `${l} (${n})`;
      return n || l || "—";
    };

    const bandText = (r: Rec) => {
      if (r.label === "wifi_check") return r.wifi_channel != null ? `Wi-Fi Ch${r.wifi_channel}` : "Wi-Fi";
      if (r.connected === false) return "NO WAN";
      const b = String(r.combo_band || r.serving_band || "?");
      const a = String(r.arfcn ?? "").trim();
      return a ? `${b}/${a}` : b;
    };

    return [
      {
        key: "timestamp",
        label: t("colTime"),
        tipTitle: t("tipColTimeTitle"),
        tipBody: t("tipColTimeBody"),
        getSortVal: (r) => (r.timestamp ? String(r.timestamp) : null),
        getText: (r) => String(r.timestamp ?? "").slice(0, 19).replace("T", " "),
        render: (r) => String(r.timestamp ?? "").slice(0, 19).replace("T", " "),
        className: "font-mono-num",
        ltr: true,
      },
      {
        key: "note",
        label: t("colNote"),
        tipTitle: t("tipColNoteTitle"),
        tipBody: t("tipColNoteBody"),
        getSortVal: (r) => {
          const s = noteText(r);
          return s === "—" ? null : s;
        },
        getText: noteText,
        render: noteText,
      },
      {
        key: "link_type",
        label: t("colLink"),
        tipTitle: t("tipColLinkTitle"),
        tipBody: t("tipColLinkBody"),
        getSortVal: (r) => (r.is_usb_tether ? "usb" : r.link_type ? String(r.link_type) : null),
        getText: (r) => (r.is_usb_tether ? "usb" : String(r.link_type ?? "—")),
        render: (r) => (r.is_usb_tether ? "usb" : String(r.link_type ?? "—")),
        ltr: true,
      },
      {
        key: "band",
        label: t("colBandCell"),
        tipTitle: t("tipBandComboTitle"),
        tipBody: t("tipBandComboBody"),
        getSortVal: (r) => {
          const s = bandText(r);
          return s === "?" ? null : s;
        },
        getText: bandText,
        render: (r) =>
          r.connected === false ? (
            <span className="text-[var(--text-danger)] font-semibold">NO WAN</span>
          ) : (
            bandText(r)
          ),
        className: "font-mono-num",
        ltr: true,
      },
      {
        key: "rsrp",
        label: "RSRP",
        tipTitle: t("tipRsrpTitle"),
        tipBody: t("tipRsrpBody"),
        tipDetail: t("tipRsrpDetail"),
        getSortVal: (r) => asNum(r.rsrp_dbm),
        getText: (r) => fmt(asNum(r.rsrp_dbm), "", 0),
        render: (r) => {
          const v = asNum(r.rsrp_dbm);
          const cls = v == null ? "" : v >= -92 ? "text-[var(--text-success)]" : v >= -102 ? "text-[var(--text-warn)]" : "text-[var(--text-danger)]";
          return <span className={cls}>{fmt(v, "", 0)}</span>;
        },
        className: "font-mono-num",
        ltr: true,
      },
      {
        key: "rsrq",
        label: "RSRQ",
        tipTitle: t("tipRsrqTitle"),
        tipBody: t("tipRsrqBody"),
        tipDetail: t("tipRsrqDetail"),
        getSortVal: (r) => asNum(r.rsrq_db),
        getText: (r) => fmt(asNum(r.rsrq_db), "", 1),
        render: (r) => {
          const v = asNum(r.rsrq_db);
          const cls = v == null ? "" : v >= -10 ? "text-[var(--text-success)]" : v >= -15 ? "text-[var(--text-warn)]" : "text-[var(--text-danger)]";
          return <span className={cls}>{fmt(v, "", 1)}</span>;
        },
        className: "font-mono-num",
        ltr: true,
      },
      {
        key: "sinr",
        label: "SINR",
        tipTitle: t("tipSinrTitle"),
        tipBody: t("tipSinrBody"),
        tipDetail: t("tipSinrDetail"),
        getSortVal: (r) => (r.sinr_source ? asNum(r.sinr_db) : null),
        getText: (r) => fmt(r.sinr_source ? asNum(r.sinr_db) : null, "", 1, true),
        render: (r) => {
          const v = r.sinr_source ? asNum(r.sinr_db) : null;
          const cls = v == null ? "text-[var(--text-dim)]" : v >= 10 ? "text-[var(--text-success)]" : v >= 0 ? "text-[var(--text-warn)]" : "text-[var(--text-danger)]";
          return <span className={cls}>{fmt(v, "", 1, true)}</span>;
        },
        className: "font-mono-num",
        ltr: true,
      },
      {
        key: "gw_idle",
        label: t("colGwIdle"),
        tipTitle: t("tipPingGwTitle"),
        tipBody: t("tipPingGwBody"),
        getSortVal: (r) => asNum(r.gw_avg_ms),
        getText: (r) => fmt(asNum(r.gw_avg_ms), "", 1),
        render: (r) => fmt(asNum(r.gw_avg_ms), "", 1),
        className: "font-mono-num",
        ltr: true,
      },
      {
        key: "cf",
        label: "1.1.1.1",
        tipTitle: t("tipPingWanTitle"),
        tipBody: t("tipPingWanBody"),
        getSortVal: (r) => asNum(r.cf_idle_avg_ms),
        getText: (r) => fmt(asNum(r.cf_idle_avg_ms), "", 1),
        render: (r) => fmt(asNum(r.cf_idle_avg_ms), "", 1),
        className: "font-mono-num",
        ltr: true,
      },
      {
        key: "secondary",
        label: secShort,
        tipTitle: t("tipPingTargetTitle"),
        tipBody: t("tipPingTargetBody"),
        getSortVal: (r) => getSecondaryAvg(r),
        getText: (r) => fmt(getSecondaryAvg(r), "", 1),
        render: (r) => {
          const v = getSecondaryAvg(r);
          const cls = v == null ? "" : v <= 80 ? "text-[var(--text-success)]" : v <= 140 ? "text-[var(--text-warn)]" : "text-[var(--text-danger)]";
          return <span className={cls}>{fmt(v, "", 1)}</span>;
        },
        className: "font-mono-num",
        ltr: true,
      },
      {
        key: "dl",
        label: t("colDlMbps"),
        tipTitle: t("tipColDlMbpsTitle"),
        tipBody: t("tipColDlMbpsBody"),
        getSortVal: (r) => asNum(r.dl_mbps),
        getText: (r) => fmt(asNum(r.dl_mbps), "", 2),
        render: (r) => {
          const v = asNum(r.dl_mbps);
          const cls = v == null ? "" : v >= 35 ? "text-[var(--text-success)]" : v >= 15 ? "text-[var(--text-warn)]" : "text-[var(--text-danger)]";
          return <span className={`font-semibold ${cls}`}>{fmt(v, "", 2)}</span>;
        },
        className: "font-mono-num",
        ltr: true,
      },
      {
        key: "dl_bloat",
        label: t("colDlBlt"),
        tipTitle: t("tipColBloatTitle"),
        tipBody: t("tipColBloatBody"),
        tipDetail: t("tipColBloatDetail"),
        getSortVal: (r) => asNum(r.dl_bloat_ms) ?? computeBloat(r.dl_loaded_avg_ms, r.cf_idle_avg_ms),
        getText: (r) => fmt(asNum(r.dl_bloat_ms) ?? computeBloat(r.dl_loaded_avg_ms, r.cf_idle_avg_ms), "ms", 0, true),
        render: (r) => {
          const v = asNum(r.dl_bloat_ms) ?? computeBloat(r.dl_loaded_avg_ms, r.cf_idle_avg_ms);
          const cls = v == null ? "" : v <= 35 ? "text-[var(--text-success)]" : v <= 120 ? "text-[var(--text-warn)]" : "text-[var(--text-danger)]";
          return <span className={cls}>{fmt(v, "ms", 0, true)}</span>;
        },
        className: "font-mono-num",
        ltr: true,
      },
      {
        key: "ul",
        label: t("colUlMbps"),
        tipTitle: t("tipColUlMbpsTitle"),
        tipBody: t("tipColUlMbpsBody"),
        getSortVal: (r) => asNum(r.ul_mbps),
        getText: (r) => fmt(asNum(r.ul_mbps), "", 2),
        render: (r) => {
          const v = asNum(r.ul_mbps);
          const cls = v == null ? "" : v >= 15 ? "text-[var(--text-success)]" : v >= 7 ? "text-[var(--text-warn)]" : "text-[var(--text-danger)]";
          return <span className={`font-semibold ${cls}`}>{fmt(v, "", 2)}</span>;
        },
        className: "font-mono-num",
        ltr: true,
      },
      {
        key: "ul_bloat",
        label: t("colUlBlt"),
        tipTitle: t("tipColBloatTitle"),
        tipBody: t("tipColBloatBody"),
        tipDetail: t("tipColBloatDetail"),
        getSortVal: (r) => asNum(r.ul_bloat_ms) ?? computeBloat(r.ul_loaded_avg_ms, r.cf_idle_avg_ms),
        getText: (r) => fmt(asNum(r.ul_bloat_ms) ?? computeBloat(r.ul_loaded_avg_ms, r.cf_idle_avg_ms), "ms", 0, true),
        render: (r) => {
          const v = asNum(r.ul_bloat_ms) ?? computeBloat(r.ul_loaded_avg_ms, r.cf_idle_avg_ms);
          const cls = v == null ? "" : v <= 35 ? "text-[var(--text-success)]" : v <= 120 ? "text-[var(--text-warn)]" : "text-[var(--text-danger)]";
          return <span className={cls}>{fmt(v, "ms", 0, true)}</span>;
        },
        className: "font-mono-num",
        ltr: true,
      },
      {
        key: "gw_ul",
        label: t("colGwUl"),
        tipTitle: t("tipColGwUlTitle"),
        tipBody: t("tipColGwUlBody"),
        getSortVal: (r) => asNum(r.gw_ul_loaded_avg_ms),
        getText: (r) => fmt(asNum(r.gw_ul_loaded_avg_ms), "ms", 0),
        render: (r) => fmt(asNum(r.gw_ul_loaded_avg_ms), "ms", 0),
        className: "font-mono-num",
        ltr: true,
      },
      {
        key: "grade",
        label: t("colGrade"),
        tipTitle: t("tipColBloatTitle"),
        tipBody: t("tipColBloatBody"),
        tipDetail: t("tipColBloatDetail"),
        getSortVal: (r) => GRADE_RANK[gradeStr(r)] ?? null,
        getText: gradeStr,
        render: (r) => {
          const g = gradeStr(r);
          return <span dir="ltr" className={`inline-block rounded border px-1.5 py-0.5 text-[10px] font-bold ${gradeColor(g)}`}>{g}</span>;
        },
      },
      {
        key: "clients",
        label: t("colClients"),
        tipTitle: t("tipColClientsTitle"),
        tipBody: t("tipColClientsBody"),
        getSortVal: (r) => asNum(r.router_clients),
        getText: (r) => fmt(asNum(r.router_clients), "", 0),
        render: (r) => fmt(asNum(r.router_clients), "", 0),
        className: "font-mono-num",
        ltr: true,
      },
    ];
  }, [view, t, secShort]);

  const { rows, totalFiltered } = useMemo(() => {
    const q = search.trim().toLowerCase();
    const filtered = q
      ? rawRows.filter((r) => cols.some((c) => c.getText(r).toLowerCase().includes(q)))
      : rawRows;
    const col = cols.find((c) => c.key === sortKey) ?? cols[0];
    const sorted = [...filtered].sort((a, b) => {
      const va = col.getSortVal(a);
      const vb = col.getSortVal(b);
      if (va == null && vb == null) return String(b.timestamp ?? "").localeCompare(String(a.timestamp ?? ""));
      if (va == null) return 1;
      if (vb == null) return -1;
      let cmp = 0;
      if (typeof va === "number" && typeof vb === "number") cmp = va - vb;
      else cmp = String(va).localeCompare(String(vb));
      if (cmp === 0) return String(b.timestamp ?? "").localeCompare(String(a.timestamp ?? ""));
      return sortDir === "asc" ? cmp : -cmp;
    });
    return { rows: sorted.slice(0, 200), totalFiltered: filtered.length };
  }, [rawRows, search, cols, sortKey, sortDir]);

  const toggleSort = (key: string) => {
    if (sortKey === key) setSortDir((d) => (d === "asc" ? "desc" : "asc"));
    else {
      setSortKey(key);
      setSortDir(key === "timestamp" || key === "grade" || key === "dl" || key === "ul" ? "desc" : "asc");
    }
  };

  const toggleSelect = (id: string, multi: boolean) => {
    setSelected((prev) => {
      if (multi) {
        return prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id];
      }
      return prev.length === 1 && prev[0] === id ? [] : [id];
    });
  };

  const diffItems = useMemo(() => {
    if (selected.length !== 2) return null;
    let a = rawRows.find((r) => r.__id === selected[0]);
    let b = rawRows.find((r) => r.__id === selected[1]);
    if (!a || !b) return null;
    if (String(a.timestamp ?? "") > String(b.timestamp ?? "")) [a, b] = [b, a];

    const mk = (lbl: string, va: unknown, vb: unknown, unit: string, higherBetter: boolean, prec = 1) => {
      const na = asNum(va);
      const nb = asNum(vb);
      if (na == null || nb == null) return null;
      const d = nb - na;
      const color = Math.abs(d) < 1e-6 ? "var(--text-muted)" : (d > 0) === higherBetter ? "var(--text-success)" : "var(--text-danger)";
      return { lbl, text: `${d >= 0 ? "+" : ""}${d.toFixed(prec)}${unit}`, color };
    };

    const items =
      view === 1 || (a.label === "wifi_check" && b.label === "wifi_check")
        ? [
            mk(t("colPcRssi"), a.wifi_pc_rssi_dbm, b.wifi_pc_rssi_dbm, "dB", true, 0),
            mk(t("colRtrRssi"), a.router_rssi_avg_dbm, b.router_rssi_avg_dbm, "dB", true, 1),
            (() => {
              const na = asNum(a.wifi_asymmetry_db);
              const nb = asNum(b.wifi_asymmetry_db);
              if (na == null || nb == null) return null;
              const dAbs = Math.abs(nb) - Math.abs(na);
              const color = Math.abs(dAbs) < 1e-6 ? "var(--text-muted)" : dAbs < 0 ? "var(--text-success)" : "var(--text-danger)";
              return { lbl: t("linkAsym"), text: `${dAbs >= 0 ? "+" : ""}${dAbs.toFixed(1)}dB`, color };
            })(),
            mk(t("colGwAvg"), a.gw_avg_ms, b.gw_avg_ms, "ms", false, 1),
            mk(t("colGwJit"), a.gw_jitter_ms, b.gw_jitter_ms, "ms", false, 1),
          ]
        : [
            mk(t("dlLabel"), a.dl_mbps, b.dl_mbps, "Mbps", true, 2),
            mk(t("ulLabel"), a.ul_mbps, b.ul_mbps, "Mbps", true, 2),
            mk("1.1.1.1", a.cf_idle_avg_ms, b.cf_idle_avg_ms, "ms", false, 1),
            mk(secShort, getSecondaryAvg(a), getSecondaryAvg(b), "ms", false, 1),
            mk(t("colDlBlt"), asNum(a.dl_bloat_ms) ?? computeBloat(a.dl_loaded_avg_ms, a.cf_idle_avg_ms), asNum(b.dl_bloat_ms) ?? computeBloat(b.dl_loaded_avg_ms, b.cf_idle_avg_ms), "ms", false, 0),
            mk(t("colUlBlt"), asNum(a.ul_bloat_ms) ?? computeBloat(a.ul_loaded_avg_ms, a.cf_idle_avg_ms), asNum(b.ul_bloat_ms) ?? computeBloat(b.ul_loaded_avg_ms, b.cf_idle_avg_ms), "ms", false, 0),
            mk("RSRP", a.rsrp_dbm, b.rsrp_dbm, "dB", true, 0),
            mk("RSRQ", a.rsrq_db, b.rsrq_db, "dB", true, 1),
            mk("SINR", a.sinr_source ? a.sinr_db : null, b.sinr_source ? b.sinr_db : null, "dB", true, 1),
          ];

    return {
      ta: String(a.timestamp ?? "").slice(0, 16).replace("T", " "),
      tb: String(b.timestamp ?? "").slice(0, 16).replace("T", " "),
      items: items.filter((x): x is NonNullable<typeof x> => x != null),
    };
  }, [selected, rawRows, view, secShort]);

  const copySelected = useCallback(() => {
    const targetRows = selected.length > 0 ? rows.filter((r) => selected.includes(r.__id)) : rows.slice(0, 20);
    if (targetRows.length === 0) return;
    const header = cols.map((c) => c.label).join("\t");
    const body = targetRows.map((r) => cols.map((c) => c.getText(r)).join("\t"));
    navigator.clipboard.writeText([header, ...body].join("\n")).catch(() => {});
    setCopied(true);
    if (copyTimerRef.current != null) window.clearTimeout(copyTimerRef.current);
    copyTimerRef.current = window.setTimeout(() => setCopied(false), 1200);
  }, [selected, rows, cols]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) return;
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "c" && selected.length > 0) {
        const selText = window.getSelection()?.toString() ?? "";
        if (!selText) {
          e.preventDefault();
          copySelected();
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [selected.length, copySelected]);

  const panelContent = (
      <div
        role={inline ? undefined : "dialog"}
        aria-modal={inline ? undefined : true}
        aria-label={t("historyTitle")}
        className={
          inline
            ? "glass-card flex flex-1 min-h-0 w-full flex-col rounded-xl overflow-hidden border border-[var(--border)]"
            : "animate-modal-in glass-card flex h-[82vh] w-full max-w-[1280px] flex-col rounded-2xl overflow-hidden border border-[var(--border)]"
        }
        onClick={(e) => {
          if (!inline) e.stopPropagation();
        }}
      >
        <div className="flex flex-wrap items-center justify-between gap-2.5 border-b border-[var(--border-subtle)] px-4 py-2.5 bg-[var(--bg-modal-bar)] shrink-0">
          <div className="flex flex-wrap items-center gap-2.5">
            <h2 className="text-[13.5px] font-semibold text-[var(--text-strong)] whitespace-nowrap">{t("historyTitle")}</h2>
            <Tip title={t("tipHistoryTabsTitle")} body={t("tipHistoryTabsBody")}>
              <div className="flex rounded-lg border border-[var(--border)] bg-[var(--bg-input)] p-0.5 text-[11px] font-medium">
                {[
                  { id: 0 as const, lbl: t("tabBenchmarks") },
                  { id: 1 as const, lbl: t("tabWifiChecks") },
                  { id: 3 as const, lbl: `${t("tabIncidents")}${incidents.length > 0 ? ` (${incidents.length})` : ""}` },
                  { id: 2 as const, lbl: t("tabAll") },
                ].map((tab) => (
                  <button
                    key={tab.id}
                    type="button"
                    onClick={() => {
                      setView(tab.id);
                      setSelected([]);
                      setSortKey("timestamp");
                      setSortDir("desc");
                    }}
                    className={`rounded-md px-2.5 py-1 transition-colors cursor-pointer whitespace-nowrap ${
                      view === tab.id ? "bg-[#1f6feb] text-white" : "text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                    }`}
                  >
                    {tab.lbl}
                  </button>
                ))}
              </div>
            </Tip>
            {view !== 3 && (
              <>
                <Tip title={t("tipHistoryFilterTitle")} body={t("tipHistoryFilterBody")}>
                  <div className="relative">
                    <Search className="pointer-events-none absolute start-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-dim)]" />
                    <input
                      value={search}
                      onChange={(e) => setSearch(e.target.value)}
                      placeholder={t("filterPlaceholder")}
                      className="w-48 rounded-lg border border-[var(--border)] bg-[var(--bg-input)] ps-8 pe-7 py-1 text-[11.5px] text-[var(--text-primary)] placeholder-[var(--text-faint)] outline-none focus:border-[#388bfd]"
                    />
                    {search && (
                      <button
                        type="button"
                        onClick={() => setSearch("")}
                        aria-label="Clear search"
                        className="absolute end-1.5 top-1/2 -translate-y-1/2 rounded p-0.5 text-[var(--text-dim)] hover:text-[var(--text-primary)] cursor-pointer"
                      >
                        <X className="h-3 w-3" />
                      </button>
                    )}
                  </div>
                </Tip>
                <span dir="ltr" className="text-[11px] text-[var(--text-dim)] font-mono-num whitespace-nowrap">
                  {totalFiltered > rows.length ? `${rows.length} / ${totalFiltered}` : `${rows.length}`}
                </span>
              </>
            )}
          </div>

          <div className="flex items-center gap-1.5 shrink-0">
            {onShareReport && (
              <button
                type="button"
                onClick={onShareReport}
                className="flex items-center gap-1.5 rounded-lg border border-[#388bfd]/40 bg-[#1f6feb]/15 px-2.5 py-1 text-[11px] font-semibold text-[var(--text-accent)] hover:bg-[#1f6feb]/25 cursor-pointer"
              >
                {shareCopied ? <Check className="h-3 w-3 text-[var(--text-success)]" /> : <Share2 className="h-3 w-3" />}
                {shareCopied ? t("reportCopied") : t("shareReport")}
              </button>
            )}
            {view !== 3 && selected.length > 0 && (
              <button
                type="button"
                onClick={() => setSelected([])}
                className="flex items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--bg-chip)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-muted)] hover:bg-[var(--bg-chip-hover)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                <Eraser className="h-3 w-3" />
                {t("clearSelection")}
              </button>
            )}
            {view !== 3 && (
              <Tip title={t("tipHistoryCopyTitle")} body={t("tipHistoryCopyBody")} shortcut="Ctrl+C">
                <button
                  type="button"
                  disabled={rows.length === 0}
                  onClick={copySelected}
                  className="flex items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--bg-chip)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-chip-hover)] disabled:opacity-40 disabled:cursor-not-allowed cursor-pointer"
                >
                  <Copy className="h-3 w-3" />
                  {copied ? (
                    t("copied")
                  ) : selected.length > 0 ? (
                    <>
                      {t("copy")} (<bdi dir="ltr">{selected.length}</bdi>)
                    </>
                  ) : (
                    <BidiText text={t("copyTsv")} />
                  )}
                </button>
              </Tip>
            )}
            <Tip title={t("tipHistoryRefreshTitle")} body={t("tipHistoryRefreshBody")}>
              <button
                type="button"
                disabled={loading}
                onClick={onRefresh}
                className="flex items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--bg-chip)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-chip-hover)] disabled:opacity-50 cursor-pointer"
              >
                <RefreshCw className={`h-3 w-3 ${loading ? "animate-spin" : ""}`} />
                {t("refresh")}
              </button>
            </Tip>
            {!inline && onClose && (
              <button
                type="button"
                onClick={onClose}
                aria-label={t("close")}
                className="rounded-lg p-1.5 text-[var(--text-muted)] hover:bg-[var(--bg-chip-hover)] hover:text-[var(--text-strong)] cursor-pointer"
              >
                <X className="h-4 w-4" />
              </button>
            )}
          </div>
        </div>

        {view === 3 ? (
          <IncidentsPanel incidents={incidents} onClear={onClearIncidents ?? (() => {})} />
        ) : (
          <>
            <div className="flex-1 overflow-auto bg-[var(--bg-app)]" onScroll={clearRowTip} onMouseLeave={clearRowTip}>
          <table className="w-full border-collapse text-start text-[11px]">
            <thead className="sticky top-0 z-10 bg-[var(--bg-table-head)] border-b border-[var(--border)]">
              <tr>
                {cols.map((c) => {
                  const isActive = sortKey === c.key;
                  const inner = (
                    <span className="inline-flex items-center gap-1">
                      <BidiText text={c.label} />
                      {isActive ? (
                        sortDir === "asc" ? (
                          <ArrowUp className="h-2.5 w-2.5 text-[var(--text-accent-icon)]" />
                        ) : (
                          <ArrowDown className="h-2.5 w-2.5 text-[var(--text-accent-icon)]" />
                        )
                      ) : (
                        <ArrowUpDown className="h-2.5 w-2.5 opacity-30" />
                      )}
                    </span>
                  );
                  return (
                    <th
                      key={c.key}
                      onClick={() => toggleSort(c.key)}
                      className="whitespace-nowrap px-2.5 py-2 text-[10px] font-bold tracking-wider text-[var(--text-muted)] uppercase cursor-pointer hover:text-[var(--text-primary)] select-none"
                    >
                      {c.tipBody ? (
                        <Tip title={c.tipTitle} body={c.tipBody} detail={c.tipDetail}>
                          {inner}
                        </Tip>
                      ) : (
                        inner
                      )}
                    </th>
                  );
                })}
              </tr>
            </thead>
            <tbody>
              {loading && !data ? (
                <tr>
                  <td colSpan={cols.length} className="px-4 py-10 text-center text-[var(--text-dim)]">
                    {t("loadingHistory")}
                  </td>
                </tr>
              ) : rows.length === 0 ? (
                <tr>
                  <td colSpan={cols.length} className="px-4 py-10 text-center text-[var(--text-dim)]">
                    {search.trim() ? (
                      <>
                        {t("noRowsMatch")} &ldquo;<bdi dir="auto">{search.trim()}</bdi>&rdquo;.
                      </>
                    ) : view === 1 ? (
                      t("noWifiChecks")
                    ) : (
                      t("noBenchmarks")
                    )}
                  </td>
                </tr>
              ) : (
                rows.map((r) => {
                  const isSel = selected.includes(r.__id);
                  const proxyLine =
                    r.proxy_dl_mbps != null || r.proxy_ul_mbps != null
                      ? `\nCustom Proxy: DL ${fmt(r.proxy_dl_mbps, " Mbps", 2)} | UL ${fmt(r.proxy_ul_mbps, " Mbps", 2)}`
                      : "";
                  const secTargetLine =
                    r.secondary_ping_label || r.secondary_ping_ip
                      ? `\n2nd Ping (${String(r.secondary_ping_label ?? "")} ${String(r.secondary_ping_ip ?? "")}): ${fmt(getSecondaryAvg(r), "ms", 1)}`
                      : r.secondary_avg_ms == null && r.dota_eu_avg_ms != null
                        ? `\nLegacy 2nd Ping: ${fmt(asNum(r.dota_eu_avg_ms), "ms", 1)}`
                        : "";
                  const rowDetail =
                    r.label === "wifi_check"
                      ? `Wi-Fi Ch ${r.wifi_channel ?? "?"} | PC ${fmt(r.wifi_pc_rssi_dbm, " dBm")} | Rtr ${fmt(r.router_rssi_avg_dbm, " dBm")}\nChains: ${String(r.router_rssi_raw || "—")} | GW Avg ${fmt(r.gw_avg_ms, "ms")} (jit ${fmt(r.gw_jitter_ms, "ms")})`
                      : `DL Loaded: WAN ${fmt(r.dl_loaded_avg_ms, "ms")} (jit ${fmt(r.dl_loaded_jitter_ms, "ms")}) | GW ${fmt(r.gw_dl_loaded_avg_ms, "ms")}\nUL Loaded: WAN ${fmt(r.ul_loaded_avg_ms, "ms")} (jit ${fmt(r.ul_loaded_jitter_ms, "ms")}) | GW ${fmt(r.gw_ul_loaded_avg_ms, "ms")}\nDNS: 8.8.8.8=${fmt(r.dns_8888_ms, "ms")} / 1.1.1.1=${fmt(r.dns_1111_ms, "ms")} / Rtr=${fmt(r.dns_gw_ms, "ms")}${secTargetLine}${proxyLine}`;
                  const rowTitle = `${String(r.timestamp ?? "").slice(0, 19).replace("T", " ")} · ${String(r.note || r.label || "run")}`;
                  return (
                    <tr
                      key={r.__id}
                      onMouseEnter={(e) => {
                        rowCursorRef.current = { x: e.clientX, y: e.clientY };
                        if (rowTipTimerRef.current != null) window.clearTimeout(rowTipTimerRef.current);
                        rowTipTimerRef.current = window.setTimeout(() => {
                          setRowTipPos({ left: 0, top: 0, ready: false });
                          setRowTip({
                            title: rowTitle,
                            detail: rowDetail,
                            cursorX: rowCursorRef.current.x,
                            cursorY: rowCursorRef.current.y,
                          });
                        }, 340);
                      }}
                      onMouseMove={(e) => {
                        rowCursorRef.current = { x: e.clientX, y: e.clientY };
                      }}
                      onMouseLeave={clearRowTip}
                      onMouseDown={clearRowTip}
                      onClick={(e) => toggleSelect(r.__id, e.ctrlKey || e.metaKey || e.shiftKey)}
                      className={`border-b border-[var(--border-subtle)] transition-colors cursor-pointer ${
                        isSel
                          ? "bg-[#1f6feb]/20 text-[var(--text-strong)]"
                          : "odd:bg-[var(--bg-table-stripe)] hover:bg-[var(--bg-table-hover)] text-[var(--text-secondary)]"
                      }`}
                    >
                      {cols.map((c) => (
                        <td
                          key={c.key}
                          className={`whitespace-nowrap px-2.5 py-1.5 text-start ${c.className ?? ""}`}
                        >
                          {c.ltr ? <bdi dir="ltr">{c.render(r)}</bdi> : <bdi dir="auto">{c.render(r)}</bdi>}
                        </td>
                      ))}
                    </tr>
                  );
                })
              )}
            </tbody>
          </table>
        </div>

            <div className="border-t border-[var(--border-subtle)] bg-[var(--bg-modal-bar)] px-4 py-2 text-[11px] text-[var(--text-muted)] shrink-0">
              {diffItems ? (
                <div dir="ltr" className="flex flex-wrap items-center gap-x-3 gap-y-1 font-mono-num">
                  <span className="text-[var(--text-primary)]">
                    <strong>{diffItems.tb}</strong> vs <strong>{diffItems.ta}</strong>:
                  </span>
                  {diffItems.items.map((it) => (
                    <span key={it.lbl}>
                      {it.lbl}{" "}
                      <strong style={{ color: it.color }}>{it.text}</strong>
                    </span>
                  ))}
                </div>
              ) : (
                <span>
                  <BidiText text={t("compareHint")} />
                </span>
              )}
            </div>
          </>
        )}
      </div>
  );

  const tooltipPortal =
    rowTip &&
    createPortal(
      <div
        ref={rowTipRef}
        role="tooltip"
        dir="ltr"
        style={{
          left: `${rowTipPos.left}px`,
          top: `${rowTipPos.top}px`,
          visibility: rowTipPos.ready ? "visible" : "hidden",
          boxShadow: "var(--popover-shadow)",
        }}
        className="animate-tip-in pointer-events-none fixed z-[100] w-max max-w-[min(350px,calc(100vw-20px))] rounded-xl border border-[var(--border-tip)] bg-[var(--bg-tip)] px-3 py-2 text-left backdrop-blur-md"
      >
        <div className="mb-1 text-[11px] font-semibold text-[var(--text-strong)] truncate">{rowTip.title}</div>
        <div className="font-mono-num text-[10px] leading-[1.45] text-[var(--text-accent)] whitespace-pre-line">
          {rowTip.detail}
        </div>
      </div>,
      document.body,
    );

  if (inline) {
    return (
      <>
        {panelContent}
        {tooltipPortal}
      </>
    );
  }

  return (
    <div
      style={{ backgroundColor: "var(--backdrop)" }}
      className="fixed inset-0 z-50 flex items-center justify-center backdrop-blur-sm p-5"
      onClick={onClose}
    >
      {panelContent}
      {tooltipPortal}
    </div>
  );
}
