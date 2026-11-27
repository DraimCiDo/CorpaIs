import { useEffect, useState } from "react";
import { BatteryCharging, BatteryMedium } from "lucide-react";
import { Battery, getBattery } from "./bridge";

const time = new Intl.DateTimeFormat("ru-RU", { hour: "2-digit", minute: "2-digit" });

/** Содержимое свёрнутого острова: часы и заряд батареи. */
export function Pill() {
  const [now, setNow] = useState(() => new Date());
  const [battery, setBattery] = useState<Battery | null>(null);

  useEffect(() => {
    const clock = window.setInterval(() => setNow(new Date()), 1000);
    const read = () => void getBattery().then(setBattery);
    read();
    const power = window.setInterval(read, 20_000);
    return () => {
      clearInterval(clock);
      clearInterval(power);
    };
  }, []);

  const Icon = battery?.charging ? BatteryCharging : BatteryMedium;

  return (
    <div className="pill">
      <span>{time.format(now)}</span>
      {battery && (
        <span className="battery">
          <Icon size={18} />
          {battery.percent}%
        </span>
      )}
    </div>
  );
}
