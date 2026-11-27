// Что открыто на вкладке «Чат»: свой чат или один из сайтов ИИ.
import { useSyncExternalStore } from "react";

// Сначала те, где поле для вопроса открыто и без учётной записи, потом требующие входа.
export const SITES = [
  ["chatgpt", "ChatGPT", false],
  ["gemini", "Gemini", false],
  ["duckai", "Duck.ai", false],
  ["perplexity", "Perplexity", false],
  ["qwen", "Qwen", false],
  ["grok", "Grok", false],
  ["deepseek", "DeepSeek", true],
  ["claude", "Claude", true],
  ["copilot", "Copilot", true],
  ["mistral", "Mistral", true],
] as const;

export type Source = "own" | (typeof SITES)[number][0];

const KEY = "chatSource";
const listeners = new Set<() => void>();

const known = (value: string | null): value is Source => value === "own" || SITES.some(([id]) => id === value);

/** Пока человек сам не выбрал: с настроенным ключом — свой чат, без него — бесплатный сайт. */
export function pickSource(saved: string | null, configured: boolean): Source {
  return known(saved) ? saved : configured ? "own" : "gemini";
}

export function setSource(source: Source): void {
  localStorage.setItem(KEY, source);
  listeners.forEach((listener) => listener());
}

export function useSource(configured: boolean): Source {
  const saved = useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
    () => localStorage.getItem(KEY),
  );
  return pickSource(saved, configured);
}
