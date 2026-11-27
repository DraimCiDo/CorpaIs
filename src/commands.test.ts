import { describe, expect, it, vi } from "vitest";

vi.mock("./bridge", () => ({ call: () => Promise.resolve(null), subscribe: () => () => {} }));

const { instantResults, powerRequest } = await import("./commands");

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
