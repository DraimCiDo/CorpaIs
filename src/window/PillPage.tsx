import { tr } from "../i18n";
// Раздел «Пилюля»: что стоит на свёрнутом острове.
import { useEffect, useState } from "react";
import { ArrowBigUpDash, BatteryMedium, Cctv, Headphones, Mic, Mouse } from "lucide-react";
import { Battery, Track, call } from "../bridge";
import { formatClock } from "../behavior";
import { CHARACTERS, Character, hasBody } from "../Character";
import { MiniPlayer, PLAYER, PLAYER_WIDE } from "../MiniPlayer";
import { MusicPill } from "../MusicPill";
import type { Settings } from "../settings";
import type { PageProps } from "../SettingsWindow";
import { temperature, useForecast } from "../weather";
import { WeatherIcon } from "../WeatherIcon";
import { Card, Choice, Picks, Row, Switch, Tile, Tiles } from "./controls";
import { LINES, nothing } from "./Stage";

const METERS = (): [string, string][] => [["cpu", tr("ЦП", "CPU")], ["memory", tr("Память", "Memory")], ["gpu", tr("Видео", "GPU")], ["net", tr("Сеть", "Network")]];

/** Вид пилюли в уменьшенном размере. */
function Miniature({ kind, track, settings }: { kind: Settings["pillMusic"]; track: Track; settings: Settings }) {
  // На картинке песня стоит: двигаться достаточно одной сцене.
  const still = { ...track, playing: false };
  if (kind === "normal" || kind === "titled") {
    return (
      <span className="miniature is-pill">
        <MusicPill track={still} style={kind} active={false} />
        <Character kind={settings.character} size={24} mood="idle" />
        <b>{formatClock(new Date(), settings.timeFormat, false)}</b>
      </span>
    );
  }
  const lyrics = kind === "lyrics";
  const width = lyrics ? PLAYER_WIDE : PLAYER.width;
  return (
    <span className="miniature" style={{ width, height: PLAYER.height, zoom: 156 / width }}>
      <MiniPlayer track={still} refresh={nothing} lines={lyrics ? LINES() : []} lyricsOn={lyrics} onLyrics={nothing} onExpand={nothing} settings={settings} weather={null} />
    </span>
  );
}

