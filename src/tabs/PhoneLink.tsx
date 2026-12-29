// «Связь с Windows»: уведомления телефона, само приложение и набор номера.
import { FormEvent, useEffect, useState } from "react";
import { Bell, ExternalLink, Phone, Smartphone } from "lucide-react";
import { PhoneLink as Link, PhoneNotice, call, subscribe } from "../bridge";
import type { Settings } from "../settings";
import { typingProps } from "../typing";

const open = (target: string) => call("open_target", { target, admin: false });

/** Номер в том виде, который понимает набор: цифры и, может быть, плюс впереди. */
export function dialable(text: string): string | null {
  const number = text.replace(/[\s()-]/g, "");
  return /^\+?\d{2,15}$/.test(number) ? number : null;
}

export function ago(time: number, now: number): string {
  const minutes = Math.max(0, Math.floor((now - time) / 60_000));
  if (minutes < 1) return "сейчас";
  if (minutes < 60) return `${minutes} мин`;
  if (minutes < 24 * 60) return `${Math.floor(minutes / 60)} ч`;
  return `${Math.floor(minutes / 1440)} дн`;
}

type Props = {
  active: boolean;
  settings: Settings;
  save: (change: Partial<Settings>) => unknown;
  onError: (message: string) => void;
};

export function PhoneLink({ active, settings, save, onError }: Props) {
  const [link, setLink] = useState<Link | null>(null);
  const [number, setNumber] = useState("");
  const [refused, setRefused] = useState(false);
  const fail = (error: unknown) => onError(String(error));

  useEffect(() => {
    if (active) void call("phone_link").then(setLink, fail);
  }, [active, settings.phoneNotices]);
  useEffect(
    () => subscribe<PhoneNotice[]>("phone-notices", (notices) => setLink((l) => l && { ...l, notices })),
    [],
  );

  const enable = async () => {
    try {
      const allowed = await call("phone_link_ask");
      setRefused(!allowed);
      if (allowed) save({ phoneNotices: true });
    } catch (error) {
      fail(error);
    }
  };
  const dial = (e: FormEvent) => {
    e.preventDefault();
    const target = dialable(number);
    if (!target) return onError("Наберите номер, например +7 900 000-00-00");
    // Звонок начинает сам человек, уже в «Связи с Windows».
    open(`tel:${target}`).then(() => setNumber(""), fail);
  };

  if (!link) return <section className="card phone-link" />;
  const watching = settings.phoneNotices && link.allowed;

  return (
    <section className="card phone-link">
      <header>
        <span className="phone-badge"><Smartphone size={18} /></span>
        <span className="body-text">
          <strong>Связь с Windows</strong>
          <span className="line dim">{!link.installed ? "Приложение не установлено" : watching ? "Уведомления телефона на острове" : "Уведомления выключены"}</span>
        </span>
        {link.installed && (
          <button className="phone-open" aria-label="Открыть «Связь с Windows»" title="Открыть приложение: сообщения, фото, звонки и экран телефона" onClick={() => void open("ms-phone:").catch(fail)}>
            <ExternalLink size={14} />
          </button>
        )}
      </header>

      {!link.installed ? (
        <div className="phone-empty">
          <p className="dim">Свяжите телефон в приложении Microsoft: остров покажет его уведомления, звонок и переписка откроются одним нажатием.</p>
          <button className="phone-main" onClick={() => void open("ms-windows-store://pdp/?productid=9NMPJ99VJBWV").catch(fail)}>Установить из Microsoft Store</button>
        </div>
      ) : !watching ? (
        <div className="phone-empty">
          <Bell size={22} />
          <p className="dim">
            {refused
              ? "Windows не разрешила читать уведомления. Включите доступ в её настройках."
              : "Сообщения и пропущенные звонки телефона появятся на острове. Windows спросит разрешение; уведомления остальных программ — на отдельной вкладке."}
          </p>
          {refused ? (
            <button className="phone-main" onClick={() => void open("ms-settings:privacy-notifications").catch(fail)}>Настройки Windows</button>
          ) : (
            <button className="phone-main" onClick={() => void enable()}>Показывать уведомления</button>
          )}
        </div>
      ) : link.notices.length === 0 ? (
        <div className="phone-empty">
          <p className="dim">Новых уведомлений нет. Если они не приходят, проверьте в «Связи с Windows», что телефон подключён и уведомления включены.</p>
        </div>
      ) : (
        <ul className="phone-notices">
          {link.notices.map((n) => (
            <li key={n.id}>
              <button title="Открыть «Связь с Windows»" onClick={() => void open("ms-phone:").catch(fail)}>
                <span><strong className="line">{n.title}</strong><time className="dim">{ago(n.time, Date.now())}</time></span>
                <span className="phone-text dim">{n.text}</span>
              </button>
            </li>
          ))}
        </ul>
      )}

      {link.installed && (
        <footer>
          <form className="field" onSubmit={dial}>
            <input {...typingProps} inputMode="tel" value={number} placeholder="Позвонить: номер телефона" onChange={(e) => setNumber(e.target.value)} />
            <button aria-label="Набрать номер" title="Откроет набор номера"><Phone size={15} /></button>
          </form>
          {watching && <button className="phone-off" onClick={() => save({ phoneNotices: false })}>Не показывать уведомления</button>}
        </footer>
      )}
    </section>
  );
}
