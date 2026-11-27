import { FormEvent, useState } from "react";
import {
  Eraser,
  FilePlus2,
  Link,
  Monitor,
  Music,
  Pause,
  Pipette,
  Play,
  Plus,
  QrCode,
  ScanText,
  Search,
  SkipBack,
  SkipForward,
  SquareDashedMousePointer,
  Video,
  Volume2,
  VolumeX,
} from "lucide-react";
import { Shortcut, Volume, call } from "../bridge";
import { stopTyping, typingProps } from "../typing";
import { usePoll } from "../usePoll";
import { useTrack } from "../useTrack";

const clock = (seconds: number) =>
  `${Math.floor(seconds / 60)}:${String(Math.floor(seconds % 60)).padStart(2, "0")}`;

function Player({ active }: { active: boolean }) {
  const { track, refresh } = useTrack(1000, active);

  const control = async (action: "toggle" | "next" | "previous") => {
    await call("media_control", { action });
    // Плееру нужно мгновение, чтобы сообщить о новом состоянии.
    setTimeout(() => void refresh(), 150);
  };

  if (!track) {
    return (
      <section className="card player is-empty">
        <Music size={32} strokeWidth={1.5} />
        <p>Сейчас ничего не играет</p>
      </section>
    );
  }

  return (
    <section className="card player">
      {track.art ? <img className="art" src={track.art} alt="" /> : <div className="art"><Music /></div>}
      <strong className="line">{track.title}</strong>
      <span className="line dim">{track.artist}</span>
      <div className="progress">
        <div style={{ width: `${track.duration ? (track.position / track.duration) * 100 : 0}%` }} />
      </div>
      <div className="controls">
        <time>{clock(track.position)}</time>
        <button aria-label="Предыдущий" onClick={() => void control("previous")}>
          <SkipBack size={20} />
        </button>
        <button className="play" aria-label={track.playing ? "Пауза" : "Играть"} onClick={() => void control("toggle")}>
          {track.playing ? <Pause size={18} fill="currentColor" /> : <Play size={18} fill="currentColor" />}
        </button>
        <button aria-label="Следующий" onClick={() => void control("next")}>
          <SkipForward size={20} />
        </button>
        <time>{clock(track.duration)}</time>
      </div>
    </section>
  );
}

function VolumeRow({ active }: { active: boolean }) {
  const [volume, setVolume] = useState<Volume | null>(null);
  usePoll(async () => setVolume(await call("volume")), 1000, active);

  if (!volume) return <section className="card volume dim">Нет устройства вывода</section>;

  const change = (next: { level?: number; muted?: boolean }) => {
    setVolume({ ...volume, ...next });
    void call("set_volume", next);
  };

  return (
    <section
      className="card volume"
      onWheel={(e) =>
        change({ level: Math.max(0, Math.min(100, volume.level - Math.sign(e.deltaY) * 2)) })
      }
    >
      <button aria-label={volume.muted ? "Включить звук" : "Выключить звук"} onClick={() => change({ muted: !volume.muted })}>
        {volume.muted ? <VolumeX size={18} /> : <Volume2 size={18} />}
      </button>
      <input
        type="range"
        aria-label="Громкость"
        min={0}
        max={100}
        value={volume.level}
        onChange={(e) => change({ level: Number(e.target.value), muted: false })}
      />
      <span className="dim">{volume.level}</span>
      <span className="device dim" title={volume.device}>{volume.device}</span>
    </section>
  );
}

type ActionProps = {
  onDone: () => void;
  onRecord: () => void;
  onCommand: () => void;
  onError: (message: string) => void;
};

