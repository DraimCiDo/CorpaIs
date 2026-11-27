// Разговор с ИИ. Ключ и сами запросы живут в Rust, здесь только сообщения.
import { Channel } from "@tauri-apps/api/core";
import { useSyncExternalStore } from "react";
import { call, inTauri } from "./bridge";
import { createStore } from "./store";

export type Message = { role: "user" | "assistant"; content: string; image?: string; failed?: boolean };

export const chatStore = createStore<Message[]>("chat", []);

/** Сколько последних сообщений хранится и уходит модели. */
const KEEP = 40;

const SYSTEM = "Ты помощник в небольшом окне у края экрана. Отвечай по делу и коротко, на языке вопроса.";

type Part = { type: "text"; text: string } | { type: "image_url"; image_url: { url: string } };

export const toWire = (messages: Message[]) => [
  { role: "system", content: SYSTEM as string | Part[] },
  ...messages
    .filter((m) => !m.failed && (m.content || m.image))
    .map((m) => ({
      role: m.role,
      content: m.image
        ? ([{ type: "text", text: m.content }, { type: "image_url", image_url: { url: m.image } }] as Part[])
        : m.content,
    })),
];

async function stream(messages: unknown, onText: (piece: string) => void): Promise<void> {
  if (!inTauri) return onText("Это пример ответа в браузере.");
  const channel = new Channel<string>();
  channel.onmessage = onText;
  await call("ai_chat", { messages, onText: channel });
}

let busy = false;
const listeners = new Set<() => void>();
const setBusy = (value: boolean) => {
  busy = value;
  listeners.forEach((l) => l());
};
export const useBusy = () =>
  useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => busy,
  );

export const stop = () => void call("ai_stop");

const editLast = (change: (m: Message) => Message) =>
  chatStore.set((list) => (list.length ? [...list.slice(0, -1), change(list[list.length - 1])] : list));

async function answer(history: Message[]): Promise<void> {
  setBusy(true);
  chatStore.set(() => [...history, { role: "assistant", content: "" }]);
  try {
    await stream(toWire(history), (piece) => editLast((m) => ({ ...m, content: m.content + piece })));
  } catch (error) {
    editLast((m) => ({ ...m, content: `${m.content}\n\n${error}`.trim(), failed: true }));
  } finally {
    setBusy(false);
  }
}

export async function send(content: string, image?: string): Promise<void> {
  if (busy) return;
  await chatStore.ready;
  await answer([...chatStore.get(), { role: "user" as const, content, image }].slice(-KEEP));
}

/** Заменяет последний ответ новым. */
export async function retry(): Promise<void> {
  const history = chatStore.get();
  if (busy || history.at(-1)?.role !== "assistant") return;
  await answer(history.slice(0, -1));
}

export const clearChat = () => chatStore.set(() => []);

export const ACTIONS = [
  ["Перевести", "Переведи на русский, а если текст уже на русском — на английский."],
  ["Исправить", "Исправь ошибки и опечатки, не меняя смысл и стиль."],
  ["Сократить", "Сократи, сохранив главное."],
  ["Объяснить", "Объясни простыми словами."],
  ["Ответить", "Напиши подходящий ответ на это сообщение."],
] as const;

/** Разовое действие над текстом: ответ приходит по частям, без истории. */
export async function transform(instruction: string, text: string, onText: (full: string) => void): Promise<void> {
  let full = "";
  await stream(
    [
      { role: "system", content: `${instruction} Верни только результат, без вступлений и кавычек.` },
      { role: "user", content: text },
    ],
    (piece) => onText((full += piece)),
  );
}
