import { useEffect, useMemo, useRef, useState } from "react";
import { Copy, Check, Trash2, Terminal, ArrowDown, ChevronDown, ChevronUp } from "lucide-react";
import { useI18n } from "../i18n";
import { BidiText } from "../utils/bidi";
import { Tip } from "./Tooltip";

export interface LogEntry {
  id: number;
  text: string;
}

interface Props {
  lines: LogEntry[];
  showTechnicalDetails?: boolean;
  collapsible?: boolean;
  defaultCollapsed?: boolean;
  onClear: () => void;
}

const ERR_RE = /\[ERROR\]|\bfail(?:ed|ure)?\b/i;
const ZERO_FAIL_RE = /\b0\s+(?:auth\s+)?fail(?:ed|ures)?\b/i;
const TS_RE = /^(\[\d{2}:\d{2}:\d{2}\])(\s*.*)$/;
const TECH_TAG_RE = /\[tech\]\s*/i;

function lineClass(line: string): string {
  if (line.includes("[ERROR]")) return "text-[var(--text-danger)]";
  if (line.includes("[WARN]") || line.includes("[warn]")) return "text-[var(--text-warn)]";
  if (line.includes("[OK]") || line.includes("[ROLLBACK]")) return "text-[var(--text-success)]";
  if (line.includes("[tech]")) return "text-[var(--text-dim)]";
  if (ERR_RE.test(line) && !ZERO_FAIL_RE.test(line)) {
    return "text-[var(--text-danger)]";
  }
  if (line.includes("===")) return "text-[var(--text-accent)] font-semibold";
  return "text-[var(--text-log)]";
}

