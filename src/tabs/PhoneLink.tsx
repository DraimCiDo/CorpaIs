import { tr } from "../islandI18n";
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
  if (minutes < 1) return tr("сейчас", "now");
  if (minutes < 60) return tr(`${minutes} мин`, `${minutes} min`);
  if (minutes < 24 * 60) return tr(`${Math.floor(minutes / 60)} ч`, `${Math.floor(minutes / 60)} h`);
  return tr(`${Math.floor(minutes / 1440)} дн`, `${Math.floor(minutes / 1440)} d`);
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
    if (!target) return onError(tr("Наберите номер, например +7 900 000-00-00", "Enter a phone number, e.g. +1 202 555 0100"));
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
          <strong>{tr("Связь с Windows", "Phone Link")}</strong>
          <span className="line dim">{!link.installed ? tr("Приложение не установлено", "App not installed") : watching ? tr("Уведомления телефона на острове", "Phone notifications on the island") : tr("Уведомления выключены", "Notifications disabled")}</span>
        </span>
        {link.installed && (
          <button className="phone-open" aria-label={tr("Открыть «Связь с Windows»", "Open Phone Link")} title={tr("Открыть приложение: сообщения, фото, звонки и экран телефона", "Open app: messages, photos, calls and phone screen")} onClick={() => void open("ms-phone:").catch(fail)}>
            <ExternalLink size={14} />
          </button>
        )}
      </header>

      {!link.installed ? (
        <div className="phone-empty">
          <p className="dim">{tr("Свяжите телефон в приложении Microsoft: остров покажет его уведомления, звонок и переписка откроются одним нажатием.", "Link your phone in Microsoft's app: notifications appear in the island, and calls and messages open with one click.")}</p>
          <button className="phone-main" onClick={() => void open("ms-windows-store://pdp/?productid=9NMPJ99VJBWV").catch(fail)}>{tr("Установить из Microsoft Store", "Install from Microsoft Store")}</button>
        </div>
      ) : !watching ? (
        <div className="phone-empty">
          <Bell size={22} />
          <p className="dim">
            {refused
              ? tr("Windows не разрешила читать уведомления. Включите доступ в её настройках.", "Windows denied notification access. Enable access in Settings.")
              : tr("Сообщения и пропущенные звонки телефона появятся на острове. Windows спросит разрешение; уведомления остальных программ — на отдельной вкладке.", "Phone messages and missed calls will appear here. Windows asks for permission; other app notifications have their own tab.")}
          </p>
          {refused ? (
            <button className="phone-main" onClick={() => void open("ms-settings:privacy-notifications").catch(fail)}>{tr("Настройки Windows", "Windows settings")}</button>
          ) : (
            <button className="phone-main" onClick={() => void enable()}>{tr("Показывать уведомления", "Show notifications")}</button>
          )}
        </div>
      ) : link.notices.length === 0 ? (
        <div className="phone-empty">
          <p className="dim">{tr("Новых уведомлений нет. Если они не приходят, проверьте в «Связи с Windows», что телефон подключён и уведомления включены.", "No new notifications. If none arrive, check that Phone Link is connected and notifications are enabled.")}</p>
        </div>
      ) : (
        <ul className="phone-notices">
          {link.notices.map((n) => (
            <li key={n.id}>
              <button title={tr("Открыть «Связь с Windows»", "Open Phone Link")} onClick={() => void open("ms-phone:").catch(fail)}>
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
            <input {...typingProps} inputMode="tel" value={number} placeholder={tr("Позвонить: номер телефона", "Call: phone number")} onChange={(e) => setNumber(e.target.value)} />
            <button aria-label={tr("Набрать номер", "Dial number")} title={tr("Откроет набор номера", "Opens the dialer")}><Phone size={15} /></button>
          </form>
          {watching && <button className="phone-off" onClick={() => save({ phoneNotices: false })}>{tr("Не показывать уведомления", "Hide notifications")}</button>}
        </footer>
      )}
    </section>
  );
}
