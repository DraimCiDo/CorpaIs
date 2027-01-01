import { locale, tr } from "../i18n";
import { useState } from "react";
import { ChevronLeft, ChevronRight } from "lucide-react";
import { monthDays } from "./groups";

/** Дата и календарь на месяц. */
export function ClockPanel() {
  const today = new Date();
  const [shift, setShift] = useState(0);
  const month = new Date(today.getFullYear(), today.getMonth() + shift, 1);
  return (
    <div className="dock-calendar">
      <header>
        <strong>{today.toLocaleDateString(locale(), { weekday: "long", day: "numeric", month: "long" })}</strong>
      </header>
      <nav>
        <button onClick={() => setShift(0)}>{month.toLocaleDateString(locale(), { month: "long", year: "numeric" })}</button>
        <button aria-label={tr("Прошлый месяц", "Previous month")} onClick={() => setShift(shift - 1)}><ChevronLeft size={16} /></button>
        <button aria-label={tr("Следующий месяц", "Next month")} onClick={() => setShift(shift + 1)}><ChevronRight size={16} /></button>
      </nav>
      <div className="dock-days">
        {[tr("пн", "Mon"), tr("вт", "Tue"), tr("ср", "Wed"), tr("чт", "Thu"), tr("пт", "Fri"), tr("сб", "Sat"), tr("вс", "Sun")].map((d) => <small key={d}>{d}</small>)}
        {monthDays(month.getFullYear(), month.getMonth()).map((day, i) => (
          <span key={i} className={shift === 0 && day === today.getDate() ? "is-today" : undefined}>{day}</span>
        ))}
      </div>
    </div>
  );
}
