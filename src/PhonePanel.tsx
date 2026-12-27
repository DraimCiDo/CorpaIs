import { useEffect, useState } from "react";
import { QrCode } from "lucide-react";
import QRCode from "qrcode";
import { call } from "./bridge";
import { useStore } from "./store";
import { shelfStore } from "./stores";

/** Передача файлов с телефона и на него по домашней сети. */
export function PhonePanel({ onError }: { onError: (message: string) => void }) {
  const [url, setUrl] = useState<string | null>(null);
  const [qr, setQr] = useState("");
  const items = useStore(shelfStore);

  useEffect(() => void call("phone_status").then(setUrl), []);
  useEffect(() => {
    if (url) void QRCode.toDataURL(url, { margin: 1, width: 300 }).then(setQr);
  }, [url]);
  useEffect(() => {
    if (url) void call("phone_share", { paths: items.map((i) => i.path) });
  }, [url, items]);

  const toggle = async () => {
    try {
      if (url) {
        await call("phone_stop");
        setUrl(null);
      } else setUrl(await call("phone_start"));
    } catch (error) {
      onError(String(error));
    }
  };

  return (
    <aside className={url ? "card phone is-on" : "card phone"}>
      {url && qr ? <img src={qr} alt="QR-код с адресом для телефона" /> : <span className="phone-badge"><QrCode size={18} /></span>}
      <span className="body-text">
        <strong>{url ? "Наведите камеру телефона" : "Передать по Wi-Fi"}</strong>
        <span className="dim">
          {url ? "Файлы с полки можно скачать, фото и текст — прислать сюда. Только домашняя сеть: связь не шифруется" : "Фото, файлы и текст по QR-коду, без приложений"}
        </span>
        {url && <button className="link" title={url} onClick={() => void call("copy_text", { text: url })}>Копировать адрес</button>}
      </span>
      <button className={url ? "phone-open" : "phone-main"} onClick={() => void toggle()}>{url ? "Отключить" : "Включить"}</button>
    </aside>
  );
}
