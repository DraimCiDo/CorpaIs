import { tr } from "../i18n";
// Разделы Windows: вид, место и состав панели, Пуск, Поиск и Alt+Tab.
import { ChangeEvent, useEffect, useState } from "react";
import { Pin as PinIcon, X } from "lucide-react";
import { Found, TrayView, call, subscribe } from "../bridge";
import { AppIcon, iconSource } from "../dock/AppIcon";
import { isShown, move } from "../dock/groups";
import { StartLogo } from "../dock/StartLogo";
import { linux } from "../platform";
import Select from "../Select";
import type { DockSettings, Settings } from "../settings";
import "./dock-page.css";
import { Card, Choice, Colors, Picks, Row, Slider, Switch, Toggle } from "./controls";

type Props = { settings: Settings; save: (change: Partial<Settings>) => unknown; peek: (change: Partial<Settings>) => void; onError: (message: string) => void; go: (page: string) => void };

/** Своя картинка для кнопки: ужимается до размера значка. */
async function shrink(file: File): Promise<string> {
  const url = await new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result as string);
    reader.onerror = () => reject(new Error(tr("Не удалось прочитать картинку", "Could not read the image")));
    reader.readAsDataURL(file);
  });
  const image = new Image();
  image.src = url;
  await image.decode().catch(() => Promise.reject(new Error(tr("Это не картинка", "Not an image"))));
  const canvas = document.createElement("canvas");
  const scale = 96 / Math.max(image.width || 96, image.height || 96);
  canvas.width = Math.round((image.width || 96) * scale);
  canvas.height = Math.round((image.height || 96) * scale);
  canvas.getContext("2d")!.drawImage(image, 0, 0, canvas.width, canvas.height);
  return canvas.toDataURL("image/png");
}

const LOOKS = (): [DockSettings["startLook"], string][] => [["windows", "Windows"], ["accent", tr("Цвет выделения", "Accent color")], ["island", tr("Остров", "Island")], ["dots", tr("Точки", "Dots")], ["custom", tr("Своя картинка", "Custom image")]];

/** Общие операции с вложенными настройками панели; исходные ключи сохраняются. */
function dockControls({ settings, save, peek }: Pick<Props, "settings" | "save" | "peek">) {
  const dock = settings.dock;
  const change = (next: Partial<DockSettings>) => void save({ dock: { ...dock, ...next } });
  const flag = (title: string, key: { [K in keyof DockSettings]: DockSettings[K] extends boolean ? K : never }[keyof DockSettings], note?: string) => (
    <Switch title={title} note={note} on={dock[key]} change={(on) => change({ [key]: on })} />
  );
  const slide = (title: string, key: { [K in keyof DockSettings]: DockSettings[K] extends number ? K : never }[keyof DockSettings], min: number, max: number, unit: string, note?: string) => (
    <Row title={title} note={note}>
      <Slider label={title} value={dock[key]} min={min} max={max} unit={unit} change={(v) => change({ [key]: v })} peek={(v) => peek({ dock: { ...dock, [key]: v } })} />
    </Row>
  );
  const color = (title: string, key: "startTint" | "searchTint" | "startColor" | "searchColor", note?: string) => (
    <Row title={title} note={note} wide><Colors value={dock[key]} change={(v) => change({ [key]: v })} /></Row>
  );
  return { change, flag, slide, color };
}

