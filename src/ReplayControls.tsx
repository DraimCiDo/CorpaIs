import { Bookmark, Circle, Clapperboard, Save, Square } from "lucide-react";
import { ReplayState, call } from "./bridge";

type Props = { replay: ReplayState; onError: (message: string) => void };

const minutes = (seconds: number) => (seconds % 60 ? `${seconds} с` : `${seconds / 60} мин`);

export function ReplayControls({ replay, onError }: Props) {
  const { recording, waiting, busy, canSave, game, marks, length, status } = replay;
  const run = (action: "save" | "mark" | "start" | "stop") => () =>
    void call("replay_control", { action }).catch((e) => onError(String(e)));
  const active = recording || waiting;
  const note = recording ? [game || "Рабочий стол", minutes(length), marks > 0 && `меток: ${marks}`].filter(Boolean).join(" · ") : status;
  return (
    <section className="card replay-controls" aria-label="ReplayLite">
      {recording ? <span className="rec" /> : <Clapperboard size={15} />}
      <span className="body-text">
        <strong className="line">ReplayLite</strong>
        <span className="line dim" title={status}>{note}</span>
      </span>
      {recording && (
        <>
          <button title="Поставить метку" aria-label="Поставить метку" onClick={run("mark")}><Bookmark size={16} /></button>
          <button title="Сохранить повтор" aria-label="Сохранить повтор" disabled={!canSave} onClick={run("save")}><Save size={16} /></button>
        </>
      )}
      <button
        title={active ? "Остановить запись" : "Начать запись"}
        aria-label={active ? "Остановить запись" : "Начать запись"}
        disabled={busy}
        onClick={run(active ? "stop" : "start")}
      >
        {active ? <Square size={13} fill="currentColor" /> : <Circle size={14} className="red" fill="currentColor" />}
      </button>
    </section>
  );
}
