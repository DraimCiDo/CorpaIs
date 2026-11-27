import { describe, expect, it } from "vitest";
import * as t from "./text";

describe("раскладка", () => {
  it("переводит набранное латиницей", () => {
    // Запятая русской раскладки в латинской набирается как «?».
    expect(t.fixLayout("ghbdtn? vbh!")).toBe("привет, мир!");
  });
  it("переводит набранное кириллицей", () => {
    expect(t.fixLayout("руддщ цщкдв")).toBe("hello world");
  });
  it("не трогает правильные слова в смешанном тексте", () => {
    expect(t.fixLayout("ghbdtn! Этот текст набран")).toBe("привет! Этот текст набран");
  });
});

describe("регистр и пробелы", () => {
  it("делает заглавной каждое слово", () => {
    expect(t.titleCase("привет, МИР-труд")).toBe("Привет, Мир-Труд");
  });
  it("ставит регистр предложений", () => {
    expect(t.sentenceCase("ПРИВЕТ. как дела? НОРМ")).toBe("Привет. Как дела? Норм");
  });
  it("склеивает строки, но не абзацы", () => {
    expect(t.joinLines("раз\r\nдва\n\nтри")).toBe("раз два\n\nтри");
  });
  it("убирает лишние пробелы", () => {
    expect(t.squeezeSpaces("  а    б  \n  в ")).toBe("а б\nв");
  });
});

describe("кодирование", () => {
  it("транслитерирует", () => {
    expect(t.translit("Щука и Ёж")).toBe("Shchuka i Yozh");
  });
  it("Base64 понимает кириллицу и эмодзи", () => {
    expect(t.fromBase64(t.toBase64("Привет 👋"))).toBe("Привет 👋");
  });
  it("бросает ошибку на неверном JSON", () => {
    expect(() => t.jsonPretty("{")).toThrow();
  });
  it("считает слова и знаки", () => {
    expect(t.stats("из-за дождя\n👋")).toEqual({ characters: 13, withoutSpaces: 11, words: 2, lines: 2 });
  });
});
