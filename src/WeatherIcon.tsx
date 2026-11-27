import { Cloud, CloudDrizzle, CloudFog, CloudLightning, CloudRain, CloudSnow, CloudSun, Moon, Sun } from "lucide-react";
import { describe } from "./weather";

const ICONS = {
  clear: Sun,
  partly: CloudSun,
  cloudy: Cloud,
  fog: CloudFog,
  drizzle: CloudDrizzle,
  rain: CloudRain,
  snow: CloudSnow,
  storm: CloudLightning,
};

export function WeatherIcon({ code, day = true, size = 18 }: { code: number; day?: boolean; size?: number }) {
  const { kind, title } = describe(code);
  const Icon = kind === "clear" && !day ? Moon : ICONS[kind];
  return <Icon size={size} aria-label={title} />;
}
