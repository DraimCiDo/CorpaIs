import { tr } from "../i18n";
// Сцена вверху настроек: настоящая пилюля, плеер и «Главная» с текущими настройками.
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { Battery, Indicators, Track, call } from "../bridge";
import { isLight } from "../behavior";
import { Character, Mood, characterSize, hasBody } from "../Character";
import { Holiday } from "../Holiday";
import { DeviceBattery, Downloading } from "../live";
import { MiniPlayer, PLAYER, PLAYER_WIDE } from "../MiniPlayer";
import { Pill } from "../Pill";
import { Settings, holidayNow } from "../settings";
import { islandPath } from "../shape";
import { Home } from "../tabs/Home";
import { TABS } from "../tabs/list";
import { useForecast } from "../weather";
import { Choice } from "./controls";

export type StageState = "idle" | "music" | "download" | "open";

export const SAMPLE = (): Track => ({
  key: "", source: "", title: tr("Название песни", "Song title"), artist: tr("Исполнитель", "Artist"), playing: true, position: 60, duration: 200,
  art: `data:image/svg+xml,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 2 2"><linearGradient id="g" x2=".4" y2="1"><stop stop-color="#ff7a4d"/><stop offset="1" stop-color="#7a2a8c"/></linearGradient><path fill="url(#g)" d="M0 0h2v2H0z"/></svg>')}`,
});
export const LINES = () => [{ at: 0, text: tr("Прошлая строка", "Previous line") }, { at: 0.1, text: tr("Звучащая строка песни", "Current lyrics") }, { at: 9999, text: tr("Следующая строка", "Next line") }];
const DOWNLOAD = (): Downloading => ({ name: tr("Новая игра", "New game"), size: 48_000_000_000, speed: 31_000_000, percent: 37 });
const OFF = { recording: false, streaming: false };
const STATES = (): [StageState, string][] => [["idle", tr("Обычный", "Regular")], ["music", tr("Музыка", "Music")], ["download", tr("Загрузка", "Download")], ["open", tr("Раскрытый", "Expanded")]];
export const nothing = async () => {};
const ignore = () => {};

function useTheme(theme: Settings["theme"]): "dark" | "light" {
  const media = window.matchMedia("(prefers-color-scheme: light)");
  const [system, setSystem] = useState(media.matches);
  useEffect(() => {
    const change = () => setSystem(media.matches);
    media.addEventListener("change", change);
    return () => media.removeEventListener("change", change);
  }, []);
  return theme === "system" ? (system ? "light" : "dark") : theme;
}

