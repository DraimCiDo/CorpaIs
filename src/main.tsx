import { useSyncExternalStore, type ReactElement } from "react";
import { createRoot } from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { calmAnimations } from "./ambient";
import { call, inTauri } from "./bridge";
import { linux } from "./platform";
import { observe, snapshot } from "./startup";
import { language, setLanguage, subscribeLanguage } from "./i18n";
import type { Settings } from "./settings";
import "./styles.css";

// Одна страница на все окна. В браузере вид выбирается по адресу: #settings.
const label = inTauri ? getCurrentWindow().label : location.hash.slice(1);

/** Re-render all app UI on locale change without unmounting views or losing input. */
function LocalizedRoot({ render }: { render: () => ReactElement }) {
  useSyncExternalStore(subscribeLanguage, language, language);
  return render();
}

async function mount() {
  const root = createRoot(document.getElementById("root")!);
  // Subscribe before reading the initial settings: a language change during
  // window creation must win over the initial, potentially older snapshot.
  let initialSettings: Settings | undefined;
  let ready!: () => void;
  const initial = new Promise<void>((resolve) => { ready = resolve; });
  const stop = observe("settings", () => call("settings_get"), (saved) => {
    initialSettings = saved;
    setLanguage(saved?.language);
    ready();
  }, ready);
  if (typeof window !== "undefined") window.addEventListener("pagehide", stop, { once: true });

  // Preserve the startup policy deadline and don't block on a hung IPC call.
  let timer: ReturnType<typeof setTimeout>;
  const localeReady = Promise.race([initial, new Promise<void>((resolve) => { timer = setTimeout(resolve, 1500); })])
    .finally(() => clearTimeout(timer!));
  if (label === "island" && inTauri && !linux) {
    const [{ Island }, initialFront] = await Promise.all([
      import("./Island"), snapshot(() => call("front_window")), localeReady,
    ]);
    root.render(<LocalizedRoot render={() => <Island waitForPolicy initialSettings={initialSettings} initialFront={initialFront} />} />);
    return;
  }

  const loadView = async () => (
    label === "capture" ? (await import("./Capture")).Capture
    : label === "settings" ? (await import("./SettingsWindow")).SettingsWindow
    : label.startsWith("dock") ? (await import("./dock/Dock")).Dock
    : label === "start" ? (await import("./dock/StartMenu")).StartMenu
    : label === "switcher" ? (await import("./dock/Switcher")).Switcher
    : label === "taskmgr" ? (await import("./taskmgr/TaskManager")).TaskManager
    : label === "files" ? (await import("./files/Files")).Files
    : label === "snow" ? (await import("./ScreenSnow")).ScreenSnow
    : (await import("./Island")).Island
  );
  const [View] = await Promise.all([loadView(), localeReady]);

  root.render(<LocalizedRoot render={() => <View />} />);
}

calmAnimations();
void mount();
