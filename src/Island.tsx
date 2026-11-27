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
import { Cursor, Rect, call, onCommand, onCursor, onFileDrag, onToggle, subscribe } from "./bridge";
import { Card } from "./Card";
import { CommandBar } from "./CommandBar";
import { send } from "./ai";
import { useLive } from "./live";
import { RecordStrip } from "./RecordStrip";
import { Chat } from "./tabs/Chat";
import { Weather } from "./tabs/Weather";
import { useRecorders } from "./useRecorders";
import { precipitationSoon, temperature, useForecast } from "./weather";
import { NoticeCard } from "./NoticeCard";
import { Controls } from "./tabs/Controls";
import { Pill } from "./Pill";
import { tick } from "./schedule";
import { islandPath } from "./shape";
import { useStore } from "./store";
import { addToShelf, scheduleStore, shelfStore } from "./stores";
import { Clipboard } from "./tabs/Clipboard";
import { Home } from "./tabs/Home";
import { Note } from "./tabs/Note";
import { Shelf } from "./tabs/Shelf";
import { TextTools } from "./tabs/TextTools";
import { isTyping, stopTyping } from "./typing";

/** Должно совпадать с шириной окна в tauri.conf.json. */
const WINDOW_WIDTH = 760;
const CENTER = WINDOW_WIDTH / 2;

type View = "closed" | "open" | "card" | "command" | "strip";
type Size = { width: number; height: number; radius: number };

const SIZES: Record<View, Size> = {
  closed: { width: 250, height: 38, radius: 18 },
  open: { width: 680, height: 420, radius: 34 },
  card: { width: 460, height: 78, radius: 28 },
  command: { width: 600, height: 400, radius: 30 },
  strip: { width: 340, height: 42, radius: 20 },
};

const OPEN_DELAY = 160;
const CLOSE_DELAY = 380;

const TABS = [
  { id: "home", label: "Главная", icon: House },
  { id: "clipboard", label: "Буфер", icon: ClipboardList },
  { id: "shelf", label: "Полка", icon: Inbox },
  { id: "text", label: "Текст", icon: Type },
  { id: "chat", label: "Чат", icon: MessageCircle },
  { id: "note", label: "Заметка", icon: NotebookPen },
  { id: "weather", label: "Погода", icon: CloudSun },
  { id: "controls", label: "Управление", icon: SlidersHorizontal },
] as const;

type TabId = (typeof TABS)[number]["id"];

