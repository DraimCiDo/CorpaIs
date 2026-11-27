import { describe, expect, it } from "vitest";
import { pickSource } from "./sites";

describe("что открыть на вкладке «Чат»", () => {
  it("без ключа сразу бесплатный сайт, с ключом — свой чат", () => {
    expect(pickSource(null, false)).toBe("gemini");
    expect(pickSource(null, true)).toBe("own");
  });
  it("помнит выбор и не верит мусору", () => {
    expect(pickSource("deepseek", true)).toBe("deepseek");
    expect(pickSource("own", false)).toBe("own");
    expect(pickSource("bing", false)).toBe("gemini");
    expect(pickSource("perplexity", false)).toBe("perplexity");
  });
});
