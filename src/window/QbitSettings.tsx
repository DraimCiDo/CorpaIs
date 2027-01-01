import { tr } from "../i18n";
import { useEffect, useState } from "react";
import { call } from "../bridge";
import { Row } from "./controls";

export function QbitSettings() {
  const [port, setPort] = useState("8080");
  const [key, setKey] = useState("");
  const [saved, setSaved] = useState(false);
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState("");
  const message = status || tr("Настройте Web UI на 127.0.0.1. Обход авторизации и проброс порта не нужны.", "Set up the Web UI on 127.0.0.1. No authorization bypass or port forwarding needed.");
  useEffect(() => {
    let closed = false;
    call("qbit_port").then((value) => {
      if (!closed && value != null) {
        setPort(String(value)); setSaved(true); setStatus(tr(`Ключ для 127.0.0.1:${value} сохранён`, `Key for 127.0.0.1:${value} saved`));
      }
    }, (error) => { if (!closed) setStatus(String(error)); });
    return () => { closed = true; };
  }, []);

  const connect = async () => {
    setBusy(true);
    try {
      await call("qbit_connect", { port: Number(port), key });
      setKey(""); setSaved(true); setStatus(tr(`Подключено к 127.0.0.1:${port}`, `Connected to 127.0.0.1:${port}`));
    } catch (error) { setStatus(String(error)); }
    finally { setBusy(false); }
  };
  const forget = async () => {
    setBusy(true);
    try {
      await call("qbit_forget");
      setKey(""); setSaved(false); setStatus(tr("Ключ удалён с этого компьютера", "Key removed from this computer"));
    } catch (error) { setStatus(String(error)); }
    finally { setBusy(false); }
  };
  return <>
    <Row title={tr("Порт qBittorrent", "qBittorrent port")} note={tr("Порт локального Web UI, не порт входящих соединений BitTorrent", "Local Web UI port, not the incoming BitTorrent connection port")}>
      <input className="port" type="number" aria-label={tr("Порт qBittorrent", "qBittorrent port")} min={1} max={65535}
        value={port} disabled={busy} onChange={(e) => setPort(e.target.value)} />
    </Row>
    <Row title={tr("API-ключ qBittorrent", "qBittorrent API key")} note={tr("Настройки qBittorrent → Веб-интерфейс → Ключ API. Ключ защищён системой.", "qBittorrent settings → Web UI → API key. The key is protected by the system.")} wide>
      <input className="path" type="password" aria-label={tr("API-ключ qBittorrent", "qBittorrent API key")} placeholder={saved ? tr("Сохранён; введите новый для замены", "Saved; enter a new key to replace") : "qbt_…"}
        autoComplete="off" spellCheck={false} disabled={busy} value={key} onChange={(e) => setKey(e.target.value)} />
    </Row>
    <Row title={tr("Подключение qBittorrent", "qBittorrent connection")} note={message}>
      <span className="links">
        <button className="plain" disabled={busy || !key.trim() || !Number.isInteger(Number(port)) || Number(port) < 1 || Number(port) > 65535}
          onClick={() => void connect()}>{busy ? tr("Подождите…", "Please wait…") : tr("Проверить и сохранить", "Verify and save")}</button>
        {saved && <button className="plain" disabled={busy} onClick={() => void forget()}>{tr("Удалить ключ", "Remove key")}</button>}
      </span>
    </Row>
  </>;
}
