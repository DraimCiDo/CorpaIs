import { useCallback, useEffect, useRef, useState } from "react";
import {
  AudioLines,
  ClipboardList,
  CloudSun,
  House,
  Inbox,
  MessageCircle,
  NotebookPen,
  Pin,
  Settings2,
  SlidersHorizontal,
  Type,
} from "lucide-react";
import { Cursor, Rect, call, onCursor, onToggle } from "./bridge";
import { Pill } from "./Pill";
import { islandPath } from "./shape";
import { Clipboard } from "./tabs/Clipboard";
import { Home } from "./tabs/Home";
import { TextTools } from "./tabs/TextTools";
import { isTyping, stopTyping } from "./typing";

/** Должно совпадать с шириной окна в tauri.conf.json. */
const WINDOW_WIDTH = 760;
const CENTER = WINDOW_WIDTH / 2;

const CLOSED = { width: 250, height: 38, radius: 18 };
const OPENED = { width: 680, height: 420, radius: 34 };

const OPEN_DELAY = 160;
const CLOSE_DELAY = 380;

const TABS = [
  { id: "home", label: "Главная", icon: House, stage: 2 },
  { id: "clipboard", label: "Буфер", icon: ClipboardList, stage: 2 },
  { id: "shelf", label: "Полка", icon: Inbox, stage: 3 },
  { id: "text", label: "Текст", icon: Type, stage: 2 },
  { id: "chat", label: "Чат", icon: MessageCircle, stage: 5 },
  { id: "note", label: "Заметка", icon: NotebookPen, stage: 3 },
  { id: "weather", label: "Погода", icon: CloudSun, stage: 5 },
  { id: "controls", label: "Управление", icon: SlidersHorizontal, stage: 4 },
] as const;

type TabId = (typeof TABS)[number]["id"];

function hitRect(open: boolean): Rect {
  const size = open ? OPENED : CLOSED;
  // Запас по краям, чтобы остров не закрывался от дрожания руки на границе.
  const margin = open ? 16 : 4;
  return {
    x: CENTER - size.width / 2 - margin,
    y: 0,
    width: size.width + margin * 2,
    height: size.height + margin,
  };
}

const contains = (r: Rect, c: Cursor) =>
  c.x >= r.x && c.x <= r.x + r.width && c.y >= r.y - 1 && c.y <= r.y + r.height;

