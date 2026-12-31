import { expect, it, vi } from "vitest";
const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("../bridge", () => ({ call: invoke }));
import { appIcon, iconSource } from "./AppIcon";

it("keeps the canonical game ID for a catalog result and the Shell identity only as fallback", async () => {
  const epic = "com.epicgames.launcher://apps/ns%3Agame%3Aartifact?action=launch&silent=true";
  const steam = "steam://rungameid/100";
  expect(iconSource(epic)).toEqual(["", epic]);
  expect(iconSource("shell:AppsFolder\\opaque", steam)).toEqual(["opaque", steam]);
  expect(iconSource("shell:AppsFolder\\opaque", "https://external.test/logo")).toEqual(["opaque", ""]);
  invoke.mockResolvedValue("data:image/png;base64,test");
  const source = iconSource("shell:AppsFolder\\opaque", steam);
  await Promise.all([appIcon(...source), appIcon(...source)]);
  expect(invoke).toHaveBeenCalledTimes(1);
  expect(invoke).toHaveBeenCalledWith("dock_icon", { app: "opaque", exe: steam, window: 0 });
});

it("does not permanently cache a missing game icon or substitute another game's logo", async () => {
  vi.useFakeTimers();
  try {
    invoke.mockReset().mockResolvedValueOnce(null).mockResolvedValueOnce("other").mockResolvedValueOnce("now-present");
    expect(await appIcon("", "steam://rungameid/123")).toBeNull();
    expect(await appIcon("", "steam://rungameid/124")).toBe("other");
    expect(await appIcon("", "steam://rungameid/123")).toBeNull();
    vi.advanceTimersByTime(11_000);
    expect(await appIcon("", "steam://rungameid/123")).toBe("now-present");
    expect(invoke).toHaveBeenCalledTimes(3);
  } finally { vi.useRealTimers(); }
});
