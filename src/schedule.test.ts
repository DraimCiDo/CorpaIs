import { describe, expect, it } from "vitest";
import * as s from "./schedule";

describe("таймер", () => {
  it("пауза сохраняет остаток", () => {
    let state = s.startTimer(s.emptySchedule, { seconds: 60, label: "чай" }, 0);
    state = s.toggleTimer(state, 20_000);
    expect(s.timeLeft(state.timer!, 999_000)).toBe(40_000);
    state = s.toggleTimer(state, 100_000);
    expect(state.timer!.endsAt).toBe(140_000);
  });
  it("по окончании даёт карточку, «Ещё раз» запускает заново", () => {
    let state = s.startTimer(s.emptySchedule, { seconds: 60, label: "чай" }, 0);
    expect(s.tick(state, 59_999)).toBe(state);
    state = s.tick(state, 60_000);
    expect(state.timer).toBeNull();
    expect(state.alerts).toHaveLength(1);
    state = s.repeatAlert(state, 70_000);
    expect(state.alerts).toHaveLength(0);
    expect(state.timer!.endsAt).toBe(130_000);
  });
});

describe("напоминания", () => {
  it("разовое уходит, повторяющееся переносится вперёд без накопления", () => {
    const day = 86_400_000;
    const start = new Date(2026, 10, 20, 9, 0).getTime();
    let state = s.addReminder(s.emptySchedule, { text: "раз", at: start, days: [] }, 1);
    state = s.addReminder(state, { text: "каждый день", at: start, days: [0, 1, 2, 3, 4, 5, 6] }, 2);
    state = s.tick(state, start + 3 * day + 1000);
    expect(state.alerts.map((a) => a.kind === "reminder" && a.text)).toEqual(["раз", "каждый день"]);
    expect(state.reminders).toEqual([{ text: "каждый день", at: start + 4 * day, days: [0, 1, 2, 3, 4, 5, 6], id: 2 }]);
  });
  it("показывает остаток", () => {
    expect(s.countdown(1_499_000)).toBe("24:59");
    expect(s.countdown(3_600_000)).toBe("1:00:00");
  });
});
