import { describe, expect, it } from "vitest";
import { enabled, pickModel, pickService } from "./services";

const CHATS = ["island", "chatgpt", "deepseek"];

describe("ИИ на вкладке «Чат»", () => {
  it("показывает включённые по порядку, а «Остров» — всегда", () => {
    expect(enabled(CHATS).map((s) => s.id)).toEqual(CHATS);
    expect(enabled(["deepseek", "нет такого"]).map((s) => s.id)).toEqual(["island", "deepseek"]);
  });
  it("помнит выбор, но не открывает выключенное и сайты из прежних версий", () => {
    expect(pickService("deepseek", CHATS)).toBe("deepseek");
    expect(pickService("gemini", CHATS)).toBe("island");
    expect(pickService("own", CHATS)).toBe("island");
    expect(pickService(null, CHATS)).toBe("island");
  });
  it("берёт из списка сервиса модель для разговора", () => {
    expect(pickModel(["a", "gpt-5-mini"], "", ["gpt-5-mini"])).toBe("gpt-5-mini");
    expect(pickModel(["a", "b"], "b", ["a"])).toBe("b");
    expect(pickModel(["text-embedding-3", "whisper-1", "gpt-9"], "", ["gpt-5-mini"])).toBe("gpt-9");
    expect(pickModel([], "", ["x"])).toBe("x");
  });
});
