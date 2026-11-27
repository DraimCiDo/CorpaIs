import { useEffect, useState } from "react";
import { BatteryCharging, BatteryMedium, Inbox } from "lucide-react";
import { Battery, call } from "./bridge";
import { countdown, timeLeft } from "./schedule";
import { useStore } from "./store";
import { scheduleStore, shelfStore } from "./stores";
import { usePoll } from "./usePoll";
import { useTrack } from "./useTrack";

const time = new Intl.DateTimeFormat("ru-RU", { hour: "2-digit", minute: "2-digit" });

/** Содержимое свёрнутого острова: музыка, таймер, полка, часы и заряд батареи. */
export function Pill({ active }: { active: boolean }) {
  const [now, setNow] = useState(() => new Date());
  const [battery, setBattery] = useState<Battery | null>(null);
  const { track } = useTrack(2000, active);
  const { timer } = useStore(scheduleStore);
  const files = useStore(shelfStore).length;

  useEffect(() => {
    const clock = window.setInterval(() => setNow(new Date()), 500);
    return () => clearInterval(clock);
  }, []);
  usePoll(async () => setBattery(await call("battery")), 20_000);

  const Icon = battery?.charging ? BatteryCharging : BatteryMedium;

  return (
    <div className="pill">
      <span className="side">{track?.art && <img src={track.art} alt="" />}</span>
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
