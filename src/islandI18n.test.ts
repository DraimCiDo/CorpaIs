import { afterEach, describe, expect, it, vi } from "vitest";
import { setLanguage } from "./i18n";
import { localizeLabels } from "./islandI18n";
vi.mock("./bridge", () => ({ call: vi.fn(async () => null), subscribe: () => () => {} }));
const { allCommands, instantResults } = await import("./commands");
import { TABS } from "./tabs/list";
import { parseReminder } from "./phrase";
import { bytes } from "./format";

const actions = { openTab: () => {} };
afterEach(() => setLanguage("ru"));
describe("island language", () => {
  it("switches static labels and display formatting without mutating stable IDs", () => {
    const ids = TABS.map((t) => t.id);
    const tuple = localizeLabels(["id", "Русский"], [[1,"Русский","English"]]);
    expect(tuple[1]).toBe("Русский");
    setLanguage("en");
    expect(tuple[0]).toBe("id");
    expect(tuple[1]).toBe("English");
    expect(TABS.find((t) => t.id === "controls")?.label).toBe("Controls");
    expect(TABS.map((t) => t.id)).toEqual(ids);
    expect(bytes(1.5 * 1024 * 1024)).toBe("1.5 MB");
    setLanguage("ru");
    expect(tuple[1]).toBe("Русский");
    expect(bytes(1.5 * 1024 * 1024)).toBe("1,5 МБ");
  });
  it("searches internal commands by both languages regardless of current locale", () => {
    for (const locale of ["ru", "en"] as const) {
      setLanguage(locale);
      for (const q of ["скриншот области", "region screenshot"]) {
        expect(instantResults(q, actions).find((r) => r.id === "snip")?.title).toBe(locale === "en" ? "Region screenshot" : "Скриншот области");
      }
      expect(allCommands(actions).some((r) => r.id === "tab-controls")).toBe(true);
    }
  });
  it("can use translated reminder examples without changing the note text", () => {
    const now = new Date(2026, 11, 31, 16, 0);
    expect(parseReminder("call mom tomorrow at 9", now)).toEqual({ text:"call mom", at:new Date(2027,0,1,9,0).getTime(), days:[] });
    expect(parseReminder("medicine every day at 23:00", now)).toEqual({ text:"medicine", at:new Date(2026,11,31,23,0).getTime(), days:[0,1,2,3,4,5,6] });
    expect(parseReminder("turn off the stove in 20 minutes", now)).toEqual({ text:"turn off the stove", at:now.getTime()+20*60_000, days:[] });
  });
});
