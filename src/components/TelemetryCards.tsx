import { Radio, Lock, Laptop, Wifi, Smartphone, Users, KeyRound } from "lucide-react";
import type { TelemetryCardId, TelemetryPayload } from "../types";
import { useI18n } from "../i18n";
import { BidiText } from "../utils/bidi";
import { usePointerSort } from "../hooks/usePointerSort";
import { Tip } from "./Tooltip";
import { CardChrome } from "./CardChrome";

interface Props {
  telemetry: TelemetryPayload | null;
  order: TelemetryCardId[];
  hidden: TelemetryCardId[];
  onReorder: (next: TelemetryCardId[]) => void;
  onHideCard: (id: TelemetryCardId) => void;
  onOpenClients: () => void;
  onOpenSettings: () => void;
}

const CARD_WEIGHTS: Record<TelemetryCardId, string> = {
  cellular: "minmax(195px,1.68fr)",
  mode_lock: "minmax(106px,0.78fr)",
  pc_link: "minmax(180px,1.44fr)",
  modem_wifi: "minmax(118px,0.88fr)",
};

export function TelemetryCards({
  telemetry,
  order,
  hidden,
  onReorder,
  onHideCard,
  onOpenClients,
  onOpenSettings,
}: Props) {
  const { t, ratLabel } = useI18n();
  const visibleIds = order.filter((id) => !hidden.includes(id));

  const { draggingId, overId, registerItem, startDrag } = usePointerSort<TelemetryCardId>(
    visibleIds,
    (nextVisible) => {
      // Preserve relative placement of hidden cards while applying the new visible order.
      const nextFull: TelemetryCardId[] = [...nextVisible];
      for (const id of order) {
        if (!nextFull.includes(id)) nextFull.push(id);
      }
      onReorder(nextFull);
    },
    "grid",
  );

  if (visibleIds.length === 0) return null;

  const rf = telemetry?.rf;
  const offline = telemetry?.status === "offline" || telemetry?.status === "auth_required";
  const isBandTech = Boolean(telemetry && !offline);
  const partialKeys = telemetry?.partial_errors ? Object.keys(telemetry.partial_errors) : [];
  const barColor =
    !telemetry || offline
      ? "#6e7681"
      : rf?.health_level === 2
        ? "#3fb950"
        : rf?.health_level === 1
          ? "#d29922"
          : "#f85149";

  const bandTitle = !telemetry
    ? t("connecting")
    : telemetry.status === "auth_required"
      ? t("authRequired")
      : telemetry.status === "offline"
        ? t("unreachable")
        : `${rf?.combo_band || "?"}${rf?.dl_bw ? ` · ${rf.dl_bw}` : ""}`;

  const rsrpS = rf?.rsrp_dbm != null ? `${rf.rsrp_dbm.toFixed(0)} dBm` : "—";
  const rsrqS = rf?.rsrq_db != null ? `${rf.rsrq_db.toFixed(1)} dB` : "—";
  const sinrS = rf?.sinr_db != null ? `${rf.sinr_db >= 0 ? "+" : ""}${rf.sinr_db.toFixed(1)} dB` : "—";

  const pc = telemetry?.pc_link;
  const ltype = pc?.is_usb_tether ? "USB TETHER" : (pc?.link_type || "?").toUpperCase();
  const phone = telemetry?.phone;
  const tempColor =
    phone?.temp_c != null && phone.temp_c >= 42
      ? "text-[var(--text-danger)]"
      : phone?.temp_c != null && phone.temp_c >= 39
        ? "text-[var(--text-warn)]"
        : "text-[var(--text-muted)]";

  const ipv6Label = pc?.ipv6 === true ? t("enabled") : pc?.ipv6 === false ? t("disabled") : t("unknown");
  const pcDetail = pc
    ? `Adapter: ${pc.desc || pc.iface}\nSpeed: ${pc.speed || "—"} | DNS: ${pc.dns || "—"}\nIPv6: ${ipv6Label} | Err RX/TX: ${pc.rx_err}/${pc.tx_err}\nOS Proxy (read-only): ${pc.proxy_on ? `ON (${pc.proxy})` : "OFF"}`
    : undefined;

  const clientsDetail =
    telemetry && telemetry.clients.length > 0
      ? telemetry.clients
          .slice(0, 6)
          .map(
            (c) =>
              `${c.band} · ${c.name || c.mac} (${c.ip || "?"}) · ${c.rssi_avg_dbm != null ? `${c.rssi_avg_dbm.toFixed(0)}dBm` : t("wired")}`,
          )
          .join("\n")
      : t("noClients");

  const partialDetail =
    partialKeys.length > 0
      ? partialKeys.map((k) => `• ${k}: ${telemetry!.partial_errors[k]}`).join("\n")
      : undefined;

  const gridTemplate = visibleIds.map((id) => CARD_WEIGHTS[id]).join(" ");

  const cardStateCls = (id: TelemetryCardId) =>
    draggingId === id
      ? "card-dragging"
      : draggingId && overId === id
        ? "card-drop-target"
        : "";

  const renderCard = (id: TelemetryCardId) => {
    const chrome = (
      <CardChrome
        compact
        onDragStart={(e) => startDrag(id, e)}
        onHide={() => onHideCard(id)}
      />
    );

    if (id === "cellular") {
      return (
        <section
          key={id}
          ref={registerItem(id)}
          data-card-id={id}
          className={`group/card glass-card rounded-xl px-3 py-2 flex flex-col justify-between gap-1.5 min-w-0 ${cardStateCls(id)}`}
        >
          <div className="flex items-center justify-between gap-1.5">
            <span className="flex items-center gap-1.5 text-[10px] font-bold tracking-wider text-[var(--text-muted)] uppercase truncate">
              <Radio className="h-3 w-3 shrink-0 text-[var(--text-accent-icon)]" />
              <span className="truncate">{t("cardCellular")}</span>
              {partialKeys.length > 0 && partialDetail && (
                <Tip title={t("tipPartialErrTitle")} body={t("tipPartialErrBody")} detail={partialDetail}>
                  <span className="h-1.5 w-1.5 rounded-full bg-[#d29922] shadow-[0_0_6px_#d29922]" />
                </Tip>
              )}
            </span>
            <div className="flex items-center gap-1 shrink-0">
              {telemetry?.status === "no_wan" && (
                <Tip title={t("tipNoWanTitle")} body={t("tipNoWanBody")}>
                  <span className="rounded bg-[#d29922]/20 px-1.5 py-0.5 text-[9px] font-bold uppercase text-[var(--text-warn)]">
                    {t("noWanBadge")}
                  </span>
                </Tip>
              )}
              {!offline && rf?.pci && (
                <Tip
                  title={t("tipPciTaTitle")}
                  body={t("tipPciTaBody")}
                  detail={`PCI ${rf.pci}${rf.arfcn ? ` · ARFCN ${rf.arfcn}` : ""}${rf.ta ? ` · TA ${rf.ta}` : ""}`}
                >
                  <span dir="ltr" className="font-mono-num text-[10px] text-[var(--text-dim)]">
                    PCI {rf.pci} · TA {rf.ta || "?"}
                  </span>
                </Tip>
              )}
              {chrome}
            </div>
          </div>

          <div>
            <Tip
              as="div"
              className="block min-w-0"
              title={t("tipBandComboTitle")}
              body={t("tipBandComboBody")}
              detail={telemetry?.error_msg ?? (rf?.arfcn ? `ARFCN ${rf.arfcn} · ${rf.net_type || "LTE"}` : undefined)}
            >
              <div className="text-[14.5px] font-bold tracking-tight text-[var(--text-strong)] truncate">
                {isBandTech ? <bdi dir="ltr">{bandTitle}</bdi> : bandTitle}
              </div>
            </Tip>
            <Tip
              as="div"
              className="mt-1 block"
              title={t("tipHealthBarTitle")}
              body={t("tipHealthBarBody")}
              detail={t("tipHealthBarDetail")}
            >
              <div className="h-1.5 w-full overflow-hidden rounded-full bg-[var(--bg-bar-track)]">
                <div
                  className="h-full rounded-full transition-all duration-500 ease-out"
                  style={{
                    width: `${offline ? 0 : rf?.health_pct ?? 0}%`,
                    backgroundColor: barColor,
                    boxShadow: offline ? "none" : `0 0 10px ${barColor}66`,
                  }}
                />
              </div>
            </Tip>
          </div>

          <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5 font-mono-num text-[10.5px] text-[var(--text-muted)]">
            {telemetry?.status === "auth_required" ? (
              <Tip title={t("tipConfigLoginTitle")} body={t("tipConfigLoginBody")}>
                <button
                  type="button"
                  onClick={onOpenSettings}
                  className="inline-flex items-center gap-1 rounded-md border border-[#d29922]/35 bg-[#d29922]/10 px-2 py-0.5 font-sans text-[10.5px] font-semibold text-[var(--text-warn)] hover:bg-[#d29922]/20 cursor-pointer"
                >
                  <KeyRound className="h-3 w-3" />
                  {t("configureLogin")}
                </button>
              </Tip>
            ) : telemetry?.status === "offline" ? (
              <Tip
                title={t("modemOffline")}
                body={telemetry.error_msg || t("unreachable")}
                className="inline-flex min-w-0 max-w-full"
              >
                <span dir="ltr" className="truncate text-[var(--text-danger)]">
                  {telemetry.error_msg}
                </span>
              </Tip>
            ) : (
              <div dir="ltr" className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
                <Tip title={t("tipRsrpTitle")} body={t("tipRsrpBody")} detail={t("tipRsrpDetail")}>
                  <span className="whitespace-nowrap">
                    RSRP <strong className="text-[var(--text-secondary)]">{rsrpS}</strong>
                  </span>
                </Tip>
                <Tip title={t("tipRsrqTitle")} body={t("tipRsrqBody")} detail={t("tipRsrqDetail")}>
                  <span className="whitespace-nowrap">
                    RSRQ <strong className="text-[var(--text-secondary)]">{rsrqS.replace(" dB", "")}</strong>
                  </span>
                </Tip>
                <Tip
                  title={t("tipSinrTitle")}
                  body={t("tipSinrBody")}
                  detail={`${t("tipSinrDetail")}${rf?.sinr_source ? `\nSource: ${rf.sinr_source}` : ""}`}
                >
                  <span className="whitespace-nowrap">
                    SINR{" "}
                    <strong
                      className={
                        rf?.sinr_db == null
                          ? "text-[var(--text-secondary)]"
                          : rf.sinr_db >= 10
                            ? "text-[var(--text-success)]"
                            : rf.sinr_db >= 0
                              ? "text-[var(--text-warn)]"
                              : "text-[var(--text-danger)]"
                      }
                    >
                      {sinrS}
                    </strong>
                  </span>
                </Tip>
                {rf?.cqi != null && (
                  <Tip title={t("tipCqiTitle")} body={t("tipCqiBody")} detail={t("tipCqiDetail")}>
                    <span className="whitespace-nowrap">
                      CQI <strong className="text-[var(--text-secondary)]">{rf.cqi}</strong>
                    </span>
                  </Tip>
                )}
              </div>
            )}
          </div>
        </section>
      );
    }

    if (id === "mode_lock") {
      return (
        <section
          key={id}
          ref={registerItem(id)}
          data-card-id={id}
          className={`group/card glass-card rounded-xl px-3 py-2 flex flex-col justify-between gap-1.5 min-w-0 ${cardStateCls(id)}`}
        >
          <div className="flex items-center justify-between gap-1">
            <Tip title={t("tipRatModeTitle")} body={t("tipRatModeBody")}>
              <span className="flex items-center gap-1.5 text-[10px] font-bold tracking-wider text-[var(--text-muted)] uppercase truncate">
                <Lock className="h-3 w-3 shrink-0 text-[var(--text-purple)]" />
                <span className="truncate">{t("cardModeLock")}</span>
              </span>
            </Tip>
            {chrome}
          </div>
          <Tip
            as="div"
            className="block min-w-0"
            title={t("tipRatModeTitle")}
            body={t("tipRatModeBody")}
            detail={telemetry && !offline ? `RAT=${telemetry.rat_mode} · Lock=${telemetry.lock_display}` : undefined}
          >
            <div className="text-[14.5px] font-bold tracking-tight text-[var(--text-strong)] truncate">
              {telemetry && !offline ? <BidiText text={ratLabel(telemetry.rat_mode)} /> : "—"}
            </div>
          </Tip>
          <div className="flex items-center justify-between gap-1 text-[10.5px] text-[var(--text-muted)]">
            <Tip
              title={t("tipRatModeTitle")}
              body={t("tipRatModeBody")}
              detail={telemetry && !offline ? `RAT=${telemetry.rat_mode} · Lock=${telemetry.lock_display}` : undefined}
              className="inline-flex min-w-0"
            >
              <span dir="ltr" className="truncate font-mono-num">
                {telemetry && !offline ? telemetry.lock_display : "—"}
              </span>
            </Tip>
            <Tip title={t("tipEndcTitle")} body={t("tipEndcBody")}>
              <span
                dir="ltr"
                className={`shrink-0 rounded px-1.5 py-0.5 text-[9px] font-bold uppercase ${
                  rf?.endc === "1"
                    ? "bg-[#3fb950]/15 text-[var(--text-success)]"
                    : "bg-[var(--bg-chip)] text-[var(--text-dim)]"
                }`}
              >
                5G {rf?.endc === "1" ? "ON" : "OFF"}
              </span>
            </Tip>
          </div>
        </section>
      );
    }

    if (id === "pc_link") {
      return (
        <section
          key={id}
          ref={registerItem(id)}
          data-card-id={id}
          className={`group/card glass-card rounded-xl px-3 py-2 flex flex-col justify-between gap-1.5 min-w-0 ${cardStateCls(id)}`}
        >
          <div className="flex items-center justify-between gap-1.5">
            <Tip title={t("tipPcLinkTitle")} body={t("tipPcLinkBody")} detail={pcDetail}>
              <span className="flex items-center gap-1.5 text-[10px] font-bold tracking-wider text-[var(--text-muted)] uppercase truncate">
                <Laptop className="h-3 w-3 shrink-0 text-[var(--text-success)]" />
                <span className="truncate">
                  <BidiText text={t("cardPcLink")} />
                </span>
              </span>
            </Tip>
            <div className="flex items-center gap-1 shrink-0">
              {pc?.speed && (
                <Tip title={t("tipPcLinkTitle")} body={t("tipPcLinkBody")} detail={pcDetail}>
                  <span dir="ltr" className="font-mono-num text-[10px] text-[var(--text-dim)] shrink-0">
                    {pc.speed}
                  </span>
                </Tip>
              )}
              {chrome}
            </div>
          </div>
          <div className="flex items-center gap-2 min-w-0">
            <Tip title={t("tipPcLinkTitle")} body={t("tipPcLinkBody")} detail={pcDetail} className="inline-flex min-w-0">
              <span dir="ltr" className="text-[13.5px] font-bold tracking-tight text-[var(--text-strong)] truncate">
                {pc?.iface || "—"}
              </span>
            </Tip>
            <Tip title={t("tipPcLinkTitle")} body={t("tipPcLinkBody")} detail={pcDetail}>
              <span dir="ltr" className="shrink-0 rounded-md border border-[var(--border)] bg-[var(--bg-chip)] px-1.5 py-0.5 text-[9px] font-bold tracking-wide text-[var(--text-accent)]">
                {ltype}
              </span>
            </Tip>
            {telemetry?.pc_router_rssi_dbm != null && (
              <Tip title={t("tipRouterRssiTitle")} body={t("tipRouterRssiBody")}>
                <span dir="ltr" className="shrink-0 font-mono-num text-[10.5px] text-[var(--text-muted)]">
                  Rtr {telemetry.pc_router_rssi_dbm.toFixed(0)}dBm
                </span>
              </Tip>
            )}
          </div>
          <Tip title={t("tipAdbPhoneTitle")} body={t("tipAdbPhoneBody")} className="flex min-w-0">
            <div
              className={`flex items-center gap-1.5 truncate text-[10.5px] ${
                phone?.connected ? tempColor : phone?.status_msg ? "text-[var(--text-warn)]" : "text-[var(--text-muted)]"
              }`}
            >
              <Smartphone className="h-3 w-3 shrink-0 opacity-75" />
              <span className="truncate">
                {phone?.connected ? (
                  <>
                    <bdi dir="ltr" className="font-mono-num">
                      {phone.model}
                    </bdi>
                    :{" "}
                    {(() => {
                      const statsStr = [
                        phone.rssi_dbm != null
                          ? `${phone.ssid ? `${phone.ssid} ` : ""}${phone.rssi_dbm}dBm ${phone.speed}`.trim()
                          : "",
                        phone.battery_pct != null ? `${phone.battery_pct}%` : "",
                        phone.temp_c != null ? `${phone.temp_c.toFixed(1)}°C` : "",
                      ]
                        .filter(Boolean)
                        .join(" · ");
                      return statsStr ? (
                        <bdi dir="ltr" className="font-mono-num">
                          {statsStr}
                        </bdi>
                      ) : (
                        t("adbConnected")
                      );
                    })()}
                  </>
                ) : (
                  <>
                    <bdi dir="ltr" className="font-mono-num">
                      ADB
                    </bdi>
                    :{" "}
                    {phone?.status_msg ? (
                      <bdi dir="ltr" className="font-mono-num">
                        {phone.status_msg}
                      </bdi>
                    ) : (
                      t("adbNotConnected")
                    )}
                  </>
                )}
              </span>
            </div>
          </Tip>
        </section>
      );
    }

    return (
      <section
        key={id}
        ref={registerItem(id)}
        data-card-id={id}
        className={`group/card glass-card rounded-xl px-3 py-2 flex flex-col justify-between gap-1.5 min-w-0 ${cardStateCls(id)}`}
      >
        <div className="flex items-center justify-between gap-1">
          <Tip title={t("tipModemWifiTitle")} body={t("tipModemWifiBody")}>
            <span className="flex items-center gap-1.5 text-[10px] font-bold tracking-wider text-[var(--text-muted)] uppercase truncate">
              <Wifi className="h-3 w-3 shrink-0 text-[var(--text-orange)]" />
              <span className="truncate">{t("cardModemWifi")}</span>
            </span>
          </Tip>
          {chrome}
        </div>
        <Tip as="div" className="block min-w-0" title={t("tipWifi2gChTitle")} body={t("tipWifi2gChBody")}>
          <div className="text-[14.5px] font-bold tracking-tight text-[var(--text-strong)] truncate">
            {telemetry && !offline ? (
              telemetry.wifi_2g_channel === "0" ? (
                <>
                  <bdi dir="ltr">2.4G</bdi> {t("autoCh")}
                </>
              ) : (
                <bdi dir="ltr">{`2.4G Ch ${telemetry.wifi_2g_channel}`}</bdi>
              )
            ) : (
              "—"
            )}
          </div>
        </Tip>
        <div className="flex items-center justify-between gap-1 text-[10.5px]">
          <Tip title={t("tipWifi5gTitle")} body={t("tipWifi5gBody")}>
            <span dir="ltr" className={`font-medium ${telemetry?.wifi_5g_state === "UP" ? "text-[var(--text-success)]" : "text-[var(--text-muted)]"}`}>
              5G: {telemetry && !offline ? telemetry.wifi_5g_state : "—"}
            </span>
          </Tip>
          <Tip title={t("tipClientsBtnTitle")} body={t("tipClientsBtnBody")} detail={clientsDetail}>
            <button
              type="button"
              onClick={onOpenClients}
              className="inline-flex items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-chip)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--text-secondary)] transition-colors hover:border-[#388bfd]/50 hover:bg-[#1f6feb]/15 hover:text-[var(--text-accent)] cursor-pointer"
            >
              <Users className="h-2.5 w-2.5" />
              <span dir="ltr" className="font-mono-num">
                {telemetry && !offline ? telemetry.clients.length : "—"}
              </span>
            </button>
          </Tip>
        </div>
      </section>
    );
  };

  return (
    <div
      style={{ gridTemplateColumns: gridTemplate }}
      className="grid shrink-0 gap-2"
    >
      {visibleIds.map(renderCard)}
    </div>
  );
}
