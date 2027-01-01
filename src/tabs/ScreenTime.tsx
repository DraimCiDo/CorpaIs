import { tr, language } from "../islandI18n";
// Экранное время: сегодня, неделя и программы за выбранный день.
import { useState } from "react";
import { Trash2 } from "lucide-react";
import { call } from "../bridge";
import { AppIcon } from "../dock/AppIcon";
import type { Settings } from "../settings";
import { Day, change, duration, lastWeek, totalOf } from "../screenTime";
import { usePoll } from "../usePoll";
import "./tools.css";

type Props = {
  active: boolean;
  settings: Settings;
  save: (change: Partial<Settings>) => unknown;
  onError: (message: string) => void;
};

const weekday = () => new Intl.DateTimeFormat(language(), { weekday: "short" });
const date = (day: string) => new Date(`${day}T12:00:00`);

export function ScreenTime({ active, settings, save, onError }: Props) {
  const [days, setDays] = useState<Day[] | null>(null);
  const [picked, setPicked] = useState(6);
  const [armed, setArmed] = useState(false);
  usePoll(async () => setDays(await call("screen_time")), 30_000, active);
  if (!days) return <div />;

  if (!settings.screenTime) {
    return (
      <div className="tool-empty">
        <p>{tr("Остров может считать, сколько времени вы проводите в каждой программе. Записываются только имя программы и минуты, и только на этом компьютере.", "The island can track time spent in each app. Only the app name and minutes are recorded, on this computer only.")}</p>
        <button className="tool-main" onClick={() => save({ screenTime: true })}>{tr("Включить", "Enable")}</button>
      </div>
    );
  }
  const week = lastWeek(days, new Date());
  const day = week[picked];
  const total = totalOf(day);
  const longest = Math.max(...week.map(totalOf), 1);
  const top = day.programs[0]?.seconds ?? 1;
  const clear = () => {
    if (!armed) return setArmed(true);
    setArmed(false);
    void call("screen_time_clear").then(() => setDays([]), (e) => onError(String(e)));
  };

  return (
    <div className="time-page">
      <section className="card time-summary">
        <span className="dim">{picked === 6 ? tr("Сегодня", "Today") : date(day.day).toLocaleDateString(language(), { weekday: "long", day: "numeric", month: "long" })}</span>
        <strong>{duration(total)}</strong>
        <span className="dim">{picked === 6 ? change(total, totalOf(week[5])) : ""}</span>
        <div className="time-week">
          {week.map((d, i) => (
            <button key={d.day} aria-pressed={i === picked} aria-label={`${d.day}: ${duration(totalOf(d))}`} title={duration(totalOf(d))} onClick={() => setPicked(i)}>
              <i style={{ height: `${Math.max(3, (totalOf(d) / longest) * 100)}%` }} />
              <small>{weekday().format(date(d.day))}</small>
            </button>
          ))}
        </div>
        <footer>
          <button onClick={() => save({ screenTime: false })}>{tr("Не считать", "Exclude")}</button>
          <button onClick={clear} onPointerLeave={() => setArmed(false)}><Trash2 size={14} />{armed ? tr("Точно стереть?", "Delete history?") : tr("Стереть", "Erase")}</button>
        </footer>
      </section>
      {!day.programs.length ? <div className="tool-empty"><p>{tr("За этот день записей нет", "No records for this day")}</p></div> : (
        <ul className="tool-scroll time-list">
          {day.programs.map((p) => (
            <li key={p.name + p.path}>
              <AppIcon app="" exe={p.path} size={24} />
              <span>
                <span><b className="line">{p.name}</b><time className="dim">{duration(p.seconds)}</time></span>
                <i style={{ width: `${Math.max(2, (p.seconds / top) * 100)}%` }} />
              </span>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
