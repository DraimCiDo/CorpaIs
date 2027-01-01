// Какие кнопки стоят на панели: закреплённые программы и программы с окнами.
// Правила сопоставления — из PixelPerch (MIT), см. THIRD_PARTY.md.

export type Pin = { name: string; target: string; app: string; exe: string };
export type TaskTarget = { id: number; pid: number; started: string };
export type DockWindow = {
  id: number;
  title: string;
  app: string;
  exe: string;
  name: string;
  screen: number;
  active: boolean;
  flashing: boolean;
  minimized: boolean;
  end_task?: TaskTarget | null;
};
export type DockState = { windows: DockWindow[]; covered: boolean[]; fullscreen: boolean[] };
export type Group = { key: string; pin: Pin | null; app: string; exe: string; windows: DockWindow[] };

const lower = (text: string) => text.toLowerCase();

/** Программа, которая обновляется в папки с версией: `…\app-1.2\Discord.exe`. */
function versioned(exe: string): [root: string, name: string] | null {
  const parts = lower(exe).split("\\");
  if (parts.length < 3) return null;
  const [folder, name] = parts.slice(-2);
  const own = `${name.replace(/\.exe$/, "")}-`;
  const version = folder.startsWith("app-") ? folder.slice(4) : folder.startsWith(own) ? folder.slice(own.length) : "";
  return /^\d/.test(version) ? [parts.slice(0, -2).join("\\"), name] : null;
}

export function sameProgram(pin: string, exe: string): boolean {
  if (!pin || !exe) return false;
  const [a, b] = [lower(pin), lower(exe)];
  if (a === b) return true;
  const at = a.lastIndexOf("\\");
  const [root, file] = [a.slice(0, at), a.slice(at + 1)];
  // Окна Steam рисует steamwebhelper.exe из его же папки.
  if (b.startsWith(`${root}\\`) && b.endsWith(`\\${file.replace(/\.exe$/, "")}webhelper.exe`)) return true;
  const running = versioned(b);
  if (!running) return false;
  const pinned = versioned(a);
  return pinned
    ? pinned[0] === running[0] && pinned[1] === running[1]
    : root === running[0] && (file === "update.exe" || file === running[1]);
}

/** Окна папок Windows называет по-разному, а ярлык Проводника — одним именем. */
const EXPLORER = "microsoft.windows.explorer";
const isExplorer = ({ app, exe }: Pick<Pin, "app" | "exe">) =>
  lower(app) === EXPLORER || (/\\explorer\.exe$/i.test(exe) && (!app || /explorer(\.exe)?$/i.test(app)));

export function matches(pin: Pin, window: Pick<DockWindow, "app" | "exe">): boolean {
  if (isExplorer(pin) || isExplorer(window)) return isExplorer(pin) && isExplorer(window);
  if (pin.app && window.app) return lower(pin.app) === lower(window.app);
  // Сайт, установленный как программа, запущен браузером, но это не браузер.
  if (window.app.includes("_crx_")) return false;
  return sameProgram(pin.exe, window.exe);
}

export function groupWindows(pins: Pin[], windows: DockWindow[]): Group[] {
  const groups: Group[] = pins.map((pin, i) => ({ key: `pin:${i}:${lower(pin.target)}`, pin, app: pin.app, exe: pin.exe, windows: [] }));
  for (const window of windows) {
    const exact = groups.find((g) => g.pin?.app && lower(g.pin.app) === lower(window.app));
    const pinned = exact ?? groups.find((g) => g.pin && matches(g.pin, window));
    const key = isExplorer(window) ? EXPLORER : lower(window.app || window.exe || String(window.id));
    const group = pinned ?? groups.find((g) => !g.pin && g.key === key);
    if (group) group.windows.push(window);
    else groups.push({ key, pin: null, app: window.app, exe: window.exe, windows: [window] });
  }
  return groups;
}

/** Завершаем только процессы открытых окон выбранной группы; пустые и защищённые группы не трогаем. */
export function taskTargets({ windows }: Pick<Group, "windows">): TaskTarget[] {
  if (!windows.length || windows.some((w) => !w.end_task)) return [];
  return windows.map((w) => w.end_task!);
}

export type Action = { do: "launch" } | { do: "choose" } | { do: "activate" | "minimize" | "close"; id: number };

/** Щелчок по кнопке программы. */
export function clickAction({ windows }: Pick<Group, "windows">): Action {
  if (windows.length === 0) return { do: "launch" };
  if (windows.length > 1) return { do: "choose" };
  const [only] = windows;
  return { do: only.active && !only.minimized ? "minimize" : "activate", id: only.id };
}

/** Только Shift + правая кнопка на программе. Shift+F10 и клавиша меню остаются меню. */
export function appContextAction(e: Pick<MouseEvent, "button" | "shiftKey" | "ctrlKey" | "altKey" | "metaKey">): "launch" | "menu" {
  return e.button === 2 && e.shiftKey && !e.ctrlKey && !e.altKey && !e.metaKey ? "launch" : "menu";
}

/** Win+цифра: следующее окно программы по кругу. */
export function numberAction({ windows }: Pick<Group, "windows">): Action {
  const front = windows.findIndex((w) => w.active && !w.minimized);
  if (windows.length < 2 || front < 0) return windows.length > 1 ? { do: "activate", id: windows[0].id } : clickAction({ windows });
  return { do: "activate", id: windows[(front + 1) % windows.length].id };
}

/** Средняя кнопка никогда не закрывает несколько окон сразу. */
export function middleAction({ windows }: Pick<Group, "windows">, closes: boolean): Action {
  if (!closes || windows.length === 0) return { do: "launch" };
  const front = windows.length === 1 ? windows[0] : windows.find((w) => w.active);
  return front ? { do: "close", id: front.id } : { do: "choose" };
}

export function move<T>(list: T[], from: number, to: number): T[] {
  const next = [...list];
  next.splice(to, 0, ...next.splice(from, 1));
  return next;
}

/** Имя для подписи: из закрепления, из списка программ или из файла. */
export function nameOf(group: Pick<Group, "pin" | "app" | "exe" | "windows">, names: Map<string, string>): string {
  return group.pin?.name || names.get(lower(group.app)) || group.windows[0]?.name || (group.exe.split("\\").pop() ?? "").replace(/\.exe$/i, "") || "Программа";
}

type TrayIcon = { key: string; legacyKey?: string | null; aliasKey?: string | null; promoted: boolean };

/** A new explicit preference always overrides a legacy key and Windows. */
export function isShown(icon: TrayIcon, shown: string[], hidden: string[]) {
  // An authoritative GUID choice must win over an older path preference,
  // even when an ambiguous path later becomes unique again.
  for (const key of [icon.key, icon.aliasKey, icon.legacyKey]) {
    if (!key) continue;
    if (hidden.includes(key)) return false;
    if (shown.includes(key)) return true;
  }
  return icon.promoted;
}

/** Недели месяца с понедельника; чужие дни — `null`. */
export function monthDays(year: number, month: number): (number | null)[] {
  const before = (new Date(year, month, 1).getDay() + 6) % 7;
  const days = new Date(year, month + 1, 0).getDate();
  const cells = [...Array<null>(before).fill(null), ...Array.from({ length: days }, (_, i) => i + 1)];
  while (cells.length % 7) cells.push(null);
  return cells;
}


/** The second native click is DBLCLK + UP, not a second click plus DBLCLK. */
export const trayClickKind = (detail: number): "left" | "double" =>
  detail > 0 && detail % 2 === 0 ? "double" : "left";
