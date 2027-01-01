import { tr } from "../i18n";
// Большое окно «Диспетчер»: слева страницы, справа выбранная.
import { useCallback, useEffect, useRef, useState } from "react";
import { Cable, CalendarClock, Cog, Gauge, HardDrive, History, LayoutList, LockKeyhole, Rocket, SquareActivity } from "lucide-react";
import { call } from "../bridge";
import { linux } from "../platform";
import { useSettings } from "../settings";
import { useGlassWindow } from "../glass";
import { usePoll } from "../usePoll";
import { POINTS } from "./Graph";
import { About, Totals, View, fromTasks } from "./model";
import { Connections, Disks, Holders, Services, Startup, Tasks } from "./Pages";
import { Past } from "./Past";
import { Performance } from "./Performance";
import { Processes } from "./Processes";
import "./taskmgr.css";

const PAGES = [
  { id: "processes", get name() { return tr("Процессы", "Processes"); }, icon: LayoutList },
  { id: "performance", get name() { return tr("Производительность", "Performance"); }, icon: Gauge },
  { id: "past", get name() { return tr("История", "History"); }, icon: History },
  { id: "startup", get name() { return tr("Автозагрузка", "Startup apps"); }, icon: Rocket },
  { id: "services", get name() { return tr("Службы", "Services"); }, icon: Cog },
  { id: "tasks", get name() { return tr("Задания", "Scheduled tasks"); }, icon: CalendarClock },
  { id: "connections", get name() { return tr("Соединения", "Connections"); }, icon: Cable },
  { id: "holders", get name() { return tr("Кто держит файл", "File locks"); }, icon: LockKeyhole },
  { id: "disks", get name() { return tr("Диски", "Disks"); }, icon: HardDrive },
] as const;
type PageId = (typeof PAGES)[number]["id"];

const read = async (): Promise<View | null> => {
  if (!linux) return call("tm_read");
  const [tasks, load] = await Promise.all([call("task_list"), call("load_meter")]);
  return fromTasks(tasks, load);
};

/** Видно ли окно: свёрнутому замеры не нужны. */
function useVisible(): boolean {
  const [visible, setVisible] = useState(!document.hidden);
  useEffect(() => {
    const change = () => setVisible(!document.hidden);
    document.addEventListener("visibilitychange", change);
    return () => document.removeEventListener("visibilitychange", change);
  }, []);
  return visible;
}

export function TaskManager() {
  const { settings, save } = useSettings();
  useGlassWindow(settings);
  const [page, setPage] = useState<PageId>("processes");
  const [view, setView] = useState<View | null>(null);
  const [about, setAbout] = useState<About | null>(null);
  const [error, setError] = useState("");
  const history = useRef<Totals[]>([]);
  const visible = useVisible();
  const refresh = useCallback(async () => {
    const next = await read();
    if (!next) return;
    history.current = [...history.current, next.totals].slice(-POINTS);
    setView(next);
  }, []);
  usePoll(refresh, 1000, visible);
  // Сведения о железе собираются не мгновенно и нужны только на своей странице.
  useEffect(() => {
    if (page === "performance" && !about && !linux) void call("tm_about").then(setAbout, (e) => setError(String(e)));
  }, [page]);
  useEffect(() => {
    if (!error) return;
    const timer = setTimeout(() => setError(""), 8000);
    return () => clearTimeout(timer);
  }, [error]);

  const props = { onError: setError };
  return (
    <div className="tm">
      <nav aria-label={tr("Страницы", "Pages")}>
        {PAGES.filter((p) => !linux || p.id === "processes" || p.id === "performance").map((p) => (
          <button key={p.id} title={p.name} aria-current={p.id === page ? "page" : undefined} onClick={() => setPage(p.id)}><p.icon size={16} />{p.name}</button>
        ))}
        <span className="spacer" />
        {!linux && <button onClick={() => void call("tm_windows").catch((e) => setError(String(e)))}><SquareActivity size={16} />{tr("Диспетчер Windows", "Windows Task Manager")}</button>}
      </nav>
      <main>
        {error && <p className="tm-error" role="alert">{error}</p>}
        {page === "past" ? <Past {...props} settings={settings} save={save} />
          : page === "startup" ? <Startup {...props} />
          : page === "services" ? <Services {...props} />
          : page === "tasks" ? <Tasks {...props} />
          : page === "connections" ? <Connections {...props} active={visible} />
          : page === "holders" ? <Holders {...props} />
          : page === "disks" ? <Disks {...props} />
          : !view ? <p className="tm-empty">{tr("Собираю сведения…", "Collecting data…")}</p>
          : page === "performance" ? <Performance history={history.current} about={about} />
          : <Processes {...props} view={view} refresh={refresh} />}
      </main>
    </div>
  );
}
