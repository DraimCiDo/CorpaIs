import { tr } from "../islandI18n";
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
  { id: "lock", get label() { return tr("Блокировка", "Lock"); }, icon: Lock, run: () => call("power_action", { action: "lock", seconds: 0 }) },
  { id: "sleep", get label() { return tr("Сон", "Sleep"); }, icon: Moon, run: () => call("sleep_computer") },
  { id: "restart", get label() { return tr("Перезагрузка", "Restart"); }, icon: RotateCw, run: () => call("power_action", { action: "restart", seconds: 0 }) },
  { id: "shutdown", get label() { return tr("Выключение", "Shut down"); }, icon: Power, run: () => call("power_action", { action: "shutdown", seconds: 0 }) },
] as const;
const detailNames = { get bluetooth() { return tr("Устройства Bluetooth", "Bluetooth devices"); }, get devices() { return tr("Подключённые устройства", "Connected devices"); }, get mixer() { return tr("Громкость программ", "App volumes"); }, get power() { return tr("Питание", "Power"); } };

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
    icon, label, name: tr("Открыть параметры: ", "Open settings: ") + label, title: label + tr(" · параметры Windows", " · Windows settings"),
    link: true, lit, act: () => open(id),
  });
  const radio = (kind: "wifi" | "bluetooth", icon: LucideIcon, name: string, more: TileSpec["more"]): TileSpec => {
    const on = switches?.[kind];
    const state = on === null ? tr("Нет адаптера", "No adapter") : on === undefined ? tr("Состояние недоступно", "Status unavailable") : on ? tr("Включён", "On") : tr("Выключен", "Off");
    return { icon, name, label: kind === "wifi" && on && switches?.wifiName ? switches.wifiName : name,
      title: name + " · " + state, pressed: on ?? undefined, more,
      act: on == null || busy.has(kind) ? undefined : () => { void run(kind, () => call("set_radio", { kind, on: !on }), refreshSwitches); } };
  };
  const wifi = switches?.wifi === null
    ? { icon: Cable, label: switches.network || tr("Сеть", "Network"), name: tr("Параметры сети", "Network settings"), title: switches.network || tr("Параметры сети", "Network settings"), link: true, act: () => open("network") }
    : radio("wifi", Wifi, "Wi-Fi", { name: tr("Список сетей", "Available networks"), act: () => open("networks") });
  const bluetooth = radio("bluetooth", Bluetooth, "Bluetooth", { name: detailNames.bluetooth, act: () => show("bluetooth") });
  const theme: TileSpec = { icon: Contrast, label: tr("Тёмная тема", "Dark mode"), pressed: switches?.dark,
    act: switches && !busy.has("theme") ? () => { void run("theme", () => call("set_dark", { on: !switches.dark }), refreshSwitches); } : undefined };
  const peripherals: TileSpec = { icon: Usb, label: tr("Устройства", "Devices"), act: () => show("devices") };
  const power: TileSpec = { icon: Power, label: tr("Питание", "Power"), act: () => show("power") };
  const mixer: TileSpec = { icon: ListMusic, label: tr("Микшер", "Mixer"), act: () => show("mixer") };
  const pages: TileSpec[][] = linux ? [[wifi, bluetooth, theme, peripherals, power, mixer]] : [
    [wifi, bluetooth, link(Plane, tr("Режим полёта", "Airplane mode"), "airplane"), link(Accessibility, tr("Спец. возможности", "Accessibility"), "accessibility"),
      link(Leaf, tr("Энергосбережение", "Energy saver"), "energy", switches?.energySaver === true), link(Captions, tr("Субтитры", "Live captions"), "captions")],
    [theme, link(Moon, tr("Ночной свет", "Night light"), "night"), peripherals, power, link(Speaker, tr("Звук", "Sound"), "sound"), link(Monitor, tr("Экран", "Display"), "display")],
  ];
  const idx = screens?.[screenIndex] ? screenIndex : 0;
  const screen = screens?.[idx];
  const output = outputs?.outputs.find((d) => d.default);
  const MutedIcon = volume?.muted ? VolumeX : Volume2;
  const BatteryIcon = battery?.charging ? BatteryCharging : BatteryMedium;

  return <section className="quick-controls" aria-label={tr("Быстрые настройки", "Quick settings")}>
    <div className="quick-grid">
      <div className="quick-left">
        <section className="quick-card">
          <header><button type="button" className="quick-badge" title={volume?.device} aria-label={volume?.muted ? tr("Включить звук", "Unmute") : tr("Выключить звук", "Mute")}
            disabled={!volume || busy.has("volume")} aria-pressed={volume?.muted}
            onClick={() => volume && void run("volume", () => call("set_volume", { muted: !volume.muted }), refreshVolume)}><MutedIcon size={18}/></button>
            <strong title={volume?.device}>{tr("Громкость", "Volume")}</strong></header>
          <QuickLevel label={tr("Громкость", "Volume")} level={volume?.level ?? null} disabled={!volume || busy.has("volume")}
            onCommit={(level) => void run("volume", () => call("set_volume", { level, muted: false }), refreshVolume)} />
          <div className="quick-output">
            <Speaker size={15} />
            {outputs?.outputs.length ? <Select label={tr("Устройство вывода по умолчанию", "Default output device")} title={output?.name ?? tr("Выберите устройство вывода", "Choose output device")}
              value={output?.id ?? ""} options={[...(!output ? [["", tr("Выберите устройство", "Select device")] as const] : []), ...outputs.outputs.map((d) => [d.id, d.name] as const)]}
              enabled={!busy.has("output")} onChange={(id) => { if (id) void run("output", () => call("set_default_output", { id }), () => Promise.all([refreshOutputs(), refreshVolume()])); }}/>
              : <span className="line dim">{volume?.device || tr("Нет устройства вывода", "No output device")}</span>}
            <button type="button" className="quick-icon" title={detailNames.mixer} aria-label={detailNames.mixer} onClick={() => show("mixer")}><ListMusic size={16} /></button>
          </div>
        </section>
        <section className="quick-card">
          <header><i className="quick-badge"><Sun size={18}/></i><strong>{tr("Яркость", "Brightness")}</strong></header>
          <QuickLevel key={idx + ":" + screen?.name} label={tr("Яркость", "Brightness") + (screen ? ": " + screen.name : "")} level={screen?.level ?? null}
            disabled={!screen || busy.has("brightness")} onCommit={(level) => void run("brightness", () => call("set_brightness", { index: idx, level }), refreshScreens)} />
          {!screen ? <small className="dim">{tr("Регулировка монитора недоступна", "Monitor brightness unavailable")}</small> : screens && screens.length > 1 ?
            <Select className="quick-monitors" label={tr("Монитор для яркости", "Brightness monitor")} enabled={!busy.has("brightness")} value={String(idx)}
              options={screens.map((s, i) => [String(i), (i + 1) + " · " + s.name] as const)} onChange={(id) => setScreenIndex(Number(id))} />
            : <small className="quick-screen line" title={screen.name}>{screen.name}</small>}
        </section>
        <footer>
          <button type="button" title={battery ? (battery.charging ? tr("Питание от сети", "On AC power") : tr("Питание от батареи", "On battery")) + tr(" · подключённые устройства", " · connected devices") : detailNames.devices}
            onClick={() => show("devices")}>{battery ? <><BatteryIcon size={18}/>{battery.percent}%</> : <><Plug size={16}/>{tr("Устройства", "Devices")}</>}</button>
          <button type="button" className="quick-icon" aria-label={linux ? tr("Настройки CorpaIS", "CorpaIS settings") : tr("Параметры Windows", "Windows settings")} title={linux ? tr("Настройки CorpaIS", "CorpaIS settings") : tr("Параметры Windows", "Windows settings")} onClick={settings}><Settings size={19}/></button>
        </footer>
      </div>
      {detail ? <section className="quick-detail" aria-label={detailNames[detail]}>
        <header><button type="button" aria-label={tr("Назад к плиткам", "Back to tiles")} title={tr("Назад", "Back")} onClick={() => show(null)}><ArrowLeft size={18}/></button><strong>{detailNames[detail]}</strong></header>
        <div className="quick-detail-body" key={detail}>
          {detail === "power" && powerActions.map(({id, icon: Icon, label, run: action}) =>
            <button type="button" key={id} className={armed === id ? "quick-power armed" : "quick-power"} disabled={busy.has("power")}
              onClick={() => { if (id !== "lock" && armed !== id) return setArmed(id); setArmed(""); void run("power", action); }}>
              <Icon size={16}/>{armed === id ? tr("Ещё раз: ", "Confirm: ") + label : label}</button>)}
          {detail === "devices" && (devices?.length ? devices.map((d, i) => { const Icon = deviceIcon(d.kind); return <p key={i}><Icon size={15}/><span>{d.name}</span>{d.level !== null && <small>{d.level}%</small>}</p>; })
            : <p className="dim">{devices ? tr("Нет подключённых устройств", "No connected devices") : tr("Нет данных об устройствах", "Device information unavailable")}</p>)}
          {detail === "bluetooth" && <>{bt?.length ? bt.map((d, i) => <p key={i}><Headphones size={15}/><span>{d.name}<small>{d.connected ? tr("Подключено", "Connected") : tr("Не подключено", "Disconnected")}</small></span>{d.battery !== null && <small>{d.battery}%</small>}</p>)
            : <p className="dim">{bt ? tr("Нет сопряжённых устройств", "No paired devices") : tr("Нет данных об устройствах", "Device information unavailable")}</p>}
            <button type="button" className="quick-link" onClick={() => open("bluetooth")}>{tr("Параметры Bluetooth", "Bluetooth settings")} <ArrowUpRight size={14}/></button></>}
          {detail === "mixer" && (apps?.length ? apps.map((app) => <div className="quick-app" key={app.pid}>
            <button type="button" aria-label={tr("Без звука: ", "Mute: ") + app.name} aria-pressed={app.muted} disabled={busy.has("app:" + app.pid)}
              onClick={() => void run("app:" + app.pid, () => call("set_app_volume", { pid: app.pid, muted: !app.muted }), refreshApps)}>
              {app.muted ? <VolumeX size={14}/> : <Volume2 size={14}/>}</button><span className="line">{app.name}</span>
            <QuickLevel label={tr("Громкость: ", "Volume: ") + app.name} level={app.level} disabled={busy.has("app:" + app.pid)} onCommit={(level) => void run("app:" + app.pid, () => call("set_app_volume", { pid: app.pid, level }), refreshApps)} />
          </div>) : <p className="dim">{apps ? tr("Сейчас ни одна программа не воспроизводит звук", "No apps currently playing audio") : tr("Нет данных микшера", "Mixer information unavailable")}</p>)}
        </div>
      </section> : <div className="quick-right">
        <div className="quick-tiles" aria-label={tr("Плитки быстрых настроек", "Quick settings tiles")}>{pages[page].map((tile) => <Tile key={tile.name || tile.label} {...tile}/>)}</div>
        {pages.length > 1 && <div className="quick-pages" aria-label={tr("Страницы плиток", "Tile pages")}>
          {pages.map((_, i) => <button type="button" key={i} title={tr("Страница ", "Page ") + (i + 1)} aria-label={tr("Страница плиток ", "Tile page ") + (i + 1)}
            aria-current={page === i ? "page" : undefined} onClick={() => go(i)}><i/></button>)}
        </div>}
      </div>}
    </div>
  </section>;
}
