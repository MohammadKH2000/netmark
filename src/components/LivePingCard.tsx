import { useEffect, useMemo, useRef, useState } from "react";
import { Trash2 } from "lucide-react";
import { useI18n } from "../i18n";
import { BidiText } from "../utils/bidi";
import { Tip, getUiZoom } from "./Tooltip";
import { CardChrome } from "./CardChrome";

export interface PingPoint {
  gw: number | null;
  wan: number | null;
}

interface Props {
  points: PingPoint[];
  target: string; // "1.1.1.1" | "secondary"
  secondaryLabel: string;
  secondaryIp: string;
  paused: boolean;
  onChangeTarget: (t: string) => void;
  onClear: () => void;
  onDragStart?: (e: React.PointerEvent) => void;
  onHide?: () => void;
  dragClassName?: string;
}

function stats(arr: (number | null)[]) {
  if (arr.length === 0) return null;
  const vals = arr.filter((v): v is number => v != null);
  const loss = ((arr.length - vals.length) / arr.length) * 100;
  const last = arr[arr.length - 1];
  if (vals.length === 0) return { last, avg: null, jit: null, loss };
  const avg = vals.reduce((a, b) => a + b, 0) / vals.length;
  let jit: number | null = null;
  if (vals.length >= 2) {
    let sum = 0;
    for (let i = 1; i < vals.length; i++) sum += Math.abs(vals[i] - vals[i - 1]);
    jit = sum / (vals.length - 1);
  }
  return { last, avg, jit, loss };
}

