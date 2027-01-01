import { useEffect, useRef, useState } from "react";
import {
  Accessibility, ArrowLeft, ArrowUpRight, BatteryCharging, BatteryMedium, Bluetooth, Cable, Captions,
  ChevronRight, Contrast, Headphones, Leaf, ListMusic, Lock, Monitor, Moon, Plane, Plug,
  Power, RotateCw, Settings, Speaker, Sun, Usb, Volume2, VolumeX, Wifi,
  type LucideIcon,
} from "lucide-react";
import { call } from "../bridge";
import { deviceIcon } from "../deviceIcons";
import { linux } from "../platform";
import Select from "../Select";
import { QuickLevel } from "./QuickLevel";
import { pageTarget, type SystemPage } from "./quickControls";
import { useControlReading } from "./useControlReading";
import "./quickControls.css";

type Props = { active: boolean; onError: (message: string) => void };
type Detail = "bluetooth" | "devices" | "mixer" | "power";
type TileSpec = { icon: LucideIcon; label: string; name?: string; title?: string; pressed?: boolean;
  lit?: boolean; link?: boolean; act?: () => void; more?: { name: string; act: () => void } };

function Tile({ icon: Icon, label, name = label, title = name, pressed, lit = pressed === true, link, act, more }: TileSpec) {
  return <div className="quick-tile">
    <div className={"quick-face" + (lit ? " lit" : "")}>
      <button type="button" className="quick-tile-action" aria-label={name} title={title} aria-pressed={pressed} disabled={!act} onClick={act}>
        <Icon size={22} />{link && <ArrowUpRight size={11} className="quick-external" />}
      </button>
      {more && <button type="button" className="quick-more" title={more.name} aria-label={more.name} onClick={more.act}><ChevronRight size={15}/></button>}
    </div>
    <span title={title}>{label}</span>
  </div>;
}

const powerActions = [
  { id: "lock", label: "Блокировка", icon: Lock, run: () => call("power_action", { action: "lock", seconds: 0 }) },
  { id: "sleep", label: "Сон", icon: Moon, run: () => call("sleep_computer") },
  { id: "restart", label: "Перезагрузка", icon: RotateCw, run: () => call("power_action", { action: "restart", seconds: 0 }) },
  { id: "shutdown", label: "Выключение", icon: Power, run: () => call("power_action", { action: "shutdown", seconds: 0 }) },
] as const;
const detailNames = { bluetooth: "Устройства Bluetooth", devices: "Подключённые устройства", mixer: "Громкость программ", power: "Питание" };

export function Controls({ active, onError }: Props) {
  // Closing the pill cancels reads, discards pending UI state and disarms power actions.
  return active ? <QuickSettings onError={onError} /> : null;
}