export function DockPage({ settings, save, peek, onError }: Props) {
  const dock = settings.dock;
  const { change, flag, slide } = dockControls({ settings, save, peek });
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

  return (
    <>
      <Card>
        <Switch title={tr("Своя панель задач", "Custom taskbar")} note={tr("Панель Windows прячется, пока работает эта, и возвращается, когда её выключают или CorpaIs закрывается", "Hides the Windows taskbar while this one is running, and restores it when disabled or CorpaIS exits")} on={dock.enabled} change={(enabled) => void enable(enabled)} />
      </Card>
      {rival && (
        <p className="dock-warning">{tr("Панель задач уже заменяет ", "The taskbar is already replaced by ")}{rival}{tr(". Пока её замена включена, CorpaIs не прячет панель Windows и не видит значков рядом с часами. Выключите её в той программе: здесь всё подхватится само. ", ". While that replacement is enabled, CorpaIS does not hide the Windows taskbar or see its tray icons. Turn the replacement off in that app; CorpaIS will detect the change automatically. ")}</p>
      )}

      <Picks title={tr("Форма", "Shape")} value={dock.shape} change={(shape) => change({ shape })}
        options={[["island", tr("Остров", "Island"), <span className="dock-pick is-island" />], ["edge", tr("У края", "Docked"), <span className="dock-pick is-edge" />]]} />
      <Card title={tr("Место и размер", "Position and size")}>
        <Row title={tr("Край экрана", "Screen edge")}>
          <Choice value={dock.edge} options={[["bottom", tr("Снизу", "Bottom")], ["top", tr("Сверху", "Top")]]} change={(edge) => change({ edge })} />
        </Row>
        <Row title={tr("Ширина", "Width")}>
          <Choice value={dock.width} options={[["fit", tr("По содержимому", "Fit content")], ["full", tr("Во весь экран", "Full width")]]} change={(width) => change({ width })} />
        </Row>
        {dock.width === "fit" && slide(tr("Положение вдоль края", "Position along edge"), "offset", -50, 50, "%", tr("0 — посередине, минус — левее, плюс — правее", "0 — centered; negative — left; positive — right"))}
        {dock.shape === "island" && slide(tr("Отступ от края", "Edge gap"), "gap", 0, 40, tr("пкс", "px"))}
        {slide(tr("Высота", "Height"), "size", 32, 72, tr("пкс", "px"))}
        {slide(tr("Размер значков", "Icon size"), "icon", 50, 150, "%", tr("Все сразу: программы, «Пуск», поиск и значки у часов", "All icons: apps, Start, Search and tray"))}
        <Row title={tr("Прозрачность", "Opacity")}>
          <Slider label={tr("Прозрачность панели", "Taskbar opacity")} value={100 - dock.opacity} min={0} max={80} unit="%" change={(v) => change({ opacity: 100 - v })} peek={(v) => peek({ dock: { ...dock, opacity: 100 - v } })} />
        </Row>
      </Card>

      <Card title={tr("Поведение", "Behavior")}>
        <Row title={tr("Автоскрытие", "Auto-hide")} note={tr("Спрятанная панель выходит, когда курсор касается края экрана. Над играми её нет совсем", "The hidden taskbar appears when the pointer touches the screen edge. It stays hidden over games")} wide>
          <Choice value={dock.autoHide} options={[["off", tr("Нет", "No")], ["maximized", tr("Над развёрнутыми окнами", "Above maximized windows")], ["always", tr("Всегда", "Always")]]} change={(autoHide) => change({ autoHide })} />
        </Row>
        <Row title={tr("Мониторы", "Monitors")}>
          <Choice value={dock.screens} options={[["primary", tr("Основной", "Primary")], ["all", tr("Все", "All")]]} change={(screens) => change({ screens })} />
        </Row>
        {dock.screens === "all" && flag(tr("Только окна своего монитора", "Only windows on this monitor"), "ownWindows", tr("Иначе на каждой панели видны все программы", "Otherwise all apps appear on every taskbar"))}
        {flag(tr("Увеличивать значок под курсором", "Enlarge icon on hover"), "zoom")}
        <Row title={tr("Окна программы", "App windows")} note={tr("Когда их несколько. Колесо выбирает окно, нажатие колеса или щелчок открывает", "For multiple windows: scroll to select a window, click or middle-click to open it")}>
          <Choice value={dock.groupLook} options={[["pictures", tr("Живые картинки", "Live thumbnails")], ["list", tr("Списком", "List")]]} change={(groupLook) => change({ groupLook })} />
        </Row>
        {flag(tr("Показывать окна по наведению", "Show windows on hover"), "groupHover", tr("Иначе — по щелчку, если окон несколько", "Otherwise open the window list on click if there are multiple windows"))}
        {flag(tr("Средняя кнопка закрывает окно", "Middle-click closes window"), "middleCloses", tr("Иначе открывает ещё одно", "Otherwise opens another window"))}
      </Card>

      <Card title={tr("Закреплённые программы", "Pinned apps")}>
        {dock.pins.map((pin, i) => (
          <Row key={pin.target + i} title={pin.name}>
            <span className="links dock-pinned">
              <AppIcon app={pin.app || iconSource(pin.target)[0]} exe={pin.exe || iconSource(pin.target)[1]} size={22} />
              <button className="plain" disabled={i === 0} aria-label={tr(`Левее: ${pin.name}`, `Move left: ${pin.name}`)} onClick={() => change({ pins: move(dock.pins, i, i - 1) })}>←</button>
              <button className="plain" disabled={i === dock.pins.length - 1} aria-label={tr(`Правее: ${pin.name}`, `Move right: ${pin.name}`)} onClick={() => change({ pins: move(dock.pins, i, i + 1) })}>→</button>
              <button className="plain" aria-label={tr(`Открепить: ${pin.name}`, `Unpin: ${pin.name}`)} onClick={() => change({ pins: dock.pins.filter((p) => p !== pin) })}><X size={14} /></button>
            </span>
          </Row>
        ))}
        <Row title={tr("Закрепить программу", "Pin app")} note={tr("То же самое — правой кнопкой по значку на панели; там же значки переставляются мышью", "You can also right-click an app on the taskbar and reorder icons by dragging")} wide>
          <Select label={tr("Программа", "Application")} value="" options={[["", tr("Выберите…", "Choose…")], ...apps.filter((a) => !dock.pins.some((p) => p.target === a.target)).map((a) => [a.target, a.name] as const)]}
            onChange={(target) => {
              const app = apps.find((a) => a.target === target);
              if (app) void call("dock_pin", { ...app }).then((pin) => change({ pins: [...dock.pins, pin] }), (e) => onError(String(e)));
            }} />
        </Row>
      </Card>

      <Card title={tr("Значки рядом с часами", "Tray icons")}>
        <Row title={tr("Где показывать", "Where to show")}>
          <Choice value={dock.tray} options={[["off", tr("Нигде", "Nowhere")], ["primary", tr("Основной", "Primary")], ["all", tr("Все мониторы", "All monitors")]]} change={(tray) => change({ tray })} />
        </Row>
        {dock.tray !== "off" && icons.map((icon) => (
          <Row key={icon.id} title={icon.tip || icon.key}>
            <span className="links dock-pinned">
              {icon.picture ? <img src={icon.picture} alt="" width={18} height={18} /> : <PinIcon size={16} />}
              <Toggle label={icon.tip || icon.key} on={isShown(icon, dock.trayShown, dock.trayHidden)} disabled={!icon.movable} change={(shown) => void call("dock_tray_place", { id: icon.id, key: icon.key, shown }).catch((error) => onError(String(error)))} />
            </span>
          </Row>
        ))}
        {dock.tray !== "off" && <p className="dock-note">{icons.length ? tr("Включённые стоят рядом с часами, остальные — под стрелкой. Значки можно перетаскивать между панелью и списком под стрелкой.", "Enabled icons appear by the clock; the rest are under the arrow. Drag icons between the taskbar and the overflow menu.") : tr("Список появится, когда панель включена и программы пришлют ей свои значки.", "Icons appear once the taskbar is enabled and apps register their tray icons.")}</p>}
      </Card>
      <Card title={tr("Что ещё на панели", "Other taskbar items")}>
        {flag(tr("Раскладка", "Keyboard layout"), "layout", tr("Щелчок меняет язык", "Click to switch layout"))}
        {flag(tr("Сеть", "Network"), "network")}
        {flag(tr("Звук", "Audio"), "sound", tr("Щелчок — громкость и выбор устройства, колесо меняет громкость", "Click — volume and output device; scroll to adjust volume"))}
        {flag(tr("Батарея", "Battery"), "battery", tr("Только если она есть", "Only when available"))}
        {flag(tr("Часы и календарь", "Clock and calendar"), "clock")}
        {flag(tr("Показать рабочий стол", "Show desktop"), "showDesktop", tr("Узкая полоска в конце панели", "Narrow strip at the end of the taskbar"))}
      </Card>
    </>
  );
}

