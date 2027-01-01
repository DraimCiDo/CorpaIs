import { tr, language } from "../islandI18n";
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
} from "lucide-react";
import { Clip, Player as PlayerInfo, ReplayState, Shortcut, call } from "../bridge";
import { VolumeRow } from "../Mixer";
import { ReplayControls } from "../ReplayControls";
import { current, type Settings } from "../settings";
import { stopTyping, typingProps } from "../typing";
import { usePoll } from "../usePoll";
import { useTrack } from "../useTrack";
import Select from "../Select";

const clock = (seconds: number) =>
  `${Math.floor(seconds / 60)}:${String(Math.floor(seconds % 60)).padStart(2, "0")}`;

type HomeSettings = { settings: Settings; save: (change: Partial<Settings>) => Promise<unknown> };

function Player({ active, settings, save }: { active: boolean } & HomeSettings) {
  const { track, refresh } = useTrack(1000, active);
  const [players, setPlayers] = useState<PlayerInfo[]>([]);
  usePoll(async () => setPlayers(await call("media_players")), 4000, active);

  const control = async (action: "toggle" | "next" | "previous") => {
    await call("media_control", { action });
    // Плееру нужно мгновение, чтобы сообщить о новом состоянии.
    setTimeout(() => void refresh(), 150);
  };

  if (!track) {
    return (
      <section className={`card player is-empty is-${settings.homePlayer}`}>
        <Music size={settings.homePlayer === "compact" ? 22 : 32} strokeWidth={1.5} />
        <p>{tr("Сейчас ничего не играет", "Nothing playing")}</p>
      </section>
    );
  }

  // Заливать нечем, пока у песни нет обложки.
  const style = settings.homePlayer === "fill" && !track.art ? "mirror" : settings.homePlayer;
  const others = players.filter((p) => !settings.hiddenPlayers.includes(p.id));

  return (
    <section className={`card player is-${style}`}>
      {style !== "compact" && track.art && <img className="backdrop" src={track.art} alt="" />}
      {others.length > 1 && (
        <Select
          enabled={active}
          className="player-choice"
          label={tr("Какой плеер показывать", "Choose player")}
          value={track.source}
          options={others.map((p) => [p.id, p.name] as const)}
          onChange={(player) => void save({ player }).then(() => setTimeout(() => void refresh(), 200))}
        />
      )}
      {style !== "fill" && (track.art ? <img className="art" src={track.art} alt="" /> : <div className="art"><Music /></div>)}
      <strong className="line">{track.title}</strong>
      <span className="line dim">{track.artist}</span>
      <div className="progress">
        <div style={{ width: `${track.duration ? (track.position / track.duration) * 100 : 0}%` }} />
      </div>
      <div className="controls">
        <time>{clock(track.position)}</time>
        <button aria-label={tr("Предыдущий", "Previous")} onClick={() => void control("previous")}>
          <SkipBack size={20} />
        </button>
        <button className="play" aria-label={track.playing ? tr("Пауза", "Pause") : tr("Играть", "Play")} onClick={() => void control("toggle")}>
          {track.playing ? <Pause size={18} fill="currentColor" /> : <Play size={18} fill="currentColor" />}
        </button>
        <button aria-label={tr("Следующий", "Next")} onClick={() => void control("next")}>
          <SkipForward size={20} />
        </button>
        <time>{clock(track.duration)}</time>
      </div>
    </section>
  );
}

