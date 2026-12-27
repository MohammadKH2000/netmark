import { useEffect, useRef, useState } from "react";
import { Copy, Check, Trash2, Terminal, ArrowDown } from "lucide-react";
import { useI18n } from "../i18n";
import { BidiText } from "../utils/bidi";
import { Tip } from "./Tooltip";
import { CardChrome } from "./CardChrome";

export interface LogEntry {
  id: number;
  text: string;
}

interface Props {
  lines: LogEntry[];
  onClear: () => void;
  onDragStart?: (e: React.PointerEvent) => void;
  onHide?: () => void;
  dragClassName?: string;
}

const ERR_RE = /\[ERROR\]|\bfail(?:ed|ure)?\b/i;
const ZERO_FAIL_RE = /\b0\s+fail(?:ed|ures)?\b/i;
const TS_RE = /^(\[\d{2}:\d{2}:\d{2}\])(\s*.*)$/;

function lineClass(line: string): string {
  if (line.includes("[ERROR]") || (ERR_RE.test(line) && !ZERO_FAIL_RE.test(line))) {
    return "text-[var(--text-danger)]";
  }
  if (line.includes("[WARN]") || line.includes("[warn]")) return "text-[var(--text-warn)]";
  if (line.includes("[OK]") || line.includes("[ROLLBACK]")) return "text-[var(--text-success)]";
  if (line.includes("===")) return "text-[var(--text-accent)] font-semibold";
  return "text-[var(--text-log)]";
}

export function LogConsole({ lines, onClear, onDragStart, onHide, dragClassName = "" }: Props) {
  const { t, dir } = useI18n();
  const ref = useRef<HTMLDivElement>(null);
  const pinnedRef = useRef(true);
  const [showJump, setShowJump] = useState(false);
  const [copied, setCopied] = useState(false);
  const copyTimerRef = useRef<number | null>(null);

  useEffect(() => {
    const el = ref.current;
    if (el && pinnedRef.current) {
      el.scrollTop = el.scrollHeight;
    }
  }, [lines]);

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
    setShowJump(!atBottom && lines.length > 0);
  };

  const jumpToLatest = () => {
    const el = ref.current;
    if (!el) return;
    pinnedRef.current = true;
    el.scrollTop = el.scrollHeight;
    setShowJump(false);
  };

  const copyAll = () => {
    if (lines.length === 0) return;
    navigator.clipboard.writeText(lines.map((l) => l.text).join("\n")).catch(() => {});
    setCopied(true);
    if (copyTimerRef.current != null) window.clearTimeout(copyTimerRef.current);
    copyTimerRef.current = window.setTimeout(() => setCopied(false), 1200);
  };

  return (
    <section className={`group/card glass-card relative flex min-h-[180px] flex-1 flex-col rounded-xl overflow-hidden ${dragClassName}`}>
      <div className="flex shrink-0 items-center justify-between border-b border-[var(--border-subtle)] px-3 py-1.5 bg-[var(--bg-chip)]">
        <Tip title={t("tipLogHeaderTitle")} body={t("tipLogHeaderBody")}>
          <span className="flex items-center gap-1.5 text-[10px] font-bold tracking-wider text-[var(--text-muted)] uppercase">
            <Terminal className="h-3 w-3 text-[var(--text-accent-icon)]" />
            {t("liveLog")}
            <span dir="ltr" className="font-mono-num text-[var(--text-dim)]">({lines.length})</span>
          </span>
        </Tip>
        <div className="flex items-center gap-1">
          <Tip title={t("tipLogCopyTitle")} body={t("tipLogCopyBody")}>
            <button
              type="button"
              disabled={lines.length === 0}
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
          <CardChrome onDragStart={onDragStart} onHide={onHide} />
        </div>
      </div>

      {/* Strictly LTR console for log entries; empty state follows UI language direction */}
      <div
        ref={ref}
        dir={lines.length === 0 ? dir : "ltr"}
        onScroll={handleScroll}
        className={`flex-1 overflow-y-auto bg-[var(--bg-console)] px-3 py-2 text-[11.5px] leading-[1.55] select-text ${
          lines.length === 0 ? "text-start" : "font-mono-num text-left"
        }`}
      >
        {lines.length === 0 ? (
          <div className="text-[var(--text-faint)] italic">
            <BidiText text={t("logReady")} />
          </div>
        ) : (
          lines.map((entry) => {
            const m = entry.text.match(TS_RE);
            return (
              <div key={entry.id} className={`whitespace-pre-wrap break-words ${lineClass(entry.text)}`}>
                {m ? (
                  <>
                    <span className="text-[var(--text-ts)]">{m[1]}</span>
                    {m[2]}
                  </>
                ) : (
                  entry.text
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
    </section>
  );
}
