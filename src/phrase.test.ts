import { describe, expect, it } from "vitest";
import { parseReminder, parseTimer } from "./phrase";

// Пятница, 27 ноября 2026, 12:00.
const now = new Date(2026, 10, 27, 12, 0);

const read = (phrase: string) => {
  const r = parseReminder(phrase, now);
  if (!r) return null;
  const d = new Date(r.at);
  const pad = (n: number) => String(n).padStart(2, "0");
  return [r.text, `${d.getDate()}.${d.getMonth() + 1}.${d.getFullYear()} ${pad(d.getHours())}:${pad(d.getMinutes())}`, r.days];
};

describe("таймер", () => {
  it("понимает единицы и подпись", () => {
    expect(parseTimer("таймер 30 мин отчёт")).toEqual({ seconds: 1800, label: "отчёт" });
    expect(parseTimer("timer 1 ч 30 мин")).toEqual({ seconds: 5400, label: "" });
    expect(parseTimer("таймер 10")).toEqual({ seconds: 600, label: "" });
    expect(parseTimer("таймер 90 сек чай")).toEqual({ seconds: 90, label: "чай" });
  });
  it("не принимает не таймер", () => {
    expect(parseTimer("таймер")).toBeNull();
    expect(parseTimer("таймер скоро")).toBeNull();
    expect(parseTimer("таймер 0")).toBeNull();
  });
});

describe("напоминание", () => {
  it("завтра в 9", () => {
    expect(read("напомни позвонить маме завтра в 9")).toEqual(["позвонить маме", "28.11.2026 09:00", []]);
  });
  it("прошедшее время переносится на завтра", () => {
    expect(read("обед в 11")).toEqual(["обед", "28.11.2026 11:00", []]);
    expect(read("ужин в 7 вечера")).toEqual(["ужин", "27.11.2026 19:00", []]);
  });
  it("через промежуток", () => {
    expect(read("выключить плиту через 20 минут")).toEqual(["выключить плиту", "27.11.2026 12:20", []]);
    expect(read("через полчаса чай")).toEqual(["чай", "27.11.2026 12:30", []]);
    expect(read("через час")).toEqual(["Напоминание", "27.11.2026 13:00", []]);
  });
  it("дата с месяцем, прошедшая уходит на следующий год", () => {
    expect(read("сдать отчёт 19 ноября в 16")).toEqual(["сдать отчёт", "19.11.2027 16:00", []]);
    expect(read("праздник 8 марта")).toEqual(["праздник", "8.3.2027 09:00", []]);
    expect(read("поход 3 мая в 10:30")).toEqual(["поход", "3.5.2027 10:30", []]);
  });
  it("повторы", () => {
    expect(read("таблетки каждый день в 23:00")).toEqual(["таблетки", "27.11.2026 23:00", [0, 1, 2, 3, 4, 5, 6]]);
    expect(read("зарядка по будням в 8")).toEqual(["зарядка", "30.11.2026 08:00", [1, 2, 3, 4, 5]]);
    expect(read("отчёт каждый понедельник и среду в 10")).toEqual(["отчёт", "30.11.2026 10:00", [1, 3]]);
  });
  it("день недели", () => {
    expect(read("баня в субботу в 18")).toEqual(["баня", "28.11.2026 18:00", []]);
    expect(read("встреча во вторник")).toEqual(["встреча", "1.12.2026 09:00", []]);
  });
  it("без времени не напоминание", () => {
    expect(read("купить хлеб")).toBeNull();
    expect(read("сделать в 25")).toBeNull();
  });
  it("понимает подсказки из пустого списка напоминаний", () => {
    const now = new Date(2026, 11, 27, 12, 0);
    expect(parseReminder("позвонить маме завтра в 9", now)).toMatchObject({ text: "позвонить маме", days: [] });
    expect(parseReminder("таблетки каждый день в 23:00", now)).toMatchObject({ text: "таблетки", days: [0, 1, 2, 3, 4, 5, 6] });
    expect(parseReminder("через 20 минут выключить плиту", now)).toMatchObject({ text: "выключить плиту", at: now.getTime() + 20 * 60_000 });
  });
});
