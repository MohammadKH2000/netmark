import { GripVertical, X } from "lucide-react";
import { useI18n } from "../i18n";
import { Tip } from "./Tooltip";

interface Props {
  onDragStart?: (e: React.PointerEvent) => void;
  onHide?: () => void;
  compact?: boolean;
}

export function CardChrome({ onDragStart, onHide, compact = false }: Props) {
  const { t } = useI18n();
  const iconCls = compact ? "h-3 w-3" : "h-3.5 w-3.5";
  const btnCls = compact ? "p-0.5" : "p-0.5";

  return (
    <span className="ms-0.5 inline-flex shrink-0 items-center gap-0.5 opacity-0 transition-opacity duration-150 group-hover/card:opacity-100 focus-within:opacity-100">
      {onDragStart && (
        <Tip title={t("tipDragCardTitle")} body={t("tipDragCardBody")}>
          <button
            type="button"
            aria-label={t("dragCard")}
            onPointerDown={onDragStart}
            className={`${btnCls} rounded text-[var(--text-dim)] hover:bg-[var(--bg-chip-hover)] hover:text-[var(--text-primary)] cursor-grab active:cursor-grabbing`}
          >
            <GripVertical className={iconCls} />
          </button>
        </Tip>
      )}
      {onHide && (
        <Tip title={t("tipHideCardTitle")} body={t("tipHideCardBody")}>
          <button
            type="button"
            aria-label={t("hideCard")}
            onClick={(e) => {
              e.stopPropagation();
              onHide();
            }}
            className={`${btnCls} rounded text-[var(--text-dim)] hover:bg-[#f85149]/15 hover:text-[var(--text-danger)] cursor-pointer`}
          >
            <X className={iconCls} />
          </button>
        </Tip>
      )}
    </span>
  );
}