/** Последнее скопированное: щелчок копирует его снова. */
function Recent({ active, onError }: { active: boolean; onError: (message: string) => void }) {
  const [clips, setClips] = useState<Clip[]>([]);
  usePoll(async () => setClips((await call("clips", { query: "" })).filter((c) => c.text).slice(0, 2)), 2000, active);
  if (!clips.length) return null;
  return (
    <section className="card recent">
      {clips.map((clip) => (
        <button key={clip.id} className="line" title={tr("Копировать", "Copy")} onClick={() => call("clip_use", { id: clip.id }).catch((e) => onError(String(e)))}>
          {clip.text}
        </button>
      ))}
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
    { label: "Область", display: tr("Область", "Region"), icon: SquareDashedMousePointer, run: run(() => call("capture_start", { mode: "shot" })) },
    { label: "Весь экран", display: tr("Весь экран", "Full screen"), icon: Monitor, run: run(() => call("capture_start", { mode: "screen" })) },
    { label: "Текст с экрана", display: tr("Текст с экрана", "Screen text"), icon: ScanText, run: run(() => call("capture_start", { mode: "ocr" })) },
    { label: "QR-код", display: tr("QR-код", "QR code"), icon: QrCode, run: run(() => call("capture_start", { mode: "qr" })) },
    { label: "Пипетка", display: tr("Пипетка", "Color picker"), icon: Pipette, run: run(() => call("capture_start", { mode: "color" })) },
    { label: "Чистый текст", display: tr("Чистый текст", "Plain text"), icon: Eraser, run: run(() => call("paste_plain")) },
    { label: "Запись экрана", display: tr("Запись экрана", "Screen recording"), icon: Video, run: onRecord },
    { label: "Команда", display: tr("Команда", "Command"), icon: Search, run: onCommand },
  ];
  const hidden = current().hiddenBlocks;
  return (
    <div className="actions">
      {actions.filter((a) => !hidden.includes(a.label)).map(({ label, display, icon: Icon, run }) => (
        <button key={label} className="card" onClick={run}>
          <Icon size={18} />
          <span>{display}</span>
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
  usePoll(reload, 30_000, active, language());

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
            placeholder={tr("Щёлкните и введите адрес, затем Enter", "Click and enter the address, then press Enter")}
            onChange={(e) => setLink(e.target.value)}
          />
          <button type="button" onClick={() => setAdding(null)}>{tr("Отмена", "Cancel")}</button>
        </form>
      ) : adding === "menu" ? (
        <>
          <button className="choice" onClick={() => { setAdding(null); void change(call("shortcut_pick")); }}>
            <FilePlus2 size={18} /> {tr("Программа или файл", "App or file")}
          </button>
          <button className="choice" onClick={() => setAdding("link")}>
            <Link size={18} /> {tr("Ссылка", "Link")}
          </button>
          <button className="choice" onClick={() => setAdding(null)}>{tr("Отмена", "Cancel")}</button>
        </>
      ) : (
        <>
          {items.map((item, index) => (
            <button
              key={`${index}:${item.target}`}
              className="shortcut"
              title={tr(`${item.name}
Правый клик — убрать`, `${item.name}
Right-click to remove`)}
              onClick={() => call("shortcut_open", { index }).catch((e) => onError(String(e)))}
              onContextMenu={(e) => {
                e.preventDefault();
                void change(call("shortcut_remove", { index }));
              }}
            >
              {item.icon ? <img src={item.icon} alt={item.name} /> : <span>{item.name.slice(0, 1).toUpperCase()}</span>}
            </button>
          ))}
          <button className="shortcut add" aria-label={tr("Добавить ярлык", "Add shortcut")} onClick={() => setAdding("menu")}>
            <Plus size={18} />
          </button>
        </>
      )}
    </section>
  );
}

type HomeProps = HomeSettings & {
  active: boolean;
  replay: ReplayState | null;
  close: () => void;
  onRecord: () => void;
  onCommand: () => void;
  onError: (message: string) => void;
};

export function Home({ active, replay, close, onRecord, onCommand, onError, settings, save }: HomeProps) {
  const shown = (block: string) => !settings.hiddenBlocks.includes(block);
  const left = shown("player") || shown("volume") || shown("recent") || replay !== null;

  return (
    <div className={left ? "home" : "home no-left"}>
      {left && (
        <div className="home-left">
          {shown("player") && <Player active={active} settings={settings} save={save} />}
          {replay && <ReplayControls replay={replay} onError={onError} />}
          {shown("recent") && !replay && <Recent active={active} onError={onError} />}
          {shown("volume") && <VolumeRow active={active} onError={onError} />}
        </div>
      )}
      <Actions onDone={close} onRecord={onRecord} onCommand={onCommand} onError={onError} />
      {shown("launcher") && <Launcher active={active} onError={onError} />}
    </div>
  );
}
