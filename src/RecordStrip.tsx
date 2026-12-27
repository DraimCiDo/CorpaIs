import { useEffect, useState } from "react";
import { LoaderCircle, Mic, Square, X } from "lucide-react";
import { useSpeechDownload } from "./speech";
import { countdown } from "./schedule";
import { useRecorders } from "./useRecorders";

const elapsed = (since: number) => countdown(Math.floor((Date.now() - since) / 1000) * 1000);

/** Полоска острова, пока идёт диктовка или запись экрана. */
export function RecordStrip({ recorders }: { recorders: ReturnType<typeof useRecorders> }) {
  const { voice, recording, toggleVoice, cancelVoice, toggleRecording } = recorders;
  const percent = useSpeechDownload();
  const [, setNow] = useState(0);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 500);
    return () => clearInterval(timer);
  }, []);

  if (voice) {
    return (
      <div className="strip">
        <Mic size={16} className="red" />
        {voice.phase === "loading" ? (
          <>
            <span className="line">Скачиваю модель для голоса, один раз</span>
            <span className="spacer" />
            <strong>{percent ?? 0} %</strong>
            <button title="Отменить" onClick={cancelVoice}><X size={15} /></button>
          </>
        ) : voice.phase === "listening" ? (
          <>
            <span className="wave" aria-hidden>
              {voice.levels.map((level, i) => (
                <i key={i} style={{ height: `${Math.min(100, 12 + Math.sqrt(level) * 110)}%` }} />
              ))}
            </span>
            <strong>{elapsed(voice.since)}</strong>
            <span className="spacer" />
            <button title="Отменить" onClick={cancelVoice}><X size={15} /></button>
            <button className="stop" title="Готово" onClick={() => void toggleVoice()}><Square size={12} fill="currentColor" /></button>
          </>
        ) : (
          <>
            <LoaderCircle size={16} className="spin" />
            <span>Распознаю…</span>
          </>
        )}
      </div>
    );
  }

  return (
    <div className="strip">
      <span className="rec" />
      <strong>{recording !== null && elapsed(recording)}</strong>
      <span className="spacer" />
      <span className="dim">MP4</span>
      <button className="stop" onClick={() => void toggleRecording()}>
        <Square size={12} fill="currentColor" /> Стоп
      </button>
    </div>
  );
}
