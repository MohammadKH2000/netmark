import { useEffect, useMemo, useRef, useState } from "react";
import {
  Bookmark,
  BookmarkPlus,
  ChevronDown,
  RotateCcw,
  Check,
  Cpu,
  Pencil,
  Trash2,
  Zap,
  X,
} from "lucide-react";
import type { AppWatchEvent, CustomPreset, TelemetryPayload } from "../types";
import { useI18n } from "../i18n";
import { BidiText } from "../utils/bidi";
import { Tip } from "./Tooltip";
import { CardChrome } from "./CardChrome";

interface Props {
  customPresets: CustomPreset[];
  telemetry: TelemetryPayload | null;
  busy: boolean;
  appWatchEnabled: boolean;
  appWatchProcess: string;
  appWatchBands: string;
  appWatchCooldownS: number;
  appWatchState: AppWatchEvent;
  onToggleAppWatch: () => void;
  onSavePresets: (next: CustomPreset[]) => void;
  onApplyBands: (rat: string, bands: string, label: string) => void;
  onDragStart?: (e: React.PointerEvent) => void;
  onHide?: () => void;
  dragClassName?: string;
}

const PRIMARY_BANDS = ["B1", "B3", "B7", "B42", "B40", "B41"];
const EXTRA_BANDS = ["B8", "B20", "B28", "B38"];

function canonicalSort(bands: string[]): string[] {
  return [...new Set(bands)].sort((a, b) => {
    const na = Number(a.replace(/\D+/g, "")) || 0;
    const nb = Number(b.replace(/\D+/g, "")) || 0;
    return na - nb;
  });
}

function sameBands(a: string[], b: string[]): boolean {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    if (a[i] !== b[i]) return false;
  }
  return true;
}

