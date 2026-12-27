// Шипы на нижнем крае острова под музыку, как у магнитной жидкости.

/** Шаг между остриями. */
export const SPIKE_PERIOD = 18;
/** На сколько самое высокое остриё выступает вниз. */
export const SPIKE_HEIGHT = 8;

export type Spikes = {
  /** Спектр от низких к высоким, 0..1. */
  bands: number[];
  /** Фаза: острия чуть «дышат» между собой. */
  phase: number;
  /** Высота по частотам, а не общая громкость. */
  byFrequency: boolean;
};

export type Wave = Spikes & {
  center: number;
  width: number;
  /** Нижний край острова. */
  bottom: number;
  radius: number;
};

/**
 * Автоусиление: тихая речь и громкая музыка дают заметную волну.
 * `peak` — недавний максимум, он медленно спадает.
 */
export function normalize(bands: number[], peak: number): { bands: number[]; peak: number } {
  const next = Math.max(peak * 0.97, ...bands, 0);
  // Ниже этого — тишина: шум не раздувается.
  if (next < 0.012) return { bands: bands.map(() => 0), peak: next };
  const gain = 0.9 / Math.max(next, 0.07);
  return { bands: bands.map((v) => Math.min(1, v * gain)), peak: next };
}

/**
 * Насколько край в точке `x` опускается ниже обычного. Впадины между остриями
 * круглые, сами острия смотрят вниз; к концам отрезка `from…to` шипы гаснут.
 */
export function spikeDepth(x: number, from: number, to: number, { bands, phase, byFrequency }: Spikes): number {
  if (!bands.length || x <= from || x >= to) return 0;
  // Остриё всегда ровно посередине, поэтому рисунок симметричен.
  const offset = (x - (from + to) / 2) / SPIKE_PERIOD;
  const spike = Math.round(offset);
  let level = Math.min(1, (bands.reduce((a, b) => a + b, 0) / bands.length) * 1.8);
  if (byFrequency) {
    const at = ((x - from) / (to - from)) * (bands.length - 1);
    const i = Math.floor(at);
    level = bands[i] + ((bands[i + 1] ?? bands[i]) - bands[i]) * (at - i);
  }
  const breathing = 0.7 + 0.3 * Math.abs(Math.cos(spike * 2.3 + phase * 0.6));
  const fade = Math.min(1, (x - from) / SPIKE_PERIOD, (to - x) / SPIKE_PERIOD);
  const shape = 1 - Math.sin(Math.PI * Math.abs(offset - spike));
  return shape * level * breathing * fade * SPIKE_HEIGHT;
}

/** Точки по ширине края: частый шаг и обязательно вершина каждого острия. */
export function spikePoints(from: number, to: number): number[] {
  const middle = (from + to) / 2;
  const step = SPIKE_PERIOD / 12;
  const first = Math.ceil((from - middle) / step);
  const last = Math.floor((to - middle) / step);
  const points: number[] = [];
  for (let n = first; n <= last; n++) points.push(middle + n * step);
  return points;
}

/** Цветная линия вдоль зубчатого края, чуть внутри чёрной формы. */
export function wavePath({ center, width, bottom, radius, ...spikes }: Wave): string {
  const from = center - width / 2 + radius;
  const to = center + width / 2 - radius;
  if (to <= from) return "";
  return spikePoints(from, to)
    .map((x, i) => `${i ? "L" : "M"} ${x.toFixed(1)} ${(bottom - 2 + spikeDepth(x, from, to, spikes)).toFixed(2)}`)
    .join(" ");
}

/** Средний насыщенный цвет обложки. Пустая строка, если не вышло. */
export async function coverColor(art: string): Promise<string> {
  const image = new Image();
  image.src = art;
  await image.decode();
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 12;
  const ctx = canvas.getContext("2d")!;
  ctx.drawImage(image, 0, 0, 12, 12);
  const data = ctx.getImageData(0, 0, 12, 12).data;
  let sum = [0, 0, 0];
  let total = 0;
  for (let i = 0; i < data.length; i += 4) {
    const pixel = [data[i], data[i + 1], data[i + 2]];
    // Яркие и насыщенные точки значат больше серых.
    const weight = (Math.max(...pixel) - Math.min(...pixel) + 8) * (Math.max(...pixel) / 255);
    sum = sum.map((s, c) => s + pixel[c] * weight);
    total += weight;
  }
  if (!total) return "";
  const mean = sum.map((s) => s / total);
  // Тёмные обложки осветляются, иначе волну не видно на чёрном.
  const lift = Math.max(1, 190 / Math.max(1, ...mean));
  return `rgb(${mean.map((v) => Math.min(255, Math.round(v * lift))).join(", ")})`;
}

/** Серым цветом включённое не отличить от выключенного. */
export const isVivid = (color: string) => {
  const parts = (color.match(/\d+/g) ?? []).map(Number);
  return parts.length === 3 && Math.max(...parts) - Math.min(...parts) >= 60;
};
