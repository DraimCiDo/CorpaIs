import { createRoot } from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { calmAnimations } from "./ambient";
import { inTauri } from "./bridge";
import "./styles.css";

// Одна страница на все окна. В браузере вид выбирается по адресу: #settings.
const label = inTauri ? getCurrentWindow().label : location.hash.slice(1);
async function mount() {
  const View =
    label === "capture" ? (await import("./Capture")).Capture
    : label === "settings" ? (await import("./SettingsWindow")).SettingsWindow
    : label.startsWith("dock") ? (await import("./dock/Dock")).Dock
    : label === "start" ? (await import("./dock/StartMenu")).StartMenu
    : label === "switcher" ? (await import("./dock/Switcher")).Switcher
    : label === "snow" ? (await import("./ScreenSnow")).ScreenSnow
    : (await import("./Island")).Island;

  createRoot(document.getElementById("root")!).render(<View />);
}

calmAnimations();
void mount();
