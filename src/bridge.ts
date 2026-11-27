// Связь с Rust. В обычном браузере (npm run dev) всё заменяется заглушками,
// чтобы интерфейс можно было смотреть без сборки приложения.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export const inTauri = "__TAURI_INTERNALS__" in window;

/** Положение курсора в логических пикселях относительно окна. */
export type Cursor = { x: number; y: number };
export type Rect = { x: number; y: number; width: number; height: number };
export type Battery = { percent: number; charging: boolean };

export function onCursor(handler: (cursor: Cursor) => void): () => void {
  if (!inTauri) {
    const move = (e: MouseEvent) => handler({ x: e.clientX, y: e.clientY });
    window.addEventListener("mousemove", move);
    return () => window.removeEventListener("mousemove", move);
  }
  const unlisten = listen<Cursor>("cursor", (event) => handler(event.payload));
  return () => void unlisten.then((stop) => stop());
}

export function onToggle(handler: () => void): () => void {
  if (!inTauri) return () => {};
  const unlisten = listen("toggle", handler);
  return () => void unlisten.then((stop) => stop());
}

/** Область окна, которая принимает клики. Всё остальное пропускает их насквозь. */
export function setHitArea(area: Rect): void {
  if (inTauri) void invoke("set_hit_area", { area });
}

export async function getBattery(): Promise<Battery | null> {
  return inTauri ? invoke<Battery | null>("battery") : null;
}
