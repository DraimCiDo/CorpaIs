import { tr } from "../i18n";
// Сцена раздела «Панель задач»: панель, Пуск, Поиск и Alt+Tab в миниатюре.
// Стоит над страницей и не уезжает, пока настройки прокручивают.
import { CSSProperties, useLayoutEffect, useRef, useState } from "react";
import { AppWindow, Search } from "lucide-react";
import { isLight } from "../behavior";
import { AppIcon, iconSource } from "../dock/AppIcon";
import { DockHoliday } from "../dock/DockHoliday";
import { StartLogo } from "../dock/StartLogo";
import { grid, spot } from "../dock/carousel";
import type { Pin } from "../dock/groups";
import { DOCK, DockSettings, Settings } from "../settings";
import { Choice } from "./controls";
import "./dock-page.css";

export type DockView = "dock" | "start" | "search" | "switcher";
const VIEWS = (): [DockView, string][] => [["dock", tr("Панель", "Taskbar")], ["start", tr("Пуск", "Start")], ["search", tr("Поиск", "Search")], ["switcher", "Alt+Tab"]];
/** Кнопки «Пуск» и «Поиск» стоят на панели. */
const BUTTONS: (keyof DockSettings)[] = ["start", "startLook", "startImage", "startTint", "search", "searchTint", "startOpens", "searchOpens"];

/** Что показать, когда поменяли эту настройку. */
export function viewOf(before: DockSettings, after: DockSettings): DockView | null {
  const changed = (Object.keys(DOCK) as (keyof DockSettings)[]).find((key) => before[key] !== after[key]);
  if (!changed) return null;
  if (BUTTONS.includes(changed)) return "dock";
  if (changed.startsWith("start") || changed === "recent") return "start";
  return changed.startsWith("search") ? "search" : changed.startsWith("alt") ? "switcher" : "dock";
}

const PinIcon = ({ pin, size }: { pin?: Pin; size: number }) => {
  if (!pin) return <AppWindow size={size * 0.8} strokeWidth={1.4} />;
  const [app, exe] = pin.game_url ? [pin.app, pin.game_url] : pin.app || pin.exe ? [pin.app, pin.exe] : iconSource(pin.target);
  return <AppIcon app={app} exe={exe} size={size} />;
};
const painted = (color: string) => (color ? { "data-theme": isLight(color) ? "light" : "dark", style: { "--bg": color, "--solid": color } as CSSProperties } : {});