export function BandControlCard({
  customPresets,
  telemetry,
  busy,
  appWatchEnabled,
  appWatchProcess,
  appWatchBands,
  appWatchCooldownS,
  appWatchState,
  onToggleAppWatch,
  onSavePresets,
  onApplyBands,
  onDragStart,
  onHide,
  dragClassName = "",
}: Props) {
  const { t, bandTip, ratLabel } = useI18n();
  const [draftRat, setDraftRat] = useState("3");
  const [draftBands, setDraftBands] = useState<string[]>([]);
  const [dirty, setDirty] = useState(false);

  const [moreOpen, setMoreOpen] = useState(false);
  const [presetsOpen, setPresetsOpen] = useState(false);
  const [saveOpen, setSaveOpen] = useState(false);
  const [presetName, setPresetName] = useState("");
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [renameVal, setRenameVal] = useState("");

  const moreRef = useRef<HTMLDivElement>(null);
  const presetsRef = useRef<HTMLDivElement>(null);
  const saveRef = useRef<HTMLDivElement>(null);

  const ratOptions = useMemo(
    () => [
      { value: "3", label: t("rat4gOnly") },
      { value: "5", label: t("rat4g3g") },
      { value: "19", label: t("rat5gNsa") },
      { value: "15", label: t("rat5gSa") },
      { value: "21", label: t("rat5g4gAuto") },
    ],
    [t],
  );

  const hasState = Boolean(telemetry?.has_modem_state);
  const liveRat = telemetry?.rat_mode || "3";
  const liveHas5g = Boolean(telemetry?.lock.bands_5g.length);
  const liveBands4g = useMemo(
    () => (hasState ? canonicalSort(telemetry!.lock.bands_4g) : []),
    [hasState, telemetry],
  );
  const liveIsFull =
    hasState &&
    liveBands4g.length === 0 &&
    !liveHas5g &&
    telemetry!.lock.state.toUpperCase() === "FULL";

  const liveSet = useMemo(() => new Set(liveBands4g), [liveBands4g]);
  const draftSet = useMemo(() => new Set(draftBands), [draftBands]);

  useEffect(() => {
    if (!hasState || dirty) return;
    setDraftRat(liveRat);
    setDraftBands(liveIsFull ? [] : liveBands4g);
  }, [hasState, dirty, liveRat, liveIsFull, liveBands4g]);

  useEffect(() => {
    if (!moreOpen && !presetsOpen && !saveOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (moreOpen && moreRef.current && !moreRef.current.contains(target)) setMoreOpen(false);
      if (presetsOpen && presetsRef.current && !presetsRef.current.contains(target)) {
        setPresetsOpen(false);
        setRenamingId(null);
      }
      if (saveOpen && saveRef.current && !saveRef.current.contains(target)) setSaveOpen(false);
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        e.preventDefault();
        setMoreOpen(false);
        setPresetsOpen(false);
        setSaveOpen(false);
        setRenamingId(null);
      }
    };
    window.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [moreOpen, presetsOpen, saveOpen]);

  const isChanged = useMemo(() => {
    if (!hasState) return false;
    return (
      draftRat !== liveRat ||
      liveHas5g ||
      (draftBands.length === 0) !== liveIsFull ||
      !sameBands(draftBands, liveBands4g)
    );
  }, [hasState, draftRat, liveRat, liveHas5g, draftBands, liveIsFull, liveBands4g]);

  const syncDirtyIfMatching = (nextRat: string, nextBands: string[]) => {
    if (!hasState) {
      setDirty(true);
      return;
    }
    const matchesLive =
      nextRat === liveRat &&
      !liveHas5g &&
      (nextBands.length === 0) === liveIsFull &&
      sameBands(nextBands, liveBands4g);
    setDirty(!matchesLive);
  };

  const toggleBand = (band: string) => {
    const next = draftSet.has(band)
      ? draftBands.filter((b) => b !== band)
      : canonicalSort([...draftBands, band]);
    setDraftBands(next);
    syncDirtyIfMatching(draftRat, next);
  };

  const selectAuto = () => {
    setDraftBands([]);
    syncDirtyIfMatching(draftRat, []);
  };

  const handleRatChange = (nextRat: string) => {
    setDraftRat(nextRat);
    syncDirtyIfMatching(nextRat, draftBands);
  };

  const handleReset = () => {
    if (!hasState) return;
    setDraftRat(liveRat);
    setDraftBands(liveIsFull ? [] : liveBands4g);
    setDirty(false);
    setMoreOpen(false);
  };

  const matchedPreset = useMemo(() => {
    if (!hasState && !dirty) return null;
    return (
      customPresets.find((p) => {
        if (p.rat !== draftRat) return false;
        if (p.bands.toUpperCase() === "FULL") return draftBands.length === 0;
        const req = canonicalSort(p.bands.split(",").map((s) => s.trim().toUpperCase()).filter(Boolean));
        return sameBands(req, draftBands);
      }) ?? null
    );
  }, [hasState, dirty, customPresets, draftRat, draftBands]);

  const selectedExtraCount = useMemo(
    () => EXTRA_BANDS.filter((b) => draftSet.has(b)).length,
    [draftSet],
  );

  const ratLabelText =
    ratOptions.find((r) => r.value === draftRat)?.label ?? `Mode ${draftRat}`;

  const ratSelectOptions = useMemo(() => {
    if (ratOptions.some((r) => r.value === draftRat)) return ratOptions;
    return [...ratOptions, { value: draftRat, label: `Mode ${draftRat}` }];
  }, [draftRat, ratOptions]);

  const handleApply = () => {
    if (busy || !hasState || !isChanged) return;
    const bandsStr = draftBands.length === 0 ? "FULL" : draftBands.join(",");
    const displayName = matchedPreset
      ? matchedPreset.name
      : draftBands.length === 0
        ? `Auto (${ratLabelText})`
        : `Custom (${draftBands.join("+")})`;
    setDirty(false);
    setMoreOpen(false);
    onApplyBands(draftRat, bandsStr, displayName);
  };

  const handleSaveNewPreset = (e: React.FormEvent) => {
    e.preventDefault();
    const clean = presetName.trim();
    if (!clean) return;
    const bandsStr = draftBands.length === 0 ? "FULL" : draftBands.join(",");
    const next: CustomPreset = {
      id: `p_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 6)}`,
      name: clean.slice(0, 36),
      rat: draftRat,
      bands: bandsStr,
    };
    onSavePresets([...customPresets, next]);
    setPresetName("");
    setSaveOpen(false);
  };

  const handleLoadPreset = (p: CustomPreset) => {
    const bandsArr =
      p.bands.toUpperCase() === "FULL"
        ? []
        : canonicalSort(p.bands.split(",").map((s) => s.trim().toUpperCase()).filter(Boolean));
    setDraftRat(p.rat);
    setDraftBands(bandsArr);
    syncDirtyIfMatching(p.rat, bandsArr);
    setPresetsOpen(false);
  };

  const handleQuickApplyPreset = (p: CustomPreset) => {
    if (busy || !hasState) return;
    setDirty(false);
    setPresetsOpen(false);
    onApplyBands(p.rat, p.bands, p.name);
  };

  const commitRename = (id: string) => {
    const clean = renameVal.trim();
    if (clean) {
      onSavePresets(customPresets.map((p) => (p.id === id ? { ...p, name: clean.slice(0, 36) } : p)));
    }
    setRenamingId(null);
  };

  const deletePreset = (id: string) => {
    onSavePresets(customPresets.filter((p) => p.id !== id));
  };

  const hasWatchProc = appWatchProcess.trim().length > 0;
  const watchDetail = hasWatchProc
    ? `${appWatchProcess.trim()} -> ${appWatchBands} · cooldown ${appWatchCooldownS}s`
    : t("autoBandSet");
  const localizedWatchStatus = appWatchState.active
    ? t("active")
    : appWatchState.restore_in_s != null
      ? `${t("restoreInPrefix")} ${appWatchState.restore_in_s}s`
      : appWatchState.label || appWatchProcess;

  return (
    <section className={`group/card glass-card relative z-20 shrink-0 rounded-xl px-3 py-2 flex flex-col gap-2 ${dragClassName}`}>
      {/* Header Row */}
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2 min-w-0">
          <span className="text-[10px] font-bold tracking-wider text-[var(--text-muted)] uppercase">
            {t("cellularBands")}
          </span>
          {matchedPreset && (
            <Tip
              title={matchedPreset.name}
              body={t("tipPresetsMenuBody")}
              detail={`${ratLabel(matchedPreset.rat)} · ${matchedPreset.bands}`}
            >
              <span
                key={`${matchedPreset.id}-${isChanged ? "p" : "a"}`}
                className={`animate-badge-pop inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[10.5px] font-semibold transition-colors ${
                  isChanged
                    ? "border-dashed border-[#388bfd]/50 bg-[#1f6feb]/10 text-[var(--text-accent)]/90"
                    : "border-[#388bfd]/45 bg-[#1f6feb]/15 text-[var(--text-accent)] shadow-[0_0_10px_rgba(31,111,235,0.2)]"
                }`}
              >
                <Bookmark className="h-3 w-3 shrink-0" />
                <span className="truncate max-w-[160px]">{matchedPreset.name}</span>
                {isChanged && (
                  <span className="text-[9.5px] font-normal opacity-80">· {t("pending")}</span>
                )}
              </span>
            </Tip>
          )}
        </div>

        <div className="flex items-center gap-1.5 shrink-0">
          {/* Saved Custom Presets Dropdown (only shown when presets exist) */}
          {customPresets.length > 0 && (
            <div ref={presetsRef} className="relative">
              <Tip title={t("tipPresetsMenuTitle")} body={t("tipPresetsMenuBody")}>
                <button
                  type="button"
                  disabled={busy}
                  aria-expanded={presetsOpen}
                  onClick={() => {
                    setPresetsOpen((v) => !v);
                    setSaveOpen(false);
                  }}
                  className={`flex items-center gap-1 rounded-lg border px-2 py-0.5 text-[10.5px] font-medium transition-all duration-150 cursor-pointer disabled:opacity-40 ${
                    presetsOpen
                      ? "border-[#388bfd]/50 bg-[#1f6feb]/15 text-[var(--text-accent)]"
                      : "border-[var(--border)] bg-[var(--bg-chip)] text-[var(--text-secondary)] hover:border-[var(--border-strong)]"
                  }`}
                >
                  <Bookmark className="h-3 w-3 text-[var(--text-accent-icon)]" />
                  <span>{t("presets")}</span>
                  <span dir="ltr" className="font-mono-num text-[9.5px] text-[var(--text-muted)]">
                    ({customPresets.length})
                  </span>
                  <ChevronDown
                    className={`h-3 w-3 transition-transform duration-150 ${presetsOpen ? "rotate-180" : ""}`}
                  />
                </button>
              </Tip>

              {presetsOpen && (
                <div
                  style={{ boxShadow: "var(--popover-shadow)" }}
                  className="animate-popover-in absolute end-0 top-full z-40 mt-1.5 w-[270px] rounded-xl border border-[var(--border)] bg-[var(--bg-popover)] p-1.5 backdrop-blur-md"
                >
                  <div className="flex flex-col gap-1 max-h-[240px] overflow-y-auto">
                    {customPresets.map((p) => {
                      const isRenaming = renamingId === p.id;
                      const ratTxt = ratOptions.find((r) => r.value === p.rat)?.label ?? `Mode ${p.rat}`;
                      return (
                        <div
                          key={p.id}
                          className="flex items-center justify-between gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-2 py-1.5 hover:border-[var(--border-strong)]"
                        >
                          {isRenaming ? (
                            <form
                              className="flex flex-1 items-center gap-1"
                              onSubmit={(e) => {
                                e.preventDefault();
                                commitRename(p.id);
                              }}
                            >
                              <input
                                autoFocus
                                value={renameVal}
                                onChange={(e) => setRenameVal(e.target.value)}
                                className="min-w-0 flex-1 rounded border border-[#388bfd]/60 bg-[var(--bg-input)] px-1.5 py-0.5 text-[11px] text-[var(--text-strong)] outline-none"
                              />
                              <Tip body={t("savePreset")}>
                                <button
                                  type="submit"
                                  aria-label={t("savePreset")}
                                  className="rounded p-1 text-[var(--text-success)] hover:bg-[var(--bg-chip-hover)] cursor-pointer"
                                >
                                  <Check className="h-3 w-3" />
                                </button>
                              </Tip>
                              <Tip body={t("cancel")}>
                                <button
                                  type="button"
                                  aria-label={t("cancel")}
                                  onClick={() => setRenamingId(null)}
                                  className="rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-chip-hover)] cursor-pointer"
                                >
                                  <X className="h-3 w-3" />
                                </button>
                              </Tip>
                            </form>
                          ) : (
                            <>
                              <Tip body={t("loadPreset")} className="flex min-w-0 flex-1">
                                <button
                                  type="button"
                                  onClick={() => handleLoadPreset(p)}
                                  className="flex min-w-0 flex-1 flex-col text-start cursor-pointer"
                                >
                                  <span className="truncate text-[11.5px] font-semibold text-[var(--text-primary)]">
                                    {p.name}
                                  </span>
                                  <span className="text-[9.5px] text-[var(--text-muted)]">
                                    <BidiText text={ratTxt} /> ·{" "}
                                    <bdi dir="ltr" className="font-mono-num">
                                      {p.bands}
                                    </bdi>
                                  </span>
                                </button>
                              </Tip>
                              <div className="flex items-center gap-0.5 shrink-0">
                                <Tip body={t("applyNow")}>
                                  <button
                                    type="button"
                                    disabled={busy || !hasState}
                                    onClick={() => handleQuickApplyPreset(p)}
                                    className="rounded p-1 text-[var(--text-accent-icon)] hover:bg-[#1f6feb]/20 disabled:opacity-35 cursor-pointer"
                                  >
                                    <Zap className="h-3 w-3" />
                                  </button>
                                </Tip>
                                <Tip body={t("renamePreset")}>
                                  <button
                                    type="button"
                                    onClick={() => {
                                      setRenamingId(p.id);
                                      setRenameVal(p.name);
                                    }}
                                    className="rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-chip-hover)] hover:text-[var(--text-primary)] cursor-pointer"
                                  >
                                    <Pencil className="h-3 w-3" />
                                  </button>
                                </Tip>
                                <Tip body={t("deletePreset")}>
                                  <button
                                    type="button"
                                    onClick={() => deletePreset(p.id)}
                                    className="rounded p-1 text-[var(--text-muted)] hover:bg-[#f85149]/15 hover:text-[var(--text-danger)] cursor-pointer"
                                  >
                                    <Trash2 className="h-3 w-3" />
                                  </button>
                                </Tip>
                              </div>
                            </>
                          )}
                        </div>
                      );
                    })}
                  </div>
                </div>
              )}
            </div>
          )}

          {/* Save Current Selection as Preset */}
          <div ref={saveRef} className="relative">
            <Tip title={t("tipSavePresetTitle")} body={t("tipSavePresetBody")}>
              <button
                type="button"
                disabled={busy}
                onClick={() => {
                  setSaveOpen((v) => !v);
                  setPresetsOpen(false);
                }}
                className={`flex items-center gap-1 rounded-lg border px-2 py-0.5 text-[10.5px] font-medium transition-all duration-150 cursor-pointer disabled:opacity-40 ${
                  saveOpen
                    ? "border-[#388bfd]/50 bg-[#1f6feb]/15 text-[var(--text-accent)]"
                    : "border-[var(--border)] bg-[var(--bg-chip)] text-[var(--text-muted)] hover:border-[var(--border-strong)] hover:text-[var(--text-secondary)]"
                }`}
              >
                <BookmarkPlus className="h-3 w-3" />
                <span>{t("savePreset")}</span>
              </button>
            </Tip>

            {saveOpen && (
              <form
                onSubmit={handleSaveNewPreset}
                style={{ boxShadow: "var(--popover-shadow)" }}
                className="animate-popover-in absolute end-0 top-full z-40 mt-1.5 w-[240px] rounded-xl border border-[var(--border)] bg-[var(--bg-popover)] p-2.5 backdrop-blur-md flex flex-col gap-2"
              >
                <div className="flex items-center justify-between">
                  <span className="text-[10.5px] font-semibold text-[var(--text-primary)]">
                    {t("savePresetTitle")}
                  </span>
                  <span dir="ltr" className="font-mono-num text-[9.5px] text-[var(--text-accent)]">
                    {draftBands.length === 0 ? "FULL" : draftBands.join("+")}
                  </span>
                </div>
                <input
                  autoFocus
                  value={presetName}
                  onChange={(e) => setPresetName(e.target.value)}
                  placeholder={t("presetNamePlaceholder")}
                  maxLength={36}
                  className="rounded-lg border border-[var(--border)] bg-[var(--bg-input)] px-2.5 py-1 text-[11.5px] text-[var(--text-primary)] placeholder-[var(--text-faint)] outline-none focus:border-[#388bfd]"
                />
                <div className="flex justify-end gap-1.5">
                  <button
                    type="button"
                    onClick={() => setSaveOpen(false)}
                    className="rounded-md border border-[var(--border)] bg-[var(--bg-chip)] px-2 py-1 text-[10.5px] text-[var(--text-muted)] hover:text-[var(--text-primary)] cursor-pointer"
                  >
                    {t("cancel")}
                  </button>
                  <button
                    type="submit"
                    disabled={!presetName.trim()}
                    className="rounded-md bg-[#1f6feb] px-2.5 py-1 text-[10.5px] font-semibold text-white hover:bg-[#388bfd] disabled:opacity-40 cursor-pointer"
                  >
                    {t("savePreset")}
                  </button>
                </div>
              </form>
            )}
          </div>

          {/* Configurable App Auto-Band Pill */}
          <Tip title={t("tipAutoBandTitle")} body={t("tipAutoBandBody")} detail={watchDetail}>
            <button
              type="button"
              aria-pressed={hasWatchProc && appWatchEnabled}
              onClick={onToggleAppWatch}
              className={`flex items-center gap-1.5 rounded-lg border px-2 py-0.5 text-[10.5px] font-medium transition-all duration-150 active:scale-[0.97] cursor-pointer ${
                hasWatchProc && appWatchEnabled
                  ? "border-[#a371f7]/50 bg-[#a371f7]/15 text-[var(--text-purple)]"
                  : "border-[var(--border)] bg-[var(--bg-chip)] text-[var(--text-muted)] hover:border-[var(--border-strong)] hover:text-[var(--text-secondary)]"
              }`}
            >
              <Cpu className="h-3 w-3" />
              <span className="max-w-[180px] truncate">
                {t("autoBand")}
                {hasWatchProc && appWatchEnabled ? (
                  <>
                    {" · "}
                    <BidiText text={localizedWatchStatus} />
                  </>
                ) : hasWatchProc ? (
                  <>
                    {" ("}
                    <bdi dir="ltr">{appWatchProcess}</bdi>
                    {")"}
                  </>
                ) : null}
              </span>
            </button>
          </Tip>

          <CardChrome onDragStart={onDragStart} onHide={onHide} />
        </div>
      </div>

      {/* Band Mixer Row */}
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-1">
          {/* Auto / FULL Pill */}
          <Tip title={t("tipAutoFullTitle")} body={t("tipAutoFullBody")}>
            <button
              type="button"
              disabled={busy || !hasState}
              onClick={selectAuto}
              className={`relative flex items-center gap-1.5 rounded-lg border px-2.5 py-1 text-[11px] font-semibold transition-all duration-150 active:scale-[0.95] disabled:opacity-40 disabled:cursor-not-allowed cursor-pointer ${
                draftBands.length === 0
                  ? "border-[#388bfd]/70 bg-[#1f6feb]/20 text-[var(--text-accent)] shadow-[0_0_10px_rgba(31,111,235,0.2)]"
                  : "border-[var(--border)] bg-[var(--bg-subtle)] text-[var(--text-muted)] hover:border-[var(--border-strong)] hover:text-[var(--text-primary)]"
              }`}
            >
              {liveIsFull && draftBands.length > 0 && (
                <span className="h-1.5 w-1.5 rounded-full bg-[#3fb950]" />
              )}
              <span>{t("autoFull")}</span>
            </button>
          </Tip>

          <div className="h-4 w-px bg-[var(--divider)] mx-0.5" />

          {/* Primary Band Pills */}
          {PRIMARY_BANDS.map((band) => {
            const selected = draftSet.has(band);
            const isLive = liveSet.has(band);
            return (
              <Tip
                key={band}
                title={`LTE ${band}`}
                body={bandTip(band)}
                detail={isLive ? t("bandActiveNote") : t("bandToggleNote")}
              >
                <button
                  type="button"
                  disabled={busy || !hasState}
                  aria-pressed={selected}
                  onClick={() => toggleBand(band)}
                  className={`relative flex items-center gap-1 rounded-lg border px-2.5 py-1 font-mono-num text-[11px] font-semibold transition-all duration-150 active:scale-[0.95] disabled:opacity-40 disabled:cursor-not-allowed cursor-pointer ${
                    selected
                      ? "border-[#388bfd]/70 bg-[#1f6feb]/20 text-[var(--text-accent)] shadow-[0_0_10px_rgba(31,111,235,0.2)]"
                      : "border-[var(--border)] bg-[var(--bg-subtle)] text-[var(--text-muted)] hover:border-[var(--border-strong)] hover:text-[var(--text-primary)]"
                  }`}
                >
                  {isLive && !selected && <span className="h-1 w-1 rounded-full bg-[#3fb950]" />}
                  <span>
                    <bdi dir="ltr">{band}</bdi>
                  </span>
                </button>
              </Tip>
            );
          })}

          {/* More Bands Popover */}
          <div ref={moreRef} className="relative">
            <Tip title={t("tipMoreBandsTitle")} body={t("tipMoreBandsBody")}>
              <button
                type="button"
                disabled={busy || !hasState}
                aria-expanded={moreOpen}
                onClick={() => setMoreOpen((v) => !v)}
                className={`flex items-center gap-1 rounded-lg border px-2 py-1 text-[11px] font-medium transition-all duration-150 active:scale-[0.95] disabled:opacity-40 disabled:cursor-not-allowed cursor-pointer ${
                  selectedExtraCount > 0 || moreOpen
                    ? "border-[#388bfd]/50 bg-[#1f6feb]/15 text-[var(--text-accent)]"
                    : "border-[var(--border)] bg-[var(--bg-subtle)] text-[var(--text-muted)] hover:border-[var(--border-strong)] hover:text-[var(--text-primary)]"
                }`}
              >
                <span>
                  {selectedExtraCount > 0 ? (
                    <>
                      {t("moreBands")} (<bdi dir="ltr">{selectedExtraCount}</bdi>)
                    </>
                  ) : (
                    t("moreBands")
                  )}
                </span>
                <ChevronDown
                  className={`h-3 w-3 transition-transform duration-150 ${moreOpen ? "rotate-180" : ""}`}
                />
              </button>
            </Tip>

            {moreOpen && (
              <div
                style={{ boxShadow: "var(--popover-shadow)" }}
                className="animate-popover-in absolute start-0 top-full z-30 mt-1.5 flex items-center gap-1 rounded-xl border border-[var(--border)] bg-[var(--bg-popover)] p-1.5 backdrop-blur-md"
              >
                {EXTRA_BANDS.map((band) => {
                  const selected = draftSet.has(band);
                  const isLive = liveSet.has(band);
                  return (
                    <Tip
                      key={band}
                      title={`LTE ${band}`}
                      body={bandTip(band)}
                      detail={isLive ? t("bandActiveNote") : t("bandToggleNote")}
                    >
                      <button
                        type="button"
                        aria-pressed={selected}
                        onClick={() => toggleBand(band)}
                        className={`relative flex items-center gap-1 rounded-lg border px-2.5 py-1 font-mono-num text-[11px] font-semibold transition-all duration-150 active:scale-[0.95] cursor-pointer whitespace-nowrap ${
                          selected
                            ? "border-[#388bfd]/70 bg-[#1f6feb]/20 text-[var(--text-accent)] shadow-[0_0_10px_rgba(31,111,235,0.2)]"
                            : "border-[var(--border)] bg-[var(--bg-subtle-2)] text-[var(--text-muted)] hover:border-[var(--border-strong)] hover:text-[var(--text-primary)]"
                        }`}
                      >
                        {isLive && !selected && <span className="h-1 w-1 rounded-full bg-[#3fb950]" />}
                        <span>
                    <bdi dir="ltr">{band}</bdi>
                  </span>
                      </button>
                    </Tip>
                  );
                })}
              </div>
            )}
          </div>
        </div>

        {/* Right Controls: RAT + Reset + Apply */}
        <div className="flex items-center gap-1.5 shrink-0">
          <Tip title={t("tipRatSelectTitle")} body={t("tipRatSelectBody")}>
            <select
              value={draftRat}
              disabled={busy || !hasState}
              onChange={(e) => handleRatChange(e.target.value)}
              aria-label={t("tipRatSelectTitle")}
              className="rounded-lg border border-[var(--border)] bg-[var(--bg-subtle)] px-2 py-1 text-[11px] text-[var(--text-primary)] outline-none transition-colors focus:border-[#388bfd] disabled:opacity-40"
            >
              {ratSelectOptions.map((opt) => (
                <option key={opt.value} value={opt.value}>
                  {opt.label}
                </option>
              ))}
            </select>
          </Tip>

          {isChanged && (
            <Tip title={t("tipResetBandsTitle")} body={t("tipResetBandsBody")}>
              <button
                type="button"
                disabled={busy}
                onClick={handleReset}
                className="animate-badge-pop flex items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--bg-chip)] px-2 py-1 text-[11px] font-medium text-[var(--text-secondary)] transition-all duration-150 hover:bg-[var(--bg-chip-hover)] active:scale-[0.97] disabled:opacity-40 cursor-pointer"
              >
                <RotateCcw className="h-3 w-3" />
                <span>{t("reset")}</span>
              </button>
            </Tip>
          )}

          <Tip
            title={t("tipApplyBandsTitle")}
            body={t("tipApplyBandsBody")}
            detail={`${ratLabelText} · ${draftBands.length === 0 ? "FULL" : draftBands.join(" + ")}`}
          >
            <button
              type="button"
              disabled={busy || !hasState || !isChanged}
              onClick={handleApply}
              className={`flex items-center gap-1 rounded-lg px-2.5 py-1 text-[11px] font-semibold transition-all duration-150 cursor-pointer disabled:cursor-not-allowed ${
                !busy && hasState && isChanged
                  ? "bg-[#1f6feb] text-white shadow-[0_0_14px_rgba(31,111,235,0.4)] hover:bg-[#388bfd] active:scale-[0.97]"
                  : "border border-[var(--border-subtle)] bg-[var(--bg-chip)] text-[var(--text-faint)]"
              }`}
            >
              <Check className="h-3 w-3" />
              <span>{t("apply")}</span>
            </button>
          </Tip>
        </div>
      </div>
    </section>
  );
}
