import { tr } from "./islandI18n";
import { useEffect, useState } from "react";
import { X } from "lucide-react";
import { Reel, call } from "./bridge";
import { fileName } from "./platform";
import { GIF_SECONDS, Range, clock, moveEdge } from "./replay";

type Props = {
  path: string;
  close: () => void;
  onDone: (path: string) => void;
  onError: (message: string) => void;
};

export function ReplayEditor({ path, close, onDone, onError }: Props) {
  const [reel, setReel] = useState<Reel | null>(null);
  const [range, setRange] = useState<Range>({ from: 0, to: 0 });
  const [busy, setBusy] = useState<"gif" | "video" | null>(null);

  useEffect(() => {
    let cancelled = false;
    call("replay_open", { path }).then(
      (opened) => {
        if (cancelled) return;
        setReel(opened);
        setRange({ from: 0, to: opened.duration });
      },
      (error) => {
        if (cancelled) return;
        close();
        onError(String(error));
      },
    );
    return () => {
      cancelled = true;
    };
  }, [path]);

  const duration = reel?.duration ?? 0;
  const length = range.to - range.from;
  const whole = range.from === 0 && range.to === duration;
  const percent = (value: number) => (duration ? (value / duration) * 100 : 0);
  const save = (gif: boolean) => {
    setBusy(gif ? "gif" : "video");
    call("replay_cut", { path, ...range, gif }).then(onDone, (error) => {
      setBusy(null);
      onError(String(error));
    });
  };
  const edge = (name: keyof Range, label: string) => (
    <input
      type="range"
      style={{ zIndex: name === "from" && range.from > duration / 2 ? 1 : undefined }}
      aria-label={label}
      aria-valuetext={clock(range[name])}
      min={0}
      max={duration}
      step="any"
      disabled={!reel || busy !== null}
      value={range[name]}
      onChange={(e) => setRange((r) => moveEdge(r, name, Number(e.target.value), duration))}
    />
  );

  return (
    <div className="replay" role="dialog" aria-label={tr("Обрезать повтор", "Trim replay")}>
      <header>
        <strong className="line">{fileName(path)}</strong>
        <button className="alert-round" aria-label={tr("Закрыть", "Close")} disabled={busy !== null} onClick={close}>
          <X size={16} />
        </button>
      </header>
      <div className="replay-strip">
        {reel?.strip && <img src={reel.strip} alt="" draggable={false} />}
        <span className="replay-off" style={{ left: 0, width: `${percent(range.from)}%` }} />
        <span className="replay-off" style={{ right: 0, width: `${100 - percent(range.to)}%` }} />
        {edge("from", tr("Начало", "Start"))}
        {edge("to", tr("Конец", "End"))}
      </div>
      <footer>
        <span className="dim">
          {reel ? tr(`${clock(range.from)} – ${clock(range.to)} · ${length.toFixed(1).replace(".", ",")} с`, `${clock(range.from)} – ${clock(range.to)} · ${length.toFixed(1).replace(".", ",")} s`) : tr("Открываю…", "Opening…")}
        </span>
        <button
          className="alert-again"
          disabled={!reel || busy !== null || length > GIF_SECONDS}
          title={length > GIF_SECONDS ? tr(`Для GIF выберите не больше ${GIF_SECONDS} секунд`, `For GIF, select at most ${GIF_SECONDS} seconds`) : undefined}
          onClick={() => save(true)}
        >
          {busy === "gif" ? tr("Делаю GIF…", "Creating GIF…") : "GIF"}
        </button>
        <button className="alert-again" disabled={!reel || busy !== null || whole} onClick={() => save(false)}>
          {busy === "video" ? tr("Сохраняю…", "Saving…") : tr("Сохранить", "Save")}
        </button>
      </footer>
    </div>
  );
}
