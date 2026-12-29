// Свой диспетчер задач: нагрузка, список программ и завершение.
import { useState } from "react";
import { ArrowDown, SquareActivity } from "lucide-react";
import { Load, Task, call } from "../bridge";
import { AppIcon } from "../dock/AppIcon";
import { bytes } from "../format";
import { linux } from "../platform";
import { typingProps } from "../typing";
import { usePoll } from "../usePoll";
import "./tools.css";

type Sort = "cpu" | "memory";
type Props = { active: boolean; onError: (message: string) => void };

export function sortTasks(tasks: Task[], sort: Sort, query: string): Task[] {
  const wanted = query.trim().toLowerCase();
  return tasks
    .filter((t) => t.name.toLowerCase().includes(wanted) || t.members.some((m) => m.name.toLowerCase().includes(wanted)))
    .sort((a, b) => b[sort] - a[sort] || b.memory - a.memory);
}

const Meter = ({ name, value, note }: { name: string; value: number | null; note?: string }) => value === null ? null : (
  <span className="card task-meter"><small className="dim">{name}</small><b>{note ?? `${value} %`}</b><i style={{ width: `${value}%` }} /></span>
);

export function Tasks({ active, onError }: Props) {
  const [tasks, setTasks] = useState<Task[] | null>(null);
  const [load, setLoad] = useState<Load | null>(null);
  const [sort, setSort] = useState<Sort>("cpu");
  const [query, setQuery] = useState("");
  const [armed, setArmed] = useState("");
  const refresh = async () => {
    const [list, meter] = await Promise.all([call("task_list"), call("load_meter")]);
    setTasks(list);
    setLoad(meter);
  };
  // Список собирается, только пока на него смотрят.
  usePoll(refresh, 2000, active);
  if (!tasks) return <div />;

  const end = (task: Task) => {
    const key = task.path || task.name;
    if (armed !== key) return setArmed(key);
    setArmed("");
    call("task_end", { members: task.members }).then(refresh).catch((e) => onError(String(e)));
  };
  return (
    <div className="tool-page">
      <header className="task-meters">
        <Meter name="Процессор" value={load?.cpu ?? null} />
        <Meter name="Память" value={load?.memory ?? null} />
        <Meter name="Видеокарта" value={load?.gpu ?? null} />
        <Meter name="Сеть" value={0} note={`↓ ${bytes(load?.down ?? 0)}/с`} />
      </header>
      <div className="tool-head">
        <span className="field"><input {...typingProps} value={query} placeholder="Найти программу" aria-label="Найти программу" onChange={(e) => setQuery(e.target.value)} /></span>
        <button aria-pressed={sort === "cpu"} onClick={() => setSort("cpu")}>{sort === "cpu" && <ArrowDown size={13} />}Процессор</button>
        <button aria-pressed={sort === "memory"} onClick={() => setSort("memory")}>{sort === "memory" && <ArrowDown size={13} />}Память</button>
        {!linux && <button title="Диспетчер задач Windows" aria-label="Диспетчер задач Windows" onClick={() => void call("open_target", { target: "taskmgr.exe", admin: false }).catch((e) => onError(String(e)))}><SquareActivity size={15} /></button>}
      </div>
      <ul className="tool-scroll task-list">
        {sortTasks(tasks, sort, query).slice(0, 60).map((task) => {
          const key = task.path || task.name;
          return (
            <li key={key} title={task.path} onPointerLeave={() => armed === key && setArmed("")}>
              <AppIcon app="" exe={task.path} size={20} />
              <span className="line">{task.name}{task.members.length > 1 && <small className="dim"> {task.members.length}</small>}</span>
              <span className={task.cpu >= 10 ? "is-hot" : undefined}>{task.cpu.toFixed(1)} %</span>
              <span>{bytes(task.memory)}</span>
              <button disabled={task.vital} className={armed === key ? "is-armed" : undefined} onClick={() => end(task)}>{task.vital ? "Системный" : armed === key ? "Точно?" : "Завершить"}</button>
            </li>
          );
        })}
      </ul>
    </div>
  );
}
