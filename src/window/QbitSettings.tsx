import { useEffect, useState } from "react";
import { call } from "../bridge";
import { Row } from "./controls";

export function QbitSettings() {
  const [port, setPort] = useState("8080");
  const [key, setKey] = useState("");
  const [saved, setSaved] = useState(false);
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState("Настройте Web UI на 127.0.0.1. Обход авторизации и проброс порта не нужны.");
  useEffect(() => {
    let closed = false;
    call("qbit_port").then((value) => {
      if (!closed && value != null) {
        setPort(String(value)); setSaved(true); setStatus(`Ключ для 127.0.0.1:${value} сохранён`);
      }
    }, (error) => { if (!closed) setStatus(String(error)); });
    return () => { closed = true; };
  }, []);

  const connect = async () => {
    setBusy(true);
    try {
      await call("qbit_connect", { port: Number(port), key });
      setKey(""); setSaved(true); setStatus(`Подключено к 127.0.0.1:${port}`);
    } catch (error) { setStatus(String(error)); }
    finally { setBusy(false); }
  };
  const forget = async () => {
    setBusy(true);
    try {
      await call("qbit_forget");
      setKey(""); setSaved(false); setStatus("Ключ удалён с этого компьютера");
    } catch (error) { setStatus(String(error)); }
    finally { setBusy(false); }
  };
  return <>
    <Row title="Порт qBittorrent" note="Порт локального Web UI, не порт входящих соединений BitTorrent">
      <input className="port" type="number" aria-label="Порт qBittorrent" min={1} max={65535}
        value={port} disabled={busy} onChange={(e) => setPort(e.target.value)} />
    </Row>
    <Row title="API-ключ qBittorrent" note="Настройки qBittorrent → Веб-интерфейс → Ключ API. Ключ защищён системой." wide>
      <input className="path" type="password" aria-label="API-ключ qBittorrent" placeholder={saved ? "Сохранён; введите новый для замены" : "qbt_…"}
        autoComplete="off" spellCheck={false} disabled={busy} value={key} onChange={(e) => setKey(e.target.value)} />
    </Row>
    <Row title="Подключение qBittorrent" note={status}>
      <span className="links">
        <button className="plain" disabled={busy || !key.trim() || !Number.isInteger(Number(port)) || Number(port) < 1 || Number(port) > 65535}
          onClick={() => void connect()}>{busy ? "Подождите…" : "Проверить и сохранить"}</button>
        {saved && <button className="plain" disabled={busy} onClick={() => void forget()}>Удалить ключ</button>}
      </span>
    </Row>
  </>;
}
