// Персонажи пилюли. Все нарисованы для CorpaIs.
import { ReactNode } from "react";

export type Mood = "idle" | "music" | "sleep" | "alert";
export type Look = { x: number; y: number };

export const CHARACTERS = [
  ["none", "Без персонажа"],
  ["eyes", "Глазки"],
  ["drop", "Капля"],
  ["cat", "Котик"],
  ["ghost", "Привидение"],
  ["robot", "Робот"],
  ["jellyfish", "Медуза"],
  ["flame", "Огонёк"],
  ["snowman", "Снеговик"],
] as const;

/** Пара глаз: зрачки смотрят на курсор, во сне закрыты. */
function Eyes({ y, gap, look, mood, color = "#111", white = false }: {
  y: number;
  gap: number;
  look: Look;
  mood: Mood;
  color?: string;
  white?: boolean;
}) {
  return (
    <g className="character-eyes">
      {[-gap, gap].map((side) => {
        const x = 16 + side;
        if (mood === "sleep") {
          return <path key={side} d={`M${x - 2} ${y} q2 2 4 0`} stroke={white ? "#ddd" : color} strokeWidth="1.2" fill="none" />;
        }
        return (
          <g key={side}>
            {white && <circle cx={x} cy={y} r="3.2" fill="#fff" />}
            <circle cx={x + look.x * 1.2} cy={y + look.y} r={mood === "alert" ? 2.2 : 1.7} fill={color} />
          </g>
        );
      })}
    </g>
  );
}

const BODIES: Record<string, (look: Look, mood: Mood) => ReactNode> = {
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
      <circle cx="16" cy="3.5" r="2" fill="#ff6b5a" />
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
      <path d="M16 2 C18 9 25 12 25 20 a9 9 0 0 1 -18 0 C7 15 11 13 11 8 C14 10 15 11 15 13 C17 10 17 6 16 2 Z" fill="#ff8a3d" />
      <path d="M16 15 c3 3 5 5 5 8 a5 5 0 0 1 -10 0 c0 -3 2 -5 5 -8 Z" fill="#ffd35a" />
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
};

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
