import { setLanguage } from "../i18n";
import { TAGS, titleOf, kindOf } from "./model";
import { KINDS } from "./treemap";
import { describe, expect, it } from "vitest";
import { Entry, HOME, NONE, choose, crumbs, folderOf, freeName, go, isFar, join, jump, keep, nameOf, newPane, parentOf, restored, saved, shown, step, tidy, toEntry } from "./model";

const file = (name: string, size = 1, modified = 0): Entry => toEntry("C:\\d", [name, size, modified, 0]);
const dir = (name: string): Entry => toEntry("C:\\d", [name, 0, 0, 1]);
const names = (list: Entry[]) => list.map((e) => e.name);
const BY_NAME = { by: "name", down: false } as const;

describe("файлы", () => {
  it("понимает пути", () => {
    expect([tidy("c:"), tidy("C:/a/b/"), tidy('"D:\\x y"'), tidy("\\\\pc\\share\\")]).toEqual(["C:\\", "C:\\a\\b", "D:\\x y", "\\\\pc\\share"]);
    expect([parentOf("C:\\a\\b"), parentOf("C:\\a"), parentOf("C:\\"), parentOf("\\\\pc\\share"), parentOf("\\\\pc\\share\\a")]).toEqual(["C:\\a", "C:\\", HOME, HOME, "\\\\pc\\share"]);
    expect(crumbs("C:\\a\\b").map((c) => c.name)).toEqual(["C:", "a", "b"]);
    expect(crumbs("\\\\pc\\share\\a").map((c) => c.name)).toEqual(["\\\\pc\\share", "a"]);
    expect([join("C:\\", "a"), join("C:\\a", "b")]).toEqual(["C:\\a", "C:\\a\\b"]);
  });

  it("понимает адреса серверов", () => {
    expect([isFar("sftp://me@h/~"), isFar("FTP://h"), isFar("C:\\ftp"), isFar("http://h")]).toEqual([true, true, false, false]);
    expect([tidy(" sftp://h/a b/ "), tidy("sftp://h/"), tidy("ftp://h//")]).toEqual(["sftp://h/a b", "sftp://h/", "ftp://h/"]);
    expect(crumbs("sftp://me@h:2222/~/50%25").map((c) => [c.name, c.path])).toEqual([["h:2222", "sftp://me@h:2222/"], ["~", "sftp://me@h:2222/~"], ["50%", "sftp://me@h:2222/~/50%25"]]);
    expect([parentOf("ftp://h/a"), parentOf("ftp://h"), parentOf("sftp://h/")]).toEqual(["ftp://h", HOME, HOME]);
    expect([join("sftp://h/", "a"), join("ftp://h", "50% "), nameOf(join("ftp://h", "50% "))]).toEqual(["sftp://h/a", "ftp://h/50%25%20", "50% "]);
    expect(go(newPane("sftp://h/a"), "sftp://h/A").trail.length).toBe(2);
  });

  it("ставит папки вперёд, а числа по величине", () => {
    const all = [file("Файл 10"), file("файл 2"), dir("я"), { ...file("тайна"), hidden: true }];
    expect(names(shown(all, "", BY_NAME, false))).toEqual(["я", "файл 2", "Файл 10"]);
    expect(names(shown(all, "", { by: "name", down: true }, true))).toEqual(["я", "Файл 10", "файл 2", "тайна"]);
    expect(names(shown([file("a", 1), file("b", 5)], "", { by: "size", down: true }, false))).toEqual(["b", "a"]);
    expect(names(shown([file("Отчёт май.txt"), file("отчет.txt")], "май отчет", BY_NAME, false))).toEqual(["Отчёт май.txt"]);
  });

  it("выделяет, как в Проводнике", () => {
    const list = ["a", "b", "c", "d"].map((n) => file(n));
    const set = (c: typeof NONE) => [...c.set].map((p) => p.slice(-1)).join("");
    let c = choose(NONE, list, 1, {});
    c = choose(c, list, 3, { shift: true });
    expect(set(c)).toBe("bcd");
    c = choose(c, list, 0, { shift: true });
    expect(set(c)).toBe("ab");
    c = choose(c, list, 1, { ctrl: true });
    expect(set(c)).toBe("a");
    c = choose(c, list, 3, { ctrl: true });
    expect([set(c), set(keep(c, list.slice(1))), keep(c, list)]).toEqual(["ad", "d", c]);
  });

  it("находит имя по первым буквам", () => {
    const list = ["Аня", "Борис", "Боря", "Ёж"].map((n) => file(n));
    expect([jump(list, 0, "б"), jump(list, 1, "б"), jump(list, 2, "б"), jump(list, 0, "бор"), jump(list, 0, "е"), jump(list, 0, "я")]).toEqual([1, 2, 1, 1, 3, -1]);
    expect(freeName(["новая папка", "Новая папка (2)"], "Новая папка")).toBe("Новая папка (3)");
  });

  it("помнит пройденный путь и открытые вкладки", () => {
    let p = go(go(newPane(HOME), "C:\\"), "C:\\a");
    p = step(step(p, -1), -1);
    expect(folderOf(p)).toBe(HOME);
    expect(go(p, "D:\\").trail).toEqual([HOME, "D:\\"]);
    const tabs = restored('{"open":1,"list":[{"side":0,"folders":["C:\\\\"]},{"side":1,"folders":["D:\\\\","E:\\\\"]}]}', null);
    expect([tabs.list.length, tabs.open === tabs.list[1].id, tabs.list[1].side]).toEqual([2, true, 1]);
    expect(saved(restored(saved(tabs), null))).toBe(saved(tabs));
    expect(folderOf(restored("мусор", "C:\\x").list[0].panes[0])).toBe("C:\\x");
    expect(restored(saved(tabs), "C:\\x").list.length).toBe(3);
  });
});

it("switches file labels without changing names, extensions or tag keys", () => {
  const item = file("Отчёт.docx");
  try {
    setLanguage("en");
    expect([titleOf(HOME), titleOf("tag:red"), TAGS[0].name, KINDS[0].name, kindOf(dir("Папка"))]).toEqual(["Home", "Tag: red", "Red", "Folders", "Folder"]);
    expect([item.name, kindOf(item), TAGS[0].key]).toEqual(["Отчёт.docx", "DOCX", "red"]);
    setLanguage("ru");
    expect([titleOf(HOME), TAGS[0].name, KINDS[0].name]).toEqual(["Начало", "Красная", "Папки"]);
  } finally { setLanguage("ru"); }
});
