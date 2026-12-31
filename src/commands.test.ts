import { describe, expect, it, vi } from "vitest";

const { bridgeCall } = vi.hoisted(() => ({ bridgeCall: vi.fn(async (..._args: unknown[]): Promise<unknown> => null) }));
vi.mock("./bridge", () => ({ call: bridgeCall, subscribe: () => () => {} }));

const { instantResults, powerRequest, searchSource } = await import("./commands");

const ids = (query: string) => instantResults(query, { openTab: () => {} }).map((r) => r.id);

describe("командная строка", () => {
  it("разбирает выключение и перезагрузку", () => {
    expect(powerRequest("выключи компьютер через 30 минут")).toEqual({ action: "shutdown", seconds: 1800 });
    expect(powerRequest("перезагрузка через час")).toEqual({ action: "restart", seconds: 3600 });
    expect(powerRequest("shutdown")).toEqual({ action: "shutdown", seconds: 0 });
    expect(powerRequest("выключить свет")).toBeNull();
  });
  it("выбирает подходящий ответ", () => {
    expect(ids("2+2")).toEqual(["calc"]);
    expect(ids("таймер 5")).toContain("timer");
    expect(ids("напомни чай через 5 минут")).toEqual(["reminder"]);
    expect(ids("qr привет")).toEqual(["qr"]);
    expect(ids("> ipconfig")).toEqual(["cmd"]);
    expect(ids("заблок")).toEqual(["lock"]);
  });
  it("понимает яркость", () => {
    expect(ids("яркость 50")).toContain("brightness");
    expect(ids("яркость 150")).not.toContain("brightness");
  });
  it("выключение требует подтверждения", () => {
    expect(instantResults("shutdown", { openTab: () => {} })[0].confirm).toBe(true);
  });
});

it("Dead from either search bar: one Steam result, Enter launches the AppID and file-only view still opens its shortcut", async () => {
  const { mergeHits } = await import("./searchFlow");
  const { selectedIndex } = await import("./useResultSelection");
  const steam = "steam://rungameid/1422450";
  for (const target of [steam, "shell:AppsFolder\\opaque-start-menu-id"]) {
    bridgeCall.mockReset();
    bridgeCall.mockResolvedValueOnce([{ name: "Deadlock", target, rank: 4, game_url: target === steam ? undefined : steam }])
      .mockResolvedValueOnce([{ name: "Deadlock.url", target: "C:\\Desktop\\Deadlock.url", rank: 5, game_url: steam }]);
    const apps = await searchSource("apps", "Dead", 6), files = await searchSource("files", "Dead", 6);
    const rows = mergeHits(apps, files);
    expect(rows.map(r => [r.title, r.hint])).toEqual([["Deadlock", "Игра · Steam"]]);
    await rows[selectedIndex(rows, "Dead", null)].run({admin: false, folder: false});
    expect(bridgeCall).toHaveBeenLastCalledWith("open_target", { target: steam, admin: false });
    await files[0].run({admin: false, folder: true});
    expect(bridgeCall).toHaveBeenLastCalledWith("reveal", {path: files[0].target});
  }
});
