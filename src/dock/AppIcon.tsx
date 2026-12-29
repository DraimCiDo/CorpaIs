import { useEffect, useState } from "react";
import { AppWindow } from "lucide-react";
import { call } from "../bridge";
import { coverColor } from "../wave";

const known = new Map<string, Promise<string | null>>();

/** Значок программы или файла. Одинаковые спрашиваются у Windows один раз. */
export function appIcon(app: string, exe: string, window = 0): Promise<string | null> {
  const key = `${app}|${exe}`;
  let icon = known.get(key);
  if (!icon) known.set(key, (icon = call("dock_icon", { app, exe, window }).catch(() => null)));
  return icon;
}

const tones = new Map<string, Promise<string>>();

/** Цвет значка: им подкрашены плитка и карточка окна. */
export function toneOf(app: string, exe: string, window = 0): Promise<string> {
  const key = `${app}|${exe}`;
  let tone = tones.get(key);
  if (!tone) tones.set(key, (tone = appIcon(app, exe, window).then((icon) => (icon ? coverColor(icon) : "")).catch(() => "")));
  return tone;
}

const PREFIX = "shell:AppsFolder\\";

/** Из того, что открывают, — то, по чему Windows отдаёт значок. */
export const iconSource = (target: string): [app: string, exe: string] =>
  target.startsWith(PREFIX) ? [target.slice(PREFIX.length), ""] : ["", target];

export function AppIcon({ app, exe, window = 0, size }: { app: string; exe: string; window?: number; size: number }) {
  const [icon, setIcon] = useState<string | null>(null);
  useEffect(() => {
    let stale = false;
    void appIcon(app, exe, window).then((found) => !stale && setIcon(found));
    return () => void (stale = true);
  }, [app, exe, window]);
  return icon
    ? <img src={icon} alt="" width={size} height={size} draggable={false} />
    : <AppWindow size={size * 0.8} strokeWidth={1.4} />;
}