export function PillPage({ settings, save, track, go, onError }: PageProps) {
  const [switchingIsland, setSwitchingIsland] = useState(false);
  const { forecast } = useForecast();
  const [battery, setBattery] = useState<Battery | null>(null);
  useEffect(() => void call("battery").then(setBattery), []);
  const picture = (kind: Settings["pillMusic"]) => <Miniature kind={kind} track={track} settings={settings} />;
  const meter = (id: string) =>
    save({ loadPill: settings.loadPill.includes(id) ? settings.loadPill.filter((m) => m !== id) : [...settings.loadPill, id] });

  return (
    <>
      <Card>
        <Switch title={tr("Динамический остров", "Dynamic Island")} note={tr("Выключает верхнюю пилюлю и её карточки. Панель задач и отдельные инструменты продолжают работать.", "Turn off the upper island and its cards. The taskbar and standalone tools still work.")}
          on={settings.islandEnabled} disabled={switchingIsland} change={(enabled) => {
            setSwitchingIsland(true);
            void call("settings_set_island_enabled", { enabled }).catch((e) => onError(String(e))).finally(() => setSwitchingIsland(false));
          }} />
      </Card>
      <Picks title={tr("Пилюля во время музыки", "Pill while music plays")} value={settings.pillMusic} change={(pillMusic) => save({ pillMusic })}
        note={tr("Щелчок по плееру открывает весь остров. Слова песен берутся из открытой базы lrclib.net", "Click the player to expand the island. Song lyrics come from the public lrclib.net database")}
        options={[["normal", tr("Обычная", "Regular"), picture("normal")], ["titled", tr("С названием", "With title"), picture("titled")], ["mini", tr("Мини-плеер", "Mini player"), picture("mini")], ["lyrics", tr("С текстом", "With lyrics"), picture("lyrics")]]} />

      <Tiles title={tr("Что показывать", "What to show")}>
        <Tile title={tr("Часы", "Clock")} on={settings.showClock} change={(showClock) => save({ showClock })}
          picture={<b className="tile-big">{formatClock(new Date(), settings.timeFormat, settings.seconds)}</b>} />
        <Tile title={tr("Погода", "Weather")} note={tr("Температура сейчас", "Current temperature")} on={settings.pillTemperature} change={(pillTemperature) => save({ pillTemperature })}
          picture={<><WeatherIcon code={forecast?.now.code ?? 2} day={forecast?.now.day ?? true} size={38} /><b className="tile-big">{forecast ? temperature(forecast.now.temperature) : "18°"}</b></>} />
        <Tile title={tr("Персонаж", "Character")} note={CHARACTERS.find(([id]) => id === settings.character)?.[1]} go={() => go("characters")}
          picture={hasBody(settings.character) ? <Character kind={settings.character} size={60} mood="idle" /> : <span className={`island-sample is-${settings.character}`} />} />
        <Tile title={tr("Раскладка", "Keyboard layout")} note={tr("Нажатие переключает на следующую", "Click to switch to the next city")} on={settings.pillLayout} change={(pillLayout) => save({ pillLayout })}
          picture={<span className="tile-key">RU</span>} />
        <Tile wide title={tr("Загрузки", "Downloads")} note={tr("Ход загрузки и карточка с готовым файлом", "Download progress and completed file card")} on={settings.evDownloads} change={(evDownloads) => save({ evDownloads })}
          picture={<span className="tile-download"><b>{tr("Новая игра", "New game")}</b><b>37 %</b><i /></span>}>
          <Choice value={settings.downloadStyle} options={[["together", tr("Вместе с остальным", "Alongside other items")], ["separate", tr("Только загрузка", "Download only")]]} change={(downloadStyle) => save({ downloadStyle })} />
        </Tile>
        <Tile wide title={tr("Заряд мыши, наушников и других устройств", "Battery levels for mouse, headphones, and other devices")} note={tr("Bluetooth, а также приёмники ASUS ROG и Logitech", "Bluetooth and ASUS ROG / Logitech receivers")}
          picture={<><span className="tile-ring"><Mouse size={18} /></span><span className="tile-ring is-low"><Headphones size={18} /></span></>}>
          <Choice value={settings.batteryMode} options={[["off", tr("Нет", "No")], ["low", tr("Когда мало", "Low level")], ["always", tr("Всегда", "Always")]]} change={(batteryMode) => save({ batteryMode })} />
        </Tile>
        <Tile wide title={tr("Нагрузка компьютера", "Computer load")} note={tr("Ничего не выбрано — она и не измеряется", "No measurements are taken if nothing is selected")}
          picture={<svg className="tile-graph" viewBox="0 0 180 46"><path d="M2 40 24 31l22 6 22-26 24 12 20-7 24 14 20-24 20 9" /></svg>}>
          <span className="switch">
            {METERS().map(([id, name]) => (
              <button type="button" key={id} aria-pressed={settings.loadPill.includes(id)} onClick={() => meter(id)}>{name}</button>
            ))}
          </span>
        </Tile>
        <Tile title="Caps Lock" note={settings.evCaps ? tr("Пока он включён", "While connected") : tr("Сначала включите его в «Живых событиях»", "Enable it in Live events first")} disabled={!settings.evCaps}
          on={settings.evCaps && settings.pillCaps} change={(pillCaps) => save({ pillCaps })}
          picture={<span className="tile-key is-caps"><ArrowBigUpDash size={20} /></span>} />
        <Tile title={tr("Край по частотам", "Audio spectrum edge")} note={tr("Нижний край двигается под музыку", "The lower edge moves to the music")} on={settings.edgeSpectrum} change={(edgeSpectrum) => save({ edgeSpectrum })}
          picture={<span className="tile-bars">{[30, 62, 100, 74, 88, 46, 64, 28].map((height, i) => <i key={i} style={{ height: `${height}%` }} />)}</span>} />
        <Tile title={tr("Микрофон и камера", "Microphone and camera")} note={tr("Точки, пока кто-то слушает или снимает", "Dots appear while a microphone or camera is active")} on={settings.evPrivacy} change={(evPrivacy) => save({ evPrivacy })}
          picture={<><Mic size={24} /><span className="dot mic" /><Cctv size={24} /><span className="dot camera" /></>} />
        <Tile title="VPN" note={tr("Значок и карточка о подключении", "Icon and connection card")} on={settings.evVpn} change={(evVpn) => save({ evVpn })}
          picture={<span className="tile-key">VPN</span>} />
        <Tile title={tr("Виртуальный стол", "Virtual desktop")} note={tr("Пока столов больше одного", "When more than one desktop exists")} on={settings.desktopPill} change={(desktopPill) => save({ desktopPill })}
          picture={<span className="tile-desks"><i /><i /><i /></span>} />
        {battery && (
          <Tile title={tr("Заряд батареи", "Battery level")} on={settings.showBattery} change={(showBattery) => save({ showBattery })}
            picture={<><BatteryMedium size={34} /><b className="tile-big">{battery.percent}%</b></>} />
        )}
      </Tiles>

      <Card title={tr("Часы", "Clock")}>
        <Switch title={tr("Секунды на часах", "Seconds on clock")} note={tr("21:05:09 вместо 21:05", "21:05:09 instead of 21:05")} on={settings.seconds} change={(seconds) => save({ seconds })} />
        <Row title={tr("Формат времени", "Time format")}>
          <Choice value={settings.timeFormat} options={[["auto", tr("Авто", "Auto")], ["24", tr("24 часа", "24-hour")], ["12", tr("12 часов", "12-hour")]]} change={(timeFormat) => save({ timeFormat })} />
        </Row>
      </Card>
    </>
  );
}
