import { tr } from "./i18n";
// Состояния ИИ-агентов: сеансов бывает несколько, а место в пилюле одно.
import type { AgentId, Ask, AskReply, Question } from "./bridge";

export type AgentEvent = {
  agent: AgentId;
  state: "working" | "waiting" | "done" | "ended";
  session: string;
  project: string;
  message: string;
};

export const AGENT_NAMES: Record<AgentId, string> = { claude: "Claude", codex: "Codex", opencode: "opencode" };

/** Последнее событие каждого сеанса и когда оно пришло. */
export type Sessions = Record<string, AgentEvent & { at: number }>;

/** «Готово» видно недолго; «работает» и «ждёт» — пока не сменится. */
const LIVES = { working: 30 * 60_000, waiting: 30 * 60_000, done: 20_000, ended: 0 };
const URGENCY = { waiting: 3, working: 2, done: 1, ended: 0 };

const keyOf = (e: Pick<AgentEvent, "agent" | "session" | "project">) => `${e.agent}:${e.session || e.project}`;

export function expire(sessions: Sessions, now: number): Sessions {
  const alive = Object.entries(sessions).filter(([, s]) => now - s.at < LIVES[s.state]);
  return alive.length === Object.keys(sessions).length ? sessions : Object.fromEntries(alive);
}

export function record(sessions: Sessions, event: AgentEvent, now: number): Sessions {
  return expire({ ...sessions, [keyOf(event)]: { ...event, at: now } }, now);
}

/** Когда в следующий раз что-нибудь устареет, мс от `now`. */
export function nextExpiry(sessions: Sessions, now: number): number | null {
  const left = Object.values(sessions).map((s) => s.at + LIVES[s.state] - now);
  return left.length ? Math.max(0, Math.min(...left)) : null;
}

/** Кого показать в пилюле: сначала тех, кто ждёт человека. */
export function foremost(sessions: Sessions): AgentEvent | null {
  return Object.values(sessions).sort((a, b) => URGENCY[b.state] - URGENCY[a.state] || b.at - a.at)[0] ?? null;
}

/** Заголовок запроса: «Claude хочет выполнить команду». */
export function askTitle({ agent, tool, questions }: Pick<Ask, "agent" | "tool" | "questions">): string {
  const name = AGENT_NAMES[agent];
  if (questions.length) return tr(`${name} спрашивает`, `${name} asks`);
  if (/^(bash|shell|powershell|local_shell|exec)/i.test(tool)) return tr(`${name} хочет выполнить команду`, `${name} wants to run a command`);
  if (/^(edit|write|notebookedit|multiedit|apply_patch|patch)/i.test(tool)) return tr(`${name} хочет изменить файл`, `${name} wants to edit a file`);
  if (/^(webfetch|websearch)/i.test(tool)) return tr(`${name} хочет зайти в интернет`, `${name} wants to access the web`);
  if (/^(read|glob|grep|list)/i.test(tool)) return tr(`${name} хочет прочитать файлы`, `${name} wants to read files`);
  if (tool === "ExitPlanMode") return tr(`${name} предлагает план`, `${name} proposes a plan`);
  return tr(`${name} просит разрешения`, `${name} requests permission`);
}

export const isCommand = (tool: string) => /^(bash|shell|powershell|local_shell|exec)/i.test(tool);

/** Ответы по порядку вопросов: несколько отмеченных — через запятую, как ждёт агент. */
export function answersReply(questions: Question[], chosen: number[][]): AskReply | null {
  const answers = questions.map((q, i) => (chosen[i] ?? []).map((n) => q.options[n].label).join(", "));
  return answers.every(Boolean) ? { choice: "answers", answers } : null;
}
