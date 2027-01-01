import { tr } from "./islandI18n";
import { ReactNode, useEffect, useLayoutEffect, useRef, useState } from "react";
import { ArrowBigUpDash, BatteryCharging, BatteryMedium, Check, Clapperboard, Inbox, MicOff } from "lucide-react";
import { Battery, Indicators, Load, ReplayState, Track, call } from "./bridge";
import { DownloadLine } from "./DownloadLine";
import { bytes } from "./format";
import { AGENT_NAMES, AgentEvent } from "./agents";
import { DeviceBattery, Downloading } from "./live";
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
  replay: ReplayState | null;
  onError: (message: string) => void;
  /** `null` на компьютерах без аккумулятора. */
  battery: Battery | null;
  /** Вместо пилюли стоит плеер: здесь остаётся только то, чего нет в нём самом. */
  player: boolean;
  /** Шире пилюля не бывает: дальше содержимое ужимается. */
  maxWidth: number;
  /** Сколько места нужно содержимому. */
  onSize: (width: number, height: number) => void;
};

/** Сколько раз пилюля может ужаться. */
const STEPS = 4;

const STATES: Partial<Record<AgentEvent["state"], string>> = { get working() { return tr("работает", "working"); }, get waiting() { return tr("ждёт ответа", "awaiting input"); }, get done() { return tr("закончил", "finished"); } };

/** Камера и микрофон заняты. */
export function PrivacyDots({ settings, indicators }: Pick<Props, "settings" | "indicators">) {
  if (!settings.evPrivacy) return null;
  return (
    <>
      {indicators?.camera && <span className="dot camera" title={tr("Камера используется", "Camera in use")} />}
      {indicators?.mic &&
        (indicators.muted ? (
          <button className="pill-mic" title={tr("Включить микрофон", "Unmute microphone")} onClick={() => void call("toggle_mic")}>
            <MicOff size={13} />
          </button>
        ) : (
          <button className="dot mic" title={tr("Микрофон используется. Нажмите, чтобы выключить", "Microphone in use. Click to mute")} onClick={() => void call("toggle_mic")} />
        ))}
    </>
  );
}

/** Содержимое свёрнутого острова: музыка, события, часы, погода и заряд батареи. */
export function Pill({ active, settings, track, player, indicators, download, weather, character, agent, devices, battery, obs, replay, onError, maxWidth, onSize }: Props) {
  const [now, setNow] = useState(() => new Date());
  const { timer } = useStore(scheduleStore);
  const files = useStore(shelfStore).length;

  const { showClock } = settings;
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

  // «Отдельно»: пока что-то качается, в пилюле только загрузка.
  const alone = download !== null && settings.downloadStyle === "separate";

  const row = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const element = row.current!;
    const watcher = new ResizeObserver(() => onSize(element.offsetWidth, element.offsetHeight));
    watcher.observe(element);
    return () => watcher.disconnect();
  }, [onSize, alone]);
  // Не поместилось — содержимое ужимается шаг за шагом, см. `.pill[data-tight]`.
  useLayoutEffect(() => {
    const element = row.current!;
    for (let step = 0; step <= STEPS; step++) {
      element.dataset.tight = String(step);
      if (element.scrollWidth <= element.clientWidth + 1) break;
    }
    onSize(element.offsetWidth, element.offsetHeight);
  });
  const [load, setLoad] = useState<Load | null>(null);
  // Нагрузка измеряется, только если её просят показывать.
  usePoll(async () => setLoad(await call("load_meter")), 2000, active && settings.loadPill.length > 0);
  const meters: Record<string, [string, string]> = load
    ? { cpu: [tr("ЦП", "CPU"), `${load.cpu}%`], memory: [tr("ОЗУ", "RAM"), `${load.memory}%`], gpu: [tr("ГП", "GPU"), load.gpu === null ? "—" : `${load.gpu}%`], net: ["↓", bytes(load.down)] }
    : {};
  const low = settings.batteryMode === "off" ? [] : devices.filter((d) => settings.batteryMode === "always" || d.level <= settings.btThreshold);

  if (alone) {
    return (
      <div className="pill" ref={row} style={{ maxWidth }}>
        <DownloadLine download={download} alone />
      </div>
    );
  }

  return (
    <div className={player ? "pill is-extras" : "pill"} ref={row} style={{ maxWidth }}>
      {!player && track && <MusicPill track={track} style={settings.pillMusic} active={active} />}
      {!player && character}
      {timer && (
        <span className="pill-timer">
          {timer.label && <span className="line">{timer.label}</span>}
          {countdown(timeLeft(timer, now.getTime()))}
        </span>
      )}
      {files > 0 && (
        <span className="pill-shelf" aria-label={tr(`Файлов на полке: ${files}`, `Files on shelf: ${files}`)}>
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
      {/* Наведение на кнопки не раскрывает остров: иначе по ним не попасть. */}
      {replay?.recording && (
        <button className="pill-key is-replay" data-hold disabled={!replay.canSave} title={tr("ReplayLite записывает. Нажмите, чтобы сохранить повтор", "ReplayLite is recording. Click to save replay")} aria-label={tr("Сохранить повтор", "Save replay")}
          onClick={() => void call("replay_control", { action: "save" }).catch((e) => onError(String(e)))}>
          <Clapperboard size={14} />
        </button>
      )}
      {settings.pillLayout && indicators?.layout && (
        <button className="pill-key" data-hold title={tr("Сменить раскладку", "Switch keyboard layout")} onClick={() => void call("next_layout").catch(() => {})}>
          <span key={indicators.layout}>{indicators.layout}</span>
        </button>
      )}
      {settings.evCaps && settings.pillCaps && indicators?.caps && (
        <span className="pill-key is-caps" title={tr("Caps Lock включён", "Caps Lock is on")}><ArrowBigUpDash size={15} /></span>
      )}
      {settings.desktopPill && indicators?.desktop && <span className="pill-chip is-extra" title={tr("Виртуальный стол", "Virtual desktop")}>{indicators.desktop}</span>}
      {settings.evVpn && indicators?.vpn && <span className="pill-chip is-extra" title={indicators.vpn}>VPN</span>}
      {download && <DownloadLine download={download} />}
      {!player && showClock && <span>{formatClock(now, settings.timeFormat, settings.seconds)}</span>}
      {agent && (
        <span className={`pill-agent is-${agent.state}`} title={`${AGENT_NAMES[agent.agent]} ${STATES[agent.state] ?? ""} · ${agent.project}`}>
          {agent.state === "done" ? <Check size={11} strokeWidth={3.5} /> : agent.state === "waiting" ? "?" : null}
        </span>
      )}
      {!player && weather && (
        <span className="pill-weather">
          <WeatherIcon code={weather.now.code} day={weather.now.day} size={18} />
          {temperature(weather.now.temperature)}
        </span>
      )}
      {settings.showBattery && battery && (
        <span className="battery">
          <Icon size={18} />
          {battery.percent}%
        </span>
      )}
      {!player && <PrivacyDots settings={settings} indicators={indicators} />}
      {!player && track?.playing && (
        <span className="bars" aria-label={tr("Играет музыка", "Music playing")}>
          <i /><i /><i /><i />
        </span>
      )}
    </div>
  );
}