function hitRect(size: Size, margin: number): Rect {
  // Запас по краям, чтобы остров не закрывался от дрожания руки на границе.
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
  const [command, setCommand] = useState(false);
  const [pinned, setPinned] = useState(false);
  const [tab, setTab] = useState<TabId>("home");
  const [error, setError] = useState("");
  const schedule = useStore(scheduleStore);
  const shelved = useStore(shelfStore).length;

  const live = useLive(setError);
  const alert = schedule.alerts[0];
  const recorders = useRecorders({
    onError: setError,
    onText: (text) => live.show({ kind: "voice", title: text, note: "Надиктовано · в буфере", value: text, time: 10_000 }),
    onVideo: (path) => live.show({ kind: "video", title: "Запись готова", note: path.split("\\").pop()!, value: path, time: 10_000 }),
  });
  const { forecast } = useForecast();
  const recording = recorders.voice !== null || recorders.recording !== null;
  const view: View = command ? "command" : open ? "open" : alert || live.notice ? "card" : recording ? "strip" : "closed";

  // Карточка о дожде один раз, пока он не начнётся и не кончится.
  const soon = forecast && precipitationSoon(forecast);
  const { show } = live;
  useEffect(() => {
    if (soon) {
      show({ kind: "rain", title: `${soon} в течение часа`, note: `Сейчас ${temperature(forecast.now.temperature)}`, time: 12_000 });
    }
  }, [soon, show]);
  // Пилюле с таймером, загрузкой и значками нужно больше места.
  const closedWidth = Math.min(
    SIZES.open.width,
    SIZES.closed.width + (schedule.timer ? 110 : 0) + (shelved ? 44 : 0) + (live.download ? 230 : 0) + (forecast ? 60 : 0),
  );
  const size = view === "closed" ? { ...SIZES.closed, width: closedWidth } : SIZES[view];
  const area = hitRect(size, view === "closed" || view === "strip" ? 4 : 16);

  const pathRef = useRef<SVGPathElement>(null);
  const bodyRef = useRef<HTMLDivElement>(null);
  const cursor = useRef<Cursor>({ x: -999, y: -999 });
  const state = useRef({ view, pinned, size, area });
  state.current = { view, pinned, size, area };

  const motion = useRef({ ...SIZES.closed, vw: 0, vh: 0, pull: 0 });
  const frame = useRef(0);

  const close = useCallback(() => setOpen(false), []);
  const closeCommand = useCallback((launched = false) => {
    stopTyping(!launched);
    setCommand(false);
  }, []);
  const toggleCommand = useCallback(() => {
    setOpen(false);
    setCommand(true);
  }, []);
  const translate = useCallback((text: string) => {
    void send(`Переведи на русский, а если уже на русском — на английский:\n\n${text}`);
    setTab("chat");
    setOpen(true);
  }, []);
  const openTab = useCallback((id: string) => {
    stopTyping();
    setCommand(false);
    setTab(id as TabId);
    setOpen(true);
  }, []);

  // Пружина для размеров. Цикл останавливается, когда всё пришло в покой.
  const animate = useCallback(() => {
    if (frame.current) return;
    let last = performance.now();

    const step = (now: number) => {
      const dt = Math.min((now - last) / 1000, 1 / 30);
      last = now;
      const m = motion.current;
      const goal = state.current.size;
      const c = cursor.current;

      m.vw += ((goal.width - m.width) * 320 - m.vw * 27) * dt;
      m.vh += ((goal.height - m.height) * 320 - m.vh * 27) * dt;
      m.width += m.vw * dt;
      m.height += m.vh * dt;
      m.radius += (goal.radius - m.radius) * Math.min(dt * 12, 1);

      const near = Math.abs(c.x - CENTER) < m.width / 2 && c.y - m.height < 70;
      const pullGoal = near ? Math.max(0, 9 - Math.abs(c.y - m.height) / 8) : 0;
      m.pull += (pullGoal - m.pull) * Math.min(dt * 10, 1);

      pathRef.current?.setAttribute("d", islandPath({ center: CENTER, ...m, pullX: c.x }));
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
    void call("set_hit_area", { area: state.current.area });
    if (view === "closed" || view === "card" || view === "strip") stopTyping();
    animate();
  }, [view, size.width, animate]);

  useEffect(
    () => () => {
      cancelAnimationFrame(frame.current);
      frame.current = 0;
    },
    [],
  );

  // Таймер и напоминания проверяются всегда, даже когда остров свёрнут.
  useEffect(() => {
    const clock = setInterval(() => {
      const current = scheduleStore.get();
      if (tick(current, Date.now()) !== current) {
        scheduleStore.set((s) => tick(s, Date.now()));
        void call("beep");
      }
    }, 500);
    return () => clearInterval(clock);
  }, []);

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
      setCommand(false);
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

  useEffect(() => {
    let timer = 0;
    let pending: boolean | null = null;

    const plan = (next: boolean | null) => {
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

    const stops = [
      onCursor((c) => {
        cursor.current = c;
        animate();
        const { view, pinned, area } = state.current;
        const inside = contains(area, c);
        if (view === "closed") plan(inside ? true : null);
        // Пока человек печатает, уход курсора остров не закрывает.
        else if (view === "open") plan(!inside && !pinned && !isTyping() ? false : null);
        else plan(null);
      }),
      onToggle(() => {
        plan(null);
        stopTyping();
        setCommand(false);
        setOpen((value) => !value);
      }),
      onCommand(() => {
        plan(null);
        if (state.current.view === "command") stopTyping();
        setOpen(false);
        setCommand((value) => !value);
      }),
      subscribe("history", () => {
        plan(null);
        setCommand(false);
        setTab("clipboard");
        setOpen(true);
      }),
      subscribe("paste-plain", () => void call("paste_plain").catch((e) => setError(String(e)))),
      subscribe("voice", () => void recorders.toggleVoice()),
      subscribe("record", () => void recorders.toggleRecording()),
      onFileDrag((event) => {
        plan(null);
        setCommand(false);
        setTab("shelf");
        setOpen(true);
        if (event.type === "drop") addToShelf(event.paths);
      }),
    ];

    return () => {
      clearTimeout(timer);
      stops.forEach((stop) => stop());
    };
  }, [animate, recorders.toggleVoice, recorders.toggleRecording]);

  const isOpen = view === "open";

  return (
    <>
      <svg className="shape" width={WINDOW_WIDTH} height={460}>
        <path ref={pathRef} d={islandPath({ center: CENTER, ...SIZES.closed, pullX: 0, pull: 0 })} />
      </svg>

      <div ref={bodyRef} className={`body is-${view}`} style={{ width: SIZES.closed.width, height: SIZES.closed.height }}>
        <Pill active={view === "closed"} indicators={live.indicators} download={live.download} weather={forecast} />

        {view === "card" &&
          (alert ? <Card alert={alert} /> : <NoticeCard notice={live.notice!} dismiss={live.dismiss} onError={setError} onTranslate={translate} />)}
        {view === "strip" && <RecordStrip recorders={recorders} />}
        {view === "command" && <CommandBar close={closeCommand} openTab={openTab} onError={setError} />}

        <div className="panel" inert={!isOpen}>
          <header className="bar">
            <nav className="tabs">
              {TABS.map(({ id, label, icon: Icon }) => (
                <button
                  key={id}
                  className={id === tab ? "tab is-active" : "tab"}
                  title={label}
                  aria-label={label}
                  aria-pressed={id === tab}
                  onClick={() => {
                    stopTyping();
                    setTab(id);
                  }}
                >
                  <Icon size={18} />
                  {id === tab && <span>{label}</span>}
                  {id === "shelf" && shelved > 0 && <span className="badge">{shelved}</span>}
                </button>
              ))}
            </nav>
            <div className="tools">
              <button
                className="tool"
                title="Голос в текст (Ctrl+Alt+D)"
                onClick={() => {
                  setOpen(false);
                  void recorders.toggleVoice();
                }}
              >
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
              <Home
                active={isOpen}
                close={close}
                onCommand={toggleCommand}
                onRecord={() => {
                  setOpen(false);
                  void recorders.toggleRecording();
                }}
                onError={setError}
              />
            ) : tab === "clipboard" ? (
              <Clipboard active={isOpen} close={close} onError={setError} />
            ) : tab === "shelf" ? (
              <Shelf active={isOpen} onError={setError} />
            ) : tab === "chat" ? (
              <Chat onError={setError} />
            ) : tab === "note" ? (
              <Note onError={setError} />
            ) : tab === "weather" ? (
              <Weather onError={setError} />
            ) : tab === "controls" ? (
              <Controls active={isOpen} onError={setError} />
            ) : null}
            {/* Вкладка не размонтируется, чтобы набранный текст не пропадал. */}
            <div className="keep" hidden={tab !== "text"}>
              <TextTools onError={setError} />
            </div>
          </main>
        </div>
        {error && <div className="toast" role="alert">{error}</div>}
      </div>
    </>
  );
}
