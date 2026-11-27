import { ReactNode, useEffect, useState } from "react";
import {
  BatteryMedium,
  Bluetooth,
  Cable,
  Contrast,
  List,
  Lock,
  LucideIcon,
  Moon,
  Power,
  RotateCw,
  Sun,
  Wifi,
} from "lucide-react";
import { Battery, Device, Load, Screen, Switches, call } from "../bridge";
import { bytes } from "../format";
import { deviceIcon } from "../deviceIcons";
import { usePoll } from "../usePoll";

type Props = { active: boolean; onError: (message: string) => void };

function Tile({ icon: Icon, title, note, on, onToggle, extra }: {
  icon: LucideIcon;
  title: string;
  note: string;
  on: boolean;
  onToggle?: () => void;
  extra?: ReactNode;
}) {
  return (
    <div className="card tile">
      <button className={on ? "round is-on" : "round"} aria-label={title} aria-pressed={on} disabled={!onToggle} onClick={onToggle}>
        <Icon size={20} />
      </button>
      {extra}
      <strong>{title}</strong>
      <span className="line dim">{note}</span>
    </div>
  );
}

function Meter({ label, value }: { label: string; value: number | null }) {
  return (
    <div className="meter">
      <strong>{value === null ? "—" : `${value} %`}</strong>
      <span className="track"><i style={{ width: `${value ?? 0}%` }} /></span>
      <span className="dim">{label}</span>
    </div>
  );
}