export function DockStartPage(props: Props) {
  const { settings, onError } = props;
  const dock = settings.dock;
  const { change, flag, color } = dockControls(props);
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
    <Card>
      {flag(tr("Кнопка «Пуск»", "Start button"), "start")}
      {dock.start && (
        <Row title={tr("Вид кнопки", "Button style")} note={tr("Свою картинку лучше взять квадратную, с прозрачным фоном", "A square image with transparent background works best")} below={
          <div className="dock-looks">
            {LOOKS().filter(([id]) => id !== "custom" || dock.startImage).map(([id, name]) => (
              <button key={id} aria-pressed={dock.startLook === id} onClick={() => change({ startLook: id })}>
                <StartLogo look={id} image={dock.startImage} size={26} />{name}
              </button>
            ))}
            <label className="plain">{tr("Выбрать картинку…", "Choose image…")}<input type="file" accept="image/*" hidden onChange={(e) => void pick(e)} /></label>
          </div>
        } />
      )}
      {dock.start && dock.startLook !== "custom" && color(tr("Цвет кнопки «Пуск»", "Start button color"), "startTint", tr("Первый кружок — обычный цвет", "First circle — default color"))}
      <Row title={tr("«Пуск» открывает", "Open Start with")}>
        <Choice value={dock.startOpens} options={[["own", tr("Пуск CorpaIs", "CorpaIS Start")], ["windows", tr("Пуск Windows", "Windows Start")]]} change={(startOpens) => change({ startOpens })} />
      </Row>
      {flag(tr("Клавиша Windows открывает то же самое", "Windows key opens the same menu"), "winKey", tr("Win — Пуск, Win+S — Поиск, Win+1…9 — программы на панели. Остальные сочетания работают как раньше", "Win — Start, Win+S — Search, Win+1…9 — apps on the taskbar. Other shortcuts work as before"))}
    </Card>
  );
}