export function DockScene({ settings, view, setView }: { settings: Settings; view: DockView; setView: (view: DockView) => void }) {
  const dock = settings.dock;
  const frame = useRef<HTMLElement>(null);
  const [room, setRoom] = useState({ width: 800, height: 230 });
  useLayoutEffect(() => {
    const element = frame.current!;
    const watcher = new ResizeObserver(() => setRoom({ width: element.clientWidth, height: element.clientHeight }));
    watcher.observe(element);
    return () => watcher.disconnect();
  }, []);
  const style = {
    "--size": `${dock.size}px`,
    "--space": `${dock.shape === "island" ? dock.gap : 0}px`,
    "--along": 0.5 + dock.offset / 100,
    "--glass": `${dock.opacity}%`,
  } as CSSProperties;
  const icon = (dock.size * 0.56 * dock.icon) / 100;
  const pins = (list: Pin[], count: number): (Pin | undefined)[] => Array.from({ length: count }, (_, i) => (list.length ? list[i % list.length] : undefined));
  const startPins = dock.startPins;
  const festive = settings.holiday !== "off" && settings.holidayPlace !== "island";
  // Экран в миниатюре: снизу место для переключателя видов.
  const screen = { width: room.width, height: room.height - 46 };
  const mini = { width: 1920, height: (1920 * screen.height) / screen.width };
  const k = screen.width / mini.width;

  return (
    <figure className="stage dock-stage" ref={frame}>
      <div className="dock-screen" inert aria-hidden>
        {view === "dock" && (
          <div className={`dock-scene is-${dock.shape} is-${dock.edge}${dock.width === "full" ? " is-full" : ""}${dock.enabled ? "" : " is-off"}`} style={style}>
            <div>
              {festive && <DockHoliday dock={dock} settings={settings} />}
              {dock.start && <StartLogo look={dock.startLook} tint={dock.startTint} image={dock.startImage} size={(dock.size * 0.46 * dock.icon) / 100} />}
              {dock.search && <Search size={(dock.size * 0.4 * dock.icon) / 100} color={dock.searchTint || undefined} />}
              {pins(dock.pins, Math.min(6, dock.pins.length || 4)).map((p, i) => <PinIcon key={i} pin={p} size={icon} />)}
              {dock.clock && <b>12:00</b>}
            </div>
          </div>
        )}
        {view === "start" && (
          <div className="mini-start" {...painted(dock.startColor)}>
            <div style={{
              transform: `scale(${Math.min(((screen.height - 16) / 578) * (dock.startSize / 130), 1)})`,
              gridTemplateColumns: `1fr${dock.startAside || (dock.startHero && dock.startPlayer) ? " 262px" : ""}`,
              gridTemplateRows: `${dock.startHero || dock.startPlayer ? "150px " : ""}1fr 48px`,
            }}>
              {dock.startHero && <i className="is-hero" style={dock.startPlayer ? undefined : WHOLE}>12:00</i>}
              {dock.startPlayer && <i style={dock.startHero ? undefined : WHOLE} />}
              <i className={dock.startPlain ? "mini-tiles is-plain" : "mini-tiles"} style={{ ...(dock.startAside ? {} : WHOLE), gridTemplateColumns: `repeat(${dock.startColumns}, 1fr)` }}>
                {pins(startPins, dock.startColumns * 3).map((p, i) => (
                  <span key={i}><em style={{ width: (58 * dock.startIcon) / 100, height: (58 * dock.startIcon) / 100 }}><PinIcon pin={p} size={(34 * dock.startIcon) / 100} /></em>{dock.startNames && <u />}</span>
                ))}
              </i>
              {dock.startAside && <i className="mini-lines">{Array.from({ length: 5 }, (_, i) => <u key={i} />)}</i>}
              <i className="mini-field" style={WHOLE}><Search size={18} /></i>
            </div>
          </div>
        )}
        {view === "search" && (
          <div className="mini-search" {...painted(dock.searchColor)}>
            <div style={{ width: dock.searchWidth, top: `${dock.searchTop * 0.6}%`, transform: "translateX(-50%) scale(0.62)" }}>
              <span><i className="mini-field"><Search size={18} /></i>{dock.searchButtons && [1, 2, 3].map((n) => <i key={n} className="mini-round" />)}</span>
              {(dock.searchStrip || dock.searchPins.length > 0) && <i className="mini-strip">{pins(dock.searchPins, 7).map((p, i) => <PinIcon key={i} pin={p} size={(34 * dock.searchIcon) / 100} />)}</i>}
            </div>
          </div>
        )}
        {view === "switcher" && (
          <div className="mini-switcher" style={{ background: `rgb(0 0 0 / ${dock.altDim}%)` }}>
            <div style={{ width: mini.width, height: mini.height, transform: `scale(${k})` }}><MiniSwitcher dock={dock} screen={mini} pins={pins(dock.pins, 5)} /></div>
          </div>
        )}
      </div>
      <figcaption>
        <Choice value={view} options={VIEWS()} change={setView} />
        {festive && settings.holiday === "dates" && view === "dock" && <small>{tr("Праздник виден здесь всегда, а на самой панели — в свои даты", "Holiday decorations always appear here in preview, and on the actual taskbar on their dates")}</small>}
      </figcaption>
    </figure>
  );
}

const WHOLE = { gridColumn: "1 / -1" };
const TONES = ["#5b8def", "#e8743b", "#3aa676", "#9a62e8", "#e0508a"];

function MiniSwitcher({ dock, screen, pins }: { dock: DockSettings; screen: { width: number; height: number }; pins: (Pin | undefined)[] }) {
  // Миниатюра ниже настоящего экрана: карточки подгоняются под её высоту.
  const size = dock.altSize / 100;
  const tone = (i: number) => ({ "--tone": dock.altTone === "accent" ? "var(--accent)" : TONES[i] }) as CSSProperties;
  if (dock.altLook === "icons" || dock.altLook === "list") {
    return (
      <div className={`mini-${dock.altLook}`} style={{ scale: String(size) }}>
        {pins.map((p, i) => <span key={i} className={i === 1 ? "is-chosen" : undefined} style={tone(i)}><PinIcon pin={p} size={90} />{dock.altLook === "list" && <u />}</span>)}
        {dock.altLook === "list" && <i />}
      </div>
    );
  }
  const places = dock.altLook === "grid"
    ? grid([1.6, 1.4, 0.8, 1.7, 1.5], screen, size)
    : [-1, 0, 1, 2, -2].map((away) => spot(away, screen, size));
  return places.map(({ x, y, width, height }, i) => (
    <section key={i} className={i === 1 ? "is-chosen" : undefined} style={{ left: x, top: y, width, height, ...tone(i) }}><PinIcon pin={pins[i]} size={Math.min(110, height * 0.4)} /></section>
  ));
}
