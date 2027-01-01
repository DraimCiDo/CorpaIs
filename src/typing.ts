// Клавиатура достаётся острову только на время ввода в его поле.
import { getCurrentWindow } from "@tauri-apps/api/window";
import { call, inTauri } from "./bridge";

// Фокус по требованию нужен только острову: остальные окна обычные.
const island = !inTauri || getCurrentWindow().label === "island";

let active = false;
export const isTyping = () => active;

export async function startTyping(field: HTMLElement): Promise<void> {
  if (island && !active) {
    active = true;
    await call("set_typing", { on: true, giveBack: true });
  }
  if (!island || active) field.focus();
}

/** `giveBack: false` — не возвращать фокус прежнему окну (запущена программа). */
export function stopTyping(giveBack = true): void {
  if (!active) return;
  active = false;
  (document.activeElement as HTMLElement | null)?.blur();
  void call("set_typing", { on: false, giveBack });
}

/** Свойства для любого поля ввода на острове. */
export const typingProps = {
  onPointerDown: (e: { currentTarget: HTMLElement }) => void startTyping(e.currentTarget),
};