function QuickSettings({ onError }: Pick<Props, "onError">) {
  const [detail, setDetail] = useState<Detail | null>(null);
  const [page, setPage] = useState(0);
  const [armed, setArmed] = useState("");
  const [screenIndex, setScreenIndex] = useState(0);
  const [busy, setBusy] = useState<ReadonlySet<string>>(new Set());
  const locks = useRef(new Set<string>());
  const alive = useRef(true);
  useEffect(() => { alive.current = true; return () => { alive.current = false; }; }, []);
  useEffect(() => {
    if (!armed) return;
    const t = window.setTimeout(() => setArmed(""), 3000);
    return () => clearTimeout(t);
  }, [armed]);

  const [switches, refreshSwitches] = useControlReading(() => call("switches"), 3500);
  const [volume, refreshVolume] = useControlReading(() => call("volume"), 2000);
  const [screens, refreshScreens] = useControlReading(() => call("brightness"), 30000);
  const [outputs, refreshOutputs] = useControlReading(() => call("audio_devices"), 8000);
  const [battery] = useControlReading(() => call("battery"), 20000);
  const [devices] = useControlReading(() => call("connected_devices"), 15000, detail === "devices");
  const [bt] = useControlReading(() => call("bluetooth_devices"), 10000, detail === "bluetooth");
  const [apps, refreshApps] = useControlReading(() => call("app_volumes"), 2500, detail === "mixer");

  const run = async (key: string, action: () => Promise<unknown>, read?: () => Promise<unknown>) => {
    if (locks.current.has(key)) return;
    locks.current.add(key);
    setBusy(new Set(locks.current));
    try { await action(); } catch (e) { if (alive.current) onError(String(e)); }
    finally {
      if (alive.current && read) try { await read(); } catch (e) { if (alive.current) onError(String(e)); }
      locks.current.delete(key);
      if (alive.current) setBusy(new Set(locks.current));
    }
  };
  const open = (id: SystemPage) => {
    const target = pageTarget(id, linux);
    if (target) void run("open", () => call("open_target", { target, admin: false }));
  };
  const settings = () => linux ? void run("open", () => call("settings_open")) : open("settings");
  const show = (next: Detail | null) => { setArmed(""); setDetail(next); };
  const go = (n: number) => { show(null); setPage(n); };
  const link = (icon: LucideIcon, label: string, id: SystemPage, lit = false): TileSpec => ({
    icon, label, name: "Открыть параметры: " + label, title: label + " · параметры Windows",
    link: true, lit, act: () => open(id),
  });
  const radio = (kind: "wifi" | "bluetooth", icon: LucideIcon, name: string, more: TileSpec["more"]): TileSpec => {
    const on = switches?.[kind];
    const state = on === null ? "Нет адаптера" : on === undefined ? "Состояние недоступно" : on ? "Включён" : "Выключен";
    return { icon, name, label: kind === "wifi" && on && switches?.wifiName ? switches.wifiName : name,
      title: name + " · " + state, pressed: on ?? undefined, more,
      act: on == null || busy.has(kind) ? undefined : () => { void run(kind, () => call("set_radio", { kind, on: !on }), refreshSwitches); } };
  };
  const wifi = switches?.wifi === null
    ? { icon: Cable, label: switches.network || "Сеть", name: "Параметры сети", title: switches.network || "Параметры сети", link: true, act: () => open("network") }
    : radio("wifi", Wifi, "Wi-Fi", { name: "Список сетей", act: () => open("networks") });
  const bluetooth = radio("bluetooth", Bluetooth, "Bluetooth", { name: detailNames.bluetooth, act: () => show("bluetooth") });
  const theme: TileSpec = { icon: Contrast, label: "Тёмная тема", pressed: switches?.dark,
    act: switches && !busy.has("theme") ? () => { void run("theme", () => call("set_dark", { on: !switches.dark }), refreshSwitches); } : undefined };
  const peripherals: TileSpec = { icon: Usb, label: "Устройства", act: () => show("devices") };
  const power: TileSpec = { icon: Power, label: "Питание", act: () => show("power") };
  const mixer: TileSpec = { icon: ListMusic, label: "Микшер", act: () => show("mixer") };
  const pages: TileSpec[][] = linux ? [[wifi, bluetooth, theme, peripherals, power, mixer]] : [
    [wifi, bluetooth, link(Plane, "Режим полёта", "airplane"), link(Accessibility, "Спец. возможности", "accessibility"),
      link(Leaf, "Энергосбережение", "energy", switches?.energySaver === true), link(Captions, "Субтитры", "captions")],
    [theme, link(Moon, "Ночной свет", "night"), peripherals, power, link(Speaker, "Звук", "sound"), link(Monitor, "Экран", "display")],
  ];
  const idx = screens?.[screenIndex] ? screenIndex : 0;
  const screen = screens?.[idx];
  const output = outputs?.outputs.find((d) => d.default);
  const MutedIcon = volume?.muted ? VolumeX : Volume2;
  const BatteryIcon = battery?.charging ? BatteryCharging : BatteryMedium;

  return <section className="quick-controls" aria-label="Быстрые настройки">
    <div className="quick-grid">
      <div className="quick-left">
        <section className="quick-card">
          <header><button type="button" className="quick-badge" title={volume?.device} aria-label={volume?.muted ? "Включить звук" : "Выключить звук"}
            disabled={!volume || busy.has("volume")} aria-pressed={volume?.muted}
            onClick={() => volume && void run("volume", () => call("set_volume", { muted: !volume.muted }), refreshVolume)}><MutedIcon size={18}/></button>
            <strong title={volume?.device}>Громкость</strong></header>
          <QuickLevel label="Громкость" level={volume?.level ?? null} disabled={!volume || busy.has("volume")}
            onCommit={(level) => void run("volume", () => call("set_volume", { level, muted: false }), refreshVolume)} />
          <div className="quick-output">
            <Speaker size={15} />
            {outputs?.outputs.length ? <Select label="Устройство вывода по умолчанию" title={output?.name ?? "Выберите устройство вывода"}
              value={output?.id ?? ""} options={[...(!output ? [["", "Выберите устройство"] as const] : []), ...outputs.outputs.map((d) => [d.id, d.name] as const)]}
              enabled={!busy.has("output")} onChange={(id) => { if (id) void run("output", () => call("set_default_output", { id }), () => Promise.all([refreshOutputs(), refreshVolume()])); }}/>
              : <span className="line dim">{volume?.device || "Нет устройства вывода"}</span>}
            <button type="button" className="quick-icon" title={detailNames.mixer} aria-label={detailNames.mixer} onClick={() => show("mixer")}><ListMusic size={16} /></button>
          </div>
        </section>
        <section className="quick-card">
          <header><i className="quick-badge"><Sun size={18}/></i><strong>Яркость</strong></header>
          <QuickLevel key={idx + ":" + screen?.name} label={"Яркость" + (screen ? ": " + screen.name : "")} level={screen?.level ?? null}
            disabled={!screen || busy.has("brightness")} onCommit={(level) => void run("brightness", () => call("set_brightness", { index: idx, level }), refreshScreens)} />
          {!screen ? <small className="dim">Регулировка монитора недоступна</small> : screens && screens.length > 1 ?
            <Select className="quick-monitors" label="Монитор для яркости" enabled={!busy.has("brightness")} value={String(idx)}
              options={screens.map((s, i) => [String(i), (i + 1) + " · " + s.name] as const)} onChange={(id) => setScreenIndex(Number(id))} />
            : <small className="quick-screen line" title={screen.name}>{screen.name}</small>}
        </section>
        <footer>
          <button type="button" title={battery ? (battery.charging ? "Питание от сети" : "Питание от батареи") + " · подключённые устройства" : detailNames.devices}
            onClick={() => show("devices")}>{battery ? <><BatteryIcon size={18}/>{battery.percent}%</> : <><Plug size={16}/>Устройства</>}</button>
          <button type="button" className="quick-icon" aria-label={linux ? "Настройки CorpaIS" : "Параметры Windows"} title={linux ? "Настройки CorpaIS" : "Параметры Windows"} onClick={settings}><Settings size={19}/></button>
        </footer>
      </div>
      {detail ? <section className="quick-detail" aria-label={detailNames[detail]}>
        <header><button type="button" aria-label="Назад к плиткам" title="Назад" onClick={() => show(null)}><ArrowLeft size={18}/></button><strong>{detailNames[detail]}</strong></header>
        <div className="quick-detail-body" key={detail}>
          {detail === "power" && powerActions.map(({id, icon: Icon, label, run: action}) =>
            <button type="button" key={id} className={armed === id ? "quick-power armed" : "quick-power"} disabled={busy.has("power")}
              onClick={() => { if (id !== "lock" && armed !== id) return setArmed(id); setArmed(""); void run("power", action); }}>
              <Icon size={16}/>{armed === id ? "Ещё раз: " + label : label}</button>)}
          {detail === "devices" && (devices?.length ? devices.map((d, i) => { const Icon = deviceIcon(d.kind); return <p key={i}><Icon size={15}/><span>{d.name}</span>{d.level !== null && <small>{d.level}%</small>}</p>; })
            : <p className="dim">{devices ? "Нет подключённых устройств" : "Нет данных об устройствах"}</p>)}
          {detail === "bluetooth" && <>{bt?.length ? bt.map((d, i) => <p key={i}><Headphones size={15}/><span>{d.name}<small>{d.connected ? "Подключено" : "Не подключено"}</small></span>{d.battery !== null && <small>{d.battery}%</small>}</p>)
            : <p className="dim">{bt ? "Нет сопряжённых устройств" : "Нет данных об устройствах"}</p>}
            <button type="button" className="quick-link" onClick={() => open("bluetooth")}>Параметры Bluetooth <ArrowUpRight size={14}/></button></>}
          {detail === "mixer" && (apps?.length ? apps.map((app) => <div className="quick-app" key={app.pid}>
            <button type="button" aria-label={"Без звука: " + app.name} aria-pressed={app.muted} disabled={busy.has("app:" + app.pid)}
              onClick={() => void run("app:" + app.pid, () => call("set_app_volume", { pid: app.pid, muted: !app.muted }), refreshApps)}>
              {app.muted ? <VolumeX size={14}/> : <Volume2 size={14}/>}</button><span className="line">{app.name}</span>
            <QuickLevel label={"Громкость: " + app.name} level={app.level} disabled={busy.has("app:" + app.pid)} onCommit={(level) => void run("app:" + app.pid, () => call("set_app_volume", { pid: app.pid, level }), refreshApps)} />
          </div>) : <p className="dim">{apps ? "Сейчас ни одна программа не воспроизводит звук" : "Нет данных микшера"}</p>)}
        </div>
      </section> : <div className="quick-right">
        <div className="quick-tiles" aria-label="Плитки быстрых настроек">{pages[page].map((tile) => <Tile key={tile.name || tile.label} {...tile}/>)}</div>
        {pages.length > 1 && <div className="quick-pages" aria-label="Страницы плиток">
          {pages.map((_, i) => <button type="button" key={i} title={"Страница " + (i + 1)} aria-label={"Страница плиток " + (i + 1)}
            aria-current={page === i ? "page" : undefined} onClick={() => go(i)}><i/></button>)}
        </div>}
      </div>}
    </div>
  </section>;
}
