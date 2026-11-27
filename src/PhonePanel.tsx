import { useEffect, useState } from "react";
import { Smartphone } from "lucide-react";
import QRCode from "qrcode";
import { call } from "./bridge";
import { useStore } from "./store";
import { shelfStore } from "./stores";

/** Связь с телефоном рядом с полкой. */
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
    <aside className="card phone">
      <strong><Smartphone size={14} /> Телефон</strong>
      {url ? (
        <>
          <img src={qr} alt="QR-код с адресом для телефона" />
          <button className="link" title={url} onClick={() => void call("copy_text", { text: url })}>Копировать адрес</button>
          <small className="dim">Только домашняя сеть: связь не шифруется</small>
        </>
      ) : (
        <p className="dim">Фото, файлы и текст с телефона по QR-коду, через домашнюю Wi-Fi</p>
      )}
      <button className="phone-toggle" onClick={() => void toggle()}>{url ? "Отключить" : "Подключить"}</button>
    </aside>
  );
}
