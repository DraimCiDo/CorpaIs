import { Bell, Check, Hourglass } from "lucide-react";
import { Alert, dismissAlert, repeatAlert } from "./schedule";
import { scheduleStore } from "./stores";

/** Сработавший таймер или напоминание: ждёт, пока на него не ответят. */
export function Card({ alert }: { alert: Alert }) {
  const isTimer = alert.kind === "timer";
  const Icon = isTimer ? Hourglass : Bell;
  const title = isTimer ? alert.label || "Таймер" : alert.text;
  const note = isTimer ? `Время вышло · ${Math.round(alert.seconds / 60) || "<1"} мин` : "Напоминание";

  return (
    <div className="alert" role="alertdialog" aria-label={title}>
      <span className="alert-icon"><Icon size={20} /></span>
      <span className="body-text">
        <strong className="line">{title}</strong>
        <span className="line dim">{note}</span>
      </span>
      <button className="alert-again" onClick={() => scheduleStore.set((s) => repeatAlert(s, Date.now()))}>
        {isTimer ? "Ещё раз" : "+10 мин"}
      </button>
      <button className="alert-done" aria-label="Готово" onClick={() => scheduleStore.set(dismissAlert)}>
        <Check size={18} />
      </button>
    </div>
  );
}
