import { useState } from "react";
import { RefreshCw, Radio, CheckCircle2 } from "lucide-react";
import type { ChannelBucket, ChannelMapData } from "../types";
import { useI18n } from "../i18n";
import { BidiText } from "../utils/bidi";
import { Tip } from "./Tooltip";

interface Props {
  data: ChannelMapData | null;
  connected: boolean;
  scanning: boolean;
  onRescan: () => void;
}

function BandChart({
  buckets,
  is2g,
  label,
  currentLabel,
  recommendedLabel,
  neighborsLabel,
  overlapLabel,
}: {
  buckets: ChannelBucket[];
  is2g: boolean;
  label: string;
  currentLabel: string;
  recommendedLabel: string;
  neighborsLabel: string;
  overlapLabel: string;
}) {
  if (buckets.length === 0) return null;

  const maxLoad = Math.max(
    3,
    ...buckets.map((b) => Math.max(b.ap_count, is2g ? b.overlap_pressure : b.ap_count)),
  );
  const W = Math.max(460, buckets.length * 42);
  const H = 132;
  const padL = 18;
  const padR = 18;
  const padT = 22;
  const padB = 34;
  const plotW = W - padL - padR;
  const plotH = H - padT - padB;
  const slotW = plotW / buckets.length;
  const barW = Math.min(28, slotW * 0.62);

  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex items-center justify-between gap-2 text-[10.5px] text-[var(--text-muted)]">
        <span className="font-semibold text-[var(--text-secondary)]">
          <BidiText text={label} />
        </span>
        <div className="flex flex-wrap items-center gap-2.5 text-[10px]">
          <span className="inline-flex items-center gap-1">
            <span className="h-2 w-2 rounded-sm bg-[#388bfd]" />
            {currentLabel}
          </span>
          <span className="inline-flex items-center gap-1">
            <span className="h-2 w-2 rounded-sm bg-[#3fb950]" />
            {recommendedLabel}
          </span>
          <span className="inline-flex items-center gap-1">
            <span className="h-2 w-2 rounded-sm bg-[#d29922]" />
            <span className="h-2 w-2 rounded-sm bg-[#f85149] -ms-0.5" />
            {neighborsLabel}
          </span>
          {is2g && (
            <span className="inline-flex items-center gap-1">
              <span className="h-2 w-2 rounded-sm bg-[#d29922]/30 border border-[#d29922]/50" />
              {overlapLabel}
            </span>
          )}
        </div>
      </div>

      <div dir="ltr" className="overflow-x-auto rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-chart)] px-1 py-1">
        <svg viewBox={`0 0 ${W} ${H}`} className="w-full h-[132px] min-w-[400px] block">
          {/* Baseline grid */}
          {[0, 0.5, 1].map((frac) => (
            <line
              key={frac}
              x1={padL}
              x2={W - padR}
              y1={padT + plotH * frac}
              y2={padT + plotH * frac}
              stroke="var(--grid-line)"
              strokeDasharray="3 4"
            />
          ))}

          {buckets.map((b, i) => {
            const cx = padL + i * slotW + slotW / 2;
            const x = cx - barW / 2;
            const load = is2g ? b.overlap_pressure : b.ap_count;
            const apH = b.ap_count > 0 ? Math.max(8, (b.ap_count / maxLoad) * plotH) : 0;
            const ovH = is2g && b.overlap_pressure > b.ap_count
              ? Math.max(4, (load / maxLoad) * plotH)
              : 0;

            const fill = b.is_current
              ? "#388bfd"
              : b.is_recommended
                ? "#3fb950"
                : b.ap_count >= 3
                  ? "#f85149"
                  : b.ap_count >= 1
                    ? "#d29922"
                    : "var(--border-strong)";

            return (
              <g key={b.channel}>
                <title>
                  {[
                    `Ch ${b.channel} (${b.band})`,
                    b.is_current ? currentLabel : "",
                    b.is_recommended ? recommendedLabel : "",
                    `APs: ${b.ap_count}`,
                    is2g ? `${overlapLabel}: ${b.overlap_pressure}` : "",
                    b.peak_signal_pct != null ? `Peak: ${b.peak_signal_pct}%` : "",
                    b.max_util_pct != null ? `Util: ${b.max_util_pct}%` : "",
                  ]
                    .filter(Boolean)
                    .join(" · ")}
                </title>
                {/* Soft overlap pressure bar (2.4 GHz) */}
                {ovH > 0 && (
                  <rect
                    x={x}
                    y={padT + plotH - ovH}
                    width={barW}
                    height={ovH}
                    rx={4}
                    fill={fill}
                    opacity={0.22}
                  />
                )}
                {/* Primary AP count bar */}
                {apH > 0 ? (
                  <rect
                    x={x}
                    y={padT + plotH - apH}
                    width={barW}
                    height={apH}
                    rx={4}
                    fill={fill}
                    opacity={b.is_current || b.is_recommended ? 0.95 : 0.78}
                  />
                ) : (
                  <rect
                    x={x + 2}
                    y={padT + plotH - 4}
                    width={barW - 4}
                    height={4}
                    rx={2}
                    fill={b.is_current ? "#388bfd" : b.is_recommended ? "#3fb950" : "var(--bg-bar-track)"}
                  />
                )}

                {/* Highlight marker dot above bar */}
                {(b.is_current || b.is_recommended) && (
                  <circle
                    cx={cx}
                    cy={Math.max(8, padT + plotH - Math.max(apH, ovH, 6) - 8)}
                    r={3.5}
                    fill={b.is_current ? "#388bfd" : "#3fb950"}
                  />
                )}

                {/* AP count label */}
                {b.ap_count > 0 && (
                  <text
                    x={cx}
                    y={Math.max(18, padT + plotH - apH - 3)}
                    textAnchor="middle"
                    fontSize="9"
                    fill="var(--text-secondary)"
                    fontFamily="Cascadia Mono, Consolas, monospace"
                  >
                    {b.ap_count}
                  </text>
                )}

                {/* Channel number */}
                <text
                  x={cx}
                  y={H - 16}
                  textAnchor="middle"
                  fontSize={is2g && b.is_primary_2g ? "11" : "10"}
                  fontWeight={b.is_current || b.is_recommended || (is2g && b.is_primary_2g) ? "700" : "400"}
                  fill={
                    b.is_current
                      ? "#388bfd"
                      : b.is_recommended
                        ? "#3fb950"
                        : is2g && b.is_primary_2g
                          ? "var(--text-primary)"
                          : "var(--text-dim)"
                  }
                  fontFamily="Cascadia Mono, Consolas, monospace"
                >
                  {b.channel}
                </text>

                {/* Primary 1/6/11 pill underline */}
                {is2g && b.is_primary_2g && (
                  <rect
                    x={cx - 8}
                    y={H - 11}
                    width={16}
                    height={2.5}
                    rx={1}
                    fill={b.is_current ? "#388bfd" : b.is_recommended ? "#3fb950" : "var(--text-dim)"}
                    opacity={0.7}
                  />
                )}
              </g>
            );
          })}
        </svg>
      </div>
    </div>
  );
}

