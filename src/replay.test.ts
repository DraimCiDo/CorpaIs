import { describe, expect, it } from "vitest";
import { clock, moveEdge } from "./replay";

describe("обрезка повтора", () => {
  it("показывает время", () => {
    expect(clock(0)).toBe("0:00");
    expect(clock(75.9)).toBe("1:15");
  });
  it("не даёт границам сойтись или выйти за клип", () => {
    const range = { from: 10, to: 20 };
    expect(moveEdge(range, "from", 25, 60)).toEqual({ from: 19, to: 20 });
    expect(moveEdge(range, "to", 5, 60)).toEqual({ from: 10, to: 11 });
    expect(moveEdge(range, "to", 90, 60)).toEqual({ from: 10, to: 60 });
    expect(moveEdge({ from: 0, to: 0.5 }, "from", 0.4, 0.5)).toEqual({ from: 0, to: 0.5 });
  });
});
