import { tr } from "./islandI18n";
import { Bookmark, Circle, Clapperboard, Save, Square } from "lucide-react";
import { ReplayState, call } from "./bridge";

type Props = { replay: ReplayState; onError: (message: string) => void };

const minutes = (seconds: number) => (seconds % 60 ? tr(`${seconds} с`, `${seconds} s`) : tr(`${seconds / 60} мин`, `${seconds / 60} min`));

export function ReplayControls({ replay, onError }: Props) {
  const { recording, waiting, busy, canSave, game, marks, length, status } = replay;
  const run = (action: "save" | "mark" | "start" | "stop") => () =>
    void call("replay_control", { action }).catch((e) => onError(String(e)));
  const active = recording || waiting;
  const note = recording ? [game || tr("Рабочий стол", "Desktop"), minutes(length), marks > 0 && tr(`меток: ${marks}`, `markers: ${marks}`)].filter(Boolean).join(" · ") : status;
  return (
    <section className="card replay-controls" aria-label="ReplayLite">
      {recording ? <span className="rec" /> : <Clapperboard size={15} />}
      <span className="body-text">
        <strong className="line">ReplayLite</strong>
        <span className="line dim" title={status}>{note}</span>
      </span>
      {recording && (
        <>
          <button title={tr("Поставить метку", "Add marker")} aria-label={tr("Поставить метку", "Add marker")} onClick={run("mark")}><Bookmark size={16} /></button>
          <button title={tr("Сохранить повтор", "Save replay")} aria-label={tr("Сохранить повтор", "Save replay")} disabled={!canSave} onClick={run("save")}><Save size={16} /></button>
        </>
      )}
      <button
        title={active ? tr("Остановить запись", "Stop recording") : tr("Начать запись", "Start recording")}
        aria-label={active ? tr("Остановить запись", "Stop recording") : tr("Начать запись", "Start recording")}
        disabled={busy}
        onClick={run(active ? "stop" : "start")}
      >
        {active ? <Square size={13} fill="currentColor" /> : <Circle size={14} className="red" fill="currentColor" />}
      </button>
    </section>
  );
}
