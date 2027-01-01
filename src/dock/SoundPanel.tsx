import { tr } from "../i18n";
import { useEffect, useState } from "react";
import { Check, Settings2, Volume2, VolumeX } from "lucide-react";
import { Devices, Volume, call } from "../bridge";

/** Громкость и выбор устройства. */
export function SoundPanel({ onError }: { onError: (error: unknown) => void }) {
  const [volume, setVolume] = useState<Volume | null>(null);
  const [devices, setDevices] = useState<Devices | null>(null);
  useEffect(() => {
    void call("volume").then(setVolume);
    void call("audio_devices").then(setDevices);
  }, []);
  if (!volume) return <p className="dock-empty">{tr("Нет устройства звука", "No audio device")}</p>;
  const set = (next: Partial<Volume>) => {
    setVolume({ ...volume, ...next });
    void call("set_volume", { level: next.level, muted: next.muted }).catch(onError);
  };
  const choose = async (id: string) => {
    await call("set_default_output", { id });
    setDevices(await call("audio_devices"));
    setVolume(await call("volume"));
  };
  return (
    <div className="dock-sound">
      <div className="dock-level">
        <button aria-label={volume.muted ? tr("Включить звук", "Unmute") : tr("Выключить звук", "Mute")} onClick={() => set({ muted: !volume.muted })}>{volume.muted ? <VolumeX size={18} /> : <Volume2 size={18} />}</button>
        <input type="range" aria-label={tr("Громкость", "Volume")} min={0} max={100} value={volume.muted ? 0 : volume.level} style={{ "--value": `${volume.muted ? 0 : volume.level}%` } as React.CSSProperties} onChange={(e) => set({ level: Number(e.target.value), muted: false })} />
        <b>{volume.muted ? 0 : volume.level}</b>
      </div>
      {devices?.outputs.map((d) => (
        <button key={d.id} className="dock-item" onClick={() => void choose(d.id).catch(onError)}>
          {d.default ? <Check size={16} /> : <i />}<span className="line">{d.name}</span>
        </button>
      ))}
      <button className="dock-item" onClick={() => void call("dock_system", { what: "sound" }).catch(onError)}><Settings2 size={16} /><span className="line">{tr("Параметры звука", "Sound settings")}</span></button>
    </div>
  );
}
