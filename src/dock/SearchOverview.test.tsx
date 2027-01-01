import { afterEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { setLanguage } from "../i18n";
import type { Pin } from "./groups";
vi.mock("../bridge", () => ({ call: vi.fn() }));
import { pinnedSearchResult, SearchOverview } from "./SearchOverview";

function pin(target: string, name = target): Pin { return { target, name, app: "", exe: "" }; }
const favorites = [pin("C:\\Apps\\One.exe", "One"), ...Array.from({ length: 10 }, (_, i) => pin(`C:\\Apps\\F${i}.exe`, `Favorite ${i}`))];
const recent = [{ name: "One", path: "C:\\Apps\\One.exe", time: 1 }, { name: "Other", path: "C:\\Other\\One.exe", time: 1 }];

function overview(showRecent: boolean, pins = favorites) {
  return renderToStaticMarkup(<SearchOverview pins={pins} recent={recent} showRecent={showRecent}
    renderPin={(p) => <span key={p.target}>{p.name}</span>} renderRecent={(f) => <span key={f.path}>{f.name}</span>} />);
}

afterEach(() => setLanguage("ru"));
describe("independent Search favorites", () => {
  it("shows all explicit Search favorites, not Start/dock pins, even with recent items", () => {
    const html = overview(true);
    expect(html).toContain("Закреплено в Поиске");
    expect(html).toContain("Недавно открытые");
    expect(html).toContain("Favorite 9");
    expect(html).toContain("Other");
    expect(html.match(/>One</g)).toHaveLength(1);
    expect(overview(true, [])).not.toContain("Закреплено в Поиске");
  });
  it("hiding Recent does not hide explicit Search favorites", () => {
    setLanguage("en");
    const html = overview(false);
    expect(html).toContain("Pinned in Search");
    expect(html).toContain("Favorite 9");
    expect(html).not.toContain("Recently opened");
    expect(overview(false, [])).toBe("");
  });
  it("marks only the existing actual app hit, not a same-name path or file hit", () => {
    expect(pinnedSearchResult(favorites, { source: "apps", target: "C:\\Apps\\One.exe" })).toBe(true);
    expect(pinnedSearchResult(favorites, { source: "apps", target: "C:\\Other\\One.exe" })).toBe(false);
    expect(pinnedSearchResult(favorites, { source: "files", target: "C:\\Apps\\One.exe" })).toBe(false);
    expect(pinnedSearchResult(favorites, { source: undefined, target: undefined })).toBe(false);
  });
});
