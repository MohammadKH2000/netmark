import { CheckCircle2, AlertTriangle, XCircle, Info } from "lucide-react";
import type { DiagnosticVerdict } from "../types";
import { useI18n, type TranslationKey } from "../i18n";
import { BidiText } from "../utils/bidi";

function interpolate(template: string, params: Record<string, string>): string {
  return template.replace(/\{([a-zA-Z0-9_]+)\}/g, (_, k: string) => params[k] ?? "");
}

export function VerdictCards({ verdicts }: { verdicts: DiagnosticVerdict[] }) {
  const { t } = useI18n();
  if (!verdicts || verdicts.length === 0) return null;

  return (
    <div className="flex flex-col gap-1.5 shrink-0">
      {verdicts.map((v, idx) => {
        const titleKey = `verdict_${v.id}_title` as TranslationKey;
        const bodyKey = `verdict_${v.id}_body` as TranslationKey;
        const rawTitle = t(titleKey);
        const rawBody = t(bodyKey);
        const title = interpolate(rawTitle, v.params ?? {});
        const body = interpolate(rawBody, v.params ?? {});

        const style =
          v.severity === "good"
            ? {
                wrap: "border-[#3fb950]/35 bg-[#3fb950]/10",
                icon: <CheckCircle2 className="h-4 w-4 shrink-0 text-[var(--text-success)]" />,
                badge: "bg-[#3fb950]/20 text-[var(--text-success)]",
                label: t("verdictGood"),
              }
            : v.severity === "bad"
              ? {
                  wrap: "border-[#f85149]/35 bg-[#f85149]/10",
                  icon: <XCircle className="h-4 w-4 shrink-0 text-[var(--text-danger)]" />,
                  badge: "bg-[#f85149]/20 text-[var(--text-danger)]",
                  label: t("verdictBad"),
                }
              : v.severity === "info"
                ? {
                    wrap: "border-[#388bfd]/35 bg-[#1f6feb]/10",
                    icon: <Info className="h-4 w-4 shrink-0 text-[var(--text-accent-icon)]" />,
                    badge: "bg-[#1f6feb]/20 text-[var(--text-accent)]",
                    label: t("verdictInfo"),
                  }
                : {
                    wrap: "border-[#d29922]/35 bg-[#d29922]/10",
                    icon: <AlertTriangle className="h-4 w-4 shrink-0 text-[var(--text-warn)]" />,
                    badge: "bg-[#d29922]/20 text-[var(--text-warn)]",
                    label: t("verdictWarn"),
                  };

        return (
          <div
            key={`${v.id}-${idx}`}
            className={`animate-slide-down flex items-start gap-2.5 rounded-xl border px-3 py-2 ${style.wrap}`}
          >
            <div className="mt-0.5">{style.icon}</div>
            <div className="min-w-0 flex-1">
              <div className="flex flex-wrap items-center gap-2">
                <span className="text-[12.5px] font-semibold text-[var(--text-strong)]">
                  <BidiText text={title} />
                </span>
                <span className={`rounded-full px-1.5 py-0.5 text-[9.5px] font-bold uppercase ${style.badge}`}>
                  {style.label}
                </span>
              </div>
              <p className="mt-0.5 text-[11.5px] leading-snug text-[var(--text-secondary)]">
                <BidiText text={body} />
              </p>
            </div>
          </div>
        );
      })}
    </div>
  );
}
