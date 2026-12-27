import { describe, expect, it } from "vitest";
import { within } from "./usePoll";

describe("опрос", () => {
  it("не ждёт вечно команду, которая не отвечает", async () => {
    await expect(within(new Promise(() => {}), 20)).rejects.toThrow("Нет ответа");
    await expect(within(Promise.resolve(1), 20)).resolves.toBeUndefined();
  });
});
