/** Center of the *visible bar*, never the Start button or app strip. */
export function barCenter(rect: Pick<DOMRect, "left" | "width"> | null, viewportWidth: number): number {
  const width = Number.isFinite(viewportWidth) && viewportWidth > 0 ? viewportWidth : 0;
  if (!rect || !Number.isFinite(rect.left) || !Number.isFinite(rect.width) || rect.width <= 0) return width / 2;
  const left = Math.max(0, rect.left);
  const right = Math.min(width, rect.left + rect.width);
  return right > left ? left + (right - left) / 2 : width / 2;
}