function Actions({ onDone, onRecord, onCommand, onError }: ActionProps) {
  const run = (task: () => Promise<void>) => () => {
    // Остров закрывается до действия, чтобы не мешать снимку.
    onDone();
    setTimeout(() => task().catch((e) => onError(String(e))), 250);
  };
  const actions = [
    { label: "Область", icon: SquareDashedMousePointer, run: run(() => call("capture_start", { mode: "shot" })) },
    { label: "Весь экран", icon: Monitor, run: run(() => call("capture_start", { mode: "screen" })) },
    { label: "Текст с экрана", icon: ScanText, run: run(() => call("capture_start", { mode: "ocr" })) },
    { label: "QR-код", icon: QrCode, run: run(() => call("capture_start", { mode: "qr" })) },
    { label: "Пипетка", icon: Pipette, run: run(() => call("capture_start", { mode: "color" })) },
    { label: "Чистый текст", icon: Eraser, run: run(() => call("paste_plain")) },
    { label: "Запись экрана", icon: Video, run: onRecord },
    { label: "Команда", icon: Search, run: onCommand },
  ];
  return (
    <div className="actions">
      {actions.map(({ label, icon: Icon, run }) => (
        <button key={label} className="card" onClick={run}>
          <Icon size={18} />
          <span>{label}</span>
        </button>
      ))}
    </div>
  );
}

function Launcher({ active, onError }: { active: boolean; onError: (message: string) => void }) {
  const [items, setItems] = useState<Shortcut[]>([]);
  const [adding, setAdding] = useState<"menu" | "link" | null>(null);
  const [link, setLink] = useState("");

  const reload = async () => setItems(await call("shortcuts"));
  // Значки читаются редко: раз при открытии и потом изредка.
  usePoll(reload, 30_000, active);

  const change = async (task: Promise<void>) => {
    try {
      await task;
      await reload();
    } catch (e) {
      onError(String(e));
    }
  };

  const submit = (e: FormEvent) => {
    e.preventDefault();
    void change(call("shortcut_link", { link }));
    setLink("");
    setAdding(null);
    stopTyping();
  };

  return (
    <section className="card launcher">
      {adding === "link" ? (
        <form onSubmit={submit}>
          <input
            {...typingProps}
            value={link}
            placeholder="Щёлкните и введите адрес, затем Enter"
            onChange={(e) => setLink(e.target.value)}
          />
          <button type="button" onClick={() => setAdding(null)}>Отмена</button>
        </form>
      ) : adding === "menu" ? (
        <>
          <button className="choice" onClick={() => { setAdding(null); void change(call("shortcut_pick")); }}>
            <FilePlus2 size={18} /> Программа или файл
          </button>
          <button className="choice" onClick={() => setAdding("link")}>
            <Link size={18} /> Ссылка
          </button>
          <button className="choice" onClick={() => setAdding(null)}>Отмена</button>
        </>
      ) : (
        <>
          {items.map((item, index) => (
            <button
              key={`${index}:${item.target}`}
              className="shortcut"
              title={`${item.name}\nПравый клик — убрать`}
              onClick={() => call("shortcut_open", { index }).catch((e) => onError(String(e)))}
              onContextMenu={(e) => {
                e.preventDefault();
                void change(call("shortcut_remove", { index }));
              }}
            >
              {item.icon ? <img src={item.icon} alt={item.name} /> : <span>{item.name.slice(0, 1).toUpperCase()}</span>}
            </button>
          ))}
          <button className="shortcut add" aria-label="Добавить ярлык" onClick={() => setAdding("menu")}>
            <Plus size={18} />
          </button>
        </>
      )}
    </section>
  );
}

type HomeProps = {
  active: boolean;
  close: () => void;
  onRecord: () => void;
  onCommand: () => void;
  onError: (message: string) => void;
};

export function Home({ active, close, onRecord, onCommand, onError }: HomeProps) {
  return (
    <div className="home">
      <div className="home-left">
        <Player active={active} />
        <VolumeRow active={active} />
      </div>
      <Actions onDone={close} onRecord={onRecord} onCommand={onCommand} onError={onError} />
      <Launcher active={active} onError={onError} />
    </div>
  );
}
