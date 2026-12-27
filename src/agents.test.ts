import { describe, expect, it } from "vitest";
import { AgentEvent, answersReply, askTitle, expire, foremost, nextExpiry, record } from "./agents";

const event = (state: AgentEvent["state"], session = "a"): AgentEvent => ({ agent: "claude", state, session, project: "shop", message: "" });

describe("ИИ-агенты", () => {
  it("показывает того, кто ждёт человека, даже если другой отозвался позже", () => {
    let sessions = record({}, event("waiting", "a"), 0);
    sessions = record(sessions, event("working", "b"), 10);
    expect(foremost(sessions)?.session).toBe("a");
    sessions = record(sessions, event("ended", "a"), 20);
    expect(foremost(sessions)?.session).toBe("b");
  });
  it("«готово» скоро исчезает", () => {
    const sessions = record({}, event("done"), 0);
    expect(nextExpiry(sessions, 5_000)).toBe(15_000);
    expect(expire(sessions, 19_000)).toBe(sessions);
    expect(foremost(expire(sessions, 20_000))).toBeNull();
  });
  it("называет, что агент хочет сделать", () => {
    expect(askTitle({ agent: "claude", tool: "Bash", questions: [] })).toBe("Claude хочет выполнить команду");
    expect(askTitle({ agent: "codex", tool: "apply_patch", questions: [] })).toBe("Codex хочет изменить файл");
    expect(askTitle({ agent: "opencode", tool: "mcp__x", questions: [] })).toBe("opencode просит разрешения");
  });
  it("ответ отправляется, только когда выбраны все", () => {
    const options = [{ label: "main", description: "" }, { label: "dev", description: "" }];
    const questions = [{ text: "1", multiple: true, options }, { text: "2", multiple: false, options }];
    expect(answersReply(questions, [[0, 1]])).toBeNull();
    expect(answersReply(questions, [[0, 1], [1]])).toEqual({ choice: "answers", answers: ["main, dev", "dev"] });
  });
});
