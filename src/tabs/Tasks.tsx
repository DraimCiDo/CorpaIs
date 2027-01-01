import { tr } from "../islandI18n";
// Свой диспетчер задач: нагрузка, список программ и завершение.
import { useState } from "react";
import { ArrowDown, ChevronRight, Maximize2 } from "lucide-react";
import { Load, Task, call } from "../bridge";
import { AppIcon } from "../dock/AppIcon";
import { bytes } from "../format";
import { Sort, groupTasks, sortTasks } from "../tasks";
import { typingProps } from "../typing";
import { usePoll } from "../usePoll";
import "./tools.css";

type Props = { active: boolean; onError: (message: string) => void };

const Meter = ({ name, value, note }: { name: string; value: number | null; note?: string }) => value === null ? null : (
  <span className="card task-meter"><small className="dim">{name}</small><b>{note ?? `${value} %`}</b><i style={{ width: `${value}%` }} /></span>
);

export function Tasks({ active, onError }: Props) {
  const [tasks, setTasks] = useState<Task[] | null>(null);
  const [load, setLoad] = useState<Load | null>(null);
  const [sort, setSort] = useState<Sort>("cpu");
  const [query, setQuery] = useState("");
  const [armed, setArmed] = useState("");
  const [open, setOpen] = useState<Task["kind"][]>(["app", ""]);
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
  const row = (task: Task) => {
    const key = task.path || task.name;
    return (
      <li key={key} title={task.path} onPointerLeave={() => armed === key && setArmed("")}>
        <AppIcon app="" exe={task.path} size={20} />
        <span className="line">{task.name}{task.members.length > 1 && <small className="dim"> {task.members.length}</small>}</span>
        <span className={task.cpu >= 10 ? "is-hot" : undefined}>{task.cpu.toFixed(1)} %</span>
        <span>{bytes(task.memory)}</span>
        <button disabled={task.vital} className={armed === key ? "is-armed" : undefined} onClick={() => end(task)}>{task.vital ? tr("Системный", "System process") : armed === key ? tr("Точно?", "Confirm?") : tr("Завершить", "End task")}</button>
      </li>
    );
  };
  return (
    <div className="tool-page">
      <header className="task-meters">
        <Meter name={tr("Процессор", "CPU")} value={load?.cpu ?? null} />
        <Meter name={tr("Память", "Memory")} value={load?.memory ?? null} />
        <Meter name={tr("Видеокарта", "GPU")} value={load?.gpu ?? null} />
        <Meter name={tr("Сеть", "Network")} value={0} note={tr(`↓ ${bytes(load?.down ?? 0)}/с`, `↓ ${bytes(load?.down ?? 0)}/s`)} />
      </header>
      <div className="tool-head">
        <span className="field"><input {...typingProps} value={query} placeholder={tr("Найти программу", "Find app")} aria-label={tr("Найти программу", "Find app")} onChange={(e) => setQuery(e.target.value)} /></span>
        <button aria-pressed={sort === "cpu"} onClick={() => setSort("cpu")}>{sort === "cpu" && <ArrowDown size={13} />}{tr("Процессор", "CPU")}</button>
        <button aria-pressed={sort === "memory"} onClick={() => setSort("memory")}>{sort === "memory" && <ArrowDown size={13} />}{tr("Память", "Memory")}</button>
        <button onClick={() => void call("tm_open").catch((e) => onError(String(e)))}><Maximize2 size={13} />{tr("Открыть полностью", "Open full Task Manager")}</button>
      </div>
      <div className="tool-scroll task-list">
        {groupTasks(sortTasks(tasks, sort, query)).map((group) => {
          // Найденное видно, в какой бы части оно ни было.
          const shown = open.includes(group.id) || Boolean(query.trim());
          return (
            <section key={group.id}>
              {group.title && (
                <button className="task-group" aria-expanded={shown} onClick={() => setOpen((list) => (list.includes(group.id) ? list.filter((g) => g !== group.id) : [...list, group.id]))}>
                  <ChevronRight size={14} /><b>{group.title}</b><small className="dim">{group.tasks.length}</small>
                  <span>{group.tasks.reduce((sum, t) => sum + t.cpu, 0).toFixed(1)} %</span>
                  <span>{bytes(group.tasks.reduce((sum, t) => sum + t.memory, 0))}</span><i />
                </button>
              )}
              {shown && <ul>{group.tasks.map(row)}</ul>}
            </section>
          );
        })}
      </div>
    </div>
  );
}
