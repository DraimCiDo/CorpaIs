import { FormEvent, useEffect, useState } from "react";
import { ExternalLink } from "lucide-react";
import { AiConfig, call } from "../bridge";
import { linux } from "../platform";
import { Service, pickModel } from "../services";
import { typingProps } from "../typing";

/** Готов ли ИИ отвечать: «Остров» — всегда, остальные — после подключения. */
export const isReady = (service: Service, config: AiConfig): boolean =>
  service.id === "island" || Boolean(config.model && (config.hasKey || service.id === "ollama"));

/** Подключение ИИ своим ключом: сначала только ключ, остальное — по желанию. */
export function ServiceSettings({ service, onDone }: { service: Service; onDone?: () => void }) {
  const [config, setConfig] = useState<AiConfig | null>(null);
  const [key, setKey] = useState("");
  const [models, setModels] = useState<string[]>([]);
  const [status, setStatus] = useState("");
  const [failed, setFailed] = useState(false);
  const local = service.id === "ollama";

  useEffect(() => {
    let gone = false;
    setConfig(null);
    setKey("");
    setModels([]);
    setStatus("");
    void call("ai_config", { service: service.id }).then((saved) => {
      if (gone) return;
      setConfig(saved.baseUrl ? saved : { ...saved, baseUrl: service.baseUrl });
      // Список моделей нужен, чтобы сменить модель без ввода её имени.
      if (isReady(service, saved)) void call("ai_models", { service: service.id }).then((found) => !gone && setModels(found), () => {});
    });
    return () => {
      gone = true;
    };
  }, [service]);

  if (!config) return <div />;
  const ready = isReady(service, config);
  const change = (next: Partial<AiConfig>) => setConfig((c) => c && { ...c, ...next });

  const save = async (e: FormEvent) => {
    e.preventDefault();
    const { hasKey, ...stored } = config;
    if (!local && !hasKey && !key.trim()) {
      setFailed(true);
      return setStatus("Вставьте ключ");
    }
    setFailed(false);
    setStatus("Проверяю…");
    try {
      await call("ai_save", { service: service.id, config: stored, key: key.trim() || null });
      const found = await call("ai_models", { service: service.id }).catch((error) => {
        // Списка моделей у сервиса может и не быть: ключ от этого не хуже.
        if (/404/.test(String(error)) && service.models.length) return [];
        throw error;
      });
      setModels(found);
      const model = pickModel(found, stored.model, service.models);
      if (!model) throw local ? "В Ollama ещё нет моделей. Скачайте любую, например: ollama pull llama3.2" : "Укажите модель";
      await call("ai_save", { service: service.id, config: { ...stored, model }, key: null });
      setKey("");
      change({ model, hasKey: hasKey || Boolean(key.trim()) });
      setStatus("Подключено");
      if (!ready) onDone?.();
    } catch (error) {
      // Непринятый ключ не хранится.
      if (!hasKey && key.trim()) await call("ai_remove_key", { service: service.id }).catch(() => {});
      setFailed(true);
      setStatus(String(error));
    }
  };

  return (
    <form className="ai-settings" onSubmit={save}>
      {!ready && (
        <div className="connect">
          <strong>{local ? "Подключить Ollama" : `Подключить ${service.name}`}</strong>
          <p className="dim">{service.note}. {local ? "Установите Ollama, скачайте модель и нажмите «Подключить»." : "Создайте ключ на сайте, скопируйте и вставьте сюда — это нужно один раз."}</p>
          <button type="button" className="choice" onClick={() => void call("open_target", { target: service.keyPage, admin: false })}>
            <ExternalLink size={14} /> {local ? "Скачать Ollama" : "Получить ключ"}
          </button>
        </div>
      )}
      {!local && (
        <label>
          Ключ
          <input {...typingProps} type="password" autoComplete="off" value={key} placeholder={config.hasKey ? "Ключ сохранён, можно вставить другой" : "Вставьте ключ (Ctrl+V)"} onChange={(e) => setKey(e.target.value)} />
        </label>
      )}
      {ready && (
        <label>
          Модель
          <input {...typingProps} list={`models-${service.id}`} value={config.model} onChange={(e) => change({ model: e.target.value })} />
          <datalist id={`models-${service.id}`}>{models.map((m) => <option key={m} value={m} />)}</datalist>
        </label>
      )}
      <details>
        <summary>Прокси и адрес</summary>
        <label>
          Прокси
          <input {...typingProps} value={config.proxy} placeholder="socks5://127.0.0.1:1080" onChange={(e) => change({ proxy: e.target.value })} />
        </label>
        <label>
          Адрес API
          <input {...typingProps} value={config.baseUrl} onChange={(e) => change({ baseUrl: e.target.value })} />
        </label>
      </details>
      <footer>
        <button className="primary" type="submit">{ready ? "Сохранить и проверить" : "Подключить"}</button>
        {config.hasKey && (
          <button type="button" className="danger" onClick={() => void call("ai_remove_key", { service: service.id }).then(() => { change({ hasKey: false }); setStatus("Ключ удалён"); })}>
            Удалить ключ
          </button>
        )}
        <span className="spacer" />
        {ready && onDone && <button type="button" onClick={onDone}>К чату</button>}
      </footer>
      {status && <p className={failed ? "setup-status is-bad" : "setup-status"} role="status">{status}</p>}
      {!local && !ready && <p className="dim">{linux ? "Ключ хранится в связке ключей системы" : "Ключ шифруется средствами Windows"} и отправляется только на {new URL(service.baseUrl).host}.</p>}
    </form>
  );
}
