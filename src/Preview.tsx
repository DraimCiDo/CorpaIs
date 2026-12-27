// Копия свёрнутого острова вверху настроек: меняется вместе с параметрами.
import { useEffect, useRef, useState } from "react";
import { BatteryMedium } from "lucide-react";
import { Battery, Track, call } from "./bridge";
import { Character, Mood, characterSize, characterSpace, hasBody } from "./Character";
import { Holiday } from "./Holiday";
import { Settings, holidayNow } from "./settings";
import { CAPSULE_GAP, islandPath } from "./shape";
import { formatClock, isLight } from "./behavior";
import { temperature, useForecast } from "./weather";
import { MiniPlayer, PLAYER, PLAYER_WIDE } from "./MiniPlayer";
import { MusicPill } from "./MusicPill";
import { WeatherIcon } from "./WeatherIcon";

const HEIGHT = 38;

/** Сколько места занимает музыка в каждом виде пилюли. */
const MUSIC = { normal: 34, titled: 130, mini: 130, lyrics: 130 };

const TRACK: Track = {
  key: "", source: "", title: "Название песни", artist: "Исполнитель", playing: true, position: 60, duration: 200,
  art: `data:image/svg+xml,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 2 2"><linearGradient id="g" x2=".4" y2="1"><stop stop-color="#ff7a4d"/><stop offset="1" stop-color="#7a2a8c"/></linearGradient><path fill="url(#g)" d="M0 0h2v2H0z"/></svg>')}`,
};
const LINES = [{ at: 0, text: "Прошлая строка" }, { at: 60, text: "Звучащая строка песни" }, { at: 200, text: "Следующая строка" }];
const nothing = async () => {};

/** Ширина пилюли при данных настройках: те же прибавки, что у настоящей. */
export function previewWidth(s: Settings, weather: boolean, music: boolean, battery = true): number {
  return (
    250 + (hasBody(s.character) ? characterSpace(s.characterLarge) : 0) + (s.seconds ? 22 : 0) + (weather ? 60 : 0) + (music ? MUSIC[s.pillMusic] : 0) -
    (s.showClock ? 0 : 50) - (s.showBattery && battery ? 0 : 62)
  );
}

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

export function Preview({ settings, mood = "idle" }: { settings: Settings; mood?: Mood }) {
  const [music, setMusic] = useState(false);
  // Вид для музыки выбирают глядя на музыку.
  const style = useRef(settings.pillMusic);
  useEffect(() => {
    if (style.current !== settings.pillMusic) setMusic(true);
    style.current = settings.pillMusic;
  }, [settings.pillMusic]);
  const [now, setNow] = useState(() => new Date());
  const [battery, setBattery] = useState<Battery | null>(null);
  const { forecast } = useForecast();
  const chosen = useTheme(settings.theme);
  const color = settings.islandColor;
  const theme = color ? (isLight(color) ? "light" : "dark") : chosen;
  const capsule = settings.shape === "capsule";

  useEffect(() => {
    const clock = setInterval(() => setNow(new Date()), 1000);
    void call("battery").then(setBattery);
    return () => clearInterval(clock);
  }, []);

  const weather = settings.pillTemperature;
  const playing = music || mood === "music";
  // Эти виды ставят вместо пилюли плеер.
  const player = playing && (settings.pillMusic === "mini" || settings.pillMusic === "lyrics");
  const lyrics = settings.pillMusic === "lyrics";
  const width = player ? (lyrics ? PLAYER_WIDE : PLAYER.width) : previewWidth(settings, weather, playing, battery !== null);
  const body = hasBody(settings.character);
  const radius = player ? PLAYER.radius : 18;
  const height = player ? PLAYER.height : HEIGHT + (body && settings.characterLarge ? 14 : 0);
  const [phase, setPhase] = useState(0);
  const liquid = settings.character === "liquid" || (body && settings.liquidUnder);
  useEffect(() => {
    if (!liquid) return;
    const timer = setInterval(() => setPhase((p) => p + 0.1), 70);
    return () => clearInterval(timer);
  }, [liquid]);
  // Очень крупный остров ужимается, чтобы уместиться в рамке.
  const zoom = Math.min(settings.scale / 100, 500 / width, 128 / height);
  const time = formatClock(now, settings.timeFormat, settings.seconds);
  // Праздник «зимой» вне сезона показывается всё равно: это предпросмотр.
  const festive = settings.holiday !== "off";
  const kind = (playing && settings.characterMusic) || settings.character;

  return (
    <figure className="island-preview">
      <div
        className="island-preview-stage"
        data-theme={theme}
        style={{ transform: `scale(${zoom})`, ...(color ? { "--bg": color } : {}) }}
      >
        <div className="island-preview-body" style={{ width, opacity: settings.opacityClosed / 100 }}>
          <svg width={width + 40} height={height + 20} aria-hidden>
            <path d={islandPath({ center: width / 2 + 20, width, height, radius, pullX: 0, pull: 0, capsule, wave: liquid && !player ? phase : undefined })} />
          </svg>
        </div>
        {player && (
          <div className="island-preview-player" inert style={{ width, height, top: capsule ? CAPSULE_GAP : 0 }}>
            <MiniPlayer
              track={TRACK} refresh={nothing} lines={lyrics ? LINES : []} lyricsOn={lyrics} onLyrics={nothing} onExpand={nothing}
              settings={settings} weather={weather ? forecast : null}
            />
          </div>
        )}
        {!player && <div className="island-preview-pill" inert style={{ width, height, top: capsule ? CAPSULE_GAP : 0 }}>
          {playing && <MusicPill track={TRACK} style={settings.pillMusic} active={false} />}
          <Character kind={kind} size={characterSize(settings.characterLarge)} mood={playing && mood === "idle" ? "music" : mood} />
          {settings.showClock && <span>{time}</span>}
          {weather && (
            <span className="pill-weather">
              <WeatherIcon code={forecast?.now.code ?? 2} day={forecast?.now.day ?? true} size={16} />
              {forecast ? temperature(forecast.now.temperature) : "18°"}
            </span>
          )}
          {settings.showBattery && battery && (
            <span className="battery">
              <BatteryMedium size={18} />
              {battery.percent}%
            </span>
          )}
          {playing && (
            <span className="bars">
              <i /><i /><i /><i />
            </span>
          )}
        </div>}
        {festive && (
          <div className={playing ? "island-preview-holiday is-playing" : "island-preview-holiday"}>
            <Holiday width={width} height={height} radius={radius} gap={capsule ? CAPSULE_GAP : 0} settings={settings} />
          </div>
        )}
      </div>
      <figcaption>
        <span>
          Свёрнутый остров
          {settings.holiday === "dates" && !holidayNow(settings, now) && " · сегодня не те даты, это предпросмотр"}
        </span>
        <button type="button" aria-pressed={music} onClick={() => setMusic((m) => !m)}>
          Пока играет музыка
        </button>
      </figcaption>
    </figure>
  );
}
