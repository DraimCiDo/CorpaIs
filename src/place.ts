// Где раскрыть выпадающий список, чтобы он целиком остался внутри границ.

export type Box = { left: number; top: number; right: number; bottom: number };
export type Place = { left: number; top: number; width: number; maxHeight: number };

const GAP = 4;
const EDGE = 6;

export function placeList(anchor: Box, list: { width: number; height: number }, bounds: Box): Place {
  const width = Math.min(Math.max(list.width + 2, anchor.right - anchor.left), bounds.right - bounds.left - EDGE * 2);
  // Правый край под правым краем кнопки, пока это не выводит за левую границу.
  const wanted = anchor.left + width > bounds.right - EDGE ? anchor.right - width : anchor.left;
  const left = Math.max(bounds.left + EDGE, Math.min(wanted, bounds.right - EDGE - width));
  const below = bounds.bottom - EDGE - anchor.bottom - GAP;
  const above = anchor.top - GAP - bounds.top - EDGE;
  const height = list.height + 2;
  const down = height <= below || below >= above;
  const maxHeight = Math.max(0, Math.min(height, down ? below : above));
  return { left, width, maxHeight, top: down ? anchor.bottom + GAP : anchor.top - GAP - maxHeight };
}
