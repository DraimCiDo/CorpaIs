// Порядок и разделы своего диспетчера задач.
import type { Task } from "./bridge";

export type Sort = "cpu" | "memory";

export function sortTasks(tasks: Task[], sort: Sort, query: string): Task[] {
  const wanted = query.trim().toLowerCase();
  return tasks
    .filter((t) => t.name.toLowerCase().includes(wanted) || t.members.some((m) => m.name.toLowerCase().includes(wanted)))
    .sort((a, b) => b[sort] - a[sort] || b.memory - a.memory);
}

const GROUPS: [Task["kind"], string][] = [["app", "Программы"], ["background", "Работают в фоне"], ["system", "Windows"]];

/** Сначала программы, которыми пользуются, потом фоновые и сама система. */
export function groupTasks(tasks: Task[]): { id: Task["kind"]; title: string; tasks: Task[] }[] {
  // Без сведений об окнах делить нечего.
  if (tasks.every((t) => !t.kind)) return tasks.length ? [{ id: "", title: "", tasks }] : [];
  return GROUPS.map(([id, title]) => ({ id, title, tasks: tasks.filter((t) => (t.kind || "background") === id) })).filter((g) => g.tasks.length);
}
