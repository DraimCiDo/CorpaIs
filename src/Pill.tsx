import { ReactNode, useEffect, useState } from "react";
import { BatteryCharging, BatteryMedium, Bot, Download, Inbox, MicOff } from "lucide-react";
import { Battery, Indicators, Track, call } from "./bridge";
import { bytes } from "./format";
import { AgentEvent, Downloading } from "./live";
import { countdown, timeLeft } from "./schedule";
import { useStore } from "./store";
import { scheduleStore, shelfStore } from "./stores";
import { usePoll } from "./usePoll";
import { formatClock } from "./behavior";
import { MusicPill } from "./MusicPill";
import type { Settings } from "./settings";
import { Forecast, temperature } from "./weather";
import { WeatherIcon } from "./WeatherIcon";


type Props = {
  settings: Settings;
  track: Track | null;
  indicators: Indicators | null;
  download: Downloading | null;
  weather: Forecast | null;
  character: ReactNode;
  agent: AgentEvent | null;
};

/** Содержимое свёрнутого острова: музыка, события, часы, погода и заряд батареи. */
export function Pill({ settings, track, indicators, download, weather, character, agent }: Props) {
  const [now, setNow] = useState(() => new Date());
  const [battery, setBattery] = useState<Battery | null>(null);
  const { timer } = useStore(scheduleStore);
  const files = useStore(shelfStore).length;

  useEffect(() => {
    const clock = window.setInterval(() => setNow(new Date()), 500);
    return () => clearInterval(clock);
  }, []);
  usePoll(async () => setBattery(await call("battery")), 20_000);

  const Icon = battery?.charging ? BatteryCharging : BatteryMedium;

  const music = track && settings.pillMusic !== "normal" ? track : null;

  return (
    <div className="pill">
      {music && <MusicPill track={music} style={settings.pillMusic} lyrics={settings.lyrics} />}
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
      {download && (
        <span className="pill-download" title={download.name}>
          <Download size={14} />
          <span className="line">{download.name.replace(/\.(crdownload|part|partial|opdownload|download)$/i, "")}</span>
          <span className="dim">{bytes(download.speed)}/с</span>
        </span>
      )}
      {settings.showClock && settings.pillMusic !== "mini" && <span>{formatClock(now, settings.timeFormat, settings.seconds)}</span>}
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
      {indicators?.camera && <span className="dot camera" title="Камера используется" />}
      {indicators?.mic &&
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
