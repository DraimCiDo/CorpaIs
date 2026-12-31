// A slow disk scan must not block app hits or queue work for every discarded keystroke.
export function latestLane() {
  let running = false;
  let next: (() => Promise<void>) | undefined;
  const drain = async () => {
    running = true;
    try {
      while (next) {
        const job = next;
        next = undefined;
        await job();
      }
    } finally { running = false; }
  };
  return (job: () => Promise<void>) => {
    next = job;
    if (!running) void drain();
  };
}

export type SearchLane = ReturnType<typeof latestLane>;

export function scheduleSource<T>(lane: SearchLane, delay: number, signal: AbortSignal, read: () => Promise<T>, show: (value: T) => void, fail: (message: string) => void) {
  const timer = setTimeout(() => lane(async () => {
    if (signal.aborted) return;
    try {
      const value = await read();
      if (!signal.aborted) show(value);
    } catch (e) {
      if (!signal.aborted) fail(String(e));
    }
  }), delay);
  signal.addEventListener("abort", () => clearTimeout(timer), { once: true });
}

export type Source = "apps" | "files";

type Ranked = { target?: string; title: string; rank?: number; source?: Source; gameUrl?: string };

// Compare real destinations, never just display names. Old Epic shortcuts sometimes
// use only the artifact name instead of namespace:catalog:artifact.
function gameId(raw?: string): string[] | null {
  const steam = raw?.match(/^steam:\/\/(?:rungameid|run)\/([1-9][0-9]{0,9})\/?$/i);
  if (steam && Number(steam[1]) <= 0xffffffff) return ["steam", steam[1]];
  if (!raw?.startsWith("com.epicgames.launcher://apps/")) return null;
  try {
    const url = new URL(raw);
    if (url.hash || url.searchParams.get("action") !== "launch" ||
      url.searchParams.getAll("action").length !== 1 || url.searchParams.getAll("silent").length > 1 ||
      [...url.searchParams].some(([k, v]) => k !== "action" && (k !== "silent" || v !== "true"))) return null;
    const ids = decodeURIComponent(url.pathname.slice(1)).split(":");
    return (ids.length === 1 || ids.length === 3) && ids.every((id) => /^[A-Za-z0-9._~-]{1,128}$/.test(id) && id !== "." && id !== "..") ? ["epic", ...ids] : null;
  } catch { return null; }
}

const sameGame = (a: string[], b: string[]) => a[0] === b[0] && (a.length === b.length
  ? a.every((part, i) => part === b[i])
  : a[a.length - 1] === b[b.length - 1]);

export function mergeHits<T extends Ranked>(apps: T[], files: T[]): T[] {
  const games = apps.map((r) => gameId(r.gameUrl ?? r.target)).filter((id) => id !== null);
  const seen = new Set<string>();
  const entries = [...apps, ...files.filter((f) => {
    const id = gameId(f.gameUrl);
    // A legacy Epic artifact name can match more than one namespace; in that case preserve it.
    return !id || new Set(games.filter((app) => sameGame(id, app)).map((app) => JSON.stringify(app))).size !== 1;
  })].filter((r) => {
    if (!r.target || seen.has(r.target)) return false;
    seen.add(r.target);
    return true;
  });
  // Each source is already in deterministic relevance order from Rust. Stable
  // sort only interleaves them (the source is included in the score).
  return entries.sort((a, b) => (a.rank ?? Infinity) - (b.rank ?? Infinity));
}
