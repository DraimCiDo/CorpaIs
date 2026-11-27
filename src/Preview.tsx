// Копия свёрнутого острова вверху настроек: меняется вместе с параметрами.
import { useEffect, useState } from "react";
import { BatteryMedium } from "lucide-react";
import { Battery, call } from "./bridge";
import { Character, Mood } from "./Character";
import { Holiday } from "./Holiday";
import { Settings, holidayNow } from "./settings";
import { CAPSULE_GAP, islandPath } from "./shape";
import { formatClock, isLight } from "./behavior";
import { temperature, useForecast } from "./weather";
import { WeatherIcon } from "./WeatherIcon";

const HEIGHT = 38;

/** Ширина пилюли при данных настройках: те же прибавки, что у настоящей. */
export function previewWidth(s: Settings, weather: boolean, music: boolean): number {
  return (
    250 + (s.character !== "none" ? 40 : 0) + (s.seconds ? 22 : 0) + (weather ? 60 : 0) + (music ? 20 : 0) -
    (s.showClock ? 0 : 50) - (s.showBattery ? 0 : 40)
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
  const width = previewWidth(settings, weather, music);
  // Очень крупный остров ужимается, чтобы уместиться в рамке.
  const zoom = Math.min(settings.scale / 100, 500 / width);
  const time = formatClock(now, settings.timeFormat, settings.seconds);
  const playing = music || mood === "music";
  // Праздник «зимой» вне сезона показывается всё равно: это предпросмотр.
  const festive = settings.holiday !== "off";

  return (
    <figure className="island-preview">
      <div
        className="island-preview-stage"
        data-theme={theme}
        style={{ transform: `scale(${zoom})`, ...(color ? { "--bg": color } : {}) }}
      >
        <div className="island-preview-body" style={{ width, opacity: settings.opacityClosed / 100 }}>
          <svg width={width + 40} height={HEIGHT + 16} aria-hidden>
            <path d={islandPath({ center: width / 2 + 20, width, height: HEIGHT, radius: 18, pullX: 0, pull: 0, capsule })} />
          </svg>
        </div>
        <div className="island-preview-pill" style={{ width, top: capsule ? CAPSULE_GAP : 0 }}>
          <Character kind={settings.character} mood={playing && mood === "idle" ? "music" : mood} />
          {playing && <span className="island-preview-art" />}
          {settings.showClock && <span>{time}</span>}
          {weather && (
            <span className="pill-weather">
              <WeatherIcon code={forecast?.now.code ?? 2} day={forecast?.now.day ?? true} size={16} />
              {forecast ? temperature(forecast.now.temperature) : "18°"}
            </span>
          )}
          {settings.showBattery && (
            <span className="battery">
              <BatteryMedium size={18} />
              {battery?.percent ?? 76}%
            </span>
          )}
          {playing && (
            <span className="bars">
              <i /><i /><i /><i />
            </span>
          )}
        </div>
        {festive && (
          <div className="island-preview-holiday">
            <Holiday width={width} height={HEIGHT} />
          </div>
        )}
      </div>
      <figcaption>
        <span>
          Свёрнутый остров
          {settings.holiday === "winter" && !holidayNow("winter", now) && " · гирлянда включится в декабре"}
        </span>
        <button type="button" aria-pressed={music} onClick={() => setMusic((m) => !m)}>
          Пока играет музыка
        </button>
      </figcaption>
    </figure>
  );
}
