// Страница «Панель задач»: вид, место и состав своей панели, Пуск и Поиск.
import { ChangeEvent, CSSProperties, useEffect, useState } from "react";
import { Pin as PinIcon, X } from "lucide-react";
import { Found, TrayView, call, subscribe } from "../bridge";
import { AppIcon, iconSource } from "../dock/AppIcon";
import { chooseIcon, isShown, move } from "../dock/groups";
import { StartLogo } from "../dock/StartLogo";
import { linux } from "../platform";
import Select from "../Select";
import type { DockSettings, Settings } from "../settings";
import "./dock-page.css";
import { Card, Choice, Picks, Row, Slider, Switch, Toggle } from "./controls";

type Props = { settings: Settings; save: (change: Partial<Settings>) => unknown; onError: (message: string) => void };

/** Экран в миниатюре: где и какой высоты встанет панель. */
function Scene({ dock }: { dock: DockSettings }) {
  const style = {
    "--size": `${dock.size * 0.7}px`,
    "--space": `${dock.shape === "island" ? dock.gap * 0.7 : 0}px`,
    "--along": 0.5 + dock.offset / 100,
    "--glass": `${dock.opacity}%`,
  } as CSSProperties;
  return (
    <div className={`dock-scene is-${dock.shape} is-${dock.edge}${dock.width === "full" ? " is-full" : ""}${dock.enabled ? "" : " is-off"}`} style={style} aria-hidden>
      <div>
        {dock.start && <StartLogo look={dock.startLook} image={dock.startImage} size={dock.size * 0.32} />}
        {dock.pins.slice(0, 5).map((p) => <AppIcon key={p.target} app={p.app || iconSource(p.target)[0]} exe={p.exe || iconSource(p.target)[1]} size={(dock.size * 0.4 * dock.icon) / 100} />)}
        {dock.clock && <b>12:00</b>}
      </div>
    </div>
  );
}

/** Своя картинка для кнопки: ужимается до размера значка. */
async function shrink(file: File): Promise<string> {
  const url = await new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result as string);
    reader.onerror = () => reject(new Error("Не удалось прочитать картинку"));
    reader.readAsDataURL(file);
  });
  const image = new Image();
  image.src = url;
  await image.decode().catch(() => Promise.reject(new Error("Это не картинка")));
  const canvas = document.createElement("canvas");
  const scale = 96 / Math.max(image.width || 96, image.height || 96);
  canvas.width = Math.round((image.width || 96) * scale);
  canvas.height = Math.round((image.height || 96) * scale);
  canvas.getContext("2d")!.drawImage(image, 0, 0, canvas.width, canvas.height);
  return canvas.toDataURL("image/png");
}

const LOOKS: [DockSettings["startLook"], string][] = [["windows", "Windows"], ["accent", "Цвет выделения"], ["island", "Остров"], ["dots", "Точки"], ["custom", "Своя картинка"]];

