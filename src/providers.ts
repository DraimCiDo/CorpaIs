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
    note: "Есть бесплатный тариф; тот же ключ годится для диктовки.",
  },
  {
    name: "Google Gemini",
    baseUrl: "https://generativelanguage.googleapis.com/v1beta/openai",
    model: "gemini-2.5-flash",
    speechModel: "",
    keyPage: "https://aistudio.google.com/apikey",
    note: "Есть бесплатный тариф. Диктовка здесь не работает.",
  },
  {
    name: "OpenRouter",
    baseUrl: "https://openrouter.ai/api/v1",
    model: "",
    speechModel: "",
    keyPage: "https://openrouter.ai/keys",
    note: "Много моделей, часть бесплатных. Диктовки нет.",
  },
  {
    name: "DeepSeek",
    baseUrl: "https://api.deepseek.com/v1",
    model: "deepseek-chat",
    speechModel: "",
    keyPage: "https://platform.deepseek.com/api_keys",
    note: "Платный. Диктовки нет.",
  },
  {
    name: "OpenAI",
    baseUrl: "https://api.openai.com/v1",
    model: "gpt-4o-mini",
    speechModel: "whisper-1",
    keyPage: "https://platform.openai.com/api-keys",
    note: "Платный. Тот же ключ годится для диктовки.",
  },
  {
    name: "Polza.ai",
    baseUrl: "https://api.polza.ai/api/v1",
    model: "",
    speechModel: "",
    keyPage: "https://polza.ai",
    note: "Платный шлюз с оплатой в рублях. Проверьте адрес API на сайте сервиса.",
  },
  {
    name: "Ollama (на этом компьютере)",
    baseUrl: "http://localhost:11434/v1",
    model: "",
    speechModel: "",
    keyPage: "https://ollama.com/download",
    note: "Модели работают у вас на компьютере, ключ не нужен.",
  },
];