export function DockStartLayoutPage(props: Props) {
  const { settings, go } = props;
  const dock = settings.dock;
  const { change, flag, slide, color } = dockControls(props);
  if (dock.startOpens !== "own") return (
    <Card>
      <Row title={tr("Выбран Пуск Windows", "Windows Start is selected")} note={tr("Вид Пуска настраивается, только когда используется Пуск CorpaIs", "Layout can only be customized when using CorpaIS Start")}>
        <button className="plain" onClick={() => go("dock-start")}>{tr("Настроить Пуск", "Start settings")}</button>
      </Row>
    </Card>
  );
  return (
    <Card>
      {color(tr("Цвет Пуска", "Start color"), "startColor")}
      {slide(tr("Размер окна Пуска", "Start menu size"), "startSize", 80, 130, "%")}
      {slide(tr("Размер значков в Пуске", "Start icon size"), "startIcon", 60, 150, "%")}
      {slide(tr("Программ в ряду", "Apps per row"), "startColumns", 3, 8, "")}
      {flag(tr("Названия под значками", "Names under icons"), "startNames")}
      <Switch title={tr("Цветные плитки под значками", "Colored tiles under icons")} on={!dock.startPlain} change={(on) => change({ startPlain: !on })} />
      <Row title={tr("Открывать с", "Open with")}>
        <Choice value={dock.startFirst} options={[["pins", tr("Закреплённых", "Pinned")], ["all", tr("Всех программ", "All apps")]]} change={(startFirst) => change({ startFirst })} />
      </Row>
      <Row title={tr("Все программы", "All apps")}>
        <Choice value={dock.startApps} options={[["list", tr("Списком", "List")], ["grid", tr("Плитками", "Tiles")]]} change={(startApps) => change({ startApps })} />
      </Row>
      {flag(tr("Обои с часами", "Wallpaper with clock"), "startHero")}
      {flag(tr("Плеер в Пуске", "Player in Start"), "startPlayer")}
      {flag(tr("Недавно добавленные программы", "Recently added apps"), "startFresh")}
      {flag(tr("Недавние файлы и папки", "Recent files and folders"), "startAside", tr("Правая колонка Пуска", "Right column of Start"))}
      {flag(tr("Помнить недавние файлы", "Remember recent files"), "recent", tr("В Пуске и в Поиске", "In Start and Search"))}
      <p className="dock-note">{tr("Порядок программ меняется в самом Пуске: правая кнопка по значку, «Левее» и «Правее».", "Rearrange apps in Start by right-clicking an icon and choosing Move left or Move right.")}</p>
    </Card>
  );
}

