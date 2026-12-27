import { X, RefreshCw, Wifi } from "lucide-react";
import type { RouterClient } from "../types";
import { useI18n } from "../i18n";
import { BidiText } from "../utils/bidi";
import { Tip } from "./Tooltip";

interface Props {
  clients: RouterClient[];
  refreshing?: boolean;
  onRefresh: () => void;
  onClose: () => void;
}

export function ClientsModal({ clients, refreshing, onRefresh, onClose }: Props) {
  const { t } = useI18n();
  return (
    <div
      style={{ backgroundColor: "var(--backdrop)" }}
      className="fixed inset-0 z-50 flex items-center justify-center backdrop-blur-sm p-5"
      onClick={onClose}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label={t("clientsTitle")}
        className="animate-modal-in glass-card flex w-full max-w-[840px] max-h-[75vh] flex-col rounded-2xl overflow-hidden border border-[var(--border)]"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-[var(--border-subtle)] bg-[var(--bg-modal-bar)] px-4 py-3">
          <div className="flex items-center gap-2">
            <Wifi className="h-4 w-4 text-[var(--text-orange)]" />
            <h2 className="text-[14px] font-semibold text-[var(--text-strong)]">
              {t("clientsTitle")} (<span dir="ltr" className="font-mono-num">{clients.length}</span>)
            </h2>
          </div>
          <div className="flex items-center gap-1.5">
            <Tip title={t("tipRefreshTitle")} body={t("tipRefreshBody")}>
              <button
                type="button"
                disabled={refreshing}
                onClick={onRefresh}
                className="flex items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--bg-chip)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-chip-hover)] disabled:opacity-50 cursor-pointer"
              >
                <RefreshCw className={`h-3 w-3 ${refreshing ? "animate-spin" : ""}`} />
                {t("refresh")}
              </button>
            </Tip>
            <button
              type="button"
              onClick={onClose}
              aria-label={t("close")}
              className="rounded-lg p-1.5 text-[var(--text-muted)] hover:bg-[var(--bg-chip-hover)] hover:text-[var(--text-strong)] cursor-pointer"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        <div className="overflow-auto bg-[var(--bg-app)]">
          <table className="w-full border-collapse text-start text-[11px]">
            <thead className="sticky top-0 bg-[var(--bg-table-head)] border-b border-[var(--border)]">
              <tr className="text-[10px] font-bold tracking-wider text-[var(--text-muted)] uppercase">
                <th className="whitespace-nowrap px-3 py-2">
                  <Tip title={t("tipColClientBandTitle")} body={t("tipColClientBandBody")}>
                    <span>{t("colBand")}</span>
                  </Tip>
                </th>
                <th className="whitespace-nowrap px-3 py-2">
                  <Tip title={t("tipColDeviceTitle")} body={t("tipColDeviceBody")}>
                    <span>{t("colDevice")}</span>
                  </Tip>
                </th>
                <th className="whitespace-nowrap px-3 py-2">
                  <Tip title={t("tipColIpTitle")} body={t("tipColIpBody")}>
                    <span>{t("colIp")}</span>
                  </Tip>
                </th>
                <th className="whitespace-nowrap px-3 py-2">
                  <Tip title={t("tipColMacTitle")} body={t("tipColMacBody")}>
                    <span>{t("colMac")}</span>
                  </Tip>
                </th>
                <th className="whitespace-nowrap px-3 py-2">
                  <Tip title={t("tipRouterRssiTitle")} body={t("tipRouterRssiBody")}>
                    <span>
                      <BidiText text={t("colRssiAvg")} />
                    </span>
                  </Tip>
                </th>
                <th className="whitespace-nowrap px-3 py-2">
                  <Tip title={t("tipColPerChainTitle")} body={t("tipColPerChainBody")}>
                    <span>{t("colPerChain")}</span>
                  </Tip>
                </th>
                <th className="whitespace-nowrap px-3 py-2">
                  <Tip title={t("tipAimSpreadTitle")} body={t("tipAimSpreadBody")}>
                    <span>{t("colSpread")}</span>
                  </Tip>
                </th>
                <th className="whitespace-nowrap px-3 py-2">
                  <Tip title={t("tipColDlUlTitle")} body={t("tipColDlUlBody")}>
                    <span>
                      <BidiText text={t("colDlUl")} />
                    </span>
                  </Tip>
                </th>
                <th className="whitespace-nowrap px-3 py-2">
                  <Tip title={t("tipColPhyTitle")} body={t("tipColPhyBody")}>
                    <span>{t("colPhy")}</span>
                  </Tip>
                </th>
              </tr>
            </thead>
            <tbody>
              {clients.length === 0 ? (
                <tr>
                  <td colSpan={9} className="px-3 py-6 text-center text-[var(--text-dim)]">
                    {t("noClients")}
                  </td>
                </tr>
              ) : (
                clients.map((c, idx) => {
                  const rssiCls =
                    c.rssi_avg_dbm == null
                      ? "text-[var(--text-muted)]"
                      : c.rssi_avg_dbm >= -70
                        ? "text-[var(--text-success)]"
                        : c.rssi_avg_dbm >= -80
                          ? "text-[var(--text-warn)]"
                          : "text-[var(--text-danger)]";
                  return (
                    <tr
                      key={`${c.list}-${c.band}-${c.mac || idx}`}
                      className="border-b border-[var(--border-subtle)] odd:bg-[var(--bg-table-stripe)] hover:bg-[var(--bg-table-hover)]"
                    >
                      <td className="whitespace-nowrap px-3 py-2">
                        <span dir="ltr" className="rounded bg-[var(--bg-chip)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--text-accent)]">
                          {c.band}
                        </span>
                      </td>
                      <td className="whitespace-nowrap px-3 py-2 text-[var(--text-primary)] font-medium">
                        <bdi dir="auto">{c.name || t("unnamed")}</bdi>
                      </td>
                      <td className="whitespace-nowrap px-3 py-2 font-mono-num text-[var(--text-secondary)]">
                        <bdi dir="ltr">{c.ip || "—"}</bdi>
                      </td>
                      <td className="whitespace-nowrap px-3 py-2 font-mono-num text-[var(--text-muted)]">
                        <bdi dir="ltr">{c.mac || "—"}</bdi>
                      </td>
                      <td className={`whitespace-nowrap px-3 py-2 font-mono-num font-semibold ${rssiCls}`}>
                        {c.rssi_avg_dbm != null ? <bdi dir="ltr">{`${c.rssi_avg_dbm.toFixed(1)} dBm`}</bdi> : t("wired")}
                      </td>
                      <td className="whitespace-nowrap px-3 py-2 font-mono-num text-[var(--text-muted)]">
                        <bdi dir="ltr">{c.rssi_raw || "—"}</bdi>
                      </td>
                      <td
                        className={`whitespace-nowrap px-3 py-2 font-mono-num ${
                          c.chain_spread_db != null && c.chain_spread_db > 10 ? "text-[var(--text-warn)]" : "text-[var(--text-muted)]"
                        }`}
                      >
                        <bdi dir="ltr">{c.chain_spread_db != null ? `${c.chain_spread_db} dB` : "—"}</bdi>
                      </td>
                      <td className="whitespace-nowrap px-3 py-2 font-mono-num text-[var(--text-secondary)]">
                        <bdi dir="ltr">
                          {c.dl_rate != null || c.ul_rate != null
                            ? `${c.dl_rate?.toFixed(0) ?? "—"}/${c.ul_rate?.toFixed(0) ?? "—"}`
                            : "—"}
                        </bdi>
                      </td>
                      <td className="whitespace-nowrap px-3 py-2 font-mono-num text-[var(--text-muted)]">
                        <bdi dir="ltr">{c.std || "—"}</bdi>
                      </td>
                    </tr>
                  );
                })
              )}
            </tbody>
          </table>
        </div>
      </div>
    </div>
  );
}
