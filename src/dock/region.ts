import type { DockViewport, Rect } from "../bridge";

type Request = { key: string; rects: Rect[]; viewport: DockViewport; failures: number };
const RETRY = [60, 200, 600];

/** Windows owns the last successful region, not the last attempted one.
 * One in-flight IPC only; a new request replaces the pending geometry.
 * Retry only the latest request, and only for a bounded burst. */
export function dockRegion(send: (rects: Rect[], viewport: DockViewport) => Promise<void>, report: (error: unknown) => void) {
  let wanted: Request | undefined;
  let applied: Request | undefined;
  let busy = false;
  let disposed = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const cancelRetry = () => {
    if (timer !== undefined) clearTimeout(timer);
    timer = undefined;
  };
  const drain = async () => {
    if (busy || timer !== undefined || disposed) return;
    busy = true;
    try {
      while (!disposed && wanted && applied !== wanted) {
        const request: Request = wanted;
        if (request.failures > RETRY.length) return;
        try {
          await send(request.rects, request.viewport);
          applied = request;
        } catch (error) {
          if (disposed || wanted !== request) continue;
          const delay = RETRY[request.failures++];
          if (delay === undefined) report(error);
          else timer = setTimeout(() => {
            timer = undefined;
            void drain();
          }, delay);
          return;
        }
      }
    } finally { busy = false; }
  };
  return {
    update(rects: Rect[], viewport: DockViewport, force = false) {
      if (disposed) return;
      const key = JSON.stringify([viewport, rects]);
      if (!force && wanted?.key === key) return;
      cancelRetry();
      wanted = { key, rects, viewport, failures: 0 };
      void drain();
    },
    dispose() {
      disposed = true;
      cancelRetry();
    },
  };
}

/** Stable layout geometry. The bar is translated vertically during auto-hide;
 * the card's entrance animation translates by up to 8 logical pixels down. */
export function dockRects(
  bar: Rect, cards: Rect[], viewportHeight: number,
  topEdge: boolean, away: boolean, side: number, over: number,
): Rect[] {
  if (away) return [{ x: bar.x, y: topEdge ? 0 : viewportHeight - 2, width: bar.width, height: 2 }];
  const top = topEdge ? 0 : bar.y - over;
  const bottom = topEdge ? bar.y + bar.height + over : viewportHeight;
  return [
    { x: bar.x - side, y: top, width: bar.width + side * 2, height: bottom - top },
    ...cards.map((card) => ({
      x: card.x - 6, y: card.y - 6, width: card.width + 12, height: card.height + 15,
    })),
  ];
}
