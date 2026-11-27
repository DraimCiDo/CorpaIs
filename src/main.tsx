import { createRoot } from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { inTauri } from "./bridge";
import { Capture } from "./Capture";
import { Island } from "./Island";
import "./styles.css";

// Одна страница на оба окна: острова и снимка.
const capture = inTauri && getCurrentWindow().label === "capture";

createRoot(document.getElementById("root")!).render(capture ? <Capture /> : <Island />);
