// Где стоят карточки своего Alt+Tab. Правила ряда — из PixelPerch (MIT), см. THIRD_PARTY.md.

export type Spot = { x: number; y: number; width: number; height: number; scale: number; opacity: number };

const SMALL = 0.62;
const GAP = 36;

/** Размер крупной карточки на экране такого размера. */
export const cardSize = (width: number, height: number) => {
  const w = Math.min(width * 0.42, height * 0.8);
  // Под картинку остаётся место с пропорциями обычного экрана.
  return { width: w, height: (w - 24) * 0.58 + 60 };
};

/** Сколько карточек от середины, по кругу короткой стороной. */
export function distance(index: number, position: number, count: number): number {
  const raw = (((index - position) % count) + count) % count;
  return raw > count / 2 ? raw - count : raw;
}

/** Карточка в `away` шагах от середины экрана. */
export function spot(away: number, screen: { width: number; height: number }): Spot {
  const card = cardSize(screen.width, screen.height);
  const far = Math.abs(away);
  const scale = 1 - (1 - SMALL) * Math.min(far, 1);
  const first = card.width * (0.5 + SMALL / 2) + GAP;
  const shift = Math.min(far, 1) * first + Math.max(far - 1, 0) * (card.width * SMALL + GAP);
  const [width, height] = [card.width * scale, card.height * scale];
  return {
    x: screen.width / 2 + Math.sign(away) * shift - width / 2,
    y: (screen.height - height) / 2,
    width,
    height,
    scale,
    opacity: Math.max(0, Math.min(1, 2.6 - far)),
  };
}

/** Картинка окна с отношением сторон `ratio` посередине отведённого места. */
export function fitted(ratio: number, room: { x: number; y: number; width: number; height: number }) {
  const width = Math.min(room.width, room.height * ratio);
  const height = width / ratio;
  return { x: room.x + (room.width - width) / 2, y: room.y + (room.height - height) / 2, width, height };
}