export function Stage({ settings, mood, state, setState, track }: {
  settings: Settings;
  mood: Mood;
  state: StageState;
  setState: (state: StageState) => void;
  track: Track;
}) {
  const [battery, setBattery] = useState<Battery | null>(null);
  const [indicators, setIndicators] = useState<Indicators | null>(null);
  const [devices, setDevices] = useState<DeviceBattery[]>([]);
  useEffect(() => {
    void call("battery").then(setBattery);
    void call("indicators").then(setIndicators);
    void call("peripherals").then(setDevices);
  }, []);
  const { forecast } = useForecast();
  const chosen = useTheme(settings.theme);
  const color = settings.islandColor;
  const theme = color ? (isLight(color) ? "light" : "dark") : chosen;

  const frame = useRef<HTMLDivElement>(null);
  const [room, setRoom] = useState({ width: 800, height: 230 });
  useLayoutEffect(() => {
    const element = frame.current!;
    const watcher = new ResizeObserver(() => setRoom({ width: element.clientWidth, height: element.clientHeight }));
    watcher.observe(element);
    return () => watcher.disconnect();
  }, []);
  const [pill, setPill] = useState({ width: 250, height: 38 });
  const measure = useCallback((width: number, height: number) => setPill((p) => (p.width === width && p.height === height ? p : { width, height })), []);

  const playing = state === "music" || (state === "idle" && mood === "music");
  const open = state === "open";
  const lyrics = settings.pillMusic === "lyrics";
  const player = playing && (lyrics || settings.pillMusic === "mini");
  const song = { ...track, playing: true };
  const wide = lyrics ? PLAYER_WIDE : PLAYER.width;
  const large = hasBody(settings.character) && settings.characterLarge;
  const compactHome = settings.homePlayer === "compact" && !settings.hiddenBlocks.includes("player");
  const size = open ? { width: 680, height: compactHome ? 332 : 420, radius: 36 }
    : player ? { width: wide, height: PLAYER.height + (pill.height && pill.height + 8), radius: PLAYER.radius }
    : { width: Math.max(150, pill.width), height: Math.max(large ? 52 : 38, pill.height), radius: 18 };

  const tabs = TABS.filter((t) => !settings.hiddenTabs.includes(t.id) && !settings.hiddenBlocks.includes(t.id));
  const capsule = settings.shape === "capsule";
  const top = capsule ? settings.gap : 0;
  const liquid = !open && !player && (settings.character === "liquid" || (hasBody(settings.character) && settings.liquidUnder));
  const [phase, setPhase] = useState(0);
  useEffect(() => {
    if (!liquid) return;
    const timer = setInterval(() => setPhase((p) => p + 0.1), 70);
    return () => clearInterval(timer);
  }, [liquid]);

  // Снизу остаётся место для переключателя, а крупный остров ужимается под сцену.
  const zoom = Math.min(settings.scale / 100, (room.width - 48) / size.width, (room.height - 62) / (size.height + top));
  const festive = settings.holiday !== "off" && settings.holidayPlace !== "dock" && !open;
  const weather = settings.pillTemperature && !settings.hiddenBlocks.includes("weather") ? forecast : null;
  const kind = (playing && settings.characterMusic) || settings.character;

  return (
    <figure className="stage" ref={frame}>
      <div
        className="stage-island"
        data-theme={theme}
        inert
        style={{ transform: `scale(${zoom})`, "--accent": settings.accent, ...(color ? { "--bg": color } : {}) } as React.CSSProperties}
      >
        <svg className="stage-shape" style={{ opacity: (open ? settings.opacityOpen : settings.opacityClosed) / 100 }} width={size.width + 40} height={size.height + 20 + top} aria-hidden>
          <path d={islandPath({ center: size.width / 2 + 20, ...size, pullX: 0, pull: 0, gap: top, wave: liquid ? phase : undefined })} />
        </svg>
        <div className="stage-content" style={{ width: size.width, height: size.height, top }}>
          {player && (
            <MiniPlayer track={song} refresh={nothing} lines={lyrics ? LINES() : []} lyricsOn={lyrics} onLyrics={ignore} onExpand={ignore} settings={settings} weather={weather} />
          )}
          {!open && (
            <Pill
              active settings={settings} track={playing ? song : null} player={player} indicators={indicators}
              download={state === "download" && settings.evDownloads ? DOWNLOAD() : null} weather={weather} agent={null}
              devices={devices} battery={battery} obs={OFF} replay={null} onError={ignore} maxWidth={player ? wide - 40 : 960} onSize={measure}
              character={<Character kind={kind} size={characterSize(settings.characterLarge)} mood={playing && mood === "idle" ? "music" : mood} />}
            />
          )}
          {open && (
            <div className="panel stage-panel" style={{ height: size.height }}>
              <header className={tabs.length > 8 ? "bar is-crowded" : "bar"}>
                <div className="tabs">
                  {tabs.map(({ id, label, icon: Icon }) => (
                    <span key={id} className={id === "home" ? "tab is-active" : "tab"}><Icon size={18} />{id === "home" && <span>{label}</span>}</span>
                  ))}
                </div>
              </header>
              <div className="content">
                <Home settings={settings} save={async () => {}} active replay={null} close={ignore} onRecord={ignore} onCommand={ignore} onError={ignore} />
              </div>
            </div>
          )}
        </div>
        {festive && (
          <div className={playing ? "stage-holiday is-playing" : "stage-holiday"} style={{ width: size.width }}>
            <Holiday width={size.width} height={size.height} radius={size.radius} gap={top} settings={settings} />
          </div>
        )}
      </div>
      <figcaption>
        <Choice value={state} options={STATES()} change={setState} />
        {festive && settings.holiday === "dates" && !holidayNow(settings, new Date()) && <small>{tr("Сегодня праздника нет, он виден только здесь", "No holiday today; shown only in this preview")}</small>}
      </figcaption>
    </figure>
  );
}
