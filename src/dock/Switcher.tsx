// Свой Alt+Tab: ряд окон, выбранное крупно посередине.
import { CSSProperties, useEffect, useRef, useState } from "react";
import { X } from "lucide-react";
import { SwitcherView, call, subscribe } from "../bridge";
import { AppIcon, toneOf } from "./AppIcon";
import { cardSize, distance, fitted, spot } from "./carousel";
import "./switcher.css";

const EMPTY: SwitcherView = { open: false, windows: [], step: 0 };
/** Заголовок и поля крупной карточки. */
const HEAD = 48;
const PAD = 12;

export function Switcher() {
  const [view, setView] = useState(EMPTY);
  const cards = useRef(new Map<number, HTMLElement>());
  const position = useRef(0);
  const running = useRef(false);
  const latest = useRef(view);
  latest.current = view;
  const wheel = useRef(0);

  useEffect(() => {
    const show = (next: SwitcherView) => {
      const before = latest.current;
      // Ряд открылся или из него ушло окно: ехать неоткуда.
      if (!before.open || before.windows.length !== next.windows.length) position.current = next.open && !before.open ? next.step - Math.sign(next.step) * 0.6 : next.step;
      latest.current = next;
      setView(next);
    };
    void call("switcher_view").then(show);
    return subscribe<SwitcherView>("switcher", show);
  }, []);

  // Карточки двигает страница, а живые картинки поверх них — Windows: места ей
  // передаются на каждом кадре движения, но не чаще, чем она успевает ответить.
  useEffect(() => {
    if (!view.open || running.current) return;
    running.current = true;
    let busy = false;
    let last = performance.now();
    const frame = (now: number) => {
      const { open, windows, step } = latest.current;
      if (!open) {
        running.current = false;
        return;
      }
      const left = step - position.current;
      const settled = Math.abs(left) < 0.002;
      position.current = settled ? step : position.current + left * (1 - Math.exp(-(now - last) / 55));
      last = now;
      const screen = { width: window.innerWidth, height: window.innerHeight };
      const places = [];
      for (const [i, item] of windows.entries()) {
        const at = spot(distance(i, position.current, windows.length), screen);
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
      void call("switcher_place", { places }).catch(console.error).finally(() => (busy = false));
      // Доехали: дальше кадры не нужны до следующего нажатия.
      if (settled) running.current = false;
      else requestAnimationFrame(frame);
    };
    requestAnimationFrame(frame);
  }, [view]);

  if (!view.open) return null;
  const count = view.windows.length;
  const selected = count ? ((view.step % count) + count) % count : 0;
  const size = cardSize(window.innerWidth, window.innerHeight);
  const act = (action: "pick" | "close" | "next" | "back" | "cancel", id = 0) => void call("switcher_mouse", { action, id });
  return (
    <div
      className="switcher"
      onContextMenu={(e) => e.preventDefault()}
      onClick={(e) => e.target === e.currentTarget && act("cancel")}
      onWheel={(e) => {
        // Тачпад шлёт много мелких шагов: они складываются в один.
        wheel.current += e.deltaY || e.deltaX;
        if (Math.abs(wheel.current) < 60) return;
        act(wheel.current > 0 ? "next" : "back");
        wheel.current = 0;
      }}
    >
      {count === 0 && <p>Открытых окон нет</p>}
      {view.windows.map((item, i) => (
        <Card key={item.id} item={item} selected={i === selected} size={size} act={act}
          place={(card) => void (card ? cards.current.set(item.id, card) : cards.current.delete(item.id))} />
      ))}
    </div>
  );
}

function Card({ item, selected, size, act, place }: {
  item: SwitcherView["windows"][number];
  selected: boolean;
  size: { width: number; height: number };
  act: (action: "pick" | "close", id: number) => void;
  place: (card: HTMLElement | null) => void;
}) {
  const [tone, setTone] = useState("");
  useEffect(() => {
    let stale = false;
    void toneOf(item.app, item.exe, item.id).then((t) => !stale && setTone(t));
    return () => void (stale = true);
  }, [item.app, item.exe, item.id]);
  return (
    <section
      ref={place}
      className={`switcher-card${selected ? " is-selected" : ""}`}
      style={{ ...size, "--tone": tone || "var(--accent)" } as CSSProperties}
      onClick={() => act("pick", item.id)}
      onAuxClick={(e) => e.button === 1 && act("close", item.id)}
    >
      <header>
        <AppIcon app={item.app} exe={item.exe} window={item.id} size={26} />
        <b className="line">{item.title}</b>
        {selected && <button aria-label={`Закрыть: ${item.title}`} onClick={(e) => { e.stopPropagation(); act("close", item.id); }}><X size={18} /></button>}
      </header>
      {!item.ratio && <span className="switcher-away"><AppIcon app={item.app} exe={item.exe} window={item.id} size={64} /><small>Свёрнуто</small></span>}
    </section>
  );
}
