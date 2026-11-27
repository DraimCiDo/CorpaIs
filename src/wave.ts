// Цветная волна под островом, пока играет музыка.

export type Wave = {
  center: number;
  width: number;
  /** Нижний край острова. */
  bottom: number;
  radius: number;
  /** Спектр от низких к высоким, 0..1. */
  bands: number[];
  /** Фаза, чтобы волна двигалась. */
  phase: number;
  /** Высота по частотам, а не общая громкость. */
  byFrequency: boolean;
};

const STEP = 5;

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

export function wavePath({ center, width, bottom, radius, bands, phase, byFrequency }: Wave): string {
  const from = center - width / 2 + radius * 0.7;
  const to = center + width / 2 - radius * 0.7;
  if (to <= from) return "";
  const loudness = bands.length ? Math.min(1, bands.reduce((a, b) => a + b, 0) / bands.length * 1.8) : 0;
  let d = "";
  for (let x = from; x <= to; x += STEP) {
    const place = (x - from) / (to - from);
    // На концах волна сходит на нет.
    const envelope = Math.sin(Math.PI * place) ** 0.5 || 0;
    let level = loudness * Math.abs(Math.sin(x / 11 + phase));
    if (byFrequency && bands.length) {
      const at = place * (bands.length - 1);
      const i = Math.floor(at);
      level = bands[i] + ((bands[i + 1] ?? bands[i]) - bands[i]) * (at - i);
    }
    d += `${d ? " L" : "M"} ${x.toFixed(1)} ${(bottom + 4 + level * 13 * envelope).toFixed(2)}`;
  }
  return d;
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