export function ChannelMapCard({ data, connected, scanning, onRescan }: Props) {
  const { t } = useI18n();
  const [pickedBand, setPickedBand] = useState<"2g" | "5g" | null>(null);
  const autoBand: "2g" | "5g" = data?.current_band?.includes("5") ? "5g" : "2g";
  const bandView = pickedBand ?? autoBand;
  const setBandView = (b: "2g" | "5g") => setPickedBand(b);

  const recommended = bandView === "2g" ? data?.recommended_2g ?? [] : data?.recommended_5g ?? [];

  return (
    <section className="glass-card rounded-xl p-3 flex flex-col gap-2.5 shrink-0">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2 min-w-0">
          <Radio className="h-3.5 w-3.5 text-[var(--text-accent-icon)] shrink-0" />
          <span className="text-[11px] font-bold tracking-wider uppercase text-[var(--text-strong)]">
            <BidiText text={t("channelMapTitle")} />
          </span>
          {data && data.scan_available && (
            <span className="font-mono-num text-[10.5px] text-[var(--text-muted)]">
              (<bdi dir="ltr">{data.neighbor_count}</bdi> {t("nearbyNetworks")})
            </span>
          )}
        </div>

        <div className="flex items-center gap-1.5">
          <div className="flex rounded-lg border border-[var(--border)] bg-[var(--bg-inset)] p-0.5 text-[10.5px] font-semibold">
            {(["2g", "5g"] as const).map((b) => (
              <button
                key={b}
                type="button"
                onClick={() => setBandView(b)}
                className={`rounded-md px-2.5 py-0.5 transition-colors cursor-pointer ${
                  bandView === b
                    ? "bg-[#1f6feb] text-white"
                    : "text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                }`}
              >
                {b === "2g" ? t("band2g") : t("band5g")}
              </button>
            ))}
          </div>

          <button
            type="button"
            disabled={scanning}
            onClick={onRescan}
            className="flex items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--bg-btn)] px-2.5 py-1 text-[11px] font-semibold text-[var(--text-primary)] hover:bg-[var(--bg-btn-hover)] disabled:opacity-45 cursor-pointer"
          >
            <RefreshCw className={`h-3 w-3 ${scanning ? "animate-spin" : ""}`} />
            {scanning ? t("scanning") : t("rescanChannels")}
          </button>
        </div>
      </div>

      {!connected ? (
        <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-chart)] px-4 py-6 text-center text-[12px] text-[var(--text-muted)]">
          <BidiText text={t("wifiDisconnected")} />
        </div>
      ) : !data ? (
        <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-chart)] px-4 py-6 text-center text-[12px] text-[var(--text-muted)]">
          <BidiText text={t("noScanYet")} />
        </div>
      ) : !data.scan_available ? (
        <div className="rounded-lg border border-[#d29922]/30 bg-[#d29922]/10 px-4 py-5 text-center text-[12px] text-[var(--text-warn)]">
          <BidiText text={t("chMapScanMissing")} />
        </div>
      ) : (
        <>
          <BandChart
            buckets={bandView === "2g" ? data.band_2g : data.band_5g}
            is2g={bandView === "2g"}
            label={bandView === "2g" ? t("band2g") : t("band5g")}
            currentLabel={t("legendCurrent")}
            recommendedLabel={t("legendRecommended")}
            neighborsLabel={t("legendNeighbors")}
            overlapLabel={t("legendOverlap")}
          />

          <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] text-[var(--text-muted)]">
            <div className="flex flex-wrap items-center gap-3">
              {recommended.length > 0 && (
                <span>
                  {t("recommendedChannels")}:{" "}
                  <bdi dir="ltr" className="font-mono-num font-semibold text-[var(--text-success)]">
                    {recommended.join(", ")}
                  </bdi>
                </span>
              )}
              {data.current_channel != null && recommended[0] === data.current_channel && (
                <span className="inline-flex items-center gap-1 rounded-full border border-[#3fb950]/35 bg-[#3fb950]/12 px-2 py-0.5 text-[10px] font-semibold text-[var(--text-success)]">
                  <CheckCircle2 className="h-3 w-3" />
                  {t("alreadyCleanest")}
                </span>
              )}
              {data.active_util_pct != null && (
                <Tip title={t("activeUtil")} body={t("tipColUtilBody")}>
                  <span className="cursor-help">
                    {t("activeUtil")}:{" "}
                    <bdi dir="ltr" className="font-mono-num font-semibold text-[var(--text-primary)]">
                      {data.active_util_pct}%
                    </bdi>
                  </span>
                </Tip>
              )}
            </div>
            {data.current_channel != null && (
              <span>
                {t("legendCurrent")}:{" "}
                <bdi dir="ltr" className="font-mono-num font-semibold text-[var(--text-accent)]">
                  Ch {data.current_channel} ({data.current_band || "?"})
                </bdi>
              </span>
            )}
          </div>
        </>
      )}
    </section>
  );
}
