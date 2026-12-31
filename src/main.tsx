import { createRoot } from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { calmAnimations } from "./ambient";
import { call, inTauri } from "./bridge";
import { linux } from "./platform";
import { snapshot } from "./startup";
import "./styles.css";

// Одна страница на все окна. В браузере вид выбирается по адресу: #settings.
const label = inTauri ? getCurrentWindow().label : location.hash.slice(1);
async function mount() {
  const root = createRoot(document.getElementById("root")!);
  if (label === "island" && inTauri && !linux) {
    // Вместе с кодом грузим правила и активное окно. Первый кадр не должен
    // мигнуть поверх игры до применения сохранённых настроек.
    const [{ Island }, initialSettings, initialFront] = await Promise.all([
      import("./Island"), snapshot(() => call("settings_get")), snapshot(() => call("front_window")),
    ]);
    root.render(<Island waitForPolicy initialSettings={initialSettings} initialFront={initialFront} />);
    return;
  }
  const View =
    label === "capture" ? (await import("./Capture")).Capture
    : label === "settings" ? (await import("./SettingsWindow")).SettingsWindow
    : label.startsWith("dock") ? (await import("./dock/Dock")).Dock
    : label === "start" ? (await import("./dock/StartMenu")).StartMenu
    : label === "switcher" ? (await import("./dock/Switcher")).Switcher
    : label === "taskmgr" ? (await import("./taskmgr/TaskManager")).TaskManager
    : label === "files" ? (await import("./files/Files")).Files
    : label === "snow" ? (await import("./ScreenSnow")).ScreenSnow
    : (await import("./Island")).Island;

  root.render(<View />);
}

calmAnimations();
void mount();
