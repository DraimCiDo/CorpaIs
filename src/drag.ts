import { PointerEvent, useRef } from "react";
import { startDrag } from "@crabnebula/tauri-plugin-drag";
import { inTauri } from "./bridge";

const BLANK =
  "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";

let dragging = false;
export const isDraggingOut = () => dragging;

export function useDragOut(onError: (message: string) => void) {
  const from = useRef<{ x: number; y: number } | null>(null);
  return (paths: string[], icon: string | null) => ({
    onPointerDown: (e: PointerEvent) => {
      if (e.button === 0) from.current = { x: e.clientX, y: e.clientY };
    },
    onPointerMove: (e: PointerEvent) => {
      const start = from.current;
      if (!start || e.buttons !== 1 || Math.hypot(e.clientX - start.x, e.clientY - start.y) < 6) return;
      from.current = null;
      if (!inTauri) return;
      dragging = true;
      startDrag({ item: paths, icon: icon ?? BLANK }, () => (dragging = false)).catch((error) => {
        dragging = false;
        onError(String(error));
      });
    },
  });
}
