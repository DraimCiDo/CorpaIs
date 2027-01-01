import { afterEach, beforeEach, expect, it, vi } from "vitest";

// Проверяем настоящий entry point, но не открываем системное окно в тестах.
const ui = vi.hoisted(() => ({ label: "island", linux: false, call: vi.fn(), bind: vi.fn(), render: vi.fn() }));
vi.mock("./bridge", () => ({ call: ui.call, subscribe: ui.bind, inTauri: true }));
vi.mock("./platform", () => ({ get linux() { return ui.linux; } }));
vi.mock("react-dom/client", () => ({ createRoot: () => ({ render: ui.render }) }));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ label: ui.label }) }));
vi.mock("./ambient", () => ({ calmAnimations() {} }));
vi.mock("./Island", () => ({ Island() {} }));
vi.mock("./SettingsWindow", () => ({ SettingsWindow() {} }));
let cleanup: (() => void) | undefined;
beforeEach(() => {
  cleanup = undefined;
  vi.resetModules();
  vi.clearAllMocks();
  Object.assign(ui, { label: "island", linux: false });
  ui.bind.mockReset().mockImplementation((_event, _notify, ready) => { ready?.(); return () => {}; });
  ui.call.mockReset().mockResolvedValue({});
  vi.stubGlobal("document", { getElementById: () => ({}), documentElement: { lang: "ru" } });
  vi.stubGlobal("window", { addEventListener: (_name: string, handler: () => void) => cleanup = handler });

});
afterEach(() => { cleanup?.(); vi.unstubAllGlobals(); });

it("в Windows первый кадр дожидается настоящих правил и активного окна", async () => {
  const settings = { hideFullscreen: true, language: "en" };
  const front = { fullscreen: true, process: "game.exe" };
  let release!: () => void;
  ui.call.mockImplementation(async (name: string) => {
    if (name === "settings_get") await new Promise<void>((resolve) => { release = resolve; });
    return name === "settings_get" ? settings : front;
  });
  await import("./main");
  expect(ui.call.mock.calls.map(([name]) => name)).toEqual(["settings_get", "front_window"]);
  expect(ui.render).not.toHaveBeenCalled();
  release();
  await vi.waitFor(() => expect(ui.render).toHaveBeenCalledOnce());
  expect(ui.render.mock.calls[0][0].props.render().props).toMatchObject({ initialSettings: settings, initialFront: front });
  expect(document.documentElement.lang).toBe("en");
});

it("при разовом сбое IPC монтирует остров с защитой до свежего снимка", async () => {
  ui.call.mockRejectedValue(new Error("ещё не готово"));
  const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
  try {
    await import("./main");
    await vi.waitFor(() => expect(ui.render).toHaveBeenCalledOnce());
    expect(ui.render.mock.calls[0][0].props.render().props).toMatchObject({
      waitForPolicy: true, initialSettings: undefined, initialFront: undefined,
    });
  } finally { warn.mockRestore(); }
});

it.each([{ label: "settings", linux: false }, { label: "island", linux: true }])(
  "снимок Windows не задерживает $label, linux=$linux", async (mode) => {
    Object.assign(ui, mode);
    await import("./main");
    await vi.waitFor(() => expect(ui.render).toHaveBeenCalledOnce());
    expect(ui.call.mock.calls.map(([name]) => name)).toEqual(["settings_get"]);
  },
);


it("событие, пришедшее во время запроса, не затирается старым ответом", async () => {
  let update!: (s: string) => void;
  let finish!: (s: string) => void;
  const unsubscribe = vi.fn();
  ui.bind.mockImplementation((_name, notify, subscribed) => {
    update = notify;
    subscribed();
    return unsubscribe;
  });
  const apply = vi.fn();
  const { observe } = await import("./startup");
  const stop = observe("front", () => new Promise<string>((resolve) => { finish = resolve; }), apply);
  update("new");
  finish("stale");
  await new Promise((resolve) => setTimeout(resolve, 0));
  expect(apply.mock.calls).toEqual([["new"]]);
  stop();
  expect(unsubscribe).toHaveBeenCalledOnce();
});

it("ждёт IPC при долгом входе в Windows и прекращает повторы после успеха", async () => {
  const unsubscribe = vi.fn();
  ui.bind.mockImplementation((_name, _notify, subscribed) => {
    subscribed();
    return unsubscribe;
  });
  const read = vi.fn()
    .mockRejectedValueOnce(new Error("not ready"))
    .mockRejectedValueOnce(new Error("not ready"))
    .mockRejectedValueOnce(new Error("not ready"))
    .mockRejectedValueOnce(new Error("not ready"))
    .mockResolvedValue("ready");
  const apply = vi.fn();
  const { observe } = await import("./startup");
  const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
  vi.useFakeTimers();
  const stop = observe("settings", read, apply);
  try {
    await vi.advanceTimersByTimeAsync(3749);
    expect(read).toHaveBeenCalledTimes(4);
    expect(apply).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(read).toHaveBeenCalledTimes(5);
    expect(apply).toHaveBeenCalledExactlyOnceWith("ready");
    await vi.advanceTimersByTimeAsync(12000);
    expect(read).toHaveBeenCalledTimes(5);
  } finally { stop(); vi.useRealTimers(); warn.mockRestore(); }
});

it("останавливает ожидание при событии и при размонтировании", async () => {
  let update!: (s: string) => void;
  ui.bind.mockImplementation((_name, notify, subscribed) => {
    update = notify;
    subscribed();
    return vi.fn();
  });
  const read = vi.fn().mockRejectedValue(new Error("not ready"));
  const apply = vi.fn();
  const { observe } = await import("./startup");
  const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
  vi.useFakeTimers();
  const stop = observe("settings", read, apply);
  try {
    await vi.advanceTimersByTimeAsync(100);
    update("fresh");
    await vi.advanceTimersByTimeAsync(10000);
    expect(read).toHaveBeenCalledOnce();
    expect(apply).toHaveBeenCalledExactlyOnceWith("fresh");
    stop();
    const stop2 = observe("settings", read, apply);
    await vi.advanceTimersByTimeAsync(100);
    stop2();
    await vi.advanceTimersByTimeAsync(10000);
    expect(read).toHaveBeenCalledTimes(2);
  } finally { stop(); vi.useRealTimers(); warn.mockRestore(); }
});
