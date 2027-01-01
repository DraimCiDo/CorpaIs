import { tr } from "../islandI18n";
// Уведомления всех программ Windows на одной вкладке.
import { useState } from "react";
import { Bell, BellOff, Trash2, X } from "lucide-react";
import { AppNotices, PhoneNotice, call } from "../bridge";
import { AppIcon } from "../dock/AppIcon";
import type { Settings } from "../settings";
import { usePoll } from "../usePoll";
import { ago } from "./PhoneLink";
import "./tools.css";

type Props = {
  active: boolean;
  settings: Settings;
  save: (change: Partial<Settings>) => unknown;
  onError: (message: string) => void;
};

/** Программы в порядке самых свежих сообщений. */
export function byApp(list: PhoneNotice[]): [app: string, list: PhoneNotice[]][] {
  const groups = new Map<string, PhoneNotice[]>();
  for (const notice of list) groups.set(notice.source, [...(groups.get(notice.source) ?? []), notice]);
  return [...groups.values()].map((group) => [group[0].app || tr("Программа", "App"), group]);
}

export function Notices({ active, settings, save, onError }: Props) {
  const [found, setFound] = useState<AppNotices | null>(null);
  const [refused, setRefused] = useState(false);
  const refresh = async () => setFound(await call("notices"));
  usePoll(refresh, 3000, active);
  const fail = (e: unknown) => onError(String(e));

  const remove = (ids: number[]) => {
    setFound((f) => f && { ...f, list: f.list.filter((n) => !ids.includes(n.id)) });
    void call("notices_remove", { ids }).catch(fail);
  };
  const ask = () =>
    void call("phone_link_ask").then((allowed) => {
      setRefused(!allowed);
      return refresh();
    }).catch(fail);

  if (!found) return <div />;
  if (!found.allowed) {
    return (
      <div className="tool-empty">
        <Bell size={26} />
        <p>{refused ? tr("Windows не разрешила читать уведомления. Включите доступ в её настройках.", "Windows denied notification access. Enable access in Settings.") : tr("Здесь соберутся уведомления всех программ. Windows спросит разрешение; они остаются на этом компьютере.", "Notifications from all apps appear here. Windows asks for permission; they remain on this computer.")}</p>
        {refused
          ? <button className="tool-main" onClick={() => void call("open_target", { target: "ms-settings:privacy-notifications", admin: false }).catch(fail)}>{tr("Настройки Windows", "Windows settings")}</button>
          : <button className="tool-main" onClick={ask}>{tr("Показывать уведомления", "Show notifications")}</button>}
      </div>
    );
  }
  return (
    <div className="tool-page">
      <header className="tool-head">
        <strong>{tr("Уведомления", "Notifications")}{found.list.length > 0 && <span className="dim"> {found.list.length}</span>}</strong>
        <button aria-pressed={settings.evNotices} onClick={() => save({ evNotices: !settings.evNotices })} title={tr("Показывать новое карточкой на острове", "Show new notifications as island cards")}>
          {settings.evNotices ? <Bell size={15} /> : <BellOff size={15} />}{settings.evNotices ? tr("Карточки включены", "Cards enabled") : tr("Карточки выключены", "Cards disabled")}
        </button>
        <button disabled={!found.list.length} onClick={() => remove(found.list.map((n) => n.id))}><Trash2 size={15} />{tr("Очистить", "Clear")}</button>
      </header>
      {!found.list.length ? <div className="tool-empty"><p>{tr("Новых уведомлений нет", "No new notifications")}</p></div> : (
        <div className="tool-scroll">
          {byApp(found.list).map(([app, list]) => (
            <section key={list[0].source} className="card notice-group">
              <header>
                <AppIcon app={list[0].source} exe="" size={18} />
                <strong className="line">{app}</strong>
                <button aria-label={tr(`Убрать все: ${app}`, `Remove all: ${app}`)} title={tr("Убрать все", "Remove all")} onClick={() => remove(list.map((n) => n.id))}><X size={14} /></button>
              </header>
              {list.map((n) => (
                <div key={n.id} className="notice-row">
                  <button title={tr("Открыть программу", "Open app")} onClick={() => void call("open_target", { target: `shell:AppsFolder\\${n.source}`, admin: false }).then(() => remove([n.id]), fail)}>
                    <span><b className="line">{n.title}</b><time className="dim">{ago(n.time, Date.now())}</time></span>
                    {n.text && <span className="notice-text dim">{n.text}</span>}
                  </button>
                  <button aria-label={tr(`Убрать: ${n.title}`, `Remove: ${n.title}`)} onClick={() => remove([n.id])}><X size={13} /></button>
                </div>
              ))}
            </section>
          ))}
        </div>
      )}
    </div>
  );
}
