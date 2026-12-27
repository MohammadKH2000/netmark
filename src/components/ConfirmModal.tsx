import { useEffect, useRef } from "react";
import { AlertTriangle } from "lucide-react";
import { useI18n } from "../i18n";
import { BidiText } from "../utils/bidi";

interface Props {
  title: string;
  body: string;
  confirmLabel: string;
  danger?: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}

export function ConfirmModal({ title, body, confirmLabel, danger, onConfirm, onCancel }: Props) {
  const { t } = useI18n();
  const confirmRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    confirmRef.current?.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Enter" && !(e.target instanceof HTMLButtonElement)) {
        e.preventDefault();
        onConfirm();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onConfirm]);

  return (
    <div
      style={{ backgroundColor: "var(--backdrop)" }}
      className="fixed inset-0 z-50 flex items-center justify-center backdrop-blur-sm p-5"
      onClick={onCancel}
    >
      <div
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="confirm-modal-title"
        aria-describedby="confirm-modal-body"
        className="animate-modal-in glass-card w-full max-w-[420px] rounded-2xl border border-[var(--border)] overflow-hidden"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="p-5 flex gap-3.5">
          <div
            className={`flex h-9 w-9 shrink-0 items-center justify-center rounded-xl ${
              danger ? "bg-[#f85149]/15 text-[var(--text-danger)]" : "bg-[#d29922]/15 text-[var(--text-warn)]"
            }`}
          >
            <AlertTriangle className="h-4.5 w-4.5" />
          </div>
          <div>
            <h3 id="confirm-modal-title" className="text-[14px] font-semibold text-[var(--text-strong)]">
              <BidiText text={title} />
            </h3>
            <p id="confirm-modal-body" className="mt-1.5 text-[12px] leading-relaxed text-[var(--text-muted)] whitespace-pre-line">
              <BidiText text={body} />
            </p>
          </div>
        </div>
        <div className="flex justify-end gap-2 border-t border-[var(--border-subtle)] bg-[var(--bg-modal-bar)] px-4 py-2.5">
          <button
            type="button"
            onClick={onCancel}
            className="rounded-lg border border-[var(--border)] bg-[var(--bg-chip)] px-3 py-1.5 text-[12px] font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-chip-hover)] cursor-pointer"
          >
            {t("cancel")}
          </button>
          <button
            ref={confirmRef}
            type="button"
            onClick={onConfirm}
            className={`rounded-lg px-3.5 py-1.5 text-[12px] font-semibold text-white cursor-pointer ${
              danger ? "bg-[#da3633] hover:bg-[#f85149]" : "bg-[#1f6feb] hover:bg-[#388bfd]"
            }`}
          >
            {confirmLabel}
          </button>
        </div>
      </div>
    </div>
  );
}
