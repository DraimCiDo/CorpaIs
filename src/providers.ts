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
];
