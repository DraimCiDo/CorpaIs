// Таймер и напоминания: состояние и то, что срабатывает по времени.
import { Reminder, TimerPhrase, nextOnDays } from "./phrase";

export type Timer = {
  label: string;
  seconds: number;
  /** Когда закончится, мс. `null`, пока на паузе. */
  endsAt: number | null;
  /** Остаток на паузе, мс. */
  left: number;
};

export type StoredReminder = Reminder & { id: number };

export type Alert =
  | { kind: "timer"; id: number; label: string; seconds: number }
  | { kind: "reminder"; id: number; text: string };

export type Schedule = {
  timer: Timer | null;
  reminders: StoredReminder[];
  /** Сработавшее и ещё не отвеченное. */
  alerts: Alert[];
};

export const emptySchedule: Schedule = { timer: null, reminders: [], alerts: [] };

export const startTimer = (s: Schedule, { seconds, label }: TimerPhrase, now: number): Schedule => ({
  ...s,
  timer: { label, seconds, endsAt: now + seconds * 1000, left: seconds * 1000 },
});

export const timeLeft = (timer: Timer, now: number) =>
  Math.max(0, timer.endsAt === null ? timer.left : timer.endsAt - now);

export function toggleTimer(s: Schedule, now: number): Schedule {
  const t = s.timer;
  if (!t) return s;
  const next = t.endsAt === null
    ? { ...t, endsAt: now + t.left }
    : { ...t, endsAt: null, left: timeLeft(t, now) };
  return { ...s, timer: next };
}

export function extendTimer(s: Schedule, ms: number): Schedule {
  const t = s.timer;
  if (!t) return s;
  const next = { ...t, seconds: t.seconds + ms / 1000, left: t.left + ms };
  if (t.endsAt !== null) next.endsAt = t.endsAt + ms;
  return { ...s, timer: next };
}

export const addReminder = (s: Schedule, reminder: Reminder, id: number): Schedule => ({
  ...s,
  reminders: [...s.reminders, { ...reminder, id }].sort((a, b) => a.at - b.at),
});

export const removeReminder = (s: Schedule, id: number): Schedule => ({
  ...s,
  reminders: s.reminders.filter((r) => r.id !== id),
});

/** Переносит наступившее в карточки. Возвращает тот же объект, если ничего не произошло. */
export function tick(s: Schedule, now: number): Schedule {
  const timerDone = s.timer?.endsAt != null && s.timer.endsAt <= now;
  const due = s.reminders.filter((r) => r.at <= now);
  if (!timerDone && !due.length) return s;

  const alerts = [...s.alerts];
  if (timerDone) {
    alerts.push({ kind: "timer", id: now, label: s.timer!.label, seconds: s.timer!.seconds });
  }
  const reminders = s.reminders.filter((r) => r.at > now);
  for (const r of due) {
    alerts.push({ kind: "reminder", id: r.id, text: r.text });
    if (r.days.length) {
      // Пропущенные за время простоя повторы не копятся.
      reminders.push({ ...r, at: nextOnDays(new Date(r.at), r.days, new Date(now)).getTime() });
    }
  }
  reminders.sort((a, b) => a.at - b.at);
  return { timer: timerDone ? null : s.timer, reminders, alerts };
}

export const dismissAlert = (s: Schedule): Schedule => ({ ...s, alerts: s.alerts.slice(1) });

/** «Ещё раз» для таймера и «+10 мин» для напоминания. */
export function repeatAlert(s: Schedule, now: number): Schedule {
  const [alert] = s.alerts;
  if (!alert) return s;
  const rest = dismissAlert(s);
  if (alert.kind === "timer") {
    return startTimer(rest, { seconds: alert.seconds, label: alert.label }, now);
  }
  return addReminder(rest, { text: alert.text, at: now + 600_000, days: [] }, now);
}

export function countdown(ms: number): string {
  const total = Math.ceil(ms / 1000);
  const [h, m, s] = [Math.floor(total / 3600), Math.floor(total / 60) % 60, total % 60];
  const pad = (n: number) => String(n).padStart(2, "0");
  return h ? `${h}:${pad(m)}:${pad(s)}` : `${pad(m)}:${pad(s)}`;
}
