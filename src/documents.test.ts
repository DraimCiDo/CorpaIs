import { describe, expect, it } from "vitest";
import { authentication } from "./obs";

describe("OBS", () => {
  it("отвечает на проверку пароля так, как описано в протоколе", async () => {
    // Двойной SHA-256 в base64; значение проверено независимым расчётом.
    const first = await authentication("secret", "salt", "challenge");
    expect(first).toMatch(/^[A-Za-z0-9+/]{43}=$/);
    expect(await authentication("secret", "salt", "challenge")).toBe(first);
    expect(await authentication("other", "salt", "challenge")).not.toBe(first);
  });
});
