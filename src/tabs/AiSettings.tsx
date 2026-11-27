import { FormEvent, useEffect, useState } from "react";
import { AiConfig, call } from "../bridge";
import { PROVIDERS } from "../providers";
import { typingProps } from "../typing";

const EMPTY: AiConfig = {
  baseUrl: PROVIDERS[0].baseUrl,
  model: PROVIDERS[0].model,
  speechModel: PROVIDERS[0].speechModel,
  proxy: "",
  speechLanguage: "",
  autoInsert: false,
  hasKey: false,
};

export function AiSettings({ onDone, onError }: { onDone: () => void; onError: (message: string) => void }) {
  const [config, setConfig] = useState<AiConfig>(EMPTY);
  const [key, setKey] = useState("");
  const [models, setModels] = useState<string[]>([]);
  const [status, setStatus] = useState("");

  useEffect(() => {
    void call("ai_config").then((saved) => setConfig(saved.baseUrl ? saved : { ...EMPTY, hasKey: saved.hasKey }));
  }, []);

  const change = (next: Partial<AiConfig>) => setConfig((c) => ({ ...c, ...next }));
  const provider = PROVIDERS.find((p) => p.baseUrl === config.baseUrl);

  const save = async (e: FormEvent) => {
    e.preventDefault();
    try {
      setStatus("Проверяю…");
      const { hasKey, ...stored } = config;
      await call("ai_save", { config: stored, key: key || null });
      setKey("");
      const found = await call("ai_models");
      setModels(found);
      const model = found.includes(stored.model) || !found.length ? stored.model : found[0];
      if (model !== stored.model) await call("ai_save", { config: { ...stored, model }, key: null });
      change({ model, hasKey: true });
      setStatus(found.includes(model) ? "Работает" : "Сохранено. Выберите модель из списка");
    } catch (error) {
      setStatus("");
      onError(String(error));
    }
  };

  return (
    <form className="ai-settings" onSubmit={save}>
      <div className="providers">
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
        {provider?.note ?? "Любой OpenAI-совместимый адрес."}{" "}
        {provider && (
          <button type="button" className="link" onClick={() => void call("open_target", { target: provider.keyPage, admin: false })}>
            Получить ключ
          </button>
        )}
      </p>
      <label>
        Адрес API
        <input {...typingProps} value={config.baseUrl} onChange={(e) => change({ baseUrl: e.target.value })} />
      </label>
      <label>
        Ключ
        <input
          {...typingProps}
          type="password"
          autoComplete="off"
          value={key}
          placeholder={config.hasKey ? "Ключ сохранён" : "Вставьте ключ (Ctrl+V)"}
          onChange={(e) => setKey(e.target.value)}
        />
      </label>
      <label>
        Модель
        <input {...typingProps} list="ai-models" value={config.model} onChange={(e) => change({ model: e.target.value })} />
        <datalist id="ai-models">{models.map((m) => <option key={m} value={m} />)}</datalist>
      </label>
      <label>
        Модель диктовки
        <input {...typingProps} value={config.speechModel} onChange={(e) => change({ speechModel: e.target.value })} />
      </label>
      <label>
        Прокси
        <input {...typingProps} value={config.proxy} placeholder="socks5://127.0.0.1:1080" onChange={(e) => change({ proxy: e.target.value })} />
      </label>
      <label className="check">
        <input type="checkbox" checked={config.autoInsert} onChange={(e) => change({ autoInsert: e.target.checked })} />
        Надиктованное сразу вставлять в окно
      </label>
      <p className="dim">Ключ шифруется средствами Windows и отправляется только на указанный адрес.</p>
      <footer>
        <button className="primary" type="submit">Сохранить и проверить</button>
        {config.hasKey && (
          <button
            type="button"
            className="danger"
            onClick={() => void call("ai_remove_key").then(() => change({ hasKey: false }))}
          >
            Удалить ключ
          </button>
        )}
        <span className="dim">{status}</span>
        <span className="spacer" />
        <button type="button" onClick={onDone}>К чату</button>
      </footer>
    </form>
  );
}
