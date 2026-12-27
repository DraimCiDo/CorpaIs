import { expect, it, vi } from "vitest";

vi.mock("./bridge", () => ({ call: () => Promise.resolve(null), subscribe: () => () => {} }));

const { matches } = await import("./window/controls");
const { isVivid } = await import("./wave");

it("поиск настроек не смотрит на регистр, «ё» и порядок слов", () => {
  expect(matches("ГИРЛЯНДА", "Гирлянда")).toBe(true);
  expect(matches("заряд мыши", "Заряд", "мыши и наушников")).toBe(true);
  expect(matches("темная", "Тёмная тема")).toBe(true);
  expect(matches("погода", "Часы", undefined)).toBe(false);
});

it("серая обложка не красит окно", () => {
  expect(isVivid("rgb(201, 194, 187)")).toBe(false);
  expect(isVivid("rgb(221, 106, 82)")).toBe(true);
  expect(isVivid("")).toBe(false);
});