export function Controls({ active, onError }: Props) {
  const [switches, setSwitches] = useState<Switches | null>(null);
  const [battery, setBattery] = useState<Battery | null>(null);
  const [load, setLoad] = useState<Load | null>(null);
  const [screens, setScreens] = useState<Screen[]>([]);
  const [devices, setDevices] = useState<Device[] | "loading" | null>(null);
  const [armed, setArmed] = useState<string | null>(null);
  const [all, setAll] = useState<{ name: string; kind: string; level: number | null }[] | "loading" | null>(null);
  const [peripherals, setPeripherals] = useState<{ name: string; level: number }[]>([]);
  usePoll(async () => setPeripherals(await call("peripherals")), 15_000, active);

  usePoll(async () => setSwitches(await call("switches")), 3000, active);
  usePoll(async () => setBattery(await call("battery")), 20_000, active);
  usePoll(async () => setLoad(await call("load_meter")), 1500, active);

  useEffect(() => {
    if (!active) {
      setDevices(null);
      setAll(null);
      setArmed(null);
      return;
    }
    void call("brightness").then(setScreens);
  }, [active]);

  useEffect(() => {
    if (!armed) return;
    const timer = setTimeout(() => setArmed(null), 3000);
    return () => clearTimeout(timer);
  }, [armed]);

  const run = (task: Promise<unknown>) => task.catch((e) => onError(String(e)));
  const radio = (kind: "wifi" | "bluetooth", on: boolean) => {
    setSwitches((s) => s && { ...s, [kind]: on });
    void run(call("set_radio", { kind, on }));
  };

  const showAll = () => {
    if (all !== null) return setAll(null);
    setDevices(null);
    setAll("loading");
    void call("connected_devices").then((found) => setAll((a) => a && found));
  };

  const showDevices = () => {
    if (devices) return setDevices(null);
    setAll(null);
    setDevices("loading");
    void call("bluetooth_devices").then((found) => setDevices((d) => d && found));
  };

  const power = [
    { id: "lock", label: "Блокировка", icon: Lock, run: () => call("power_action", { action: "lock", seconds: 0 }) },
    { id: "sleep", label: "Сон", icon: Moon, confirm: true, run: () => call("sleep_computer") },
    { id: "restart", label: "Перезагрузка", icon: RotateCw, confirm: true, run: () => call("power_action", { action: "restart", seconds: 0 }) },
    { id: "shutdown", label: "Выключение", icon: Power, confirm: true, run: () => call("power_action", { action: "shutdown", seconds: 0 }) },
  ];

  const radioNote = (on: boolean | null | undefined) => (on === null ? "Нет адаптера" : on ? "Включён" : "Выключен");

  return (
    <div className={all !== null ? "controls-tab is-listing" : "controls-tab"}>
      <div className="tiles">
        {switches && switches.wifi === null ? (
          <Tile
            icon={Cable}
            title="Сеть"
            note={switches.network || "Нет подключения"}
            on={Boolean(switches.network)}
            extra={
              <button className="tile-more" title="Параметры сети" onClick={() => run(call("open_target", { target: "ms-settings:network", admin: false }))}>
                <List size={16} />
              </button>
            }
          />
        ) : (
        <Tile
          icon={Wifi}
          title="Wi-Fi"
          note={switches?.wifi ? switches.network || "Включён" : radioNote(switches?.wifi)}
          on={switches?.wifi === true}
          onToggle={switches?.wifi == null ? undefined : () => radio("wifi", !switches.wifi)}
          extra={
            <button className="tile-more" title="Список сетей" onClick={() => run(call("open_target", { target: "ms-availablenetworks:", admin: false }))}>
              <List size={16} />
            </button>
          }
        />
        )}
        <Tile
          icon={Bluetooth}
          title="Bluetooth"
          note={radioNote(switches?.bluetooth)}
          on={switches?.bluetooth === true}
          onToggle={switches?.bluetooth == null ? undefined : () => radio("bluetooth", !switches.bluetooth)}
          extra={
            <button className="tile-more" title="Устройства" aria-pressed={devices !== null} onClick={showDevices}>
              <List size={16} />
            </button>
          }
        />
        <Tile
          icon={Contrast}
          title="Тёмная тема"
          note={switches?.dark ? "Включена" : "Выключена"}
          on={switches?.dark === true}
          onToggle={
            switches
              ? () => {
                  setSwitches({ ...switches, dark: !switches.dark });
                  void run(call("set_dark", { on: !switches.dark }));
                }
              : undefined
          }
        />
        {battery ? (
          <Tile
            icon={BatteryMedium}
            title="Батарея"
            note={`${battery.percent} % · ${battery.charging ? "от сети" : "от батареи"}`}
            on={false}
            extra={
              <button className="tile-more" title="Вся подключённая периферия" aria-pressed={all !== null} onClick={showAll}>
                <List size={16} />
              </button>
            }
          />
        ) : (
          <div className="card tile peripherals">
            <strong>Устройства</strong>
            <button className="tile-more" title="Вся подключённая периферия" aria-pressed={all !== null} onClick={showAll}>
              <List size={16} />
            </button>
            {peripherals.length === 0 ? (
              <span className="dim">Никто не сообщает заряд</span>
            ) : (
              peripherals.slice(0, 4).map((d) => (
                <span key={d.name} className="peripheral" title={d.name}>
                  <span className="line">{d.name}</span>
                  <strong>{d.level}%</strong>
                </span>
              ))
            )}
          </div>
        )}
      </div>

      {all !== null ? (
        <div className="card devices all-devices">
          {all === "loading" ? (
            <p className="dim">Ищу устройства…</p>
          ) : (
            <ul>
              {all.map((d) => {
                const Icon = deviceIcon(d.kind);
                return (
                  <li key={`${d.kind}:${d.name}`}>
                    <Icon size={14} />
                    <span className="line">{d.name}</span>
                    <span className="dim">{d.level === null ? "" : `${d.level} %`}</span>
                  </li>
                );
              })}
            </ul>
          )}
        </div>
      ) : devices ? (
        <div className="card devices">
          {devices === "loading" ? (
            <p className="dim">Ищу устройства…</p>
          ) : devices.length === 0 ? (
            <p className="dim">Нет сопряжённых устройств</p>
          ) : (
            <ul>
              {devices.map((d) => (
                <li key={d.name}>
                  <span className="line">{d.name}</span>
                  <span className="dim">
                    {d.connected ? "Подключено" : "Не подключено"}
                    {d.battery !== null && ` · ${d.battery} %`}
                  </span>
                </li>
              ))}
            </ul>
          )}
          <button onClick={() => run(call("open_target", { target: "ms-settings:bluetooth", admin: false }))}>
            Параметры Bluetooth
          </button>
        </div>
      ) : (
        <div className="meters">
          <div className="card load">
            <Meter label="Процессор" value={load?.cpu ?? null} />
            <Meter label="Память" value={load?.memory ?? null} />
            <Meter label="Видеокарта" value={load?.gpu ?? null} />
            <div className="meter">
              <strong>↓ {bytes(load?.down ?? 0)}/с</strong>
              <span>↑ {bytes(load?.up ?? 0)}/с</span>
              <span className="dim">Сеть</span>
            </div>
          </div>
          <div className="card brightness">
            <Sun size={18} />
            {screens.length === 0 ? (
              <span className="dim">Яркость монитора недоступна</span>
            ) : (
              screens.slice(0, 3).map((screen, index) => (
                <label key={index}>
                  <span className="line dim">{screen.name} · {screen.level} %</span>
                  <input
                    type="range"
                    min={0}
                    max={100}
                    value={screen.level}
                    onChange={(e) => {
                      const level = Number(e.target.value);
                      setScreens((list) => list.map((s, i) => (i === index ? { ...s, level } : s)));
                    }}
                    // Монитор отвечает медленно: значение уходит, когда ползунок отпущен.
                    onPointerUp={(e) => run(call("set_brightness", { index, level: Number(e.currentTarget.value) }))}
                    onKeyUp={(e) => run(call("set_brightness", { index, level: Number(e.currentTarget.value) }))}
                  />
                </label>
              ))
            )}
          </div>
        </div>
      )}

      <div className="power">
        {power.map(({ id, label, icon: Icon, confirm, run: action }) => (
          <button
            key={id}
            className={armed === id ? "card is-armed" : "card"}
            onClick={() => {
              if (confirm && armed !== id) return setArmed(id);
              setArmed(null);
              void run(action());
            }}
          >
            <Icon size={20} />
            <strong>{armed === id ? "Ещё раз" : label}</strong>
          </button>
        ))}
      </div>
    </div>
  );
}
