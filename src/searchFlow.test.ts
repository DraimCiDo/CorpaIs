import { afterEach, expect, it, vi } from "vitest";
import { selectedIndex } from "./useResultSelection";
import { latestLane, mergeHits, scheduleSource } from "./searchFlow";

const game = "com.epicgames.launcher://apps/ns%3Aitem%3AFortnite?action=launch&silent=true";
type Hit = { title: string; target: string; rank: number; gameUrl?: string };
const app: Hit = { title: "Fortnite", target: game, rank: 4 };
const tools = { title: "Tools for UWP Apps", target: "shell:AppsFolder\\tools", rank: 8 };
const folder = { title: "Forest", target: "C:\\work\\Forest", rank: 6 };
const link = { title: "Fortnite.url", target: "C:\\Desktop\\Fortnite.url", rank: 5 };
const legacy = "com.epicgames.launcher://apps/Fortnite?action=launch";
afterEach(() => vi.useRealTimers());

it("orders by title relevance across sources; removes only a matching Epic shortcut", () => {
  for (const gameUrl of [game, legacy]) {
    expect(mergeHits([app, tools], [folder, { ...link, gameUrl }])).toEqual([app, folder, tools]);
  }
  expect(mergeHits([tools], [folder, link])).toEqual([link, folder, tools]);
  expect(mergeHits([app], [link])).toEqual([app, link]); // unrelated .url with same title stays
  expect(mergeHits([app], [{ ...link, gameUrl: game.replace("item", "other") }])).toHaveLength(2);
  expect(mergeHits([app], [{ ...link, gameUrl: game.replace("action=launch", "action=other") }])).toHaveLength(2);
  for (const suffix of ["&args=-safe", "&silent=false", "#custom", "&action=other"]) {
    expect(mergeHits([app], [{ ...link, gameUrl: game + suffix }])).toHaveLength(2);
  }
  expect(mergeHits([app, { ...app, target: game.replace("ns", "another") }], [{ ...link, gameUrl: legacy }])).toHaveLength(3);
  expect(mergeHits([app], [link, { ...folder, target: "C:\\other\\Forest" }, folder])).toHaveLength(4);
});

it("renders apps without waiting for files, skips superseded reads and stale replies", async () => {
  vi.useFakeTimers();
  let resolve!: (v: string) => void;
  const stale = new Promise<string>((done) => { resolve = done; });
  const slow = latestLane(), fast = latestLane(), seen: string[] = [];
  const fail = vi.fn(), skipped = vi.fn(async () => "stale");
  const a = new AbortController(), b = new AbortController(), c = new AbortController();
  const show = (value: string) => seen.push(value);
  scheduleSource(slow, 0, a.signal, () => stale, show, fail);
  scheduleSource(fast, 0, a.signal, async () => "For apps", show, fail);
  await vi.advanceTimersByTimeAsync(1);
  expect(seen).toEqual(["For apps"]);
  a.abort();
  scheduleSource(slow, 0, b.signal, skipped, show, fail);
  await vi.advanceTimersByTimeAsync(1);
  b.abort();
  scheduleSource(slow, 0, c.signal, async () => "Forntite files", show, fail);
  scheduleSource(fast, 0, c.signal, async () => "Forntite apps", show, fail);
  await vi.advanceTimersByTimeAsync(1);
  expect(seen).toEqual(["For apps", "Forntite apps"]);
  resolve("For files");
  await vi.advanceTimersByTimeAsync(1);
  expect(seen).toEqual(["For apps", "Forntite apps", "Forntite files"]);
  expect(skipped).not.toHaveBeenCalled();
  expect(fail).not.toHaveBeenCalled();
});

it("does not issue a disk query for a keystroke aborted during debounce", async () => {
  vi.useFakeTimers();
  const a = new AbortController(), read = vi.fn(async () => "file");
  scheduleSource(latestLane(), 35, a.signal, read, vi.fn(), vi.fn());
  a.abort();
  await vi.advanceTimersByTimeAsync(35);
  expect(read).not.toHaveBeenCalled();
});


it("keeps a manually selected app when files arrive ahead; a removed hit cannot activate another row", () => {
  const app = { id: "game" }, exactFile = { id: "/exact" }, link = { id: "/desktop/link" };
  const pick = { key: "For", id: app.id };
  expect(selectedIndex([app], "For", pick)).toBe(0);
  expect(selectedIndex([exactFile, app], "For", pick)).toBe(1);
  expect(selectedIndex([app], "For", { key: "For", id: link.id })).toBe(-1);
  expect(selectedIndex([exactFile, app], "Fort", pick)).toBe(0);
  expect(selectedIndex([], "Fort", null)).toBe(-1);
});

it("collapses confirmed Steam app and shortcut only in mixed results", () => {
  const uri = "steam://rungameid/1422450";
  const game: Hit = { title: "Deadlock", target: uri, rank: 4 };
  const file = { title: "Deadlock.url", target: "C:\\Desktop\\Deadlock.url", rank: 5 };
  const shell = { ...game, target: "shell:AppsFolder\\opaque", gameUrl: uri };
  for (const app of [game, shell]) {
    for (const alias of [uri, "steam://run/1422450/"]) {
      expect(mergeHits([app], [{ ...file, gameUrl: alias }])).toEqual([app]);
    }
    for (const other of [undefined, "steam://run/1422451", "steam://run/1422450/-safe", uri + "?x=y", "steam://store/1422450", "com.epicgames.launcher://apps/1422450?action=launch"]) {
      expect(mergeHits([app], [{ ...file, gameUrl: other }])).toHaveLength(2);
    }
  }
  expect(mergeHits([], [{ ...file, gameUrl: uri }])).toHaveLength(1);
  expect(mergeHits([{ ...game, target: "shell:AppsFolder\\unverified" }], [{ ...file, gameUrl: uri }])).toHaveLength(2);
});
