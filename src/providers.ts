import { tr } from "./islandI18n";
// Готовые адреса сервисов. Модель после проверки выбирается из списка самого сервиса.
export type Provider = {
  name: string;
  baseUrl: string;
  model: string;
  speechModel: string;
  keyPage: string;
  note: string;
};

export const PROVIDERS: Provider[] = [
  {
    name: "Groq",
    baseUrl: "https://api.groq.com/openai/v1",
    model: "llama-3.3-70b-versatile",
    speechModel: "whisper-large-v3-turbo",
    keyPage: "https://console.groq.com/keys",
    get note() { return tr("Есть бесплатный тариф; тот же ключ годится для диктовки.", "Free tier available; the same key works for dictation."); },
  },
  {
    name: "Google Gemini",
    baseUrl: "https://generativelanguage.googleapis.com/v1beta/openai",
    model: "gemini-2.5-flash",
    speechModel: "",
    keyPage: "https://aistudio.google.com/apikey",
    get note() { return tr("Есть бесплатный тариф. Диктовка здесь не работает.", "Free tier available. Dictation is not supported."); },
  },
  {
    name: "OpenRouter",
    baseUrl: "https://openrouter.ai/api/v1",
    model: "",
    speechModel: "",
    keyPage: "https://openrouter.ai/keys",
    get note() { return tr("Много моделей, часть бесплатных. Диктовки нет.", "Many models, some free. No dictation."); },
  },
  {
    name: "DeepSeek",
    baseUrl: "https://api.deepseek.com/v1",
    model: "deepseek-chat",
    speechModel: "",
    keyPage: "https://platform.deepseek.com/api_keys",
    get note() { return tr("Платный. Диктовки нет.", "Paid. No dictation."); },
  },
  {
    name: "OpenAI",
    baseUrl: "https://api.openai.com/v1",
    model: "gpt-4o-mini",
    speechModel: "whisper-1",
    keyPage: "https://platform.openai.com/api-keys",
    get note() { return tr("Платный. Тот же ключ годится для диктовки.", "Paid. The same key works for dictation."); },
  },
  {
    name: "Polza.ai",
    baseUrl: "https://api.polza.ai/api/v1",
    model: "",
    speechModel: "",
    keyPage: "https://polza.ai",
    get note() { return tr("Платный шлюз с оплатой в рублях. Проверьте адрес API на сайте сервиса.", "Paid gateway billed in rubles. Check the API endpoint on the service website."); },
  },
  {
    name: "Ollama",
    baseUrl: "http://localhost:11434/v1",
    model: "",
    speechModel: "",
    keyPage: "https://ollama.com/download",
    get note() { return tr("Модели работают у вас на компьютере, ключ не нужен.", "Models run on your computer, no key required."); },
  },
];
