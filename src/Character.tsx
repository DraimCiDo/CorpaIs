// Персонажи пилюли. Все нарисованы для CorpaIs.
import type { CSSProperties } from "react";
import { Grid, Items } from "./pixels";
import { EyesAt, SPRITES, Sprite } from "./sprites";

export type Mood = "idle" | "music" | "thinking" | "done" | "alert" | "file" | "sleep";
export type Look = { x: number; y: number };

export const MOODS: [Mood, string][] = [
  ["idle", "Покой"],
  ["music", "Музыка"],
  ["thinking", "ИИ думает"],
  ["done", "Готово"],
  ["alert", "Внимание"],
  ["file", "Файл"],
  ["sleep", "Сон"],
];

/** Группы галереи. «liquid» и «none» — это сам остров, без фигурки. */
export const GROUPS: [string, [id: string, name: string][]][] = [
  ["Остров", [["liquid", "Жидкий остров"], ["tail", "Хвост"], ["legs", "Остров на ножках"], ["none", "Без персонажа"]]],
  ["Новый год", [["snowman", "Снеговик"], ["santa", "Дед Мороз"], ["bullfinch", "Снегирь"], ["gingerbread", "Пряник"], ["reindeer", "Олень"]]],
  ["Персонажи", [
    ["pixel", "Пиксель"], ["spark", "Искра"], ["eyes", "Глазки"], ["robot", "Робот"], ["cat", "Котик"], ["drop", "Капля"],
    ["jellyfish", "Медуза"], ["sloth", "Ленивец"], ["astronaut", "Космонавт"], ["sprout", "Росток"], ["swarm", "Рой"],
    ["kaomoji", "Каомодзи"], ["ghost", "Привидение"],
  ]],
  ["Существа", [["hamster", "Хомяк в колесе"], ["stickman", "Человечек"], ["koi", "Рыбка-кои"], ["snail", "Улитка"]]],
  ["Вещи", [["flame", "Костёр"], ["lava", "Лава-лампа"], ["lens", "Объектив"], ["coffee", "Кофе"], ["cradle", "Маятник Ньютона"], ["pulse", "Пульс"]]],
];

export const CHARACTERS = GROUPS.flatMap(([, list]) => list);

const TONE: Record<Mood, string> = {
  idle: "#8ea2ff", music: "#d88cff", thinking: "#5ad1ff", done: "#4cd08a", alert: "#ff9f0a", file: "#8ea2ff", sleep: "#8a8fa8",
};

function Eyes({ at, look, mood }: { at: EyesAt; look: Look; mood: Mood }) {
  const { left, right, size, color = "K", shine } = at;
  const dx = mood === "thinking" ? 1 : Math.round(look.x);
  const dy = mood === "thinking" ? -1 : mood === "file" ? 1 : Math.round(look.y);
  const eye = (x: number) => {
    const y = at.y;
    if (size === 6) {
      const [cx, cy] = [x + dx, y + dy];
      return mood === "alert"
        ? `${color} ${cx - 1} ${cy} 8 6, ${color} ${cx} ${cy - 1} 6 8, K ${cx + 2} ${cy + 2} 2 2`
        : `${color} ${cx} ${cy + 1} 6 4, ${color} ${cx + 1} ${cy} 4 6, ${shine} ${cx + 1} ${cy + 1} 2 2`;
    }
    if (mood === "done") return `${color} ${x} ${y} ${size} 1, ${color} ${x - 1} ${y + 1}, ${color} ${x + size} ${y + 1}`;
    if (mood === "sleep") return `${color} ${x} ${y + 1} ${size} 1, ${color} ${x - 1} ${y}, ${color} ${x + size} ${y}`;
    const top = y + dy - (mood === "alert" ? 1 : 0);
    const height = mood === "alert" ? 3 : 2;
    return `${color} ${x + dx} ${top} ${size} ${height}` + (shine ? `, ${shine} ${x + dx} ${top}` : "");
  };
  return <Items text={right === undefined ? eye(left) : `${eye(left)}, ${eye(right)}`} motion={mood === "sleep" || mood === "done" ? undefined : "px-eyes"} />;
}

const MOVES: Record<Mood, string> = { idle: "", music: "bob", thinking: "", done: "hop", alert: "shake", file: "", sleep: "breathe" };

type Layer = { text: string; motion: string; free: boolean; place: "back" | "under" | "over" };
const parsed = new Map<string, Layer[]>();

function layersOf(source: string): Layer[] {
  let layers = parsed.get(source);
  if (!layers) {
    layers = source.split("\n").map((line) => {
      const at = line.indexOf(":");
      const words = at < 0 ? [] : line.slice(0, at).split(" ");
      const motion = words.filter((w) => !["free", "back", "under"].includes(w)).map((w) => `px-${w}`).join(" ");
      return { text: line.slice(at + 1), motion, free: words.includes("free"), place: words.includes("back") ? "back" : words.includes("under") ? "under" : "over" };
    });
    parsed.set(source, layers);
  }
  return layers;
}

function Body({ sprite, look, mood }: { sprite: Sprite; look: Look; mood: Mood }) {
  const own = sprite.poses?.[mood];
  const pose = own === undefined ? sprite.body : own;
  const eyes = sprite.eyesIn?.[mood] === undefined ? sprite.eyes : sprite.eyesIn[mood];
  const move = sprite.move?.[mood] ?? MOVES[mood];
  const layers = [sprite.always, sprite.layers?.[mood]].flatMap((source) => (source ? layersOf(source) : []));
  const draw = (free: boolean, place: Layer["place"]) =>
    layers.filter((l) => l.free === free && l.place === place).map((l, i) => <Items key={i} text={l.text} motion={l.motion} />);
  return (
    <>
      {draw(true, "back")}
      <g className={move ? `px-${move}` : undefined}>
        {draw(false, "back")}
        {typeof pose === "string" ? <Grid text={pose} /> : pose && (
          <>
            <Grid text={pose[0]} motion="px-a" />
            <Grid text={pose[1]} motion="px-b" />
          </>
        )}
        {draw(false, "under")}
        {eyes && <Eyes at={eyes} look={look} mood={mood} />}
        {draw(false, "over")}
      </g>
      {draw(true, "over")}
    </>
  );
}

export const characterSize = (large: boolean) => (large ? 48 : 32);
export const characterSpace = (large: boolean) => (large ? 64 : 44);
export const hasBody = (kind: string) => kind in SPRITES;

export function Character({ kind, mood = "idle", look = { x: 0, y: 0 }, size = 32 }: {
  kind: string;
  mood?: Mood;
  look?: Look;
  size?: number;
}) {
  const sprite = SPRITES[kind];
  if (!sprite) return null;
  return (
    <svg className={`character is-${mood}`} width={size} height={size} viewBox="0 0 16 16" shapeRendering="crispEdges" style={{ "--tone": TONE[mood] } as CSSProperties} aria-hidden>
      <Body sprite={sprite} look={look} mood={mood} />
    </svg>
  );
}
