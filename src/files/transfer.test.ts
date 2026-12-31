import { expect, test } from "vitest";
import { Way, isBusy, lasts, looksLikeCode, said } from "./transfer";

const way = (more: Partial<Way>): Way => ({ id: 1, sends: true, name: "а", code: null, stage: "goes", straight: true, done: 512, total: 1024, speed: null, left: null, people: 1, trouble: null, made: [], ...more });

test("ход передачи сказан словами", () => {
  expect(said(way({ speed: 1024, left: 600, straight: false, people: 2 }))).toMatch(/из .* · .*\/с · осталось 10 мин · забирают: 2 · через посредника/);
  expect(said(way({}))).not.toMatch(/·/);
  expect(said(way({ stage: "failed", trouble: "Код неверный" }))).toBe("Код неверный");
  expect(said(way({ stage: "starts", trouble: "Этот компьютер не в сети" }))).toContain("не в сети");
});
test("ожидание не считается работой", () => {
  expect([way({ stage: "waits" }), way({ stage: "goes" }), way({ stage: "done" })].map(isBusy)).toEqual([false, true, false]);
});
test("время и код", () => {
  expect([lasts(5), lasts(3700)]).toEqual(["меньше минуты", "1 ч 2 мин"]);
  expect(["7K2M-9QXD-4TRB-HW3E", "вот код 7k2m 9qxd 4trb hw3e", "7K2M"].map(looksLikeCode)).toEqual([true, true, false]);
});
