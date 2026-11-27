import { useEffect, useState } from "react";
import { BatteryCharging, BatteryMedium } from "lucide-react";
import { Battery, call } from "./bridge";
import { usePoll } from "./usePoll";
import { useTrack } from "./useTrack";

const time = new Intl.DateTimeFormat("ru-RU", { hour: "2-digit", minute: "2-digit" });

/** Содержимое свёрнутого острова: музыка, часы и заряд батареи. */
export function Pill({ active }: { active: boolean }) {
  const [now, setNow] = useState(() => new Date());
  const [battery, setBattery] = useState<Battery | null>(null);
  const { track } = useTrack(2000, active);

  useEffect(() => {
    const clock = window.setInterval(() => setNow(new Date()), 1000);
    return () => clearInterval(clock);
  }, []);
  usePoll(async () => setBattery(await call("battery")), 20_000);

  const Icon = battery?.charging ? BatteryCharging : BatteryMedium;

  return (
    <div className="pill">
      <span className="side">{track?.art && <img src={track.art} alt="" />}</span>
      <span>{time.format(now)}</span>
      {battery && (
        <span className="battery">
          <Icon size={18} />
          {battery.percent}%
        </span>
      )}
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
