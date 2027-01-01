import { tr } from "../i18n";
// Свой Alt+Tab: рядом, сеткой, списком или одними значками.
import { CSSProperties, ReactNode, useEffect, useLayoutEffect, useRef, useState } from "react";
import { X } from "lucide-react";
import { SwitcherView, call, subscribe } from "../bridge";
import { DockSettings, useSettings } from "../settings";
import { AppIcon, toneOf } from "./AppIcon";
import { GRID, cardSize, distance, fitted, grid, spot } from "./carousel";
import "./switcher.css";

const EMPTY: SwitcherView = { open: false, windows: [], step: 0 };
/** Заголовок и поля крупной карточки. */
const HEAD = 48;
const PAD = 12;

type Item = SwitcherView["windows"][number];
type Act = (action: "pick" | "close" | "next" | "back" | "cancel", id?: number) => void;
type Look = { windows: Item[]; selected: number; dock: DockSettings; act: Act };

export function Switcher() {
  const { settings } = useSettings();
  const dock = settings.dock;
  const [view, setView] = useState(EMPTY);
  const wheel = useRef(0);
  useEffect(() => {
    void call("switcher_view").then(setView);
    return subscribe<SwitcherView>("switcher", setView);
  }, []);
  if (!view.open) return null;

  const count = view.windows.length;
  const act: Act = (action, id = 0) => void call("switcher_mouse", { action, id });
  const look = { windows: view.windows, selected: count ? ((view.step % count) + count) % count : 0, dock, act };
  return (
    <div
      className="switcher"
      style={{ "--dim": `${dock.altDim}%` } as CSSProperties}
      onContextMenu={(e) => e.preventDefault()}
      onMouseDown={(e) => e.button === 1 && e.preventDefault()}
      onClick={(e) => !(e.target as Element).closest("[data-window]") && act("cancel")}
      onWheel={(e) => {
        // Тачпад шлёт много мелких шагов: они складываются в один.
        wheel.current += e.deltaY || e.deltaX;
        if (Math.abs(wheel.current) < 60) return;
        act(wheel.current > 0 ? "next" : "back");
        wheel.current = 0;
      }}
    >
      {count === 0 ? <p>{tr("Открытых окон нет", "No open windows")}</p>
        : dock.altLook === "grid" ? <Grid {...look} />
          : dock.altLook === "list" ? <List {...look} />
            : dock.altLook === "icons" ? <Icons {...look} />
              : <Row {...look} step={view.step} />}
    </div>
  );
}

const screenSize = () => ({ width: window.innerWidth, height: window.innerHeight });
/** Спрятанное окно узнаёт размер экрана уже после первого кадра. */
function useScreen() {
  const [screen, setScreen] = useState(screenSize);
  useLayoutEffect(() => {
    const measure = () => setScreen((old) => (old.width === window.innerWidth && old.height === window.innerHeight ? old : screenSize()));
    measure();
    window.addEventListener("resize", measure);
    return () => window.removeEventListener("resize", measure);
  }, []);
  return screen;
}
type Place = { id: number; x: number; y: number; width: number; height: number; opacity: number };
const put = (places: Place[]) => call("pictures_place", { places, clip: null }).catch(console.error);

/** Ряд: выбранное крупно посередине, остальные проезжают мимо. */
function Row({ windows, selected, dock, act, step }: Look & { step: number }) {
  const size = dock.altSize / 100;
  const screen = useScreen();
  const cards = useRef(new Map<number, HTMLElement>());
  // Ряд выезжает с той стороны, куда шагнули.
  const position = useRef(step - Math.sign(step) * 0.6);
  const running = useRef(false);
  const latest = useRef({ windows, step, size });
  if (latest.current.windows.length !== windows.length) position.current = step;
  latest.current = { windows, step, size };

  // Карточки двигает страница, а живые картинки поверх них — Windows: места ей
  // передаются на каждом кадре движения, но не чаще, чем она успевает ответить.
  useEffect(() => {
    if (running.current) return;
    running.current = true;
    let busy = false;
    let last = performance.now();
    const frame = (now: number) => {
      if (!running.current) return;
      const { windows, step, size } = latest.current;
      const left = step - position.current;
      const settled = Math.abs(left) < 0.002;
      position.current = settled ? step : position.current + left * (1 - Math.exp(-(now - last) / 55));
      last = now;
      const places: Place[] = [];
      for (const [i, item] of windows.entries()) {
        const at = spot(distance(i, position.current, windows.length), screenSize(), size);
        const card = cards.current.get(item.id);
        if (card) {
          card.style.transform = `translate(${at.x}px, ${at.y}px) scale(${at.scale})`;
          card.style.opacity = String(at.opacity);
          card.style.visibility = at.opacity ? "visible" : "hidden";
        }
        if (!item.ratio || !at.opacity) continue;
        const [head, pad] = [HEAD * at.scale, PAD * at.scale];
        places.push({ id: item.id, opacity: at.opacity, ...fitted(item.ratio, { x: at.x + pad, y: at.y + head, width: at.width - 2 * pad, height: at.height - head - pad }) });
      }
      if (busy) return void requestAnimationFrame(frame);
      busy = true;
      void put(places).finally(() => (busy = false));
      // Доехали: дальше кадры не нужны до следующего нажатия.
      if (settled) running.current = false;
      else requestAnimationFrame(frame);
    };
    requestAnimationFrame(frame);
  }, [windows, step, size, screen]);
  useEffect(() => () => void (running.current = false), []);

  return windows.map((item, i) => (
    <Card key={item.id} item={item} selected={i === selected} accent={dock.altTone === "accent"} act={act} away={64}
      style={cardSize(screen.width, screen.height, size)}
      place={(card) => void (card ? cards.current.set(item.id, card) : cards.current.delete(item.id))} />
  ));
}

