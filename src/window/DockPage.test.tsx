import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, expect, it, vi } from "vitest";
import { setLanguage } from "../i18n";
import { DEFAULTS, type DockSettings } from "../settings";
import { DockPage, DockStartPage, DockStartLayoutPage, DockSearchPage, DockSwitcherPage } from "./DockPage";
import { Query } from "./controls";

vi.mock("../bridge", () => ({ call: vi.fn(), subscribe: vi.fn() }));

const props = (dock: Partial<DockSettings> = {}) => ({
  settings: { ...DEFAULTS, dock: { ...DEFAULTS.dock, ...dock } },
  save: vi.fn(), peek: vi.fn(), go: vi.fn(), onError: vi.fn(),
});

afterEach(() => setLanguage("ru"));

it("moves existing controls to exactly one Windows settings page in both languages", () => {
  for (const language of ["ru", "en"] as const) {
    setLanguage(language);
    const data = props({ altTab: true });
    const pages = [DockPage, DockStartPage, DockStartLayoutPage, DockSearchPage, DockSwitcherPage].map((Page) => renderToStaticMarkup(<Page {...data} />));
    const label = (ru: string, en: string) => language === "ru" ? ru : en;
    const names = [label("Своя панель задач", "Custom taskbar"), label("Кнопка «Пуск»", "Start button"), label("Названия под значками", "Names under icons"), label("Кнопка «Поиск»", "Search button"), label("Свой Alt+Tab", "Custom Alt+Tab")];
    names.forEach((name, i) => {
      const exact = `aria-label="${name}"`;
      expect(pages.map((html) => html.includes(exact))).toEqual(names.map((_, at) => at === i));
    });
    expect(pages[4]).toContain(label("Затемнение экрана", "Screen dimming"));
  }
});

it("keeps the existing native Start and Search restrictions without an empty layout page", () => {
  setLanguage("en");
  const data = props({ startOpens: "windows", searchOpens: "windows" });
  expect(renderToStaticMarkup(<DockStartLayoutPage {...data} />)).toContain("Windows Start is selected");
  expect(renderToStaticMarkup(<DockStartLayoutPage {...data} />)).not.toContain('aria-label="Names under icons"');
  expect(renderToStaticMarkup(<DockSearchPage {...data} />)).not.toContain('aria-label="Search width"');
});

it("finds moved settings in the new page using the existing search context", () => {
  setLanguage("en");
  const data = props();
  const result = renderToStaticMarkup(<Query.Provider value="Start icon size"><DockStartLayoutPage {...data} /></Query.Provider>);
  expect(result).toContain('aria-label="Start icon size"');
  expect(result).not.toContain('aria-label="Names under icons"');
});
