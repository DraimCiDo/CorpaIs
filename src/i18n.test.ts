import { afterEach, describe, expect, it, vi } from "vitest";
import { language, locale, normalizeLanguage, setLanguage, subscribeLanguage, tr } from "./i18n";

afterEach(() => setLanguage("ru"));
describe("app interface locale", () => {
  it("defaults old or unsupported settings to Russian", () => {
    expect(normalizeLanguage(undefined)).toBe("ru");
    expect(normalizeLanguage("fr")).toBe("ru");
    expect(language()).toBe("ru");
    expect(tr("Русский", "English")).toBe("Русский");
  });
  it("notifies each window view only on a real language change", () => {
    const notify = vi.fn();
    const stop = subscribeLanguage(notify);
    setLanguage("en");
    expect(locale()).toBe("en-US");
    expect(tr("Настройки", "Settings")).toBe("Settings");
    setLanguage("en");
    expect(notify).toHaveBeenCalledTimes(1);
    stop();
    setLanguage("ru");
    expect(locale()).toBe("ru-RU");
    expect(notify).toHaveBeenCalledTimes(1);
  });
  it("returns user content unchanged when interpolated", () => {
    setLanguage("en");
    const file = "C:\\Документы\\Папка.txt";
    expect(tr(`Открыть ${file}`, `Open ${file}`)).toBe("Open " + file);
  });
});