export function LivePingCard({
  points,
  target,
  secondaryLabel,
  secondaryIp,
  paused,
  onChangeTarget,
  onClear,
  onDragStart,
  onHide,
  dragClassName = "",
}: Props) {
  const { t, dir } = useI18n();
  const [hoverIdx, setHoverIdx] = useState<number | null>(null);
  const containerRef = useRef<HTMLDivElement>(null);
  const [chartW, setChartW] = useState(860);

  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    const ro = new ResizeObserver((entries) => {
      const w = Math.round(entries[0]?.contentRect.width ?? 0);
      if (w >= 200) setChartW(w);
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const maxPoints = 60;
  const W = chartW;
  const H = 66;
  const padL = 8;
  const padR = 52;
  const padT = 10;
  const padB = 8;
  const plotW = Math.max(100, W - padL - padR);
  const plotH = H - padT - padB;

  const yMax = useMemo(() => {
    const vals: number[] = [];
    for (const p of points) {
      if (p.gw != null) vals.push(p.gw);
      if (p.wan != null) vals.push(p.wan);
    }
    if (vals.length === 0) return 60;
    vals.sort((a, b) => a - b);
    const p95 = vals[Math.min(vals.length - 1, Math.max(0, Math.ceil(0.95 * vals.length) - 1))];
    const maxV = vals[vals.length - 1];
    if (maxV > Math.max(120, p95 * 2.2)) return Math.max(60, Math.round(p95 * 1.45));
    return Math.max(60, Math.round(maxV * 1.18));
  }, [points]);

  const gwStats = useMemo(() => stats(points.map((p) => p.gw)), [points]);
  const wanStats = useMemo(() => stats(points.map((p) => p.wan)), [points]);
  const secDisplay = secondaryLabel.trim() || secondaryIp || "8.8.8.8";
  const isPrimary = target === "1.1.1.1";
  const shortTarget = isPrimary ? "1.1.1.1" : secDisplay;

  const step = plotW / Math.max(1, maxPoints - 1);
  const xOffset = padL + (maxPoints - points.length) * step;

  const buildPaths = (series: (number | null)[]) => {
    let line = "";
    const areas: string[] = [];
    let segStartX = 0;
    let segLastX = 0;
    let segPath = "";
    let started = false;
    const baseY = padT + plotH;

    series.forEach((val, i) => {
      if (val == null) {
        if (started) {
          areas.push(`${segPath} L ${segLastX.toFixed(1)} ${baseY} L ${segStartX.toFixed(1)} ${baseY} Z`);
          started = false;
        }
        return;
      }
      const x = xOffset + i * step;
      const y = padT + plotH * (1 - Math.min(val, yMax) / yMax);
      if (!started) {
        const pt = `M ${x.toFixed(1)} ${y.toFixed(1)}`;
        line += ` ${pt}`;
        segPath = pt;
        segStartX = x;
        started = true;
      } else {
        const pt = ` L ${x.toFixed(1)} ${y.toFixed(1)}`;
        line += pt;
        segPath += pt;
      }
      segLastX = x;
    });

    if (started && segLastX > segStartX) {
      areas.push(`${segPath} L ${segLastX.toFixed(1)} ${baseY} L ${segStartX.toFixed(1)} ${baseY} Z`);
    }
    return { line: line.trim(), areas };
  };

  const gwPaths = buildPaths(points.map((p) => p.gw));
  const wanPaths = buildPaths(points.map((p) => p.wan));

  const onMouseMove = (e: React.MouseEvent<SVGSVGElement>) => {
    if (points.length === 0) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const xSvg = (e.clientX - rect.left) / getUiZoom();
    const idx = Math.round((xSvg - xOffset) / step);
    if (idx >= 0 && idx < points.length) setHoverIdx(idx);
    else setHoverIdx(null);
  };

  const hovered = hoverIdx != null ? points[hoverIdx] : null;
  const hoverLeftSide = hoverIdx != null && xOffset + hoverIdx * step > padL + plotW * 0.55;

  const lastPt = points.length > 0 ? points[points.length - 1] : null;
  const lastX = xOffset + (points.length - 1) * step;

  return (
    <section className={`group/card glass-card shrink-0 rounded-xl px-3 py-2 flex flex-col gap-1.5 ${dragClassName}`}>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-x-3 gap-y-1 min-w-0 text-[11px]">
          <span className="text-[10px] font-bold tracking-wider text-[var(--text-muted)] uppercase font-sans shrink-0">
            <BidiText text={t("liveLatency")} />
          </span>
          <Tip title={t("tipPingGwTitle")} body={t("tipPingGwBody")}>
            <span dir="ltr" className="flex items-center gap-1.5 font-mono-num whitespace-nowrap">
              <span className="h-2 w-2 rounded-sm bg-[#58a6ff]" />
              <span className="text-[var(--text-muted)]">GW</span>
              <strong className={gwStats?.last == null && gwStats ? "text-[var(--text-danger)]" : "text-[var(--text-primary)]"}>
                {!gwStats ? "—" : gwStats.last == null ? <bdi>{t("drop")}</bdi> : `${gwStats.last}ms`}
              </strong>
              {gwStats && (
                <span className="text-[var(--text-dim)]">
                  {gwStats.avg != null ? `${t("avgShort")} ${gwStats.avg.toFixed(1)} · ` : ""}
                  {gwStats.loss.toFixed(0)}%
                </span>
              )}
            </span>
          </Tip>
          <span className="text-[var(--divider)]">|</span>
          <Tip
            title={t("tipPingWanTitle")}
            body={t("tipPingWanBody")}
            detail={isPrimary ? "1.1.1.1" : `${secDisplay} (${secondaryIp})`}
          >
            <span dir="ltr" className="flex items-center gap-1.5 font-mono-num whitespace-nowrap">
              <span className="h-2 w-2 rounded-sm bg-[#f0883e]" />
              <span className="text-[var(--text-muted)]">
                <bdi>{shortTarget}</bdi>
              </span>
              <strong className={wanStats?.last == null && wanStats ? "text-[var(--text-danger)]" : "text-[var(--text-primary)]"}>
                {!wanStats ? "—" : wanStats.last == null ? <bdi>{t("drop")}</bdi> : `${wanStats.last}ms`}
              </strong>
              {wanStats && (
                <span className="text-[var(--text-dim)]">
                  {wanStats.avg != null
                    ? `${t("avgShort")} ${wanStats.avg.toFixed(1)}${wanStats.jit != null ? ` · ${t("jitShort")} ${wanStats.jit.toFixed(1)}` : ""} · `
                    : ""}
                  {wanStats.loss.toFixed(0)}%
                </span>
              )}
            </span>
          </Tip>
          {paused && (
            <Tip title={t("tipPingPausedTitle")} body={t("tipPingPausedBody")}>
              <span className="rounded bg-[#d29922]/15 px-1.5 py-0.5 text-[10px] font-semibold text-[var(--text-warn)]">
                {t("paused")}
              </span>
            </Tip>
          )}
        </div>

        <div className="flex items-center gap-1.5 shrink-0">
          <Tip
            title={t("tipPingTargetTitle")}
            body={t("tipPingTargetBody")}
            detail={`Primary: 1.1.1.1 · Secondary: ${secDisplay} (${secondaryIp})`}
          >
            <div dir="ltr" className="flex rounded-lg border border-[var(--border)] bg-[var(--bg-inset)] p-0.5 text-[10px] font-semibold">
              {[
                { key: "1.1.1.1", label: "1.1.1.1" },
                { key: "secondary", label: secDisplay },
              ].map((opt) => (
                <button
                  key={opt.key}
                  type="button"
                  onClick={() => onChangeTarget(opt.key)}
                  className={`rounded-md px-2 py-0.5 transition-colors cursor-pointer ${
                    (opt.key === "1.1.1.1" ? isPrimary : !isPrimary)
                      ? "bg-[#1f6feb] text-white"
                      : "text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                  }`}
                >
                  <bdi>{opt.label}</bdi>
                </button>
              ))}
            </div>
          </Tip>
          <Tip title={t("tipClearSamplesTitle")} body={t("tipClearSamplesBody")}>
            <button
              type="button"
              onClick={onClear}
              aria-label={t("clearSamples")}
              className="flex items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-chip)] px-2 py-1 text-[10px] font-medium text-[var(--text-muted)] hover:text-[var(--text-strong)] cursor-pointer"
            >
              <Trash2 className="h-3 w-3" />
            </button>
          </Tip>
          <CardChrome onDragStart={onDragStart} onHide={onHide} />
        </div>
      </div>

      <div ref={containerRef} dir="ltr" className="relative overflow-hidden rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-chart)]">
        <svg
          width={W}
          height={H}
          viewBox={`0 0 ${W} ${H}`}
          className="h-[66px] w-full block"
          onMouseMove={onMouseMove}
          onMouseLeave={() => setHoverIdx(null)}
        >
          <defs>
            <linearGradient id="gwAreaGrad" x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stopColor="#58a6ff" stopOpacity="0.16" />
              <stop offset="100%" stopColor="#58a6ff" stopOpacity="0" />
            </linearGradient>
            <linearGradient id="wanAreaGrad" x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stopColor="#f0883e" stopOpacity="0.16" />
              <stop offset="100%" stopColor="#f0883e" stopOpacity="0" />
            </linearGradient>
          </defs>

          {[0, 0.5, 1].map((frac) => (
            <line
              key={frac}
              x1={padL}
              x2={padL + plotW}
              y1={padT + plotH * frac}
              y2={padT + plotH * frac}
              stroke="var(--grid-line)"
              strokeDasharray="3 4"
            />
          ))}
          <text x={W - padR + 6} y={padT + 4} fill="var(--text-dim)" fontSize="9" fontFamily="Cascadia Mono, Consolas, monospace">
            {yMax}ms
          </text>
          <text x={W - padR + 6} y={padT + plotH * 0.5 + 3} fill="var(--text-dim)" fontSize="9" fontFamily="Cascadia Mono, Consolas, monospace">
            {Math.round(yMax / 2)}ms
          </text>
          <text x={W - padR + 6} y={padT + plotH + 3} fill="var(--text-dim)" fontSize="9" fontFamily="Cascadia Mono, Consolas, monospace">
            0ms
          </text>

          {points.length > 0 && (
            <>
              {wanPaths.areas.map((d, idx) => (
                <path key={`wa${idx}`} d={d} fill="url(#wanAreaGrad)" />
              ))}
              {gwPaths.areas.map((d, idx) => (
                <path key={`ga${idx}`} d={d} fill="url(#gwAreaGrad)" />
              ))}
              <path d={wanPaths.line} fill="none" stroke="#f0883e" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round" />
              <path d={gwPaths.line} fill="none" stroke="#58a6ff" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round" />

              {points.map((pt, i) => {
                const x = xOffset + i * step;
                const nodes = [];
                if (pt.wan == null) {
                  nodes.push(<circle key={`wd${i}`} cx={x} cy={padT} r={2.8} fill="#f85149" stroke="#f0883e" strokeWidth={1} />);
                } else {
                  if (pt.wan > yMax) {
                    nodes.push(<rect key={`wc${i}`} x={x - 2.5} y={padT - 6} width={5} height={3} rx={1} fill="#f0883e" />);
                  }
                  const isolated = (i === 0 || points[i - 1].wan == null) && (i === points.length - 1 || points[i + 1].wan == null);
                  if (isolated) {
                    const y = padT + plotH * (1 - Math.min(pt.wan, yMax) / yMax);
                    nodes.push(<circle key={`wi${i}`} cx={x} cy={y} r={2.3} fill="#f0883e" />);
                  }
                }
                if (pt.gw == null) {
                  nodes.push(<circle key={`gd${i}`} cx={x} cy={H - padB} r={2.8} fill="#f85149" stroke="#58a6ff" strokeWidth={1} />);
                } else {
                  if (pt.gw > yMax) {
                    nodes.push(<rect key={`gc${i}`} x={x - 2.5} y={padT - 2.5} width={5} height={3} rx={1} fill="#58a6ff" />);
                  }
                  const isolated = (i === 0 || points[i - 1].gw == null) && (i === points.length - 1 || points[i + 1].gw == null);
                  if (isolated) {
                    const y = padT + plotH * (1 - Math.min(pt.gw, yMax) / yMax);
                    nodes.push(<circle key={`gi${i}`} cx={x} cy={y} r={2.3} fill="#58a6ff" />);
                  }
                }
                return nodes;
              })}

              {!paused && lastPt?.wan != null && (
                <circle
                  cx={lastX}
                  cy={padT + plotH * (1 - Math.min(lastPt.wan, yMax) / yMax)}
                  r={3}
                  fill="#f0883e"
                  className="animate-pulse"
                />
              )}
              {!paused && lastPt?.gw != null && (
                <circle
                  cx={lastX}
                  cy={padT + plotH * (1 - Math.min(lastPt.gw, yMax) / yMax)}
                  r={3}
                  fill="#58a6ff"
                  className="animate-pulse"
                />
              )}

              {hoverIdx != null && (
                <line
                  x1={xOffset + hoverIdx * step}
                  x2={xOffset + hoverIdx * step}
                  y1={padT - 2}
                  y2={H - padB + 2}
                  stroke="var(--crosshair)"
                  strokeDasharray="2 2"
                />
              )}
            </>
          )}
        </svg>

        {points.length === 0 && (
          <div
            dir={dir}
            className="pointer-events-none absolute inset-0 flex items-center justify-center pe-12 text-[11px] text-[var(--text-dim)]"
          >
            <BidiText text={t("waitingPing")} />
          </div>
        )}

        {hovered && hoverIdx != null && (
          <div
            className={`pointer-events-none absolute top-1.5 rounded-md border border-[var(--border)] bg-[var(--bg-popover)] px-2 py-0.5 font-mono-num text-[10px] text-[var(--text-primary)] shadow-lg ${
              hoverLeftSide ? "left-2.5" : "right-14"
            }`}
          >
            #{hoverIdx + 1} · GW:{" "}
            <span className={hovered.gw == null ? "text-[var(--text-danger)]" : "text-[var(--text-accent-icon)]"}>
              {hovered.gw == null ? <bdi>{t("drop")}</bdi> : `${hovered.gw}ms`}
            </span>{" "}
            · <bdi>{shortTarget}</bdi>:{" "}
            <span className={hovered.wan == null ? "text-[var(--text-danger)]" : "text-[var(--text-orange)]"}>
              {hovered.wan == null ? <bdi>{t("drop")}</bdi> : `${hovered.wan}ms`}
            </span>
          </div>
        )}
      </div>
    </section>
  );
}
