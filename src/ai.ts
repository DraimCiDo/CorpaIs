import { tr, localizeLabels } from "./islandI18n";
// Разговор с ИИ. Ключ и сами запросы живут в Rust, здесь только сообщения.
import { Channel } from "@tauri-apps/api/core";
import { useSyncExternalStore } from "react";
import { call, inTauri } from "./bridge";
import type { ServiceId } from "./services";
import { createStore, useStore } from "./store";

export type Message = { role: "user" | "assistant"; content: string; image?: string; failed?: boolean };

/** У каждого ИИ свой разговор. */
export type Chats = Partial<Record<ServiceId, Message[]>>;

/** До появления нескольких ИИ в файле лежал один список: это разговор острова. */
export const chatsFrom = (data: Chats | Message[]): Chats => (Array.isArray(data) ? { island: data } : data);

const store = createStore<Chats | Message[]>("chat", {});
export const useChat = (service: ServiceId): Message[] => chatsFrom(useStore(store))[service] ?? NONE;
const NONE: Message[] = [];
const chat = (service: ServiceId): Message[] => chatsFrom(store.get())[service] ?? NONE;
const setChat = (service: ServiceId, change: (list: Message[]) => Message[]) =>
  store.set((data) => {
    const chats = chatsFrom(data);
    return { ...chats, [service]: change(chats[service] ?? NONE) };
  });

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

async function stream(service: ServiceId, messages: unknown, onText: (piece: string) => void): Promise<void> {
  if (!inTauri) return onText(tr("Это **пример ответа** в браузере:\n\n```bash\ngit reset --soft HEAD~1\n```\n\n- `--mixed` оставит изменения вне индекса\n- `--hard` выбросит их", "This is a **sample response** in the browser:\n\n```bash\ngit reset --soft HEAD~1\n```\n\n- `--mixed` leaves changes unstaged\n- `--hard` discards them"));
  const channel = new Channel<string>();
  channel.onmessage = onText;
  await call("ai_chat", { service, messages, onText: channel });
}

/** Кто сейчас отвечает: ответ всегда один. */
let busy: ServiceId | null = null;
const listeners = new Set<() => void>();
const setBusy = (value: ServiceId | null) => {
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

async function answer(service: ServiceId, history: Message[]): Promise<void> {
  const editLast = (change: (m: Message) => Message) =>
    setChat(service, (list) => (list.length ? [...list.slice(0, -1), change(list[list.length - 1])] : list));
  setBusy(service);
  setChat(service, () => [...history, { role: "assistant", content: "" }]);
  try {
    await stream(service, toWire(history), (piece) => editLast((m) => ({ ...m, content: m.content + piece })));
  } catch (error) {
    editLast((m) => ({ ...m, content: `${m.content}\n\n${error}`.trim(), failed: true }));
  } finally {
    setBusy(null);
  }
}

export async function send(service: ServiceId, content: string, image?: string): Promise<void> {
  if (busy) return;
  await store.ready;
  await answer(service, [...chat(service), { role: "user" as const, content, image }].slice(-KEEP));
}

/** Заменяет последний ответ новым. */
export async function retry(service: ServiceId): Promise<void> {
  const history = chat(service);
  if (busy || history.at(-1)?.role !== "assistant") return;
  await answer(service, history.slice(0, -1));
}

export const clearChat = (service: ServiceId) => setChat(service, () => []);

export const ACTIONS = [
  localizeLabels(["Перевести", "Переведи на русский, а если текст уже на русском — на английский."], [[0,"Перевести","Translate"]]),
  localizeLabels(["Исправить", "Исправь ошибки и опечатки, не меняя смысл и стиль."], [[0,"Исправить","Correct"]]),
  localizeLabels(["Сократить", "Сократи, сохранив главное."], [[0,"Сократить","Shorten"]]),
  localizeLabels(["Объяснить", "Объясни простыми словами."], [[0,"Объяснить","Explain"]]),
  localizeLabels(["Ответить", "Напиши подходящий ответ на это сообщение."], [[0,"Ответить","Reply"]]),
] as const;

/** Разовое действие над текстом: ответ приходит по частям, без истории. */
export async function transform(instruction: string, text: string, onText: (full: string) => void): Promise<void> {
  let full = "";
  await stream(
    "island",
    [
      { role: "system", content: `${instruction} Верни только результат, без вступлений и кавычек.` },
      { role: "user", content: text },
    ],
    (piece) => onText((full += piece)),
  );
}
