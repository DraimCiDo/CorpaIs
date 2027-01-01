import { afterEach, describe, expect, it, vi } from "vitest";
import { answers, mock } from "./mock";
vi.mock("./bridge", () => ({ call: vi.fn(async () => null), subscribe: () => () => {} }));
const { DEFAULTS, current } = await import("./settings");
const { allCommands, instantResults } = await import("./commands");

const saved = answers.settings_get;
afterEach(() => {
  answers.settings_get = saved;
  // State used by search is intentionally shared between settings-dependent helpers.
  current().islandEnabled = true;
});

describe("independent Dynamic Island setting", () => {
  it("defaults on and a stale full snapshot cannot undo the dedicated switch or alter the dock", async () => {
    expect(DEFAULTS.islandEnabled).toBe(true);
    answers.settings_get = { ...DEFAULTS, dock: { ...DEFAULTS.dock, enabled: true } };
    const stale = answers.settings_get;
    await mock("settings_set_island_enabled", { enabled: false });
    expect(answers.settings_get).toMatchObject({ islandEnabled: false, dock: { enabled: true } });
    await mock("settings_save", { settings: stale });
    expect(answers.settings_get).toMatchObject({ islandEnabled: false, dock: { enabled: true } });
    await mock("settings_set_island_enabled", { enabled: true });
    expect(answers.settings_get).toMatchObject({ islandEnabled: true, dock: { enabled: true } });
  });
  it("removes invisible island tab commands while preserving useful system actions", () => {
    const actions = { openTab: vi.fn() };
    current().islandEnabled = false;
    expect(allCommands(actions).some((r) => r.id.startsWith("tab-"))).toBe(false);
    expect(allCommands(actions).some((r) => r.id === "snip")).toBe(true);
    expect(instantResults("controls", actions).some((r) => r.id === "tab-controls")).toBe(false);
    expect(instantResults("2+2", actions).some((r) => r.id === "calc")).toBe(true);
    current().islandEnabled = true;
    expect(allCommands(actions).some((r) => r.id === "tab-controls")).toBe(true);
  });
});
