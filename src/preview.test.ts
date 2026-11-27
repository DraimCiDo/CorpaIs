import { describe, expect, it, vi } from "vitest";

vi.mock("./bridge", () => ({ call: () => Promise.resolve(null), subscribe: () => () => {} }));

const { previewWidth } = await import("./Preview");
const { DEFAULTS } = await import("./settings");

describe("предпросмотр", () => {
  it("растёт вместе с тем, что показывает пилюля", () => {
    const bare = previewWidth(DEFAULTS, false, false);
    expect(previewWidth({ ...DEFAULTS, character: "cat" }, false, false)).toBe(bare + 40);
    expect(previewWidth({ ...DEFAULTS, seconds: true }, true, true)).toBeGreaterThan(bare + 60);
  });
});
