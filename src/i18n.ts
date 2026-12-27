import { createContext, createElement, useContext, useEffect } from "react";
import type { Locale } from "./types";
import { EN, type TranslationKey } from "./locales/en";
import { FA } from "./locales/fa";
import { AR } from "./locales/ar";
import { ZH } from "./locales/zh";
import { RU } from "./locales/ru";

export type { TranslationKey };

export const LOCALES: { code: Locale; label: string; dir: "ltr" | "rtl" }[] = [
  { code: "en", label: "English", dir: "ltr" },
  { code: "fa", label: "فارسی (Persian)", dir: "rtl" },
  { code: "ar", label: "العربية (Arabic)", dir: "rtl" },
  { code: "zh", label: "简体中文 (Chinese)", dir: "ltr" },
  { code: "ru", label: "Русский (Russian)", dir: "ltr" },
];

const DICTS: Record<Locale, Record<TranslationKey, string>> = {
  en: EN,
  fa: FA,
  ar: AR,
  zh: ZH,
  ru: RU,
};

function normalizeLocale(raw: string): Locale {
  switch (raw) {
    case "fa":
      return "fa";
    case "ar":
      return "ar";
    case "zh":
      return "zh";
    case "ru":
      return "ru";
    default:
      return "en";
  }
}

interface I18nCtx {
  locale: Locale;
  dir: "ltr" | "rtl";
  isRtl: boolean;
  t: (key: TranslationKey) => string;
  bandTip: (band: string) => string;
  ratLabel: (rat: string) => string;
}

function resolveRatLabel(dict: Record<TranslationKey, string>, rat: string): string {
  switch (rat) {
    case "3":
      return dict.rat4gOnly;
    case "5":
      return dict.rat4g3g;
    case "15":
      return dict.rat5gSa;
    case "19":
      return dict.rat5gNsa;
    case "21":
      return dict.rat5g4gAuto;
    case "":
    case "?":
      return "—";
    default:
      return `Mode ${rat}`;
  }
}

const Context = createContext<I18nCtx>({
  locale: "en",
  dir: "ltr",
  isRtl: false,
  t: (k) => EN[k],
  bandTip: (b) => (EN as Record<string, string>)[`bandTip_${b}`] ?? b,
  ratLabel: (r) => resolveRatLabel(EN, r),
});

export function I18nProvider({
  locale,
  children,
}: {
  locale: Locale;
  children: React.ReactNode;
}) {
  const safeLocale = normalizeLocale(locale);
  const dir: "ltr" | "rtl" = safeLocale === "fa" || safeLocale === "ar" ? "rtl" : "ltr";

  useEffect(() => {
    document.documentElement.dir = dir;
    document.documentElement.lang = safeLocale === "zh" ? "zh-CN" : safeLocale;
  }, [dir, safeLocale]);

  const dict = DICTS[safeLocale];
  const value: I18nCtx = {
    locale: safeLocale,
    dir,
    isRtl: dir === "rtl",
    t: (k) => dict[k] ?? EN[k],
    bandTip: (b) => (dict as Record<string, string>)[`bandTip_${b}`] ?? `LTE ${b}`,
    ratLabel: (r) => resolveRatLabel(dict, r),
  };

  return createElement(Context.Provider, { value }, children);
}

export function useI18n() {
  return useContext(Context);
}
