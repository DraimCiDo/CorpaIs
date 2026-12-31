import { useEffect, useState } from "react";
import { File as FileIcon, GripVertical, Maximize2, Trash2, X } from "lucide-react";
import { FileInfo, call } from "../bridge";
import { useDragOut } from "../drag";
import { useStore } from "../store";
import { shelfStore } from "../stores";
import { PhonePanel } from "../PhonePanel";
import { linux } from "../platform";
import type { Settings } from "../settings";
import { PhoneLink } from "./PhoneLink";

const clock = new Intl.DateTimeFormat("ru-RU", { hour: "2-digit", minute: "2-digit" });
const day = new Intl.DateTimeFormat("ru-RU", { day: "numeric", month: "short" });
const when = (time: number) =>
  new Date(time).toDateString() === new Date().toDateString() ? clock.format(time) : day.format(time);

type Props = {
  active: boolean;
  settings: Settings;
  save: (change: Partial<Settings>) => unknown;
  onError: (message: string) => void;
};

/** Телефон: «Связь с Windows», передача по Wi-Fi и полка для файлов. */
export function Shelf({ active, settings, save, onError }: Props) {
  const items = useStore(shelfStore);
  const [files, setFiles] = useState<Record<string, FileInfo>>({});
  const drag = useDragOut(onError);

  useEffect(() => {
    if (!active || !items.length) return;
    void call("file_info", { paths: items.map((i) => i.path) }).then((found) =>
      setFiles(Object.fromEntries(found.map((f) => [f.path, f]))),
    );
  }, [active, items]);

  const remove = (path: string) => shelfStore.set((list) => list.filter((i) => i.path !== path));
  const existing = items.map((i) => i.path).filter((path) => files[path]?.exists);

  const list = !items.length ? (
    <p className="empty drop">Полка: перетащите сюда файлы, они подождут, пока понадобятся</p>
  ) : (
    <div className="column">
      <div className="shelf-bar">
        <button className="card" disabled={!existing.length} {...drag(existing, files[existing[0]]?.icon ?? null)}>
          <GripVertical size={16} /> Перетащить все {existing.length}
        </button>
        <button onClick={() => shelfStore.set(() => [])}>
          <Trash2 size={16} /> Очистить
        </button>
      </div>
      <ul className="shelf">
        {items.map(({ path, added }) => {
          const file = files[path];
          const missing = file && !file.exists;
          return (
            <li key={path} className={missing ? "is-missing" : undefined}>
              <button
                title={`${path}\nДвойной клик — открыть, правый — показать в папке`}
                {...(missing ? {} : drag([path], file?.icon ?? null))}
                onDoubleClick={() => call("open_target", { target: path, admin: false }).catch((e) => onError(String(e)))}
                onContextMenu={(e) => {
                  e.preventDefault();
                  void call("reveal", { path }).catch((error) => onError(String(error)));
                }}
              >
                {file?.icon ? <img src={file.icon} alt="" draggable={false} /> : <FileIcon size={44} strokeWidth={1.2} />}
                <span className="line">{file?.name ?? path}</span>
                <span className="line dim">{missing ? "файла нет" : when(added)}</span>
              </button>
              <button className="remove" aria-label="Убрать с полки" onClick={() => remove(path)}>
                <X size={12} />
              </button>
            </li>
          );
        })}
      </ul>
      <footer className="hint">Тяните файл в любое окно · двойной клик — открыть</footer>
    </div>
  );

  return (
    <div className={linux ? "shelf-tab no-link" : "shelf-tab"}>
      {/* «Связь с Windows» есть только в Windows. */}
      {!linux && <PhoneLink active={active} settings={settings} save={save} onError={onError} />}
      <div className="column">
        <PhonePanel onError={onError} />
        {!linux && (
          <div className="shelf-bar">
            <button onClick={() => void call("fx_open", { folder: null }).catch((e) => onError(String(e)))}>
              <Maximize2 size={16} /> Окно «Файлы»
            </button>
          </div>
        )}
        {list}
      </div>
    </div>
  );
}
