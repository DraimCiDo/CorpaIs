// Клавиатура достаётся острову только на время ввода в его поле.
import { call } from "./bridge";

let active = false;
export const isTyping = () => active;

export async function startTyping(field: HTMLElement): Promise<void> {
  if (!active) {
    active = true;
    await call("set_typing", { on: true, giveBack: true });
  }
  field.focus();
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