export function LogConsole({
  lines,
  showTechnicalDetails = false,
  collapsible = false,
  defaultCollapsed = false,
  onClear,
}: Props) {
  const { t, dir } = useI18n();
  const ref = useRef<HTMLDivElement>(null);
  const pinnedRef = useRef(true);
  const [collapsed, setCollapsed] = useState(collapsible && defaultCollapsed);
  const [showJump, setShowJump] = useState(false);
  const [copied, setCopied] = useState(false);
  const copyTimerRef = useRef<number | null>(null);

  const visibleLines = useMemo(() => {
    if (showTechnicalDetails) {
      return lines.map((l) => ({ ...l, display: l.text.replace(TECH_TAG_RE, "[diag] ") }));
    }
    return lines
      .filter((l) => !TECH_TAG_RE.test(l.text))
      .map((l) => ({ ...l, display: l.text }));
  }, [lines, showTechnicalDetails]);

  useEffect(() => {
    const el = ref.current;
    if (el && pinnedRef.current && !collapsed) {
      el.scrollTop = el.scrollHeight;
    }
  }, [visibleLines, collapsed]);

  useEffect(() => {
    return () => {
      if (copyTimerRef.current != null) window.clearTimeout(copyTimerRef.current);
    };
  }, []);

  const handleScroll = () => {
    const el = ref.current;
    if (!el) return;
    const dist = el.scrollHeight - el.scrollTop - el.clientHeight;
    const atBottom = dist <= 28;
    pinnedRef.current = atBottom;
    setShowJump(!atBottom && visibleLines.length > 0);
  };

  const jumpToLatest = () => {
    const el = ref.current;
    if (!el) return;
    pinnedRef.current = true;
    el.scrollTop = el.scrollHeight;
    setShowJump(false);
  };

  const copyAll = () => {
    if (visibleLines.length === 0) return;
    navigator.clipboard.writeText(visibleLines.map((l) => l.display).join("\n")).catch(() => {});
    setCopied(true);
    if (copyTimerRef.current != null) window.clearTimeout(copyTimerRef.current);
    copyTimerRef.current = window.setTimeout(() => setCopied(false), 1200);
  };

  return (
    <section
      className={`glass-card relative flex flex-col rounded-xl overflow-hidden shrink-0 ${
        collapsed ? "" : "min-h-[160px] max-h-[260px]"
      }`}
    >
      <div className="flex shrink-0 items-center justify-between border-b border-[var(--border-subtle)] px-3 py-1.5 bg-[var(--bg-chip)]">
        <button
          type="button"
          onClick={() => collapsible && setCollapsed((c) => !c)}
          className={`flex items-center gap-1.5 text-[10.5px] font-bold tracking-wider text-[var(--text-muted)] uppercase ${
            collapsible ? "cursor-pointer hover:text-[var(--text-primary)]" : "cursor-default"
          }`}
        >
          <Terminal className="h-3.5 w-3.5 text-[var(--text-accent-icon)]" />
          <Tip title={t("tipLogHeaderTitle")} body={t("tipLogHeaderBody")}>
            <span>{t("activityDrawer")}</span>
          </Tip>
          <span dir="ltr" className="font-mono-num text-[var(--text-dim)]">
            ({visibleLines.length})
          </span>
          {collapsible &&
            (collapsed ? (
              <ChevronDown className="h-3.5 w-3.5 ms-1" />
            ) : (
              <ChevronUp className="h-3.5 w-3.5 ms-1" />
            ))}
        </button>

        <div className="flex items-center gap-1">
          {!collapsed && (
            <>
              <Tip title={t("tipLogCopyTitle")} body={t("tipLogCopyBody")}>
                <button
                  type="button"
                  disabled={visibleLines.length === 0}
                  onClick={copyAll}
                  className="flex items-center gap-1 rounded px-2 py-0.5 text-[10px] font-medium text-[var(--text-muted)] hover:bg-[var(--bg-chip-hover)] hover:text-[var(--text-primary)] disabled:opacity-40 disabled:cursor-not-allowed cursor-pointer"
                >
                  {copied ? <Check className="h-3 w-3 text-[var(--text-success)]" /> : <Copy className="h-3 w-3" />}
                  {copied ? t("copied") : t("copy")}
                </button>
              </Tip>
              <Tip title={t("tipLogClearTitle")} body={t("tipLogClearBody")}>
                <button
                  type="button"
                  disabled={lines.length === 0}
                  onClick={() => {
                    pinnedRef.current = true;
                    setShowJump(false);
                    onClear();
                  }}
                  className="flex items-center gap-1 rounded px-2 py-0.5 text-[10px] font-medium text-[var(--text-muted)] hover:bg-[var(--bg-chip-hover)] hover:text-[var(--text-primary)] disabled:opacity-40 disabled:cursor-not-allowed cursor-pointer"
                >
                  <Trash2 className="h-3 w-3" />
                  {t("clear")}
                </button>
              </Tip>
            </>
          )}
          {collapsible && (
            <button
              type="button"
              onClick={() => setCollapsed((c) => !c)}
              className="rounded px-2 py-0.5 text-[10px] font-medium text-[var(--text-accent)] hover:bg-[var(--bg-chip-hover)] cursor-pointer"
            >
              {collapsed ? t("expandLog") : t("collapseLog")}
            </button>
          )}
        </div>
      </div>

      {!collapsed && (
        <>
          <div
            ref={ref}
            dir={visibleLines.length === 0 ? dir : "ltr"}
            onScroll={handleScroll}
            className={`flex-1 overflow-y-auto bg-[var(--bg-console)] px-3 py-2 text-[11.5px] leading-[1.55] select-text ${
              visibleLines.length === 0 ? "text-start" : "font-mono-num text-left"
            }`}
          >
            {visibleLines.length === 0 ? (
              <div className="text-[var(--text-faint)] italic">
                <BidiText text={t("logReady")} />
              </div>
            ) : (
              visibleLines.map((entry) => {
                const m = entry.display.match(TS_RE);
                return (
                  <div key={entry.id} className={`whitespace-pre-wrap break-words ${lineClass(entry.text)}`}>
                    {m ? (
                      <>
                        <span className="text-[var(--text-ts)]">{m[1]}</span>
                        {m[2]}
                      </>
                    ) : (
                      entry.display
                    )}
                  </div>
                );
              })
            )}
          </div>

          {showJump && (
            <button
              type="button"
              onClick={jumpToLatest}
              className="animate-slide-down absolute bottom-3 end-4 flex items-center gap-1 rounded-full border border-[#388bfd]/50 bg-[#1f6feb] px-2.5 py-1 text-[10px] font-semibold text-white shadow-lg hover:bg-[#388bfd] cursor-pointer"
            >
              {t("jumpLatest")}
              <ArrowDown className="h-3 w-3" />
            </button>
          )}
        </>
      )}
    </section>
  );
}
