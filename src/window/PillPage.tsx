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

const METERS: [string, string][] = [["cpu", "ЦП"], ["memory", "Память"], ["gpu", "Видео"], ["net", "Сеть"]];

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
      <MiniPlayer track={still} refresh={nothing} lines={lyrics ? LINES : []} lyricsOn={lyrics} onLyrics={nothing} onExpand={nothing} settings={settings} weather={null} />
    </span>
  );
}

export function PillPage({ settings, save, track, go }: PageProps) {
  const { forecast } = useForecast();
  const [battery, setBattery] = useState<Battery | null>(null);
  useEffect(() => void call("battery").then(setBattery), []);
  const picture = (kind: Settings["pillMusic"]) => <Miniature kind={kind} track={track} settings={settings} />;
  const meter = (id: string) =>
    save({ loadPill: settings.loadPill.includes(id) ? settings.loadPill.filter((m) => m !== id) : [...settings.loadPill, id] });

  return (
    <>
      <Picks title="Пилюля во время музыки" value={settings.pillMusic} change={(pillMusic) => save({ pillMusic })}
        note="Щелчок по плееру открывает весь остров. Слова песен берутся из открытой базы lrclib.net"
        options={[["normal", "Обычная", picture("normal")], ["titled", "С названием", picture("titled")], ["mini", "Мини-плеер", picture("mini")], ["lyrics", "С текстом", picture("lyrics")]]} />

      <Tiles title="Что показывать">
        <Tile title="Часы" on={settings.showClock} change={(showClock) => save({ showClock })}
          picture={<b className="tile-big">{formatClock(new Date(), settings.timeFormat, settings.seconds)}</b>} />
        <Tile title="Погода" note="Температура сейчас" on={settings.pillTemperature} change={(pillTemperature) => save({ pillTemperature })}
          picture={<><WeatherIcon code={forecast?.now.code ?? 2} day={forecast?.now.day ?? true} size={38} /><b className="tile-big">{forecast ? temperature(forecast.now.temperature) : "18°"}</b></>} />
        <Tile title="Персонаж" note={CHARACTERS.find(([id]) => id === settings.character)?.[1]} go={() => go("characters")}
          picture={hasBody(settings.character) ? <Character kind={settings.character} size={60} mood="idle" /> : <span className={`island-sample is-${settings.character}`} />} />
        <Tile title="Раскладка" note="Нажатие переключает на следующую" on={settings.pillLayout} change={(pillLayout) => save({ pillLayout })}
          picture={<span className="tile-key">RU</span>} />
        <Tile wide title="Загрузки" note="Ход загрузки и карточка с готовым файлом" on={settings.evDownloads} change={(evDownloads) => save({ evDownloads })}
          picture={<span className="tile-download"><b>Новая игра</b><b>37 %</b><i /></span>}>
          <Choice value={settings.downloadStyle} options={[["together", "Вместе с остальным"], ["separate", "Только загрузка"]]} change={(downloadStyle) => save({ downloadStyle })} />
        </Tile>
        <Tile wide title="Заряд мыши, наушников и других устройств" note="Bluetooth, а также приёмники ASUS ROG и Logitech"
          picture={<><span className="tile-ring"><Mouse size={18} /></span><span className="tile-ring is-low"><Headphones size={18} /></span></>}>
          <Choice value={settings.batteryMode} options={[["off", "Нет"], ["low", "Когда мало"], ["always", "Всегда"]]} change={(batteryMode) => save({ batteryMode })} />
        </Tile>
        <Tile wide title="Нагрузка компьютера" note="Ничего не выбрано — она и не измеряется"
          picture={<svg className="tile-graph" viewBox="0 0 180 46"><path d="M2 40 24 31l22 6 22-26 24 12 20-7 24 14 20-24 20 9" /></svg>}>
          <span className="switch">
            {METERS.map(([id, name]) => (
              <button type="button" key={id} aria-pressed={settings.loadPill.includes(id)} onClick={() => meter(id)}>{name}</button>
            ))}
          </span>
        </Tile>
        <Tile title="Caps Lock" note={settings.evCaps ? "Пока он включён" : "Сначала включите его в «Живых событиях»"} disabled={!settings.evCaps}
          on={settings.evCaps && settings.pillCaps} change={(pillCaps) => save({ pillCaps })}
          picture={<span className="tile-key is-caps"><ArrowBigUpDash size={20} /></span>} />
        <Tile title="Край по частотам" note="Нижний край двигается под музыку" on={settings.edgeSpectrum} change={(edgeSpectrum) => save({ edgeSpectrum })}
          picture={<span className="tile-bars">{[30, 62, 100, 74, 88, 46, 64, 28].map((height, i) => <i key={i} style={{ height: `${height}%` }} />)}</span>} />
        <Tile title="Микрофон и камера" note="Точки, пока кто-то слушает или снимает" on={settings.evPrivacy} change={(evPrivacy) => save({ evPrivacy })}
          picture={<><Mic size={24} /><span className="dot mic" /><Cctv size={24} /><span className="dot camera" /></>} />
        <Tile title="VPN" note="Значок и карточка о подключении" on={settings.evVpn} change={(evVpn) => save({ evVpn })}
          picture={<span className="tile-key">VPN</span>} />
        <Tile title="Виртуальный стол" note="Пока столов больше одного" on={settings.desktopPill} change={(desktopPill) => save({ desktopPill })}
          picture={<span className="tile-desks"><i /><i /><i /></span>} />
        {battery && (
          <Tile title="Заряд батареи" on={settings.showBattery} change={(showBattery) => save({ showBattery })}
            picture={<><BatteryMedium size={34} /><b className="tile-big">{battery.percent}%</b></>} />
        )}
      </Tiles>

      <Card title="Часы">
        <Switch title="Секунды на часах" note="21:05:09 вместо 21:05" on={settings.seconds} change={(seconds) => save({ seconds })} />
        <Row title="Формат времени">
          <Choice value={settings.timeFormat} options={[["auto", "Авто"], ["24", "24 часа"], ["12", "12 часов"]]} change={(timeFormat) => save({ timeFormat })} />
        </Row>
      </Card>
    </>
  );
}
