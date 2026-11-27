import { createRoot } from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { inTauri } from "./bridge";
import { Capture } from "./Capture";
import { Island } from "./Island";
import { ScreenSnow } from "./ScreenSnow";
import { SettingsWindow } from "./SettingsWindow";
import "./styles.css";

// Одна страница на все окна. В браузере вид выбирается по адресу: #settings.
const label = inTauri ? getCurrentWindow().label : location.hash.slice(1);
const view =
  label === "capture" ? <Capture /> : label === "settings" ? <SettingsWindow /> : label === "snow" ? <ScreenSnow /> : <Island />;

createRoot(document.getElementById("root")!).render(view);
