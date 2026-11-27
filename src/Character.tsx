// Персонажи пилюли. Все нарисованы для CorpaIs.
import { ReactNode } from "react";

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

/** Цвет настроения для тех, у кого нет лица. */
const TONE: Record<Mood, string> = {
  idle: "#8ea2ff", music: "#d88cff", thinking: "#5ad1ff", done: "#4cd08a", alert: "#ff9f0a", file: "#8ea2ff", sleep: "#6b6f86",
};

/** Пара глаз: зрачки смотрят на курсор, во сне закрыты, от радости щурятся. */
function Eyes({ y, gap, look, mood, color = "#111", white = false, x = 16 }: {
  y: number;
  gap: number;
  look: Look;
  mood: Mood;
  color?: string;
  white?: boolean;
  x?: number;
}) {
  const line = white ? "#ddd" : color;
  return (
    <g className="character-eyes">
      {[-gap, gap].map((side) => {
        const at = x + side;
        if (mood === "sleep") return <path key={side} d={`M${at - 2} ${y} q2 2 4 0`} stroke={line} strokeWidth="1.2" fill="none" />;
        if (mood === "done") return <path key={side} d={`M${at - 2} ${y + 1} q2 -3 4 0`} stroke={line} strokeWidth="1.4" fill="none" />;
        // Задумчивый смотрит вверх.
        const up = mood === "thinking" ? -1.2 : 0;
        return (
          <g key={side}>
            {white && <circle cx={at} cy={y} r="3.2" fill="#fff" />}
            <circle cx={at + look.x * 1.2} cy={y + look.y + up} r={mood === "alert" || mood === "file" ? 2.2 : 1.7} fill={color} />
          </g>
        );
      })}
    </g>
  );
}

type Draw = (look: Look, mood: Mood) => ReactNode;