/** Все окна сразу. */
function Grid({ windows, selected, dock, act }: Look) {
  const screen = useScreen();
  const places = grid(windows.map((w) => w.ratio), screen, dock.altSize / 100);
  const key = windows.map((w) => w.id).join();
  useLayoutEffect(() => {
    const { head, pad } = GRID;
    void put(windows.flatMap((item, i) => {
      const at = places[i];
      return item.ratio ? [{ id: item.id, opacity: 1, ...fitted(item.ratio, { x: at.x + pad, y: at.y + head, width: at.width - 2 * pad, height: at.height - head - pad }) }] : [];
    }));
  }, [key, dock.altSize, screen]);
  return windows.map((item, i) => {
    const { x, y, width, height } = places[i];
    return <Card key={item.id} item={item} selected={i === selected} accent={dock.altTone === "accent"} act={act} away={44} small style={{ width, height, transform: `translate(${x}px, ${y}px)`, visibility: "visible" }} />;
  });
}

/** Список названий и крупная картинка выбранного. */
function List({ windows, selected, dock, act }: Look) {
  const size = dock.altSize / 100;
  const screen = useScreen();
  const list = useRef<HTMLUListElement>(null);
  const picture = useRef<HTMLDivElement>(null);
  const item = windows[selected];
  useLayoutEffect(() => {
    list.current?.children[selected]?.scrollIntoView({ block: "nearest" });
    const { x, y, width, height } = picture.current!.getBoundingClientRect();
    void put(item.ratio ? [{ id: item.id, opacity: 1, ...fitted(item.ratio, { x, y, width, height }) }] : []);
  }, [item.id, windows.length, size, screen]);
  return (
    <div className="switcher-list" data-window style={{ "--k": size } as CSSProperties}>
      <ul ref={list}>
        {windows.map((w, i) => (
          <Toned key={w.id} item={w} accent={dock.altTone === "accent"}>
            {(style) => (
              <li style={style} className={i === selected ? "is-selected" : undefined} onClick={() => act("pick", w.id)} onAuxClick={(e) => e.button === 1 && act("close", w.id)}>
                <AppIcon app={w.app} exe={w.exe} window={w.id} size={Math.round(24 * size)} /><span className="line">{w.title}</span>
              </li>
            )}
          </Toned>
        ))}
      </ul>
      <div ref={picture} onClick={() => act("pick", item.id)}>
        {!item.ratio && <span className="switcher-away"><AppIcon app={item.app} exe={item.exe} window={item.id} size={72} /><small>{tr("Свёрнуто", "Minimized")}</small></span>}
      </div>
    </div>
  );
}

/** Одни значки, под ними название выбранного. */
function Icons({ windows, selected, dock, act }: Look) {
  const size = dock.altSize / 100;
  return (
    <div className="switcher-icons" data-window style={{ "--k": size } as CSSProperties}>
      <div>
        {windows.map((w, i) => (
          <Toned key={w.id} item={w} accent={dock.altTone === "accent"}>
            {(style) => (
              <button style={style} className={i === selected ? "is-selected" : undefined} aria-label={w.title} onClick={() => act("pick", w.id)} onAuxClick={(e) => e.button === 1 && act("close", w.id)}>
                <AppIcon app={w.app} exe={w.exe} window={w.id} size={Math.round(56 * size)} />
              </button>
            )}
          </Toned>
        ))}
      </div>
      <b className="line">{windows[selected].title}</b>
    </div>
  );
}

/** Цвет окна — от его значка или общий цвет выделения. */
function Toned({ item, accent, children }: { item: Item; accent: boolean; children: (style: CSSProperties) => ReactNode }) {
  const [tone, setTone] = useState("");
  useEffect(() => {
    let stale = false;
    void toneOf(item.app, item.exe, item.id).then((t) => !stale && setTone(t));
    return () => void (stale = true);
  }, [item.app, item.exe, item.id]);
  return children({ "--tone": (!accent && tone) || "var(--accent)" } as CSSProperties);
}

function Card({ item, selected, accent, small, away, style, act, place }: {
  item: Item;
  selected: boolean;
  accent: boolean;
  small?: boolean;
  /** Размер значка вместо картинки. */
  away: number;
  style: CSSProperties;
  act: Act;
  place?: (card: HTMLElement | null) => void;
}) {
  return (
    <Toned item={item} accent={accent}>
      {(tone) => (
        <section
          ref={place}
          data-window
          className={`switcher-card${selected ? " is-selected" : ""}${small ? " is-small" : ""}`}
          style={{ ...style, ...tone }}
          onClick={() => act("pick", item.id)}
          onAuxClick={(e) => e.button === 1 && act("close", item.id)}
        >
          <header>
            <AppIcon app={item.app} exe={item.exe} window={item.id} size={small ? 20 : 26} />
            <b className="line">{item.title}</b>
            {selected && <button aria-label={tr(`Закрыть: ${item.title}`, `Close: ${item.title}`)} onClick={(e) => { e.stopPropagation(); act("close", item.id); }}><X size={small ? 15 : 18} /></button>}
          </header>
          {!item.ratio && <span className="switcher-away"><AppIcon app={item.app} exe={item.exe} window={item.id} size={away} /><small>{tr("Свёрнуто", "Minimized")}</small></span>}
        </section>
      )}
    </Toned>
  );
}
