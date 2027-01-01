import { tr } from "./islandI18n";
// Разбор фраз «напомни позвонить маме завтра в 9» и «таймер 30 мин отчёт».

export type Reminder = {
  text: string;
  /** Время срабатывания, мс. */
  at: number;
  /** Дни недели для повтора (0 — воскресенье). Пусто — без повтора. */
  days: number[];
};

export type TimerPhrase = { seconds: number; label: string };

const EVERY_DAY = [0, 1, 2, 3, 4, 5, 6];

const WEEKDAYS: [RegExp, number][] = [
  [/^воскресен/, 0],
  [/^понедельник/, 1],
  [/^вторник/, 2],
  [/^сред/, 3],
  [/^четверг/, 4],
  [/^пятниц/, 5],
  [/^суббот/, 6],
];

const MONTHS = ["янв", "фев", "мар", "апр", "ма", "июн", "июл", "авг", "сен", "окт", "ноя", "дек"];

const DAY_WORD = "(?:понедельник[а-я]*|вторник[а-я]*|сред[а-я]*|четверг[а-я]*|пятниц[а-я]*|суббот[а-я]*|воскресень[а-я]*)";

/** Границы слова: обычный \b не понимает кириллицу. */
const word = (body: string) => new RegExp(`(?<![\\p{L}\\p{N}])(?:${body})(?![\\p{L}\\p{N}])`, "iu");

const UNITS: [RegExp, number][] = [
  [/^(с|сек|секунд[ауы]?|s|sec|seconds?)$/i, 1],
  [/^(м|мин|минут[ауы]?|m|min|minutes?)$/i, 60],
  [/^(ч|час|часа|часов|h|hours?)$/i, 3600],
  [/^(д|день|дня|дней|d|days?)$/i, 86400],
];

const unitSeconds = (unit: string) => UNITS.find(([pattern]) => pattern.test(unit))?.[1];

const AMOUNT = "(\\d+(?:[.,]\\d+)?)\\s*(секунд[ауы]?|сек|минут[ауы]?|мин|часов|часа|час|дней|дня|день|seconds?|sec|minutes?|min|hours?|days?|с|м|ч|д|s|m|h|d)";

const tidy = (text: string) =>
  text.replace(/\s+/g, " ").replace(/^[\s,.:;—-]+|[\s,:;—-]+$/g, "");

/** «30 мин отчёт», «1 ч 30 мин», «10» (минуты). Без слова «таймер». */
export function parseDuration(input: string): TimerPhrase | null {
  let rest = input.trim();
  let seconds = 0;
  const step = new RegExp(`^${AMOUNT}(?![\\p{L}\\p{N}])\\s*`, "iu");
  for (let match = step.exec(rest); match; match = step.exec(rest)) {
    seconds += Number(match[1].replace(",", ".")) * unitSeconds(match[2])!;
    rest = rest.slice(match[0].length);
  }
  if (!seconds) {
    const bare = /^(\d+)(?![\p{L}\p{N}])\s*/u.exec(rest);
    if (!bare) return null;
    seconds = Number(bare[1]) * 60;
    rest = rest.slice(bare[0].length);
  }
  seconds = Math.round(seconds);
  return seconds > 0 && seconds <= 7 * 86400 ? { seconds, label: tidy(rest) } : null;
}

export function parseTimer(input: string): TimerPhrase | null {
  const match = /^\s*(?:таймер|timer)\s+(.+)$/i.exec(input);
  return match && parseDuration(match[1]);
}

