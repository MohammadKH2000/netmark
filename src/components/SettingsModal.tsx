import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  X,
  ShieldCheck,
  Eye,
  EyeOff,
  AlertCircle,
  CheckCircle2,
  PlugZap,
  Globe,
  Sliders,
} from "lucide-react";
import type {
  AppSettings,
  FontSizeMode,
  Locale,
  SecretsPublicInfo,
  TestConnectionResult,
  ThemeMode,
} from "../types";
import { LOCALES, useI18n } from "../i18n";
import { BidiText } from "../utils/bidi";
import { Tip } from "./Tooltip";

interface Props {
  info: SecretsPublicInfo;
  settings: AppSettings;
  onSave: (payload: {
    credentials: {
      modem_ip: string;
      modem_user: string;
      modem_pass?: string;
      modem_proxy: string;
    };
    settingsPatch: Partial<AppSettings>;
  }) => Promise<void>;
  onSavingChange?: (saving: boolean) => void;
  onClose: () => void;
}

export function SettingsModal({ info, settings, onSave, onSavingChange, onClose }: Props) {
  const { t, dir } = useI18n();

  const [language, setLanguage] = useState<Locale>(settings.language);
  const [theme, setTheme] = useState<ThemeMode>(settings.theme);
  const [fontSize, setFontSize] = useState<FontSizeMode>(settings.font_size);

  const [ip, setIp] = useState(info.modem_ip);
  const [user, setUser] = useState(info.modem_user);
  const [pass, setPass] = useState("");
  const [showPass, setShowPass] = useState(false);
  const [proxy, setProxy] = useState(info.modem_proxy);

  const [secLabel, setSecLabel] = useState(settings.secondary_ping_label);
  const [secIp, setSecIp] = useState(settings.secondary_ping_ip);

  const [watchEnabled, setWatchEnabled] = useState(settings.app_watch_enabled);
  const [watchProc, setWatchProc] = useState(settings.app_watch_process);
  const [watchRat, setWatchRat] = useState(settings.app_watch_rat);
  const [watchBands, setWatchBands] = useState(settings.app_watch_bands);
  const [watchCooldown, setWatchCooldown] = useState(String(settings.app_watch_cooldown_s));

  const [saving, setSaving] = useState(false);
  const [testing, setTesting] = useState(false);
  const [testRes, setTestRes] = useState<TestConnectionResult | null>(null);
  const [err, setErr] = useState<string | null>(null);

  const ratOptions = [
    { value: "3", label: t("rat4gOnly") },
    { value: "5", label: t("rat4g3g") },
    { value: "19", label: t("rat5gNsa") },
    { value: "15", label: t("rat5gSa") },
    { value: "21", label: t("rat5g4gAuto") },
  ];

  const handleTest = async () => {
    setErr(null);
    setTestRes(null);
    setTesting(true);
    try {
      const res = await invoke<TestConnectionResult>("test_modem_connection", {
        modemIp: ip.trim(),
        modemUser: user.trim(),
        modemPass: pass ? pass : null,
      });
      setTestRes(res);
    } catch (e) {
      setTestRes({
        ok: false,
        message: String(e),
        band: "",
        dl_bw: "",
        rsrp_dbm: null,
        sinr_db: null,
        latency_ms: 0,
      });
    } finally {
      setTesting(false);
    }
  };

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setErr(null);
    setSaving(true);
    onSavingChange?.(true);
    try {
      const parsedCd = Number.parseInt(watchCooldown, 10);
      const cooldownParsed = Number.isNaN(parsedCd)
        ? 120
        : Math.max(0, Math.min(3600, parsedCd));
      const trimmedProc = watchProc.trim();
      await onSave({
        credentials: {
          modem_ip: ip.trim(),
          modem_user: user.trim(),
          modem_pass: pass ? pass : undefined,
          modem_proxy: proxy.trim(),
        },
        settingsPatch: {
          language,
          theme,
          font_size: fontSize,
          secondary_ping_label: secLabel.trim() || "Google DNS",
          secondary_ping_ip: secIp.trim() || "8.8.8.8",
          app_watch_enabled: trimmedProc ? watchEnabled : false,
          app_watch_process: trimmedProc,
          app_watch_rat: watchRat,
          app_watch_bands: watchBands.trim() || "FULL",
          app_watch_cooldown_s: cooldownParsed,
          with_proxy: proxy.trim() ? settings.with_proxy : false,
        },
      });
      onClose();
    } catch (error) {
      setErr(String(error));
    } finally {
      setSaving(false);
      onSavingChange?.(false);
    }
  };

  const inputCls =
    "rounded-lg border border-[var(--border)] bg-[var(--bg-input)] px-2.5 py-1.5 text-[var(--text-primary)] placeholder-[var(--text-faint)] outline-none focus:border-[#388bfd] disabled:opacity-50";

  return (
    <div
      style={{ backgroundColor: "var(--backdrop)" }}
      className="fixed inset-0 z-50 flex items-center justify-center backdrop-blur-sm p-4"
      onClick={() => {
        if (!saving) onClose();
      }}
    >
      <form
        role="dialog"
        aria-modal="true"
        aria-label={t("settingsTitle")}
        onSubmit={submit}
        onClick={(e) => e.stopPropagation()}
        className="animate-modal-in glass-card flex max-h-[88vh] w-full max-w-[560px] flex-col rounded-2xl border border-[var(--border)] overflow-hidden"
      >
        <div className="flex shrink-0 items-center justify-between border-b border-[var(--border-subtle)] bg-[var(--bg-modal-bar)] px-4 py-3">
          <div className="flex items-center gap-2">
            <ShieldCheck className="h-4 w-4 text-[var(--text-success)]" />
            <h2 className="text-[14px] font-semibold text-[var(--text-strong)]">{t("settingsTitle")}</h2>
          </div>
          <button
            type="button"
            disabled={saving}
            onClick={onClose}
            aria-label={t("close")}
            className="rounded-lg p-1.5 text-[var(--text-muted)] hover:bg-[var(--bg-chip-hover)] hover:text-[var(--text-strong)] disabled:opacity-40 cursor-pointer"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="flex-1 overflow-y-auto p-4 flex flex-col gap-4 text-[12px]">
          {err && (
            <div className="flex items-start gap-2 rounded-lg border border-[#f85149]/35 bg-[#f85149]/10 px-3 py-2 text-[11px] text-[var(--text-danger)]">
              <AlertCircle className="h-3.5 w-3.5 mt-0.5 shrink-0" />
              <span className="break-words">{err}</span>
            </div>
          )}

          {/* Section 1: Appearance & Language */}
          <div className="flex flex-col gap-2.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-section-box)] p-3">
            <div className="flex items-center gap-1.5 text-[10px] font-bold tracking-wider text-[var(--text-accent)] uppercase">
              <Globe className="h-3 w-3" />
              {t("secGeneral")}
            </div>

            <div className="grid grid-cols-3 gap-2">
              <Tip as="div" className="block min-w-0" title={t("tipSetLangTitle")} body={t("tipSetLangBody")}>
                <label className="flex flex-col gap-1">
                  <span className="text-[10px] font-bold tracking-wider text-[var(--text-muted)] uppercase">
                    {t("languageLabel")}
                  </span>
                  <select
                    value={language}
                    disabled={saving}
                    onChange={(e) => setLanguage(e.target.value as Locale)}
                    className={`${inputCls} text-[11.5px]`}
                  >
                    {LOCALES.map((loc) => (
                      <option key={loc.code} value={loc.code}>
                        {loc.label}
                      </option>
                    ))}
                  </select>
                </label>
              </Tip>

              <Tip as="div" className="block min-w-0" title={t("tipSetThemeTitle")} body={t("tipSetThemeBody")}>
                <label className="flex flex-col gap-1">
                  <span className="text-[10px] font-bold tracking-wider text-[var(--text-muted)] uppercase">
                    {t("themeLabel")}
                  </span>
                  <select
                    value={theme}
                    disabled={saving}
                    onChange={(e) => setTheme(e.target.value as ThemeMode)}
                    className={`${inputCls} text-[11.5px]`}
                  >
                    <option value="system">{t("themeSystem")}</option>
                    <option value="dark">{t("themeDark")}</option>
                    <option value="light">{t("themeLight")}</option>
                  </select>
                </label>
              </Tip>

              <Tip as="div" className="block min-w-0" title={t("tipSetFontSizeTitle")} body={t("tipSetFontSizeBody")}>
                <label className="flex flex-col gap-1">
                  <span className="text-[10px] font-bold tracking-wider text-[var(--text-muted)] uppercase">
                    {t("fontSizeLabel")}
                  </span>
                  <select
                    value={fontSize}
                    disabled={saving}
                    onChange={(e) => setFontSize(e.target.value as FontSizeMode)}
                    className={`${inputCls} text-[11.5px]`}
                  >
                    <option value="small">{t("fontSmall")}</option>
                    <option value="default">{t("fontDefault")}</option>
                    <option value="large">{t("fontLarge")}</option>
                  </select>
                </label>
              </Tip>
            </div>
          </div>

          {/* Section 2: Modem Connection & Proxy */}
          <div className="flex flex-col gap-2.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-section-box)] p-3">
            <div className="flex items-center justify-between gap-2">
              <span className="text-[10px] font-bold tracking-wider text-[var(--text-success)] uppercase">
                {t("secModem")}
              </span>
              <Tip title={t("tipTestConnTitle")} body={t("tipTestConnBody")}>
                <button
                  type="button"
                  disabled={saving || testing}
                  onClick={handleTest}
                  className="inline-flex items-center gap-1 rounded-md border border-[#388bfd]/40 bg-[#1f6feb]/15 px-2 py-0.5 text-[10.5px] font-semibold text-[var(--text-accent)] hover:bg-[#1f6feb]/25 disabled:opacity-40 cursor-pointer"
                >
                  <PlugZap className="h-3 w-3" />
                  {testing ? t("testingConnection") : t("testConnection")}
                </button>
              </Tip>
            </div>
            <p className="text-[10.5px] text-[var(--text-muted)] leading-relaxed">
              <BidiText text={t("secretsNote")} />
            </p>

            {testRes && (
              <div
                dir="ltr"
                className={`flex items-start gap-2 rounded-lg border px-2.5 py-2 font-mono-num text-[10.5px] ${
                  testRes.ok
                    ? "border-[#3fb950]/35 bg-[#3fb950]/10 text-[var(--text-success)]"
                    : "border-[#f85149]/35 bg-[#f85149]/10 text-[var(--text-danger)]"
                }`}
              >
                {testRes.ok ? (
                  <CheckCircle2 className="h-3.5 w-3.5 mt-0.5 shrink-0" />
                ) : (
                  <AlertCircle className="h-3.5 w-3.5 mt-0.5 shrink-0" />
                )}
                <div className="min-w-0 break-words">
                  <div>{testRes.message}</div>
                  {testRes.ok && (testRes.band || testRes.rsrp_dbm != null) && (
                    <div className="text-[var(--text-secondary)] mt-0.5">
                      {testRes.band || "?"}
                      {testRes.dl_bw ? ` · ${testRes.dl_bw}` : ""}
                      {testRes.rsrp_dbm != null ? ` · RSRP ${testRes.rsrp_dbm.toFixed(0)} dBm` : ""}
                      {testRes.sinr_db != null
                        ? ` · SINR ${testRes.sinr_db >= 0 ? "+" : ""}${testRes.sinr_db.toFixed(1)} dB`
                        : ""}
                    </div>
                  )}
                </div>
              </div>
            )}

            <div className="grid grid-cols-2 gap-2.5">
              <Tip as="div" className="block min-w-0" title={t("tipSetIpTitle")} body={t("tipSetIpBody")}>
                <label className="flex flex-col gap-1">
                  <span className="text-[10px] font-bold tracking-wider text-[var(--text-muted)] uppercase">
                    <BidiText text={t("modemIpLabel")} />
                  </span>
                  <input
                    dir="ltr"
                    value={ip}
                    onChange={(e) => setIp(e.target.value)}
                    disabled={saving}
                    className={`${inputCls} font-mono-num`}
                    required
                  />
                </label>
              </Tip>

              <Tip as="div" className="block min-w-0" title={t("tipSetUserTitle")} body={t("tipSetUserBody")}>
                <label className="flex flex-col gap-1">
                  <span className="text-[10px] font-bold tracking-wider text-[var(--text-muted)] uppercase">
                    {t("usernameLabel")}
                  </span>
                  <input
                    dir="ltr"
                    value={user}
                    onChange={(e) => setUser(e.target.value)}
                    disabled={saving}
                    placeholder="Admin"
                    className={inputCls}
                  />
                </label>
              </Tip>
            </div>

            <Tip as="div" className="block" title={t("tipSetPassTitle")} body={t("tipSetPassBody")}>
              <label className="flex flex-col gap-1">
                <span className="text-[10px] font-bold tracking-wider text-[var(--text-muted)] uppercase">
                  {t("passwordLabel")} {info.has_password ? t("passwordKeepHint") : ""}
                </span>
                <div className="relative">
                  <input
                    dir={pass ? "ltr" : dir}
                    type={showPass ? "text" : "password"}
                    value={pass}
                    onChange={(e) => setPass(e.target.value)}
                    disabled={saving}
                    placeholder={info.has_password ? "••••••••" : t("passwordPlaceholder")}
                    className={`${inputCls} w-full ps-3 pe-9`}
                  />
                  <button
                    type="button"
                    tabIndex={-1}
                    aria-label={showPass ? "Hide password" : "Show password"}
                    onClick={() => setShowPass((v) => !v)}
                    className="absolute end-2 top-1/2 -translate-y-1/2 rounded p-1 text-[var(--text-dim)] hover:text-[var(--text-primary)] cursor-pointer"
                  >
                    {showPass ? <EyeOff className="h-3.5 w-3.5" /> : <Eye className="h-3.5 w-3.5" />}
                  </button>
                </div>
              </label>
            </Tip>

            <Tip as="div" className="block" title={t("tipCustomProxyTitle")} body={t("tipCustomProxyBody")}>
              <label className="flex flex-col gap-1">
                <span className="text-[10px] font-bold tracking-wider text-[var(--text-muted)] uppercase">
                  {t("customProxyLabel")}
                </span>
                <input
                  dir="ltr"
                  value={proxy}
                  onChange={(e) => setProxy(e.target.value)}
                  disabled={saving}
                  placeholder={t("customProxyPlaceholder")}
                  className={`${inputCls} font-mono-num`}
                />
              </label>
            </Tip>
          </div>

          {/* Section 3: Automation & Targets */}
          <div className="flex flex-col gap-2.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-section-box)] p-3">
            <div className="flex items-center gap-1.5 text-[10px] font-bold tracking-wider text-[var(--text-purple)] uppercase">
              <Sliders className="h-3 w-3" />
              {t("secAutomation")}
            </div>

            <div className="grid grid-cols-2 gap-2.5">
              <Tip as="div" className="block min-w-0" title={t("tipSetSecLabelTitle")} body={t("tipSetSecLabelBody")}>
                <label className="flex flex-col gap-1">
                  <span className="text-[10px] font-bold tracking-wider text-[var(--text-muted)] uppercase">
                    {t("secPingLabel")}
                  </span>
                  <input
                    value={secLabel}
                    onChange={(e) => setSecLabel(e.target.value)}
                    disabled={saving}
                    maxLength={24}
                    placeholder="Google DNS"
                    className={inputCls}
                  />
                </label>
              </Tip>

              <Tip as="div" className="block min-w-0" title={t("tipSetSecIpTitle")} body={t("tipSetSecIpBody")}>
                <label className="flex flex-col gap-1">
                  <span className="text-[10px] font-bold tracking-wider text-[var(--text-muted)] uppercase">
                    <BidiText text={t("secPingIp")} />
                  </span>
                  <input
                    dir="ltr"
                    value={secIp}
                    onChange={(e) => setSecIp(e.target.value)}
                    disabled={saving}
                    placeholder="8.8.8.8"
                    className={`${inputCls} font-mono-num`}
                    required
                  />
                </label>
              </Tip>
            </div>

            <div className="h-px bg-[var(--divider)] my-0.5" />

            <Tip
              title={t("tipAutoBandTitle")}
              body={t("tipAutoBandBody")}
              detail={!watchProc.trim() ? t("tipSetWatchNeedProc") : undefined}
            >
              <label
                className={`flex items-center gap-2 text-[11.5px] font-medium select-none ${
                  watchProc.trim() ? "text-[var(--text-primary)] cursor-pointer" : "text-[var(--text-muted)] cursor-not-allowed"
                }`}
              >
                <input
                  type="checkbox"
                  checked={watchEnabled}
                  disabled={saving || !watchProc.trim()}
                  onChange={(e) => setWatchEnabled(e.target.checked)}
                  className="accent-[#a371f7] rounded"
                />
                <span>{t("appWatchEnable")}</span>
              </label>
            </Tip>

            <div className="grid grid-cols-2 gap-2.5">
              <Tip as="div" className="block min-w-0" title={t("tipSetWatchProcTitle")} body={t("tipSetWatchProcBody")}>
                <label className="flex flex-col gap-1">
                  <span className="text-[10px] font-bold tracking-wider text-[var(--text-muted)] uppercase">
                    <BidiText text={t("appWatchProcLabel")} />
                  </span>
                  <input
                    dir={watchProc ? "ltr" : dir}
                    value={watchProc}
                    onChange={(e) => setWatchProc(e.target.value)}
                    disabled={saving}
                    placeholder={t("appWatchProcPlaceholder")}
                    className={`${inputCls} ${watchProc ? "font-mono-num" : ""}`}
                  />
                </label>
              </Tip>

              <Tip as="div" className="block min-w-0" title={t("tipSetWatchRatTitle")} body={t("tipSetWatchRatBody")}>
                <label className="flex flex-col gap-1">
                  <span className="text-[10px] font-bold tracking-wider text-[var(--text-muted)] uppercase">
                    <BidiText text={t("appWatchRatLabel")} />
                  </span>
                  <select
                    value={watchRat}
                    disabled={saving}
                    onChange={(e) => setWatchRat(e.target.value)}
                    className={inputCls}
                  >
                    {ratOptions.map((o) => (
                      <option key={o.value} value={o.value}>
                        {o.label}
                      </option>
                    ))}
                  </select>
                </label>
              </Tip>

              <Tip as="div" className="block min-w-0" title={t("tipSetWatchBandsTitle")} body={t("tipSetWatchBandsBody")}>
                <label className="flex flex-col gap-1">
                  <span className="text-[10px] font-bold tracking-wider text-[var(--text-muted)] uppercase">
                    {t("appWatchBandsLabel")}
                  </span>
                  <input
                    dir="ltr"
                    value={watchBands}
                    onChange={(e) => setWatchBands(e.target.value)}
                    disabled={saving}
                    placeholder="B1 or B42,B1 or FULL"
                    className={`${inputCls} font-mono-num`}
                  />
                </label>
              </Tip>

              <Tip as="div" className="block min-w-0" title={t("tipSetWatchCooldownTitle")} body={t("tipSetWatchCooldownBody")}>
                <label className="flex flex-col gap-1">
                  <span className="text-[10px] font-bold tracking-wider text-[var(--text-muted)] uppercase">
                    {t("appWatchCooldownLabel")}
                  </span>
                  <input
                    dir="ltr"
                    type="number"
                    min={0}
                    max={3600}
                    value={watchCooldown}
                    onChange={(e) => setWatchCooldown(e.target.value)}
                    disabled={saving}
                    className={`${inputCls} font-mono-num`}
                  />
                </label>
              </Tip>
            </div>
          </div>

          {info.data_dir && (
            <Tip as="div" className="block min-w-0" title={t("tipFolderTitle")} body={t("tipFolderBody")} detail={info.data_dir}>
              <div className="text-[10px] text-[var(--text-dim)] truncate">
                {t("dataFolder")}: <bdi dir="ltr" className="font-mono-num">{info.data_dir}</bdi>
              </div>
            </Tip>
          )}
        </div>

        <div className="flex shrink-0 justify-end gap-2 border-t border-[var(--border-subtle)] bg-[var(--bg-modal-bar)] px-4 py-2.5">
          <button
            type="button"
            disabled={saving}
            onClick={onClose}
            className="rounded-lg border border-[var(--border)] bg-[var(--bg-chip)] px-3 py-1.5 text-[12px] font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-chip-hover)] disabled:opacity-40 cursor-pointer"
          >
            {t("cancel")}
          </button>
          <button
            type="submit"
            disabled={saving}
            className="rounded-lg bg-[#1f6feb] px-3.5 py-1.5 text-[12px] font-semibold text-white hover:bg-[#388bfd] disabled:opacity-50 cursor-pointer"
          >
            {saving ? t("saving") : t("saveSettings")}
          </button>
        </div>
      </form>
    </div>
  );
}
