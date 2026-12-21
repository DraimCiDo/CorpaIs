export const GIF_SECONDS = 15;
export const MIN_SECONDS = 1;

export type Range = { from: number; to: number };

export const clock = (seconds: number) => {
  const total = Math.floor(seconds);
  return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, "0")}`;
};

export function moveEdge(range: Range, edge: keyof Range, value: number, duration: number): Range {
  const gap = Math.min(MIN_SECONDS, duration);
  return edge === "from"
    ? { ...range, from: Math.max(0, Math.min(value, range.to - gap)) }
    : { ...range, to: Math.min(duration, Math.max(value, range.from + gap)) };
}