export function Island() {
  const [open, setOpen] = useState(false);
  const [pinned, setPinned] = useState(false);
  const [tab, setTab] = useState<TabId>("home");
  const [error, setError] = useState("");
  const close = useCallback(() => setOpen(false), []);

  useEffect(() => {
    if (!error) return;
    const timer = setTimeout(() => setError(""), 3500);
    return () => clearTimeout(timer);
  }, [error]);

  // Escape и уход в другое окно возвращают клавиатуру и закрывают остров.
  useEffect(() => {
    const leave = () => {
      if (!isTyping()) return;
      stopTyping();
      if (!state.current.pinned) setOpen(false);
    };
    const key = (e: KeyboardEvent) => e.key === "Escape" && leave();
    window.addEventListener("blur", leave);
    window.addEventListener("keydown", key);
    return () => {
      window.removeEventListener("blur", leave);
      window.removeEventListener("keydown", key);
    };
  }, []);

  const pathRef = useRef<SVGPathElement>(null);
  const bodyRef = useRef<HTMLDivElement>(null);
  const cursor = useRef<Cursor>({ x: -999, y: -999 });
  const state = useRef({ open, pinned });
  state.current = { open, pinned };

  const motion = useRef({ ...CLOSED, vw: 0, vh: 0, pull: 0 });
  const frame = useRef(0);

  // Пружина для размеров. Цикл останавливается, когда всё пришло в покой.
  const animate = useCallback(() => {
    if (frame.current) return;
    let last = performance.now();

    const step = (now: number) => {
      const dt = Math.min((now - last) / 1000, 1 / 30);
      last = now;
      const m = motion.current;
      const goal = state.current.open ? OPENED : CLOSED;
      const c = cursor.current;

      m.vw += ((goal.width - m.width) * 320 - m.vw * 27) * dt;
      m.vh += ((goal.height - m.height) * 320 - m.vh * 27) * dt;
      m.width += m.vw * dt;
      m.height += m.vh * dt;
      m.radius += (goal.radius - m.radius) * Math.min(dt * 12, 1);

      const near = Math.abs(c.x - CENTER) < m.width / 2 && c.y - m.height < 70;
      const pullGoal = near ? Math.max(0, 9 - Math.abs(c.y - m.height) / 8) : 0;
      m.pull += (pullGoal - m.pull) * Math.min(dt * 10, 1);

      pathRef.current?.setAttribute(
        "d",
        islandPath({ center: CENTER, ...m, pullX: c.x }),
      );
      if (bodyRef.current) {
        bodyRef.current.style.width = `${m.width}px`;
        bodyRef.current.style.height = `${m.height}px`;
      }

      const settled =
        Math.abs(goal.width - m.width) < 0.2 &&
        Math.abs(goal.height - m.height) < 0.2 &&
        Math.abs(m.vw) + Math.abs(m.vh) < 1 &&
        Math.abs(pullGoal - m.pull) < 0.05;
      frame.current = settled ? 0 : requestAnimationFrame(step);
    };
    frame.current = requestAnimationFrame(step);
  }, []);

  useEffect(() => {
    void call("set_hit_area", { area: hitRect(open) });
    if (!open) stopTyping();
    animate();
  }, [open, animate]);

  useEffect(
    () => () => {
      cancelAnimationFrame(frame.current);
      frame.current = 0;
    },
    [],
  );

  useEffect(() => {
    let timer = 0;
    let pending: boolean | null = null;

    const schedule = (next: boolean | null) => {
      if (next === pending) return;
      clearTimeout(timer);
      pending = next;
      if (next === null) return;
      timer = window.setTimeout(
        () => {
          pending = null;
          setOpen(next);
        },
        next ? OPEN_DELAY : CLOSE_DELAY,
      );
    };

    const stopCursor = onCursor((c) => {
      cursor.current = c;
      animate();
      const { open, pinned } = state.current;
      const inside = contains(hitRect(open), c);
      if (!open) schedule(inside ? true : null);
      // Пока человек печатает, уход курсора остров не закрывает.
      else schedule(!inside && !pinned && !isTyping() ? false : null);
    });
    const stopToggle = onToggle(() => {
      schedule(null);
      setOpen((value) => !value);
    });

    return () => {
      clearTimeout(timer);
      stopCursor();
      stopToggle();
    };
  }, [animate]);

  const active = TABS.find((t) => t.id === tab)!;

  return (
    <>
      <svg className="shape" width={WINDOW_WIDTH} height={460}>
        <path ref={pathRef} d={islandPath({ center: CENTER, ...CLOSED, pullX: 0, pull: 0 })} />
      </svg>

      <div
        ref={bodyRef}
        className={open ? "body is-open" : "body"}
        style={{ width: CLOSED.width, height: CLOSED.height }}
      >
        <Pill active={!open} />

        <div className="panel" inert={!open}>
          <header className="bar">
            <nav className="tabs">
              {TABS.map(({ id, label, icon: Icon }) => (
                <button
                  key={id}
                  className={id === tab ? "tab is-active" : "tab"}
                  title={label}
                  aria-label={label}
                  aria-pressed={id === tab}
                  onClick={() => setTab(id)}
                >
                  <Icon size={18} />
                  {id === tab && <span>{label}</span>}
                </button>
              ))}
            </nav>
            <div className="tools">
              <button className="tool" title="Голос в текст — этап 5" disabled>
                <AudioLines size={18} />
              </button>
              <button
                className={pinned ? "tool is-on" : "tool"}
                title="Не закрывать остров"
                aria-pressed={pinned}
                onClick={() => setPinned((value) => !value)}
              >
                <Pin size={18} />
              </button>
              <button className="tool" title="Настройки — этап 6" disabled>
                <Settings2 size={18} />
              </button>
            </div>
          </header>

          <main className="content">
            {tab === "home" ? (
              <Home active={open} close={close} onError={setError} />
            ) : tab === "clipboard" ? (
              <Clipboard active={open} close={close} onError={setError} />
            ) : tab !== "text" ? (
              <div className="page">
                <active.icon size={40} strokeWidth={1.5} />
                <h1>{active.label}</h1>
                <p>Появится на этапе {active.stage}.</p>
              </div>
            ) : null}
            {/* Вкладка не размонтируется, чтобы набранный текст не пропадал. */}
            <div className="keep" hidden={tab !== "text"}>
              <TextTools onError={setError} />
            </div>
          </main>
          {error && <div className="toast" role="alert">{error}</div>}
        </div>
      </div>
    </>
  );
}
