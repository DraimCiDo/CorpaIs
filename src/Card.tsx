import { tr } from "./islandI18n";
import { Bell, Check, Hourglass } from "lucide-react";
import { Alert, dismissAlert, repeatAlert } from "./schedule";
import { scheduleStore } from "./stores";

/** Сработавший таймер или напоминание: ждёт, пока на него не ответят. */
export function Card({ alert }: { alert: Alert }) {
  const isTimer = alert.kind === "timer";
  const Icon = isTimer ? Hourglass : Bell;
  const title = isTimer ? alert.label || tr("Таймер", "Timer") : alert.text;
  const note = isTimer ? tr(`Время вышло · ${Math.round(alert.seconds / 60) || "<1"} мин`, `Time's up · ${Math.round(alert.seconds / 60) || "<1"} min`) : tr("Напоминание", "Reminder");

  return (
    <div className="alert" role="alertdialog" aria-label={title}>
      <span className="alert-icon"><Icon size={20} /></span>
      <span className="body-text">
        <strong className="line">{title}</strong>
        <span className="line dim">{note}</span>
      </span>
      <button className="alert-again" onClick={() => scheduleStore.set((s) => repeatAlert(s, Date.now()))}>
        {isTimer ? tr("Ещё раз", "Again") : tr("+10 мин", "+10 min")}
      </button>
      <button className="alert-done" aria-label={tr("Готово", "Done")} onClick={() => scheduleStore.set(dismissAlert)}>
        <Check size={18} />
      </button>
    </div>
  );
}
