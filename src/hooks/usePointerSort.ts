import { useCallback, useEffect, useRef, useState } from "react";

export function reorderList<T>(list: T[], fromId: T, toId: T): T[] {
  const fromIdx = list.indexOf(fromId);
  const toIdx = list.indexOf(toId);
  if (fromIdx === -1 || toIdx === -1 || fromIdx === toIdx) return list;
  const next = [...list];
  const [moved] = next.splice(fromIdx, 1);
  next.splice(toIdx, 0, moved);
  return next;
}

/**
 * Pointer-event drag-and-drop reordering hook (works cleanly in WebView2 and
 * WebKitGTK without colliding with Tauri's native HTML5 file drop handler).
 */
export function usePointerSort<T extends string>(
  items: T[],
  onReorder: (next: T[]) => void,
  axis: "y" | "grid" = "y",
) {
  const [draggingId, setDraggingId] = useState<T | null>(null);
  const [overId, setOverId] = useState<T | null>(null);
  const refs = useRef<Map<T, HTMLElement>>(new Map());
  const itemsRef = useRef(items);
  const onReorderRef = useRef(onReorder);
  const draggingRef = useRef<T | null>(null);
  const overRef = useRef<T | null>(null);

  useEffect(() => {
    itemsRef.current = items;
  }, [items]);

  useEffect(() => {
    onReorderRef.current = onReorder;
  }, [onReorder]);

  const registerItem = useCallback(
    (id: T) => (el: HTMLElement | null) => {
      if (el) refs.current.set(id, el);
      else refs.current.delete(id);
    },
    [],
  );

  const hitTest = useCallback(
    (clientX: number, clientY: number): T | null => {
      let bestId: T | null = null;
      let bestDist = Infinity;

      for (const id of itemsRef.current) {
        const el = refs.current.get(id);
        if (!el) continue;
        const r = el.getBoundingClientRect();
        if (r.width === 0 || r.height === 0) continue;
        if (clientX >= r.left && clientX <= r.right && clientY >= r.top && clientY <= r.bottom) {
          return id;
        }
        const cx = r.left + r.width / 2;
        const cy = r.top + r.height / 2;
        const d = axis === "y" ? Math.abs(clientY - cy) : Math.hypot(clientX - cx, clientY - cy);
        if (d < bestDist) {
          bestDist = d;
          bestId = id;
        }
      }
      return bestId;
    },
    [axis],
  );

  const startDrag = useCallback(
    (id: T, e: React.PointerEvent) => {
      if (e.button !== 0) return;
      e.preventDefault();
      e.stopPropagation();

      draggingRef.current = id;
      overRef.current = id;
      setDraggingId(id);
      setOverId(id);
      const prevCursor = document.body.style.cursor;
      document.body.style.cursor = "grabbing";

      const onMove = (ev: PointerEvent) => {
        const target = hitTest(ev.clientX, ev.clientY);
        if (target && target !== overRef.current) {
          overRef.current = target;
          setOverId(target);
        }
      };

      const finish = (commit: boolean) => {
        window.removeEventListener("pointermove", onMove);
        window.removeEventListener("pointerup", onUp);
        window.removeEventListener("pointercancel", onCancel);
        document.body.style.cursor = prevCursor;

        const from = draggingRef.current;
        const to = overRef.current;
        draggingRef.current = null;
        overRef.current = null;
        setDraggingId(null);
        setOverId(null);

        if (commit && from && to && from !== to) {
          const next = reorderList(itemsRef.current, from, to);
          if (next !== itemsRef.current) onReorderRef.current(next);
        }
      };

      const onUp = () => finish(true);
      const onCancel = () => finish(false);

      window.addEventListener("pointermove", onMove);
      window.addEventListener("pointerup", onUp);
      window.addEventListener("pointercancel", onCancel);
    },
    [hitTest],
  );

  return {
    draggingId,
    overId,
    registerItem,
    startDrag,
  };
}