export function DockSearchPage(props: Props) {
  const dock = props.settings.dock;
  const { change, flag, slide, color } = dockControls(props);
  return (
    <Card>
      {flag(tr("Кнопка «Поиск»", "Search button"), "search")}
      {dock.search && color(tr("Цвет кнопки «Поиск»", "Search button color"), "searchTint", tr("Первый кружок — обычный цвет", "First circle — default color"))}
      <Row title={tr("«Поиск» открывает", "Open Search with")}>
        <Choice value={dock.searchOpens} options={[["own", tr("Поиск CorpaIs", "CorpaIS Search")], ["windows", tr("Поиск Windows", "Windows Search")]]} change={(searchOpens) => change({ searchOpens })} />
      </Row>
      {dock.searchOpens === "own" && (
        <>
          {color(tr("Цвет Поиска", "Search color"), "searchColor")}
          {slide(tr("Ширина Поиска", "Search width"), "searchWidth", 420, 900, tr("пкс", "px"))}
          {slide(tr("Отступ от верха экрана", "Gap from top of screen"), "searchTop", 3, 60, "%")}
          {slide(tr("Находок сразу", "Results shown at once"), "searchCount", 4, 14, "")}
          {slide(tr("Размер значков в Поиске", "Search icon size"), "searchIcon", 70, 160, "%")}
          {flag(tr("Кнопки «Программы», «Файлы», «Команды»", "Apps, Files, and Commands buttons"), "searchButtons")}
          {flag(tr("Недавнее под строкой", "Recent items under search"), "searchStrip", tr("Пока ничего не набрано", "While the search box is empty"))}
        </>
      )}
    </Card>
  );
}

export function DockSwitcherPage(props: Props) {
  const dock = props.settings.dock;
  const { change, flag, slide } = dockControls(props);
  return (
    <>
      <Card title={tr("Переключение окон", "Window switching")}>
        {flag(tr("Свой Alt+Tab", "Custom Alt+Tab"), "altTab", tr("Стрелки и колесо листают, Delete закрывает окно, Esc оставляет всё как было. Работает и без своей панели задач", "Use arrow keys or scroll to browse, Delete closes a window, and Esc leaves everything unchanged. Works without the custom taskbar"))}
      </Card>
      {dock.altTab && (
        <>
          <Picks title={tr("Вид Alt+Tab", "Alt+Tab style")} value={dock.altLook} change={(altLook) => change({ altLook })} options={[
            ["row", tr("Ряд", "Row"), <span className="alt-pick is-row"><i /><i /><i /></span>],
            ["grid", tr("Сетка", "Grid"), <span className="alt-pick is-grid"><i /><i /><i /><i /><i /><i /></span>],
            ["list", tr("Список с картинкой", "List with preview"), <span className="alt-pick is-list"><i /><i /><i /><b /></span>],
            ["icons", tr("Одни значки", "Icons only"), <span className="alt-pick is-icons"><i /><i /><i /><i /></span>],
          ]} />
          <Card title={tr("Настройка Alt+Tab", "Alt+Tab settings")}>
            {slide(tr("Размер Alt+Tab", "Alt+Tab size"), "altSize", 60, 130, "%")}
            {slide(tr("Затемнение экрана", "Screen dimming"), "altDim", 0, 95, "%")}
            <Row title={tr("Цвет выбранного окна", "Selected window color")}>
              <Choice value={dock.altTone} options={[["app", tr("От значка", "From icon")], ["accent", tr("Цвет выделения", "Accent color")]]} change={(altTone) => change({ altTone })} />
            </Row>
            {slide(tr("Задержка появления", "Show delay"), "altDelay", 0, 500, tr("мс", "ms"), tr("Быстрое нажатие меняет окна, не показывая переключатель", "Quickly tapping switches windows without showing the switcher"))}
            {flag(tr("Свёрнутые окна", "Minimized windows"), "altMinimized")}
            {flag(tr("Только окна этого монитора", "Only windows on this monitor"), "altOwnScreen", tr("Того, на котором сейчас работаете", "The monitor you are working on"))}
          </Card>
        </>
      )}
    </>
  );
}
