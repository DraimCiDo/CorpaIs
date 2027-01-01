import { useEffect, useRef, useState } from "react";
import { X } from "lucide-react";
import { tr } from "../i18n";
import { call, type Found } from "../bridge";
import { AppIcon, iconSource } from "../dock/AppIcon";
import { hasPin, makePin, pinsOf, pinTarget, reorderPin, updatePins, type PinScope } from "../dock/pins";
import type { DockSettings } from "../settings";
import Select from "../Select";
import { Card, Row } from "./controls";

// One in-flight catalog lookup even when Settings search renders all groups.
let requesting: Promise<Found[]> | undefined;
function catalog() {
  return requesting ??= call("all_apps").finally(() => { requesting = undefined; });
}

export function PinnedAppsEditor({ dock, scope, onError }: { dock: DockSettings; scope: PinScope; onError: (message: string) => void }) {
  const [apps, setApps] = useState<Found[]>([]);
  const [busy, setBusy] = useState(false);
  const pending = useRef(false);
  useEffect(() => {
    let alive = true;
    void catalog().then((items) => { if (alive) setApps(items); }, (e) => { if (alive) onError(String(e)); });
    return () => { alive = false; };
  }, []);
  const pins = pinsOf(dock, scope);
  const title = scope === "taskbar" ? tr("Закреплённые на панели задач", "Pinned to taskbar")
    : scope === "start" ? tr("Закреплённые в Пуске", "Pinned in Start") : tr("Закреплённые в Поиске", "Pinned in Search");
  const addTitle = scope === "taskbar" ? tr("Закрепить на панели задач", "Pin to taskbar")
    : scope === "start" ? tr("Закрепить в Пуске", "Pin to Start") : tr("Закрепить в Поиске", "Pin to Search");
  const note = scope === "taskbar" ? tr("Значки на панели задач CorpaIs, независимые от Пуска и Поиска", "CorpaIS taskbar icons, independent of Start and Search")
    : scope === "start" ? tr("Плитки в Пуске CorpaIs, независимые от панели задач и Поиска", "CorpaIS Start tiles, independent of the taskbar and Search")
      : tr("Избранное в Поиске CorpaIs, независимое от Пуска, панели задач и списка недавних файлов", "CorpaIS Search favorites, independent of Start, the taskbar and recent files");
  const run = async (action: () => Promise<void>) => {
    if (pending.current) return;
    pending.current = true; setBusy(true);
    try { await action(); } catch (e) { onError(String(e)); }
    finally { pending.current = false; setBusy(false); }
  };
  const moveAt = (from: number, to: number) => {
    const operation = reorderPin(pins, from, to);
    if (operation) void run(() => updatePins(scope, operation));
  };
  return <Card title={title}>
    <Row title={addTitle} note={note} wide>
      <Select label={addTitle} value="" enabled={!busy && pins.length < 60}
        options={[["", tr("Выберите…", "Choose…")], ...apps.filter((app) => !hasPin(pins, pinTarget(app))).map((app) => [app.target, app.name] as const)]}
        onChange={(target) => {
          const app = apps.find((a) => a.target === target);
          if (app) void run(async () => updatePins(scope, { kind: "add", pin: await makePin(app) }));
        }} />
    </Row>
    {pins.map((pin, i) => {
      const [app, exe] = pin.game_url ? [pin.app, pin.game_url] : pin.app || pin.exe ? [pin.app, pin.exe] : iconSource(pin.target);
      return <Row key={JSON.stringify([pin.target, i])} title={pin.name}>
        <span className="links dock-pinned">
          <AppIcon app={app} exe={exe} size={22} />
          <button className="plain" disabled={busy || i === 0} aria-label={tr(`Левее: ${pin.name}`, `Move left: ${pin.name}`)} onClick={() => moveAt(i, i - 1)}>←</button>
          <button className="plain" disabled={busy || i === pins.length - 1} aria-label={tr(`Правее: ${pin.name}`, `Move right: ${pin.name}`)} onClick={() => moveAt(i, i + 1)}>→</button>
          <button className="plain" disabled={busy} aria-label={tr(`Открепить: ${pin.name}`, `Unpin: ${pin.name}`)} onClick={() => void run(() => updatePins(scope, { kind: "remove", target: pin.target }))}><X size={14} /></button>
        </span>
      </Row>;
    })}
    {pins.length === 0 && <Row title={tr("Нет закреплённых программ", "No pinned apps")} />}
  </Card>;
}
