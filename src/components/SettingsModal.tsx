import { useEffect, useRef, useState } from "react";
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
  Router,
  Plus,
  Pencil,
  Trash2,
  Check,
} from "lucide-react";
import type {
  AppSettings,
  DriverMeta,
  FontSizeMode,
  Locale,
  ModemDriverKind,
  ModemProfileInput,
  ModemProfilePublic,
  SecretsPublicInfo,
  TestConnectionResult,
  ThemeMode,
} from "../types";
import { LOCALES, useI18n } from "../i18n";
import { BidiText } from "../utils/bidi";
import { Tip } from "./Tooltip";

interface Props {
  info: SecretsPublicInfo;
  drivers: DriverMeta[];
  settings: AppSettings;
  initialSection?: "general" | "modems" | "automation";
  onSaveSettings: (settingsPatch: Partial<AppSettings>) => Promise<void>;
  onSaveProfile: (profile: ModemProfileInput, setActive: boolean) => Promise<SecretsPublicInfo>;
  onDeleteProfile: (profileId: string) => Promise<SecretsPublicInfo>;
  onSetActiveProfile: (profileId: string) => Promise<SecretsPublicInfo>;
  onSavingChange?: (saving: boolean) => void;
  onClose: () => void;
}

export function SettingsModal({
  info,
  drivers,
  settings,
  initialSection,
  onSaveSettings,
  onSaveProfile,
  onDeleteProfile,
  onSetActiveProfile,
  onSavingChange,
  onClose,
}: Props) {
  const { t, dir } = useI18n();
  const modemsRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (initialSection === "modems" && modemsRef.current) {
      modemsRef.current.scrollIntoView({ behavior: "smooth", block: "start" });
    }
  }, [initialSection]);

  const [language, setLanguage] = useState<Locale>(settings.language);
  const [theme, setTheme] = useState<ThemeMode>(settings.theme);
  const [fontSize, setFontSize] = useState<FontSizeMode>(settings.font_size);
  const [showTech, setShowTech] = useState(Boolean(settings.show_technical_details));

  const [secLabel, setSecLabel] = useState(settings.secondary_ping_label);
  const [secIp, setSecIp] = useState(settings.secondary_ping_ip);

  const [watchEnabled, setWatchEnabled] = useState(settings.app_watch_enabled);
  const [watchProc, setWatchProc] = useState(settings.app_watch_process);
  const [watchRat, setWatchRat] = useState(settings.app_watch_rat);
  const [watchBands, setWatchBands] = useState(settings.app_watch_bands);
  const [watchCooldown, setWatchCooldown] = useState(String(settings.app_watch_cooldown_s));

  // Multi-modem editor state
  const [editingId, setEditingId] = useState<string | null | "new">(null);
  const [mName, setMName] = useState("");
  const [mDriver, setMDriver] = useState<ModemDriverKind>("jointelly_mt6890");
  const [mHost, setMHost] = useState("192.168.70.1");
  const [mUser, setMUser] = useState("Admin");
  const [mPass, setMPass] = useState("");
  const [mHasSavedPass, setMHasSavedPass] = useState(false);
  const [mShowPass, setMShowPass] = useState(false);
  const [mProxy, setMProxy] = useState("");
  const [mSaving, setMSaving] = useState(false);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);

  const [testingId, setTestingId] = useState<string | null>(null);
  const [testRes, setTestRes] = useState<{ key: string; res: TestConnectionResult } | null>(null);

  const [saving, setSaving] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  const ratOptions = [
    { value: "3", label: t("rat4gOnly") },
    { value: "5", label: t("rat4g3g") },
    { value: "19", label: t("rat5gNsa") },
    { value: "15", label: t("rat5gSa") },
    { value: "21", label: t("rat5g4gAuto") },
  ];

  const driverLabel = (kind: ModemDriverKind, fallback?: string): string => {
    switch (kind) {
      case "jointelly_mt6890":
        return t("driverJointelly");
      case "generic_router":
        return t("driverGeneric");
      case "zlt_x28":
        return t("driverZltX28");
      default:
        return fallback ?? kind;
    }
  };

  const driverOptions: DriverMeta[] =
    drivers.length > 0
      ? drivers
      : [
          {
            kind: "jointelly_mt6890",
            label: t("driverJointelly"),
            capabilities: {
              cellular_rf: true,
              band_lock: true,
              wifi_controls: true,
              router_clients: true,
              web_ui: true,
              implemented: true,
            },
          },
          {
            kind: "generic_router",
            label: t("driverGeneric"),
            capabilities: {
              cellular_rf: false,
              band_lock: false,
              wifi_controls: false,
              router_clients: false,
              web_ui: true,
              implemented: true,
            },
          },
          {
            kind: "zlt_x28",
            label: t("driverZltX28"),
            capabilities: {
              cellular_rf: false,
              band_lock: false,
              wifi_controls: false,
              router_clients: false,
              web_ui: true,
              implemented: false,
            },
          },
        ];

  const startAddProfile = () => {
    setErr(null);
    setTestRes(null);
    setConfirmDeleteId(null);
    setEditingId("new");
    setMName("");
    setMDriver("jointelly_mt6890");
    setMHost("192.168.70.1");
    setMUser("Admin");
    setMPass("");
    setMHasSavedPass(false);
    setMProxy("");
    setMShowPass(false);
  };

  const startEditProfile = (p: ModemProfilePublic) => {
    setErr(null);
    setTestRes(null);
    setConfirmDeleteId(null);
    setEditingId(p.id);
    setMName(p.name);
    setMDriver(p.driver);
    setMHost(p.host);
    setMUser(p.username);
    setMPass("");
    setMHasSavedPass(p.has_password);
    setMProxy(p.proxy_url);
    setMShowPass(false);
  };

  const handleTest = async (params: {
    key: string;
    host: string;
    user: string;
    pass?: string;
    driver: ModemDriverKind;
    profileId?: string;
  }) => {
    setErr(null);
    setTestRes(null);
    setTestingId(params.key);
    try {
      const res = await invoke<TestConnectionResult>("test_modem_connection", {
        modemIp: params.host.trim(),
        modemUser: params.user.trim(),
        modemPass: params.pass ? params.pass : null,
        driver: params.driver,
        profileId: params.profileId ?? null,
      });
      setTestRes({ key: params.key, res });
    } catch (e) {
      setTestRes({
        key: params.key,
        res: {
          ok: false,
          message: String(e),
          band: "",
          dl_bw: "",
          rsrp_dbm: null,
          sinr_db: null,
          latency_ms: 0,
        },
      });
    } finally {
      setTestingId(null);
    }
  };

  const handleSaveProfileClick = async () => {
    setErr(null);
    setMSaving(true);
    try {
      const isNew = editingId === "new";
      const fallbackName = driverLabel(mDriver, "Modem");
      await onSaveProfile(
        {
          id: isNew ? null : editingId,
          name: mName.trim() || fallbackName,
          driver: mDriver,
          host: mHost.trim(),
          username: mUser.trim(),
          password: mPass ? mPass : null,
          clear_password: false,
          proxy_url: mProxy.trim(),
        },
        isNew || editingId === info.active_profile_id || !info.active_profile_id,
      );
      setEditingId(null);
      setMPass("");
    } catch (e) {
      setErr(String(e));
    } finally {
      setMSaving(false);
    }
  };

  const handleDeleteClick = async (id: string) => {
    setErr(null);
    try {
      await onDeleteProfile(id);
      if (editingId === id) setEditingId(null);
      setConfirmDeleteId(null);
    } catch (e) {
      setErr(String(e));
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
      await onSaveSettings({
        language,
        theme,
        font_size: fontSize,
        show_technical_details: showTech,
        secondary_ping_label: secLabel.trim() || "Google DNS",
        secondary_ping_ip: secIp.trim() || "8.8.8.8",
        app_watch_enabled: trimmedProc ? watchEnabled : false,
        app_watch_process: trimmedProc,
        app_watch_rat: watchRat,
        app_watch_bands: watchBands.trim() || "FULL",
        app_watch_cooldown_s: cooldownParsed,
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
        if (!saving && !mSaving) onClose();
      }}
    >
      <form
        role="dialog"
        aria-modal="true"
        aria-label={t("settingsTitle")}
        onSubmit={submit}
        onClick={(e) => e.stopPropagation()}
        className="animate-modal-in glass-card flex max-h-[88vh] w-full max-w-[600px] flex-col rounded-2xl border border-[var(--border)] overflow-hidden"
      >
        <div className="flex shrink-0 items-center justify-between border-b border-[var(--border-subtle)] bg-[var(--bg-modal-bar)] px-4 py-3">
          <div className="flex items-center gap-2">
            <ShieldCheck className="h-4 w-4 text-[var(--text-success)]" />
            <h2 className="text-[14px] font-semibold text-[var(--text-strong)]">{t("settingsTitle")}</h2>
          </div>
          <button
            type="button"
            disabled={saving || mSaving}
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

          {/* Section 1: General & Display */}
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

            <Tip title={t("tipShowTechTitle")} body={t("tipShowTechBody")}>
              <label className="flex items-center gap-2 text-[11.5px] font-medium text-[var(--text-primary)] cursor-pointer select-none pt-0.5">
                <input
                  type="checkbox"
                  checked={showTech}
                  disabled={saving}
                  onChange={(e) => setShowTech(e.target.checked)}
                  className="accent-[#1f6feb] rounded"
                />
                <span>{t("showTechDetails")}</span>
              </label>
            </Tip>
          </div>

          {/* Section 2: Multi-Modem Profiles */}
          <div
            ref={modemsRef}
            className="flex flex-col gap-2.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-section-box)] p-3"
          >
            <div className="flex items-center justify-between gap-2">
              <span className="flex items-center gap-1.5 text-[10px] font-bold tracking-wider text-[var(--text-success)] uppercase">
                <Router className="h-3 w-3" />
                {t("secModems")}
              </span>
              {editingId === null && (
                <button
                  type="button"
                  onClick={startAddProfile}
                  className="inline-flex items-center gap-1 rounded-md border border-[#3fb950]/40 bg-[#2ea043]/15 px-2 py-0.5 text-[10.5px] font-semibold text-[var(--text-success)] hover:bg-[#2ea043]/25 cursor-pointer"
                >
                  <Plus className="h-3 w-3" />
                  {t("addModem")}
                </button>
              )}
            </div>
            <p className="text-[10.5px] text-[var(--text-muted)] leading-relaxed">
              <BidiText text={t("secretsNote")} />
            </p>

            {/* Saved profiles list */}
            {info.profiles.length > 0 && editingId === null && (
              <div className="flex flex-col gap-1.5">
                {info.profiles.map((p) => {
                  const isActive = p.id === info.active_profile_id;
                  const pTest = testRes?.key === p.id ? testRes.res : null;
                  return (
                    <div
                      key={p.id}
                      className={`flex flex-col gap-1.5 rounded-lg border px-2.5 py-2 ${
                        isActive
                          ? "border-[#388bfd]/45 bg-[#1f6feb]/10"
                          : "border-[var(--border-subtle)] bg-[var(--bg-inset)]"
                      }`}
                    >
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <div className="min-w-0 flex-1">
                          <div className="flex flex-wrap items-center gap-1.5">
                            <span className="font-semibold text-[var(--text-strong)] truncate">{p.name}</span>
                            {isActive && (
                              <span className="rounded bg-[#3fb950]/20 px-1.5 py-0.5 text-[9px] font-bold uppercase text-[var(--text-success)]">
                                {t("activeModem")}
                              </span>
                            )}
                            <span className="rounded border border-[var(--border)] bg-[var(--bg-chip)] px-1.5 py-0.5 text-[9.5px] text-[var(--text-muted)]">
                              <BidiText text={driverLabel(p.driver, p.driver_label)} />
                            </span>
                          </div>
                          <div dir="ltr" className="font-mono-num text-[10.5px] text-[var(--text-dim)] mt-0.5 truncate">
                            {p.host}
                            {p.username ? ` · ${p.username}` : ""}
                            {p.proxy_url ? ` · ${t("proxyBadge")}` : ""}
                          </div>
                        </div>

                        <div className="flex items-center gap-1 shrink-0">
                          {!isActive && (
                            <button
                              type="button"
                              onClick={() => onSetActiveProfile(p.id).catch((e) => setErr(String(e)))}
                              className="inline-flex items-center gap-1 rounded-md border border-[#388bfd]/40 bg-[#1f6feb]/15 px-2 py-1 text-[10.5px] font-semibold text-[var(--text-accent)] hover:bg-[#1f6feb]/25 cursor-pointer"
                            >
                              <Check className="h-3 w-3" />
                              {t("useModem")}
                            </button>
                          )}
                          <button
                            type="button"
                            disabled={testingId === p.id}
                            onClick={() =>
                              handleTest({
                                key: p.id,
                                host: p.host,
                                user: p.username,
                                driver: p.driver,
                                profileId: p.id,
                              })
                            }
                            className="inline-flex items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-chip)] px-2 py-1 text-[10.5px] text-[var(--text-secondary)] hover:bg-[var(--bg-chip-hover)] disabled:opacity-45 cursor-pointer"
                          >
                            <PlugZap className="h-3 w-3" />
                            {testingId === p.id ? t("testingConnection") : t("testConnection")}
                          </button>
                          <button
                            type="button"
                            onClick={() => startEditProfile(p)}
                            aria-label={t("editModem")}
                            className="rounded-md border border-[var(--border)] bg-[var(--bg-chip)] p-1 text-[var(--text-muted)] hover:text-[var(--text-strong)] hover:bg-[var(--bg-chip-hover)] cursor-pointer"
                          >
                            <Pencil className="h-3 w-3" />
                          </button>
                          {confirmDeleteId === p.id ? (
                            <button
                              type="button"
                              onClick={() => handleDeleteClick(p.id)}
                              className="rounded-md bg-[#f85149] px-2 py-1 text-[10px] font-bold text-white cursor-pointer"
                            >
                              {t("deleteModem")}?
                            </button>
                          ) : (
                            <button
                              type="button"
                              onClick={() => setConfirmDeleteId(p.id)}
                              aria-label={t("deleteModem")}
                              className="rounded-md border border-[var(--border)] bg-[var(--bg-chip)] p-1 text-[var(--text-muted)] hover:text-[var(--text-danger)] hover:bg-[#f85149]/15 cursor-pointer"
                            >
                              <Trash2 className="h-3 w-3" />
                            </button>
                          )}
                        </div>
                      </div>

                      {pTest && (
                        <div
                          dir="ltr"
                          className={`flex items-start gap-2 rounded-md border px-2 py-1.5 font-mono-num text-[10px] ${
                            pTest.ok
                              ? "border-[#3fb950]/35 bg-[#3fb950]/10 text-[var(--text-success)]"
                              : "border-[#f85149]/35 bg-[#f85149]/10 text-[var(--text-danger)]"
                          }`}
                        >
                          {pTest.ok ? (
                            <CheckCircle2 className="h-3.5 w-3.5 mt-0.5 shrink-0" />
                          ) : (
                            <AlertCircle className="h-3.5 w-3.5 mt-0.5 shrink-0" />
                          )}
                          <span className="break-words">{pTest.message}</span>
                        </div>
                      )}
                    </div>
                  );
                })}
              </div>
            )}

            {info.profiles.length === 0 && editingId === null && (
              <div className="rounded-lg border border-dashed border-[var(--border-strong)] bg-[var(--bg-inset)] px-3 py-4 text-center text-[11px] text-[var(--text-muted)]">
                <BidiText text={t("noModemsBody")} />
              </div>
            )}

            {/* Add / Edit Modem inline form */}
            {editingId !== null && (
              <div
                onKeyDown={(e) => {
                  // Prevent Enter inside the inline modem editor from submitting the outer Settings form.
                  if (e.key === "Enter" && e.target instanceof HTMLInputElement) {
                    e.preventDefault();
                    e.stopPropagation();
                    if (!mSaving && mHost.trim()) {
                      void handleSaveProfileClick();
                    }
                  }
                }}
                className="flex flex-col gap-2.5 rounded-lg border border-[#388bfd]/35 bg-[var(--bg-inset)] p-3"
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="text-[11px] font-semibold text-[var(--text-strong)]">
                    {editingId === "new" ? t("addModem") : t("editModem")}
                  </span>
                  <Tip title={t("tipTestConnTitle")} body={t("tipTestConnBody")}>
                    <button
                      type="button"
                      disabled={mSaving || testingId === "editor"}
                      onClick={() =>
                        handleTest({
                          key: "editor",
                          host: mHost,
                          user: mUser,
                          pass: mPass,
                          driver: mDriver,
                          profileId: editingId === "new" ? undefined : editingId,
                        })
                      }
                      className="inline-flex items-center gap-1 rounded-md border border-[#388bfd]/40 bg-[#1f6feb]/15 px-2 py-0.5 text-[10.5px] font-semibold text-[var(--text-accent)] hover:bg-[#1f6feb]/25 disabled:opacity-40 cursor-pointer"
                    >
                      <PlugZap className="h-3 w-3" />
                      {testingId === "editor" ? t("testingConnection") : t("testConnection")}
                    </button>
                  </Tip>
                </div>

                {testRes?.key === "editor" && (
                  <div
                    dir="ltr"
                    className={`flex items-start gap-2 rounded-lg border px-2.5 py-2 font-mono-num text-[10.5px] ${
                      testRes.res.ok
                        ? "border-[#3fb950]/35 bg-[#3fb950]/10 text-[var(--text-success)]"
                        : "border-[#f85149]/35 bg-[#f85149]/10 text-[var(--text-danger)]"
                    }`}
                  >
                    {testRes.res.ok ? (
                      <CheckCircle2 className="h-3.5 w-3.5 mt-0.5 shrink-0" />
                    ) : (
                      <AlertCircle className="h-3.5 w-3.5 mt-0.5 shrink-0" />
                    )}
                    <span className="break-words">{testRes.res.message}</span>
                  </div>
                )}

                <div className="grid grid-cols-2 gap-2.5">
                  <label className="flex flex-col gap-1">
                    <span className="text-[10px] font-bold tracking-wider text-[var(--text-muted)] uppercase">
                      {t("modemNameLabel")}
                    </span>
                    <input
                      value={mName}
                      onChange={(e) => setMName(e.target.value)}
                      placeholder={t("modemNamePlaceholder")}
                      maxLength={40}
                      className={inputCls}
                    />
                  </label>
                  <label className="flex flex-col gap-1">
                    <span className="text-[10px] font-bold tracking-wider text-[var(--text-muted)] uppercase">
                      {t("modemDriverLabel")}
                    </span>
                    <select
                      value={mDriver}
                      onChange={(e) => setMDriver(e.target.value as ModemDriverKind)}
                      className={inputCls}
                    >
                      {driverOptions.map((d) => (
                        <option key={d.kind} value={d.kind}>
                          {driverLabel(d.kind, d.label)}
                        </option>
                      ))}
                    </select>
                  </label>
                </div>

                <div className="grid grid-cols-2 gap-2.5">
                  <Tip as="div" className="block min-w-0" title={t("tipSetIpTitle")} body={t("tipSetIpBody")}>
                    <label className="flex flex-col gap-1">
                      <span className="text-[10px] font-bold tracking-wider text-[var(--text-muted)] uppercase">
                        <BidiText text={t("modemIpLabel")} />
                      </span>
                      <input
                        dir="ltr"
                        value={mHost}
                        onChange={(e) => setMHost(e.target.value)}
                        className={`${inputCls} font-mono-num`}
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
                        value={mUser}
                        onChange={(e) => setMUser(e.target.value)}
                        placeholder="Admin"
                        className={inputCls}
                      />
                    </label>
                  </Tip>
                </div>

                <Tip as="div" className="block" title={t("tipSetPassTitle")} body={t("tipSetPassBody")}>
                  <label className="flex flex-col gap-1">
                    <span className="text-[10px] font-bold tracking-wider text-[var(--text-muted)] uppercase">
                      {t("passwordLabel")} {mHasSavedPass ? t("passwordKeepHint") : ""}
                    </span>
                    <div className="relative">
                      <input
                        dir={mPass ? "ltr" : dir}
                        type={mShowPass ? "text" : "password"}
                        value={mPass}
                        onChange={(e) => setMPass(e.target.value)}
                        placeholder={mHasSavedPass ? "••••••••" : t("passwordPlaceholder")}
                        className={`${inputCls} w-full ps-3 pe-9`}
                      />
                      <button
                        type="button"
                        tabIndex={-1}
                        aria-label={mShowPass ? t("hidePassword") : t("showPassword")}
                        onClick={() => setMShowPass((v) => !v)}
                        className="absolute end-2 top-1/2 -translate-y-1/2 rounded p-1 text-[var(--text-dim)] hover:text-[var(--text-primary)] cursor-pointer"
                      >
                        {mShowPass ? <EyeOff className="h-3.5 w-3.5" /> : <Eye className="h-3.5 w-3.5" />}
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
                      value={mProxy}
                      onChange={(e) => setMProxy(e.target.value)}
                      placeholder={t("customProxyPlaceholder")}
                      className={`${inputCls} font-mono-num`}
                    />
                  </label>
                </Tip>

                <div className="flex justify-end gap-2 pt-1">
                  <button
                    type="button"
                    disabled={mSaving}
                    onClick={() => {
                      setEditingId(null);
                      setTestRes(null);
                    }}
                    className="rounded-lg border border-[var(--border)] bg-[var(--bg-chip)] px-3 py-1 text-[11px] text-[var(--text-secondary)] hover:bg-[var(--bg-chip-hover)] cursor-pointer"
                  >
                    {t("cancel")}
                  </button>
                  <button
                    type="button"
                    disabled={mSaving || !mHost.trim()}
                    onClick={handleSaveProfileClick}
                    className="rounded-lg bg-[#238636] px-3 py-1 text-[11px] font-semibold text-white hover:bg-[#2ea043] disabled:opacity-45 cursor-pointer"
                  >
                    {mSaving ? t("saving") : t("saveModem")}
                  </button>
                </div>
              </div>
            )}
          </div>

          {/* Section 3: Targets & Automation */}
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
            disabled={saving || mSaving}
            onClick={onClose}
            className="rounded-lg border border-[var(--border)] bg-[var(--bg-chip)] px-3 py-1.5 text-[12px] font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-chip-hover)] disabled:opacity-40 cursor-pointer"
          >
            {t("cancel")}
          </button>
          <button
            type="submit"
            disabled={saving || mSaving}
            className="rounded-lg bg-[#1f6feb] px-3.5 py-1.5 text-[12px] font-semibold text-white hover:bg-[#388bfd] disabled:opacity-50 cursor-pointer"
          >
            {saving ? t("saving") : t("saveSettings")}
          </button>
        </div>
      </form>
    </div>
  );
}