export function DockPage({ settings, save, onError }: Props) {
  const dock = settings.dock;
  const change = (next: Partial<DockSettings>) => void save({ dock: { ...dock, ...next } });
  const [rival, setRival] = useState("");
  const [icons, setIcons] = useState<TrayView[]>([]);
  const [apps, setApps] = useState<Found[]>([]);
  useEffect(() => {
    if (linux) return;
    void call("dock_status").then((s) => setRival(s.rival));
    void call("dock_tray").then(setIcons);
    void call("all_apps").then(setApps);
    const stops = [subscribe<string>("dock-rival", setRival), subscribe<TrayView[]>("dock-tray", setIcons)];
    return () => stops.forEach((stop) => stop());
  }, []);

  /** При первом включении на панель переходит закреплённое в Windows. */
  const enable = async (enabled: boolean) => {
    const pins = enabled && !dock.imported && !dock.pins.length ? await call("dock_windows_pins").catch(() => []) : dock.pins;
    change({ enabled, pins, imported: dock.imported || enabled });
  };

  const flag = (title: string, key: { [K in keyof DockSettings]: DockSettings[K] extends boolean ? K : never }[keyof DockSettings], note?: string) => (
    <Switch title={title} note={note} on={dock[key]} change={(on) => change({ [key]: on })} />
  );
  const slide = (title: string, key: "offset" | "gap" | "size" | "icon" | "opacity", min: number, max: number, unit: string, note?: string) => (
    <Row title={title} note={note}>
      <Slider label={title} value={dock[key]} min={min} max={max} unit={unit} change={(v) => change({ [key]: v })} />
    </Row>
  );
  const pick = async (e: ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    try {
      change({ startImage: await shrink(file), startLook: "custom" });
    } catch (error) {
      onError(error instanceof Error ? error.message : String(error));
    }
  };

  return (
    <>
      <Scene dock={dock} />
      <Card>
        <Switch title="Своя панель задач" note="Панель Windows прячется, пока работает эта, и возвращается, когда её выключают или CorpaIs закрывается" on={dock.enabled} change={(enabled) => void enable(enabled)} />
      </Card>
      {rival && (
        <p className="dock-warning">
          Панель задач уже заменяет {rival}. Пока её замена включена, CorpaIs не прячет панель Windows и не видит значков рядом с часами. Выключите её в той программе: здесь всё подхватится само.
        </p>
      )}

      <Picks title="Форма" value={dock.shape} change={(shape) => change({ shape })}
        options={[["island", "Остров", <span className="dock-pick is-island" />], ["edge", "У края", <span className="dock-pick is-edge" />]]} />
      <Card title="Место и размер">
        <Row title="Край экрана">
          <Choice value={dock.edge} options={[["bottom", "Снизу"], ["top", "Сверху"]]} change={(edge) => change({ edge })} />
        </Row>
        <Row title="Ширина">
          <Choice value={dock.width} options={[["fit", "По содержимому"], ["full", "Во весь экран"]]} change={(width) => change({ width })} />
        </Row>
        {dock.width === "fit" && slide("Положение вдоль края", "offset", -50, 50, "%", "0 — посередине, минус — левее, плюс — правее")}
        {dock.shape === "island" && slide("Отступ от края", "gap", 0, 40, "пкс")}
        {slide("Высота", "size", 32, 72, "пкс")}
        {slide("Размер значков", "icon", 50, 150, "%", "Все сразу: программы, «Пуск», поиск и значки у часов")}
        <Row title="Прозрачность">
          <Slider label="Прозрачность панели" value={100 - dock.opacity} min={0} max={80} unit="%" change={(v) => change({ opacity: 100 - v })} />
        </Row>
      </Card>

      <Card title="Поведение">
        <Row title="Автоскрытие" note="Спрятанная панель выходит, когда курсор касается края экрана. Над играми её нет совсем" wide>
          <Choice value={dock.autoHide} options={[["off", "Нет"], ["maximized", "Над развёрнутыми окнами"], ["always", "Всегда"]]} change={(autoHide) => change({ autoHide })} />
        </Row>
        <Row title="Мониторы">
          <Choice value={dock.screens} options={[["primary", "Основной"], ["all", "Все"]]} change={(screens) => change({ screens })} />
        </Row>
        {dock.screens === "all" && flag("Только окна своего монитора", "ownWindows", "Иначе на каждой панели видны все программы")}
        {flag("Увеличивать значок под курсором", "zoom")}
        {flag("Средняя кнопка закрывает окно", "middleCloses", "Иначе открывает ещё одно")}
      </Card>

      <Card title="Пуск и Поиск">
        {flag("Кнопка «Пуск»", "start")}
        {dock.start && (
          <Row title="Вид кнопки" note="Свою картинку лучше взять квадратную, с прозрачным фоном" below={
            <div className="dock-looks">
              {LOOKS.filter(([id]) => id !== "custom" || dock.startImage).map(([id, name]) => (
                <button key={id} aria-pressed={dock.startLook === id} onClick={() => change({ startLook: id })}>
                  <StartLogo look={id} image={dock.startImage} size={26} />{name}
                </button>
              ))}
              <label className="plain">Выбрать картинку…<input type="file" accept="image/*" hidden onChange={(e) => void pick(e)} /></label>
            </div>
          } />
        )}
        <Row title="«Пуск» открывает">
          <Choice value={dock.startOpens} options={[["own", "Пуск CorpaIs"], ["windows", "Пуск Windows"]]} change={(startOpens) => change({ startOpens })} />
        </Row>
        {flag("Кнопка «Поиск»", "search")}
        <Row title="«Поиск» открывает">
          <Choice value={dock.searchOpens} options={[["own", "Поиск CorpaIs"], ["windows", "Поиск Windows"]]} change={(searchOpens) => change({ searchOpens })} />
        </Row>
        {flag("Клавиша Windows открывает то же самое", "winKey", "Win — Пуск, Win+S — Поиск, Win+1…9 — программы на панели. Остальные сочетания работают как раньше")}
        {flag("Недавние файлы в Пуске", "recent")}
      </Card>

      <Card title="Переключение окон">
        {flag("Свой Alt+Tab", "altTab", "Живые картинки окон, выбранное крупно посередине. Стрелки и колесо листают, Delete закрывает окно, Esc оставляет всё как было. Работает и без своей панели задач")}
      </Card>

      <Card title="Закреплённые программы">
        {dock.pins.map((pin, i) => (
          <Row key={pin.target + i} title={pin.name}>
            <span className="links dock-pinned">
              <AppIcon app={pin.app || iconSource(pin.target)[0]} exe={pin.exe || iconSource(pin.target)[1]} size={22} />
              <button className="plain" disabled={i === 0} aria-label={`Левее: ${pin.name}`} onClick={() => change({ pins: move(dock.pins, i, i - 1) })}>←</button>
              <button className="plain" disabled={i === dock.pins.length - 1} aria-label={`Правее: ${pin.name}`} onClick={() => change({ pins: move(dock.pins, i, i + 1) })}>→</button>
              <button className="plain" aria-label={`Открепить: ${pin.name}`} onClick={() => change({ pins: dock.pins.filter((p) => p !== pin) })}><X size={14} /></button>
            </span>
          </Row>
        ))}
        <Row title="Закрепить программу" note="То же самое — правой кнопкой по значку на панели; там же значки переставляются мышью" wide>
          <Select label="Программа" value="" options={[["", "Выберите…"], ...apps.filter((a) => !dock.pins.some((p) => p.target === a.target)).map((a) => [a.target, a.name] as const)]}
            onChange={(target) => {
              const app = apps.find((a) => a.target === target);
              if (app) void call("dock_pin", { ...app }).then((pin) => change({ pins: [...dock.pins, pin] }), (e) => onError(String(e)));
            }} />
        </Row>
      </Card>

      <Card title="Значки рядом с часами">
        <Row title="Где показывать">
          <Choice value={dock.tray} options={[["off", "Нигде"], ["primary", "Основной"], ["all", "Все мониторы"]]} change={(tray) => change({ tray })} />
        </Row>
        {dock.tray !== "off" && icons.map((icon) => (
          <Row key={icon.id} title={icon.tip || icon.key}>
            <span className="links dock-pinned">
              {icon.picture ? <img src={icon.picture} alt="" width={18} height={18} /> : <PinIcon size={16} />}
              <Toggle label={icon.tip || icon.key} on={isShown(icon, dock.trayShown, dock.trayHidden)} change={(on) => change(chooseIcon(icon, on, dock.trayShown, dock.trayHidden))} />
            </span>
          </Row>
        ))}
        {dock.tray !== "off" && <p className="dock-note">{icons.length ? "Включённые стоят рядом с часами, остальные — под стрелкой." : "Список появится, когда панель включена и программы пришлют ей свои значки."}</p>}
      </Card>
      <Card title="Что ещё на панели">
        {flag("Раскладка", "layout", "Щелчок меняет язык")}
        {flag("Сеть", "network")}
        {flag("Звук", "sound", "Щелчок — громкость и выбор устройства, колесо меняет громкость")}
        {flag("Батарея", "battery", "Только если она есть")}
        {flag("Часы и календарь", "clock")}
        {flag("Показать рабочий стол", "showDesktop", "Узкая полоска в конце панели")}
      </Card>
    </>
  );
}
