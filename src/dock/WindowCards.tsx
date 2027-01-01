import { tr } from "../i18n";
// Окна одной программы над панелью: живые картинки или список.
import { useCallback, useEffect, useRef, useState } from "react";
import { X } from "lucide-react";
import { call } from "../bridge";
import { AppIcon } from "./AppIcon";
import { fitted } from "./carousel";
import type { DockWindow } from "./groups";

const HIGH = 126;
/** Сколько после перемены картинки догоняют страницу: прокрутка и появление карточки. */
const FOLLOW = 360;

type Props = {
  look: "pictures" | "list";
  windows: DockWindow[];
  app: string;
  exe: string;
  name: string;
  /** Номер выбранного: его меняют колесо и курсор. */
  at: number;
  setAt: (at: number) => void;
  open: (id: number) => void;
};

export function WindowCards({ look, windows, app, exe, name, at, setAt, open }: Props) {
  const list = useRef<HTMLDivElement>(null);
  const [ratios, setRatios] = useState<Record<number, number>>({});
  const ids = windows.map((w) => w.id).join();
  const away = windows.map((w) => w.minimized).join();
  const pictures = look === "pictures";
  useEffect(() => {
    if (!pictures) return;
    let stale = false;
    const asked = windows.map((w) => w.id);
    void call("pictures_ratio", { ids: asked }).then((found) => !stale && setRatios(Object.fromEntries(asked.map((id, i) => [id, found[i] ?? 0]))), console.error);
    return () => void (stale = true);
  }, [ids, away, pictures]);

  const until = useRef(0);
  const frame = useRef(0);
  const follow = useCallback(() => {
    until.current = performance.now() + FOLLOW;
    if (frame.current) return;
    let busy = false;
    const step = () => {
      frame.current = 0;
      if (!list.current) return;
      if (!busy) {
        busy = true;
        const { x, y, width, height } = list.current.getBoundingClientRect();
        const places = [...list.current.querySelectorAll<HTMLElement>("[data-live]")].map((element) => {
          const room = element.getBoundingClientRect();
          return { id: Number(element.dataset.live), opacity: 1, ...fitted(Number(element.dataset.ratio), room) };
        });
        void call("pictures_place", { places, clip: { x, y, width, height } }).catch(console.error).finally(() => (busy = false));
      }
      if (performance.now() < until.current) frame.current = requestAnimationFrame(step);
    };
    frame.current = requestAnimationFrame(step);
  }, []);
  useEffect(() => {
    if (pictures) follow();
  }, [ratios, ids, pictures, follow]);
  useEffect(() => () => {
    cancelAnimationFrame(frame.current);
    void call("pictures_place", { places: [], clip: null }).catch(console.error);
  }, []);

  useEffect(() => {
    list.current?.children[at]?.scrollIntoView({ block: "nearest", inline: "nearest", behavior: "smooth" });
  }, [at]);

  const close = (id: number) => void call("dock_window", { id, action: "close" });
  return (
    <div ref={list} className={pictures ? "dock-cards" : "dock-lines"} onScroll={pictures ? follow : undefined}>
      {windows.map((w, i) => {
        const ratio = ratios[w.id] ?? 0;
        const title = w.title || name;
        const cross = <button aria-label={tr(`Закрыть: ${title}`, `Close: ${title}`)} onClick={(e) => { e.stopPropagation(); close(w.id); }}><X size={14} /></button>;
        return pictures ? (
          <section key={w.id} className={i === at ? "is-chosen" : undefined} onPointerMove={() => i !== at && setAt(i)} onClick={() => open(w.id)}>
            <header><AppIcon app={app} exe={exe} window={w.id} size={16} /><span className="line">{title}</span>{cross}</header>
            <div data-live={ratio ? w.id : undefined} data-ratio={ratio} style={{ height: HIGH, width: Math.round(Math.max(130, Math.min(226, HIGH * (ratio || 1.5)))) }}>
              {!ratio && <><AppIcon app={app} exe={exe} window={w.id} size={40} /><small>{w.minimized ? tr("Свёрнуто", "Minimized") : ""}</small></>}
            </div>
          </section>
        ) : (
          <span key={w.id} className={i === at ? "dock-window is-chosen" : "dock-window"} onPointerMove={() => i !== at && setAt(i)}>
            <button onClick={() => open(w.id)}><AppIcon app={app} exe={exe} window={w.id} size={18} /><span className="line">{title}</span></button>
            {cross}
          </span>
        );
      })}
    </div>
  );
}
