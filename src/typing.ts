// Клавиатура достаётся острову только на время ввода в его поле.
import { call } from "./bridge";

let active = false;
export const isTyping = () => active;

export async function startTyping(field: HTMLElement): Promise<void> {
  if (!active) {
    active = true;
    await call("set_typing", { on: true });
  }
  field.focus();
}

export function stopTyping(): void {
  if (!active) return;
  active = false;
  (document.activeElement as HTMLElement | null)?.blur();
  void call("set_typing", { on: false });
}

/** Свойства для любого поля ввода на острове. */
export const typingProps = {
  onPointerDown: (e: { currentTarget: HTMLElement }) => void startTyping(e.currentTarget),
};
