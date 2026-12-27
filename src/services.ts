// ИИ на вкладке «Чат»: какие есть, какие включены и какой открыт.
import { useSyncExternalStore } from "react";

export type ServiceId = "island" | "chatgpt" | "deepseek" | "gemini" | "claude" | "grok" | "mistral" | "qwen" | "groq" | "openrouter" | "ollama";

export type Service = {
  id: ServiceId;
  name: string;
  /** Цвет метки на вкладке. */
  color: string;
  baseUrl: string;
  /** Желательные модели, лучшая первой: чего у сервиса нет, пропускается. */
  models: string[];
  keyPage: string;
  note: string;
};

export const SERVICES: Service[] = [
  { id: "island", name: "Остров", color: "var(--accent)", baseUrl: "", models: [], keyPage: "", note: "Работает сразу и бесплатно, ключ не нужен" },
  { id: "chatgpt", name: "ChatGPT", color: "#10a37f", baseUrl: "https://api.openai.com/v1", models: ["gpt-5-mini", "gpt-4.1-mini", "gpt-4o-mini"], keyPage: "https://platform.openai.com/api-keys", note: "Ключ платный и покупается отдельно от подписки ChatGPT Plus" },
  { id: "deepseek", name: "DeepSeek", color: "#4d6bfe", baseUrl: "https://api.deepseek.com/v1", models: ["deepseek-chat"], keyPage: "https://platform.deepseek.com/api_keys", note: "Ключ платный, но один из самых дешёвых" },
  { id: "gemini", name: "Gemini", color: "#8e7bef", baseUrl: "https://generativelanguage.googleapis.com/v1beta/openai", models: ["gemini-flash-latest", "gemini-2.5-flash"], keyPage: "https://aistudio.google.com/apikey", note: "Есть бесплатный ключ с суточным лимитом" },
  { id: "claude", name: "Claude", color: "#d97757", baseUrl: "https://api.anthropic.com/v1", models: ["claude-sonnet-5-6", "claude-haiku-5-5"], keyPage: "https://platform.claude.com/settings/keys", note: "Ключ платный и покупается отдельно от подписки Claude" },
  { id: "grok", name: "Grok", color: "#9aa0a6", baseUrl: "https://api.x.ai/v1", models: [], keyPage: "https://console.x.ai", note: "Ключ платный" },
  { id: "mistral", name: "Mistral", color: "#fa520f", baseUrl: "https://api.mistral.ai/v1", models: ["mistral-small-latest"], keyPage: "https://console.mistral.ai/api-keys", note: "Есть бесплатный ключ с лимитом" },
  { id: "qwen", name: "Qwen", color: "#615ced", baseUrl: "https://dashscope-intl.aliyuncs.com/compatible-mode/v1", models: ["qwen-plus", "qwen-flash"], keyPage: "https://modelstudio.console.alibabacloud.com/", note: "Ключ Alibaba Cloud Model Studio" },
  { id: "groq", name: "Groq", color: "#f55036", baseUrl: "https://api.groq.com/openai/v1", models: ["llama-3.3-70b-versatile"], keyPage: "https://console.groq.com/keys", note: "Есть бесплатный ключ, отвечает очень быстро" },
  { id: "openrouter", name: "OpenRouter", color: "#6467f2", baseUrl: "https://openrouter.ai/api/v1", models: ["openrouter/auto"], keyPage: "https://openrouter.ai/keys", note: "Один ключ на сотни моделей, часть бесплатна" },
  { id: "ollama", name: "Ollama", color: "#c9c9c9", baseUrl: "http://localhost:11434/v1", models: [], keyPage: "https://ollama.com/download", note: "Модели работают на этом компьютере, ключ не нужен" },
];

export const serviceOf = (id: ServiceId): Service => SERVICES.find((s) => s.id === id)!;

/** Не для разговора: звук, картинки, поиск по смыслу. */
const OTHER = /embed|whisper|tts|audio|image|dall|sora|moderation|realtime|transcribe|speech|guard|video|vision-?only|instruct|codex|search|imagen|veo|ocr/i;

/** Какую модель взять из тех, что сервис отдал по ключу. */
export function pickModel(found: string[], saved: string, wanted: string[]): string {
  if (!found.length) return saved || wanted[0] || "";
  if (found.includes(saved)) return saved;
  return wanted.find((m) => found.includes(m)) ?? found.find((m) => !OTHER.test(m)) ?? found[0];
}

/** Включённые ИИ. «Остров» есть всегда: он же обслуживает командную строку. */
export const enabled = (chats: string[]): Service[] =>
  SERVICES.filter((s) => s.id === "island" || chats.includes(s.id)).sort((a, b) => place(chats, a.id) - place(chats, b.id));

const place = (chats: string[], id: string) => {
  const index = chats.indexOf(id);
  return index < 0 ? -1 : index;
};

const KEY = "chatSource";
const listeners = new Set<() => void>();

/** Выключенный или давно убранный ИИ не остаётся открытым. */
export const pickService = (saved: string | null, chats: string[]): ServiceId => {
  const list = enabled(chats);
  return (list.find((s) => s.id === saved) ?? list[0]).id;
};

export function setService(id: ServiceId): void {
  localStorage.setItem(KEY, id);
  listeners.forEach((listener) => listener());
}

export function useService(chats: string[]): ServiceId {
  const saved = useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
    () => localStorage.getItem(KEY),
  );
  return pickService(saved, chats);
}
