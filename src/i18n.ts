/** Application UI locale, independent of OS locale and dictation language. */
export type Language = "ru" | "en";
export const normalizeLanguage = (value: unknown): Language => value === "en" ? "en" : "ru";
let current: Language = "ru";
const listeners = new Set<() => void>();

export function language(): Language { return current; }
export function locale(): "ru-RU" | "en-US" { return current === "en" ? "en-US" : "ru-RU"; }
export function tr<T>(ru: T, en: T): T { return current === "en" ? en : ru; }
export function setLanguage(value: unknown): void {
  const next = normalizeLanguage(value);
  if (typeof document !== "undefined") document.documentElement.lang = next;
  if (next === current) return;
  current = next;
  listeners.forEach((f) => f());
}
export function subscribeLanguage(listener: () => void): () => void {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}