export function parseReminder(input: string, now: Date): Reminder | null {
  let rest = input.replace(/^\s*(?:напомни(?:ть)?(?:\s+мне)?|remind(?:\s+me)?(?:\s+to)?)\s+/i, "");

  const take = (pattern: RegExp): RegExpExecArray | null => {
    const match = pattern.exec(rest);
    if (match) rest = rest.slice(0, match.index) + " " + rest.slice(match.index + match[0].length);
    return match;
  };

  // «через 20 минут», «через час», «через полчаса»
  let offset = 0;
  if (take(word("(?:через\\s+полчаса|in\\s+half\\s+an\\s+hour)"))) offset = 1800;
  else {
    const amount = take(word(`(?:через|in)\\s+${AMOUNT}`));
    if (amount) offset = Number(amount[1].replace(",", ".")) * unitSeconds(amount[2])!;
    else {
      const single = take(word("через\\s+(минуту|час|день)"));
      if (single) offset = { минуту: 60, час: 3600, день: 86400 }[single[1].toLowerCase()]!;
    }
  }

  let days: number[] = [];
  if (take(word("каждый\\s+день|ежедневно|every\\s+day|daily"))) days = EVERY_DAY;
  else if (take(word("по\\s+будням|on\\s+weekdays|every\\s+weekday"))) days = [1, 2, 3, 4, 5];
  else if (take(word("по\\s+выходным|on\\s+weekends|every\\s+weekend"))) days = [0, 6];
  else {
    const every = take(word(`кажд(?:ый|ую|ое)\\s+${DAY_WORD}(?:(?:\\s*,\\s*|\\s+и\\s+)${DAY_WORD})*`));
    if (every) {
      for (const part of every[0].toLowerCase().split(/[\s,]+/)) {
        const found = WEEKDAYS.find(([pattern]) => pattern.test(part));
        if (found && !days.includes(found[1])) days.push(found[1]);
      }
    }
  }

  let date: Date | null = null;
  const at = (add: number) => new Date(now.getFullYear(), now.getMonth(), now.getDate() + add);
  if (take(word("послезавтра|day\\s+after\\s+tomorrow"))) date = at(2);
  else if (take(word("завтра|tomorrow"))) date = at(1);
  else if (take(word("сегодня|today"))) date = at(0);

  const calendar = take(word("(\\d{1,2})\\s+(января|февраля|марта|апреля|мая|июня|июля|августа|сентября|октября|ноября|декабря)"));
  if (calendar) {
    const name = calendar[2].toLowerCase();
    // «мая» и «марта» начинаются похоже, поэтому берётся самое длинное совпадение.
    const month = MONTHS.map((m, i) => [m, i] as const)
      .filter(([m]) => name.startsWith(m))
      .sort((a, b) => b[0].length - a[0].length)[0][1];
    date = new Date(now.getFullYear(), month, Number(calendar[1]));
    if (date < at(0)) date.setFullYear(date.getFullYear() + 1);
  }

  let weekday: number | null = null;
  if (!date && !days.length) {
    const single = take(word(`(?:во?\\s+)(${DAY_WORD})`));
    if (single) weekday = WEEKDAYS.find(([pattern]) => pattern.test(single[1].toLowerCase()))![1];
  }

  let time: [number, number] | null = null;
  const clock = take(word("(?:в|at)\\s+(\\d{1,2})(?:[:.](\\d{2}))?(?:\\s*(?:часов|часа|час|ч))?(?:\\s+(утра|дня|вечера|ночи|am|pm))?"));
  if (clock) {
    let hours = Number(clock[1]);
    const part = clock[3]?.toLowerCase();
    if ((part === "дня" || part === "вечера" || part === "pm") && hours < 12) hours += 12;
    if ((part === "ночи" || part === "утра" || part === "am") && hours === 12) hours = 0;
    const minutes = Number(clock[2] ?? 0);
    if (hours > 23 || minutes > 59) return null;
    time = [hours, minutes];
  }

  const text = tidy(rest) || tr("Напоминание", "Reminder");

  if (offset) return { text, at: now.getTime() + offset * 1000, days: [] };
  if (!time && !date && weekday === null && !days.length) return null;

  const [hours, minutes] = time ?? [9, 0];
  const result = date ? new Date(date) : at(0);
  result.setHours(hours, minutes, 0, 0);

  if (days.length) {
    return { text, at: nextOnDays(result, days, now).getTime(), days };
  }
  if (weekday !== null) {
    return { text, at: nextOnDays(result, [weekday], now).getTime(), days: [] };
  }
  // «в 9», когда девять уже прошло, значит завтра.
  if (!date && result <= now) result.setDate(result.getDate() + 1);
  return result > now ? { text, at: result.getTime(), days: [] } : null;
}

/** Ближайшее после `now` время суток из `start` в один из указанных дней недели. */
export function nextOnDays(start: Date, days: number[], now: Date): Date {
  const result = new Date(start);
  while (result <= now || !days.includes(result.getDay())) {
    result.setDate(result.getDate() + 1);
  }
  return result;
}