const BODIES: Record<string, Draw> = {
  tail: () => (
    <path className="character-wag" d="M14 2 Q15 14 22 18 Q28 22 24 28" stroke="#f2a65a" strokeWidth="4.5" strokeLinecap="round" fill="none" />
  ),
  legs: (look, mood) => (
    <>
      <rect x="3" y="3" width="26" height="14" rx="6" fill="#000" stroke="#333" />
      <Eyes y={10} gap={5} look={look} mood={mood} white />
      <g className="character-wag" stroke="#666" strokeWidth="2" fill="none">
        <path d="M11 17 v9" />
        <path d="M21 17 v9" />
      </g>
      <path d="M8 27 h5 M19 27 h5" stroke="#ff6b4a" strokeWidth="3" strokeLinecap="round" />
    </>
  ),
  eyes: (look, mood) => <Eyes y={16} gap={6} look={look} mood={mood} white />,
  drop: (look, mood) => (
    <>
      <path d="M16 3 C20 10 26 15 26 20 a10 10 0 0 1 -20 0 C6 15 12 10 16 3 Z" fill="var(--accent)" />
      <Eyes y={19} gap={4} look={look} mood={mood} />
    </>
  ),
  cat: (look, mood) => (
    <>
      <path d="M6 14 L7 4 L13 9 Q16 8 19 9 L25 4 L26 14 Q28 28 16 28 Q4 28 6 14 Z" fill="#f2a65a" />
      <Eyes y={17} gap={4.5} look={look} mood={mood} />
      <path d="M14.5 21 q1.5 1.5 3 0 M2 20 h6 M24 20 h6" stroke="#5a3418" strokeWidth="1" fill="none" />
    </>
  ),
  ghost: (look, mood) => (
    <>
      <path d="M6 28 V15 a10 10 0 0 1 20 0 V28 l-4 -3 l-3 3 l-3 -3 l-3 3 l-3 -3 Z" fill="#eef0ff" />
      <Eyes y={15} gap={4} look={look} mood={mood} />
    </>
  ),
  robot: (look, mood) => (
    <>
      <path d="M16 3 v5" stroke="#9aa" strokeWidth="1.5" />
      <circle className="character-blink" cx="16" cy="3.5" r="2" fill={mood === "done" ? "#4cd08a" : "#ff6b5a"} />
      <rect x="5" y="8" width="22" height="19" rx="6" fill="#b9bec9" />
      <rect x="8" y="12" width="16" height="9" rx="4" fill="#1d2430" />
      <Eyes y={16.5} gap={4} look={look} mood={mood} color="#5ef2c2" />
    </>
  ),
  jellyfish: (look, mood) => (
    <>
      <path className="character-tail" d="M9 18 q-2 5 1 10 M14 18 q2 5 -1 10 M19 18 q-2 5 1 10 M23 18 q2 5 -1 10" stroke="#c79bff" strokeWidth="1.5" fill="none" />
      <path d="M5 18 a11 12 0 0 1 22 0 Z" fill="#c79bff" />
      <Eyes y={13} gap={4} look={look} mood={mood} />
    </>
  ),
  flame: (look, mood) => (
    <>
      <path d="M6 28 l20 -3 M6 25 l20 3" stroke="#7a4a28" strokeWidth="3" strokeLinecap="round" />
      <path className="character-flicker" d="M16 2 C18 9 24 12 24 19 a8 8 0 0 1 -16 0 C8 15 11 13 11 8 C14 10 15 11 15 13 C17 10 17 6 16 2 Z" fill={mood === "sleep" ? "#a3452a" : "#ff8a3d"} />
      <path d="M16 15 c3 3 4 4 4 7 a4 4 0 0 1 -8 0 c0 -3 2 -4 4 -7 Z" fill="#ffd35a" />
      <Eyes y={21} gap={3} look={look} mood={mood} />
    </>
  ),
  snowman: (look, mood) => (
    <>
      <circle cx="16" cy="23" r="8" fill="#eef6ff" />
      <circle cx="16" cy="12" r="6.5" fill="#fff" />
      <path d="M10 7 h12 M12 7 v-5 h8 v5" stroke="#4a5568" strokeWidth="2" fill="#4a5568" />
      <Eyes y={11} gap={2.5} look={look} mood={mood} />
      <path d="M16 13.5 l6 1.5 l-6 1 Z" fill="#ff8a3d" />
      <path d="M10 18 q6 3 12 0" stroke="#e5484d" strokeWidth="2.5" fill="none" />
    </>
  ),
  santa: (look, mood) => (
    <>
      <circle cx="16" cy="15" r="8" fill="#f2c4a0" />
      <path d="M7 11 Q10 1 20 3 Q27 5 26 12 L24 10 H8 Z" fill="#d93a3a" />
      <rect x="7" y="9" width="18" height="3" rx="1.5" fill="#fff" />
      <circle className="character-wag" cx="27" cy="13" r="3" fill="#fff" />
      <path d="M7 18 Q9 31 16 30 Q23 31 25 18 Q20 22 16 20 Q12 22 7 18 Z" fill="#f4f6fa" />
      <Eyes y={14.5} gap={3} look={look} mood={mood} />
    </>
  ),
  bullfinch: (look, mood) => (
    <>
      <path d="M3 22 L10 18 L9 25 Z" fill="#555c6b" />
      <ellipse cx="18" cy="19" rx="10" ry="9" fill="#8d95a5" />
      <path d="M13 17 Q27 14 28 20 Q26 28 17 28 Q12 24 13 17 Z" fill="#e8543f" />
      <path d="M10 14 Q12 5 21 6 Q28 8 27 14 Q19 12 10 14 Z" fill="#1c1f26" />
      <path d="M27 14 l4 2 l-4 2 Z" fill="#3b3f47" />
      <Eyes x={22} y={13} gap={2.5} look={look} mood={mood} white />
      <path className="character-tail" d="M12 19 q5 6 10 3" stroke="#565d6c" strokeWidth="2.5" fill="none" />
      <path d="M15 28 v3 M21 28 v3" stroke="#a66" strokeWidth="1.2" />
    </>
  ),
  gingerbread: (look, mood) => (
    <>
      <path className="character-wag" d="M9 17 L2 14 M23 17 L30 14" stroke="#c98a4b" strokeWidth="5" strokeLinecap="round" />
      <path d="M12 20 L8 29 M20 20 L24 29" stroke="#c98a4b" strokeWidth="6" strokeLinecap="round" />
      <rect x="10" y="13" width="12" height="12" rx="5" fill="#c98a4b" />
      <circle cx="16" cy="9" r="7" fill="#c98a4b" />
      <Eyes y={8} gap={2.6} look={look} mood={mood} />
      <path d="M13 11 q3 2.5 6 0" stroke="#fff" strokeWidth="1" fill="none" />
      <circle cx="16" cy="17" r="1.4" fill="#e5484d" />
      <circle cx="16" cy="22" r="1.4" fill="#4cd08a" />
    </>
  ),
  reindeer: (look, mood) => (
    <>
      <path className="character-sway" d="M11 10 L7 2 M9 6 L4 5 M21 10 L25 2 M23 6 L28 5" stroke="#d8c3a0" strokeWidth="1.8" strokeLinecap="round" fill="none" />
      <path d="M9 12 L2 13 L9 17 Z M23 12 L30 13 L23 17 Z" fill="#9b6a3f" />
      <path d="M8 13 Q16 6 24 13 Q24 25 16 28 Q8 25 8 13 Z" fill="#b07a48" />
      <ellipse cx="16" cy="23" rx="5" ry="4" fill="#e7cfae" />
      <circle cx="16" cy="21.5" r="2" fill={mood === "alert" ? "#ff4d4d" : "#4a2e1c"} />
      <Eyes y={15} gap={4} look={look} mood={mood} />
      <circle cx="16" cy="29.5" r="2" fill="#ffd35a" />
    </>
  ),
  pixel: (look, mood) => (
    <>
      <path d="M8 6 h16 v4 h4 v14 h-4 v4 h-4 v-4 h-8 v4 H8 v-4 H4 V10 h4 Z" fill={mood === "idle" ? "#e07b5a" : TONE[mood]} shapeRendering="crispEdges" />
      <g fill="#111" shapeRendering="crispEdges" transform={`translate(${Math.round(look.x) * 2} ${Math.round(look.y) * 2})`}>
        <rect x="10" y="13" width="4" height={mood === "sleep" ? 1 : 5} />
        <rect x="18" y="13" width="4" height={mood === "sleep" ? 1 : 5} />
      </g>
    </>
  ),
  spark: (look, mood) => (
    <>
      <path className="character-flicker" d="M16 1 L20 12 L31 16 L20 20 L16 31 L12 20 L1 16 L12 12 Z" fill={TONE[mood]} />
      <Eyes y={16} gap={3} look={look} mood={mood} />
    </>
  ),
  sloth: (look, mood) => (
    <g className="character-sway">
      <path d="M11 1 v14 M21 1 v14" stroke="#8a6d55" strokeWidth="4" strokeLinecap="round" />
      <circle cx="16" cy="20" r="10" fill="#a58468" />
      <ellipse cx="16" cy="21" rx="8" ry="7" fill="#e9d6c0" />
      <path d="M9 18 q3 -3 6 1 M23 18 q-3 -3 -6 1" stroke="#5a4335" strokeWidth="3" fill="none" />
      <Eyes y={19} gap={3.8} look={look} mood={mood} white />
      <ellipse cx="16" cy="23" rx="1.8" ry="1.2" fill="#5a4335" />
    </g>
  ),
  astronaut: (look, mood) => (
    <g className="character-float">
      <path d="M10 22 h12 l2 8 h-5 l-1 -3 h-4 l-1 3 H8 Z" fill="#dfe3ea" />
      <circle cx="16" cy="14" r="11" fill="#f2f4f8" />
      <circle cx="16" cy="14" r="7.5" fill={mood === "idle" ? "#35508f" : TONE[mood]} />
      <Eyes y={14} gap={3} look={look} mood={mood} white />
      <circle cx="28" cy="4" r="1.5" fill="#fff" />
    </g>
  ),
  sprout: (look, mood) => (
    <>
      <path d="M16 20 V9" stroke="#59b36a" strokeWidth="2.5" />
      <g className="character-sway" fill="#6fd183">
        <path d="M16 12 Q7 13 6 5 Q14 4 16 12 Z" />
        <path d="M16 10 Q24 11 27 3 Q18 1 16 10 Z" />
      </g>
      {mood === "done" && <circle cx="16" cy="7" r="4" fill="#ff7ab6" />}
      <path d="M7 20 h18 l-3 11 H10 Z" fill="#c9694a" />
      <Eyes y={25} gap={3.5} look={look} mood={mood} />
    </>
  ),
  swarm: (_look, mood) => (
    <g className={mood === "sleep" ? undefined : "character-spin"} fill={TONE[mood]}>
      {Array.from({ length: 16 }, (_, i) => {
        const angle = (i / 16) * Math.PI * 2;
        const radius = 11 + (i % 3) - 1;
        return <circle key={i} cx={16 + Math.cos(angle) * radius} cy={16 + Math.sin(angle) * radius} r={1.2 + (i % 2) * 0.6} />;
      })}
      {mood === "done" && <path d="M10 16 l4 4 l8 -8" stroke={TONE.done} strokeWidth="2.5" fill="none" />}
      {mood === "alert" && <path d="M16 9 v9 M16 22 v1" stroke={TONE.alert} strokeWidth="3" />}
    </g>
  ),
  kaomoji: (_look, mood) => (
    <text x="16" y="20" textAnchor="middle" fontSize="9" fontFamily="Segoe UI, sans-serif" fill="currentColor">
      {{ idle: "(・ω・)", music: "(♪ω♪)", thinking: "(・_・?)", done: "(^ω^)", alert: "(°Д°)", file: "(っ°ω°)", sleep: "(-ω-)" }[mood]}
    </text>
  ),
  hamster: (look, mood) => (
    <>
      <g className={mood === "sleep" ? undefined : mood === "music" ? "character-spin is-fast" : "character-spin"} stroke="#9aa0ad" fill="none">
        <circle cx="16" cy="16" r="14" strokeWidth="1.8" />
        <path d="M16 2 v28 M2 16 h28 M6 6 l20 20 M26 6 L6 26" strokeWidth="0.7" opacity="0.6" />
      </g>
      <ellipse cx="16" cy="22" rx="8" ry="6" fill="#e8b277" />
      <circle cx="11" cy="17" r="2.2" fill="#e8b277" />
      <circle cx="21" cy="17" r="2.2" fill="#e8b277" />
      <Eyes y={21} gap={3} look={look} mood={mood} />
    </>
  ),
  stickman: (_look, mood) => (
    <g stroke="currentColor" strokeWidth="1.8" fill="none" strokeLinecap="round">
      <circle cx="16" cy="7" r="4.5" />
      <path d="M16 12 V21 M16 21 L11 30 M16 21 L21 30" />
      <path className={mood === "music" || mood === "done" ? "character-wag" : undefined} d={mood === "thinking" ? "M16 15 L10 18 M16 15 L19 12" : mood === "alert" || mood === "done" ? "M16 15 L8 8 M16 15 L24 8" : "M16 15 L9 20 M16 15 L23 20"} />
      <path d={mood === "sleep" ? "M14 7 h1 M18 7 h1" : "M14.5 6.5 v1 M17.5 6.5 v1"} />
    </g>
  ),
  koi: (look, mood) => (
    <g className={mood === "sleep" ? undefined : "character-swim"}>
      <path className="character-wag" d="M9 16 L1 9 L3 16 L1 23 Z" fill="#ff7a45" />
      <ellipse cx="18" cy="16" rx="12" ry="7" fill="#f6f2ee" />
      <path d="M12 11 q5 -3 9 1 q-3 4 -9 -1 Z M20 20 q4 -3 8 -1 q-3 4 -8 1 Z" fill="#ff5a36" />
      <Eyes x={25} y={14.5} gap={1.8} look={look} mood={mood} />
    </g>
  ),
  snail: (look, mood) => (
    <>
      {mood !== "sleep" && (
        <>
          <path d="M22 24 Q25 22 25 15 M27 24 Q30 20 30 13" stroke="#d9c58f" strokeWidth="1.5" fill="none" />
          <Eyes x={27.5} y={13} gap={2.5} look={look} mood={mood} white />
          <path d="M6 27 Q8 22 30 23 Q32 29 27 29 H6 Z" fill="#e5d29b" />
        </>
      )}
      <circle cx="13" cy="18" r="10" fill="#d9663f" />
      <path d="M13 18 a3 3 0 1 1 3 -3 a6 6 0 1 1 -6 3 a8 8 0 0 0 11 6" stroke="#8d3d24" strokeWidth="1.5" fill="none" />
    </>
  ),
  lava: (_look, mood) => (
    <>
      <path d="M12 3 h8 l4 21 H8 Z" fill="#2a2436" stroke="#8b8fa0" />
      <g className={mood === "sleep" ? undefined : "character-bubbles"} fill={TONE[mood]}>
        <circle cx="15" cy="20" r="3.5" />
        <circle cx="18" cy="13" r="2.5" />
        <circle cx="14" cy="8" r="1.7" />
      </g>
      <path d="M8 24 h16 l2 6 H6 Z" fill="#8b8fa0" />
    </>
  ),
  lens: (look, mood) => (
    <>
      <circle cx="16" cy="16" r="14" fill="#2b2e36" stroke="#666c7a" strokeWidth="2" />
      <g className={mood === "thinking" ? "character-spin" : undefined} stroke="#4a4f5c" strokeWidth="2">
        <path d="M16 5 L24 13 M27 16 L19 24 M16 27 L8 19 M5 16 L13 8" />
      </g>
      <circle cx={16 + look.x * 2} cy={16 + look.y * 2} r={mood === "sleep" ? 1 : mood === "alert" ? 8 : 5.5} fill={TONE[mood]} />
      <circle cx={14 + look.x * 2} cy={14 + look.y * 2} r="1.4" fill="#fff" />
    </>
  ),
  coffee: (look, mood) => (
    <>
      <path className="character-tail" d="M11 10 q-3 -4 0 -8 M16 10 q3 -4 0 -8 M21 10 q-3 -4 0 -8" stroke="#cfd3dc" strokeWidth="1.3" fill="none" opacity={mood === "sleep" ? 0.2 : 0.8} />
      <path d="M6 13 h18 v11 a6 6 0 0 1 -6 6 h-6 a6 6 0 0 1 -6 -6 Z" fill="#f4f1ea" />
      <path d="M24 16 h2 a4 4 0 0 1 0 8 h-2" stroke="#f4f1ea" strokeWidth="2.5" fill="none" />
      <path d="M6 15 h18" stroke={mood === "alert" ? "#ff453a" : "#c8553d"} strokeWidth="2" />
      <Eyes x={15} y={21} gap={3.5} look={look} mood={mood} />
    </>
  ),
  cradle: (look, mood) => (
    <>
      <path d="M3 4 h26 M5 4 v26 M27 4 v26 M2 30 h28" stroke="#8b8fa0" strokeWidth="1.5" fill="none" />
      {[9, 12.5, 16, 19.5, 23].map((x, i) => (
        <g key={x} className={mood !== "sleep" && (i === 0 || i === 4) ? `character-ball${i ? " is-right" : ""}` : undefined}>
          <path d={`M${x} 4 V20`} stroke="#666" strokeWidth="0.6" />
          <circle cx={x} cy="22" r="1.9" fill="#d7dae2" />
        </g>
      ))}
      <Eyes x={16} y={22} gap={0.7} look={look} mood={mood === "sleep" ? "idle" : mood} />
    </>
  ),
  pulse: (_look, mood) => (
    <path
      className="character-pulse"
      d={mood === "sleep" ? "M1 18 H31" : mood === "thinking" ? "M1 18 q3 -6 6 0 t6 0 t6 0 t6 0 t6 0" : "M1 18 H9 L12 15 L15 26 L19 5 L22 21 L24 18 H31"}
      stroke={mood === "alert" ? "#ff453a" : "#4cd08a"}
      strokeWidth="1.8"
      fill="none"
      strokeLinejoin="round"
    />
  ),
};

export const hasBody = (kind: string) => kind in BODIES;

export function Character({ kind, mood = "idle", look = { x: 0, y: 0 }, size = 28 }: {
  kind: string;
  mood?: Mood;
  look?: Look;
  size?: number;
}) {
  const body = BODIES[kind];
  if (!body) return null;
  return (
    <svg className={`character is-${mood}`} width={size} height={size} viewBox="0 0 32 32" aria-hidden>
      {body(look, mood)}
    </svg>
  );
}
