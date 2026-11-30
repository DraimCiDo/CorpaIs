import { ReactNode, useEffect, useState } from "react";
import { BatteryCharging, BatteryMedium, Bot, Download, Inbox, MicOff } from "lucide-react";
import { Battery, Indicators, Load, Track, call } from "./bridge";
import { bytes } from "./format";
import { AgentEvent, DeviceBattery, Downloading } from "./live";
import { countdown, timeLeft } from "./schedule";
import { useStore } from "./store";
import { scheduleStore, shelfStore } from "./stores";
import { usePoll } from "./usePoll";
import { formatClock } from "./behavior";
import type { ObsState } from "./obs";
import { deviceIcon } from "./deviceIcons";
import { MusicPill } from "./MusicPill";
import type { Settings } from "./settings";
import { Forecast, temperature } from "./weather";
import { WeatherIcon } from "./WeatherIcon";


type Props = {
  active: boolean;
  settings: Settings;
  track: Track | null;
  indicators: Indicators | null;
  download: Downloading | null;
  weather: Forecast | null;
  character: ReactNode;
  agent: AgentEvent | null;
  devices: DeviceBattery[];
  obs: ObsState;
  /** `null` на компьютерах без аккумулятора. */
  battery: Battery | null;
};

/** Содержимое свёрнутого острова: музыка, события, часы, погода и заряд батареи. */
export function Pill({ active, settings, track, indicators, download, weather, character, agent, devices, battery, obs }: Props) {
  const [now, setNow] = useState(() => new Date());
  const { timer } = useStore(scheduleStore);
  const files = useStore(shelfStore).length;

  const showClock = settings.showClock && settings.pillMusic !== "mini";
  const timerRunning = timer?.endsAt != null;
  useEffect(() => {
    if (!active || (!showClock && !timerRunning)) return;
    const period = timerRunning ? 500 : settings.seconds ? 1000 : 60_000;
    let timeout: number;
    const update = () => {
      const date = new Date();
      setNow(date);
      timeout = window.setTimeout(update, period - date.getTime() % period);
    };
    update();
    return () => clearTimeout(timeout);
  }, [active, showClock, settings.seconds, timerRunning]);

  const Icon = battery?.charging ? BatteryCharging : BatteryMedium;

  const music = track && settings.pillMusic !== "normal" ? track : null;
  const [load, setLoad] = useState<Load | null>(null);
  // Нагрузка измеряется, только если её просят показывать.
  usePoll(async () => setLoad(await call("load_meter")), 2000, active && settings.loadPill.length > 0);
  const meters: Record<string, [string, string]> = load
    ? { cpu: ["ЦП", `${load.cpu}%`], memory: ["ОЗУ", `${load.memory}%`], gpu: ["ГП", load.gpu === null ? "—" : `${load.gpu}%`], net: ["↓", bytes(load.down)] }
    : {};
  const low = settings.batteryMode === "off" ? [] : devices.filter((d) => settings.batteryMode === "always" || d.level <= settings.btThreshold);

  return (
    <div className="pill">
      {music && <MusicPill track={music} style={settings.pillMusic} lyrics={active && settings.lyrics} />}
      {character}
      {!music && <span className="side">{track?.art && <img src={track.art} alt="" />}</span>}
      {agent && (
        <span className={`pill-agent is-${agent.state}`} title={`Claude Code · ${agent.project}`}>
          <Bot size={14} />
          {agent.state === "working" ? "работает" : agent.state === "waiting" ? "ждёт" : "готово"}
        </span>
      )}
      {timer && (
        <span className="pill-timer">
          {timer.label && <span className="line">{timer.label}</span>}
          {countdown(timeLeft(timer, now.getTime()))}
        </span>
      )}
      {files > 0 && (
        <span className="pill-shelf" aria-label={`Файлов на полке: ${files}`}>
          <Inbox size={13} /> {files}
        </span>
      )}
      {settings.loadPill.map((key) => meters[key] && (
        <span key={key} className="pill-meter"><small>{meters[key][0]}</small>{meters[key][1]}</span>
      ))}
      {low.slice(0, 3).map((device) => {
        const Glyph = deviceIcon(device.kind);
        return (
          <span key={device.name} className={device.level <= settings.btThreshold ? "pill-meter is-low" : "pill-meter"} title={`${device.name}: ${device.level}%`}>
            <Glyph size={13} />{device.level}%
          </span>
        );
      })}
      {obs.recording && <span className="pill-chip is-live">REC</span>}
      {obs.streaming && <span className="pill-chip is-live">LIVE</span>}
      {settings.layoutPill && indicators?.layout && <span className="pill-chip">{indicators.layout}</span>}
      {settings.desktopPill && indicators?.desktop && <span className="pill-chip" title="Виртуальный стол">{indicators.desktop}</span>}
      {settings.evVpn && indicators?.vpn && <span className="pill-chip" title={indicators.vpn}>VPN</span>}
      {download && settings.downloadStyle === "icon" && <span className="pill-download" title={download.name}><Download size={14} /></span>}
      {download && settings.downloadStyle === "pill" && (
        <span className="pill-download" title={download.name}>
          <Download size={14} />
          <span className="line">{download.name.replace(/\.(crdownload|part|partial|opdownload|download)$/i, "")}</span>
          <span className="dim">{bytes(download.speed)}/с</span>
        </span>
      )}
      {showClock && <span>{formatClock(now, settings.timeFormat, settings.seconds)}</span>}
      {weather && (
        <span className="pill-weather">
          <WeatherIcon code={weather.now.code} day={weather.now.day} size={16} />
          {temperature(weather.now.temperature)}
        </span>
      )}
      {settings.showBattery && battery && (
        <span className="battery">
          <Icon size={18} />
          {battery.percent}%
        </span>
      )}
      {settings.evPrivacy && indicators?.camera && <span className="dot camera" title="Камера используется" />}
      {settings.evPrivacy && indicators?.mic &&
        (indicators.muted ? (
          <button className="pill-mic" title="Включить микрофон" onClick={() => void call("toggle_mic")}>
            <MicOff size={13} />
          </button>
        ) : (
          <button className="dot mic" title="Микрофон используется. Нажмите, чтобы выключить" onClick={() => void call("toggle_mic")} />
        ))}
      <span className="side end">
        {track?.playing && (
          <span className="bars" aria-label="Играет музыка">
            <i /><i /><i /><i />
          </span>
        )}
      </span>
    </div>
  );
}
