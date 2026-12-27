import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useI18n } from "../i18n";
import { BidiText, hasRtlChars } from "../utils/bidi";

export function getUiZoom(): number {
  const z = Number.parseFloat(getComputedStyle(document.documentElement).zoom || "1");
  return Number.isFinite(z) && z > 0.2 ? z : 1;
}

export interface TipProps {
  title?: string;
  body: string;
  detail?: string;
  shortcut?: string;
  delay?: number;
  disabled?: boolean;
  className?: string;
  as?: "span" | "div";
  children: React.ReactNode;
}

/**
 * GPU-Z style contextual hover tooltip rendered in a viewport-clamped portal.
 * Supports LTR/RTL, Light/Dark themes, CSS zoom font scaling, disabled inner
 * controls, keyboard Tab focus, and smart bidi detail blocks.
 */
export function Tip({
  title,
  body,
  detail,
  shortcut,
  delay = 260,
  disabled = false,
  className = "inline-flex items-center",
  as = "span",
  children,
}: TipProps) {
  const { dir } = useI18n();
  const [open, setOpen] = useState(false);
  const [pos, setPos] = useState<{ left: number; top: number; ready: boolean }>({
    left: 0,
    top: 0,
    ready: false,
  });
  const anchorRef = useRef<HTMLElement | null>(null);
  const tipRef = useRef<HTMLDivElement | null>(null);
  const timerRef = useRef<number | null>(null);
  const lastPointerRef = useRef<number>(0);

  const clearTimer = useCallback(() => {
    if (timerRef.current != null) {
      window.clearTimeout(timerRef.current);
      timerRef.current = null;
    }
  }, []);

  const close = useCallback(() => {
    clearTimer();
    setOpen(false);
    setPos({ left: 0, top: 0, ready: false });
  }, [clearTimer]);

  const scheduleOpen = useCallback(
    (ms: number) => {
      if (disabled || !body) return;
      clearTimer();
      timerRef.current = window.setTimeout(() => {
        setOpen(true);
      }, ms);
    },
    [body, clearTimer, disabled],
  );

  useEffect(() => {
    return () => clearTimer();
  }, [clearTimer]);

  useEffect(() => {
    if (!open) return;
    const onScroll = (e: Event) => {
      const tgt = e.target;
      if (
        tgt === document ||
        tgt === window ||
        (tgt instanceof Node && anchorRef.current && tgt.contains(anchorRef.current))
      ) {
        close();
      }
    };
    const onResize = () => close();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") close();
    };
    window.addEventListener("scroll", onScroll, true);
    window.addEventListener("resize", onResize);
    window.addEventListener("keydown", onKey, true);
    return () => {
      window.removeEventListener("scroll", onScroll, true);
      window.removeEventListener("resize", onResize);
      window.removeEventListener("keydown", onKey, true);
    };
  }, [open, close]);

  useLayoutEffect(() => {
    if (!open || !anchorRef.current || !tipRef.current) return;
    const z = getUiZoom();
    const aRect = anchorRef.current.getBoundingClientRect();
    const aLeft = aRect.left / z;
    const aTop = aRect.top / z;
    const aBottom = aRect.bottom / z;
    const aWidth = aRect.width / z;

    // offsetWidth/offsetHeight measure true un-transformed layout size (immune to animate-tip-in scale).
    const tW = tipRef.current.offsetWidth;
    const tH = tipRef.current.offsetHeight;
    const margin = 8;
    const gap = 8;
    const vw = window.innerWidth / z;
    const vh = window.innerHeight / z;

    let left = aLeft + aWidth / 2 - tW / 2;
    left = Math.max(margin, Math.min(left, vw - tW - margin));

    let top = aTop - tH - gap;
    if (top < margin) {
      const below = aBottom + gap;
      if (below + tH <= vh - margin) {
        top = below;
      } else {
        top = Math.max(margin, vh - tH - margin);
      }
    }
    setPos({ left: Math.round(left), top: Math.round(top), ready: true });
  }, [open, title, body, detail, shortcut, dir]);

  const handlers = {
    onMouseEnter: () => scheduleOpen(delay),
    onMouseLeave: close,
    onPointerDown: () => {
      lastPointerRef.current = Date.now();
      close();
    },
    onKeyDownCapture: (e: React.KeyboardEvent) => {
      if (e.key !== "Tab" && e.key !== "Shift") close();
    },
    onFocusCapture: (e: React.FocusEvent) => {
      if (Date.now() - lastPointerRef.current < 300) return;
      if (e.target instanceof HTMLElement && e.target.matches(":focus-visible")) {
        scheduleOpen(120);
      }
    },
    onBlurCapture: close,
  };

  const Tag = as;
  const isRtl = dir === "rtl";
  const detailLines = detail ? detail.split("\n") : [];

  return (
    <>
      <Tag
        ref={(el: HTMLElement | null) => {
          anchorRef.current = el;
        }}
        className={className}
        {...handlers}
      >
        {children}
      </Tag>
      {open &&
        createPortal(
          <div
            ref={tipRef}
            role="tooltip"
            dir={dir}
            style={{
              left: `${pos.left}px`,
              top: `${pos.top}px`,
              visibility: pos.ready ? "visible" : "hidden",
              boxShadow: "var(--popover-shadow)",
            }}
            className="animate-tip-in pointer-events-none fixed z-[100] w-max max-w-[min(340px,calc(100vw-16px))] rounded-xl border border-[var(--border-tip)] bg-[var(--bg-tip)] px-3 py-2 text-start backdrop-blur-md"
          >
            {(title || shortcut) && (
              <div className="mb-1 flex items-center justify-between gap-2.5">
                {title && (
                  <span className="text-[11.5px] font-semibold tracking-tight text-[var(--text-strong)]">
                    <BidiText text={title} rtl={isRtl} />
                  </span>
                )}
                {shortcut && (
                  <kbd
                    dir="ltr"
                    className="shrink-0 rounded border border-[var(--border)] bg-[var(--bg-chip)] px-1.5 py-0.5 font-mono-num text-[9.5px] font-medium text-[var(--text-accent)]"
                  >
                    {shortcut}
                  </kbd>
                )}
              </div>
            )}
            <div className="text-[11px] leading-[1.48] text-[var(--text-secondary)] whitespace-pre-line">
              <BidiText text={body} rtl={isRtl} />
            </div>
            {detailLines.length > 0 && (
              <div className="mt-1.5 border-t border-[var(--divider)] pt-1.5 flex flex-col gap-0.5 text-[10px] leading-[1.45] text-[var(--text-accent)]">
                {detailLines.map((line, i) => {
                  const lineRtl = hasRtlChars(line);
                  return (
                    <div
                      key={i}
                      dir={lineRtl ? "rtl" : "ltr"}
                      className={lineRtl ? "text-start" : "font-mono-num text-left"}
                    >
                      <BidiText text={line} rtl={lineRtl} />
                    </div>
                  );
                })}
              </div>
            )}
          </div>,
          document.body,
        )}
    </>
  );
}
