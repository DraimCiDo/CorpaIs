import { tr } from "../islandI18n";
import { FormEvent, useEffect, useState } from "react";
import { AiConfig, call } from "../bridge";
import { PROVIDERS } from "../providers";
import { typingProps } from "../typing";
import { linux } from "../platform";

const SERVICE = "island";

export const FREE_NOTE = "Отвечает бесплатный сервис Pollinations: сообщения уходят ему, поэтому не пишите сюда пароли и личное.";
export const freeNote = () => tr(FREE_NOTE, "The free Pollinations service responds. Messages are sent to it, so do not enter passwords or private information.");

const EMPTY: AiConfig = {
  baseUrl: "",
  model: "",
  speechModel: "",
  speechEngine: "",
  proxy: "",
  speechLanguage: "",
  autoInsert: false,
  hasKey: false,
};

/** Чем отвечает «Остров»: бесплатным сервисом или своим. Без `onDone` форма стоит в окне настроек: возвращаться некуда. */
export function AiSettings({ onDone, onError }: { onDone?: () => void; onError: (message: string) => void }) {
  const [config, setConfig] = useState<AiConfig>(EMPTY);
  const [key, setKey] = useState("");
  const [models, setModels] = useState<string[]>([]);
  const [status, setStatus] = useState("");

  useEffect(() => {
    void call("ai_config", { service: SERVICE }).then(setConfig);
  }, []);

  const change = (next: Partial<AiConfig>) => setConfig((c) => ({ ...c, ...next }));
  const free = !config.baseUrl;
  const provider = PROVIDERS.find((p) => p.baseUrl === config.baseUrl);

  const save = async (e: FormEvent) => {
    e.preventDefault();
    try {
      const { hasKey, ...stored } = config;
      if (free) {
        await call("ai_save", { service: SERVICE, config: { ...stored, model: "", speechModel: "" }, key: null });
        return onDone ? onDone() : setStatus(tr("Готово", "Done"));
      }
      setStatus(tr("Проверяю…", "Checking…"));
      await call("ai_save", { service: SERVICE, config: stored, key: key || null });
      setKey("");
      const found = await call("ai_models", { service: SERVICE });
      setModels(found);
      const model = found.includes(stored.model) || !found.length ? stored.model : found[0];
      if (model !== stored.model) await call("ai_save", { service: SERVICE, config: { ...stored, model }, key: null });
      change({ model, hasKey: true });
      setStatus(found.includes(model) ? tr("Работает", "Connected") : tr("Сохранено. Выберите модель из списка", "Saved. Choose a model from the list"));
    } catch (error) {
      setStatus("");
      onError(String(error));
    }
  };

  return (
    <form className="ai-settings" onSubmit={save}>
      <div className="providers">
        <button type="button" aria-pressed={free} onClick={() => change({ baseUrl: "", model: "", speechModel: "", hasKey: false })}>{tr("Бесплатно, без ключа", "Free, no key needed")}</button>
        {PROVIDERS.map((p) => (
          <button
            type="button"
            key={p.name}
            aria-pressed={p === provider}
            onClick={() => change({ baseUrl: p.baseUrl, model: p.model, speechModel: p.speechModel, hasKey: false })}
          >
            {p.name}
          </button>
        ))}
      </div>
      <p className="dim">
        {free ? freeNote() : provider?.note ?? tr("Любой OpenAI-совместимый адрес.", "Any OpenAI-compatible endpoint.")}{" "}
        {provider && (
          <button type="button" className="link" onClick={() => void call("open_target", { target: provider.keyPage, admin: false })}>
            {tr("Получить ключ", "Get API key")}
          </button>
        )}
      </p>
      {!free && <>
      <label>
        {tr("Адрес API", "API endpoint")}
        <input {...typingProps} value={config.baseUrl} onChange={(e) => change({ baseUrl: e.target.value })} />
      </label>
      <label>
        {tr("Ключ", "API key")}
        <input
          {...typingProps}
          type="password"
          autoComplete="off"
          value={key}
          placeholder={config.hasKey ? tr("Ключ сохранён", "Key saved") : tr("Вставьте ключ (Ctrl+V)", "Paste key (Ctrl+V)")}
          onChange={(e) => setKey(e.target.value)}
        />
      </label>
      <label>
        {tr("Модель", "Model")}
        <input {...typingProps} list="ai-models" value={config.model} onChange={(e) => change({ model: e.target.value })} />
        <datalist id="ai-models">{models.map((m) => <option key={m} value={m} />)}</datalist>
      </label>
      <label>
        {tr("Модель диктовки", "Dictation model")}
        <input {...typingProps} value={config.speechModel} onChange={(e) => change({ speechModel: e.target.value })} />
      </label>
      <label>
        {tr("Прокси", "Proxy")}
        <input {...typingProps} value={config.proxy} placeholder="socks5://127.0.0.1:1080" onChange={(e) => change({ proxy: e.target.value })} />
      </label>
      </>}
      {!free && <p className="dim">{linux ? tr("Ключ хранится в связке ключей системы", "The key is stored in the system keychain") : tr("Ключ шифруется средствами Windows", "The key is encrypted by Windows")} {tr("и отправляется только на указанный адрес.", "and sent only to the specified endpoint.")}</p>}
      <footer>
        <button className="primary" type="submit">{free ? tr("Сохранить", "Save") : tr("Сохранить и проверить", "Save and verify")}</button>
        {config.hasKey && (
          <button
            type="button"
            className="danger"
            onClick={() => void call("ai_remove_key", { service: SERVICE }).then(() => change({ hasKey: false }))}
          >
            {tr("Удалить ключ", "Delete key")}
          </button>
        )}
        <span className="dim">{status}</span>
        <span className="spacer" />
        {onDone && <button type="button" onClick={onDone}>{tr("К чату", "Back to chat")}</button>}
      </footer>
    </form>
  );
}
