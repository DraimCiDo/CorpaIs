import { tr } from "./islandI18n";
// Строка громкости на «Главной»: громкость, устройство вывода, программы.
import { useState } from "react";
import { SlidersVertical, Volume2, VolumeX } from "lucide-react";
import { AppVolume, Devices, Volume, call } from "./bridge";
import { usePoll } from "./usePoll";
import Select from "./Select";

type Props = { active: boolean; onError: (message: string) => void };

export function VolumeRow({ active, onError }: Props) {
  const [volume, setVolume] = useState<Volume | null>(null);
  const [devices, setDevices] = useState<Devices | null>(null);
  const [apps, setApps] = useState<AppVolume[] | null>(null);

  usePoll(async () => setVolume(await call("volume")), 1000, active);
  usePoll(async () => setDevices(await call("audio_devices")), 5000, active);
  usePoll(async () => setApps(await call("app_volumes")), 1500, active && apps !== null);

  if (!volume) return <section className="card volume dim">{tr("Нет устройства вывода", "No output device")}</section>;

  const change = (next: { level?: number; muted?: boolean }) => {
    setVolume({ ...volume, ...next });
    void call("set_volume", next);
  };
  const app = (pid: number, next: { level?: number; muted?: boolean }) => {
    setApps((list) => list && list.map((a) => (a.pid === pid ? { ...a, ...next } : a)));
    call("set_app_volume", { pid, ...next }).catch((e) => onError(String(e)));
  };

  return (
    <section
      className="card volume"
      onWheel={(e) => change({ level: Math.max(0, Math.min(100, volume.level - Math.sign(e.deltaY) * 2)) })}
    >
      <button aria-label={volume.muted ? tr("Включить звук", "Unmute") : tr("Выключить звук", "Mute")} onClick={() => change({ muted: !volume.muted })}>
        {volume.muted ? <VolumeX size={18} /> : <Volume2 size={18} />}
      </button>
      <input
        type="range"
        aria-label={tr("Громкость", "Volume")}
        min={0}
        max={100}
        value={volume.level}
        onChange={(e) => change({ level: Number(e.target.value), muted: false })}
      />
      <span className="dim">{volume.level}</span>
      <button title={tr("Громкость программ", "App volumes")} aria-pressed={apps !== null} onClick={() => setApps(apps ? null : [])}>
        <SlidersVertical size={16} />
      </button>
      {devices && devices.outputs.length > 0 ? (
        <Select
          enabled={active}
          className="device"
          label={tr("Куда идёт звук", "Audio output")}
          title={volume.device}
          value={devices.outputs.find((d) => d.default)?.id ?? ""}
          options={devices.outputs.map((d) => [d.id, d.name] as const)}
          onChange={(id) =>
            call("set_default_output", { id })
              .then(async () => setDevices(await call("audio_devices")))
              .catch((error) => onError(String(error)))
          }
        />
      ) : (
        <span className="device dim">{volume.device}</span>
      )}

      {apps !== null && (
        <div className="app-mixer" onWheel={(e) => e.stopPropagation()}>
          {apps.length === 0 && <p className="dim">{tr("Никто сейчас не звучит", "No apps playing audio")}</p>}
          {apps.map((a) => (
            <div key={a.pid}>
              <button aria-label={tr(`Звук: ${a.name}`, `Sound: ${a.name}`)} onClick={() => app(a.pid, { muted: !a.muted })}>
                {a.muted ? <VolumeX size={15} /> : <Volume2 size={15} />}
              </button>
              <span className="line">{a.name}</span>
              <input type="range" aria-label={tr(`Громкость: ${a.name}`, `Volume: ${a.name}`)} min={0} max={100} value={a.level} onChange={(e) => app(a.pid, { level: Number(e.target.value) })} />
              <span className="dim">{a.level}</span>
            </div>
          ))}
        </div>
      )}
    </section>
  );
}
