// Копия свёрнутого острова вверху настроек: меняется вместе с параметрами.
import { useEffect, useState } from "react";
import { BatteryMedium } from "lucide-react";
import { Battery, call } from "./bridge";
import { Character, Mood, characterSize, characterSpace, hasBody } from "./Character";
import { Holiday } from "./Holiday";
import { Settings, holidayNow } from "./settings";
import { CAPSULE_GAP, islandPath } from "./shape";
import { formatClock, isLight } from "./behavior";
import { temperature, useForecast } from "./weather";
import { WeatherIcon } from "./WeatherIcon";

const HEIGHT = 38;

/** Ширина пилюли при данных настройках: те же прибавки, что у настоящей. */
export function previewWidth(s: Settings, weather: boolean, music: boolean, battery = true): number {
  return (
    250 + (hasBody(s.character) ? characterSpace(s.characterLarge) : 0) + (s.seconds ? 22 : 0) + (weather ? 60 : 0) + (music ? 20 : 0) -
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
  const width = previewWidth(settings, weather, music, battery !== null);
  const body = hasBody(settings.character);
  const height = HEIGHT + (body && settings.characterLarge ? 14 : 0);
  const [phase, setPhase] = useState(0);
  const liquid = settings.character === "liquid" || (body && settings.liquidUnder);
  useEffect(() => {
    if (!liquid) return;
    const timer = setInterval(() => setPhase((p) => p + 0.1), 70);
    return () => clearInterval(timer);
  }, [liquid]);
  // Очень крупный остров ужимается, чтобы уместиться в рамке.
  const zoom = Math.min(settings.scale / 100, 500 / width);
  const time = formatClock(now, settings.timeFormat, settings.seconds);
  const playing = music || mood === "music";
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
            <path d={islandPath({ center: width / 2 + 20, width, height, radius: 18, pullX: 0, pull: 0, capsule, wave: liquid ? phase : undefined })} />
          </svg>
        </div>
        <div className="island-preview-pill" style={{ width, height, top: capsule ? CAPSULE_GAP : 0 }}>
          <Character kind={kind} size={characterSize(settings.characterLarge)} mood={playing && mood === "idle" ? "music" : mood} />
          {playing && <span className="island-preview-art" />}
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
        </div>
        {festive && (
          <div className={playing ? "island-preview-holiday is-playing" : "island-preview-holiday"}>
            <Holiday width={width} height={height + (capsule ? CAPSULE_GAP : 0)} settings={settings} capTop={capsule ? CAPSULE_GAP : undefined} />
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
