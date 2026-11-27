import { PointerEvent, useEffect, useRef, useState } from "react";
import { startDrag } from "@crabnebula/tauri-plugin-drag";
import { File as FileIcon, GripVertical, Trash2, X } from "lucide-react";
import { FileInfo, call, inTauri } from "../bridge";
import { useStore } from "../store";
import { shelfStore } from "../stores";
import { PhonePanel } from "../PhonePanel";

/** Значок под курсором, если у файла своего нет: один прозрачный пиксель. */
const BLANK =
  "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";

const clock = new Intl.DateTimeFormat("ru-RU", { hour: "2-digit", minute: "2-digit" });
const day = new Intl.DateTimeFormat("ru-RU", { day: "numeric", month: "short" });
const when = (time: number) =>
  new Date(time).toDateString() === new Date().toDateString() ? clock.format(time) : day.format(time);

/** Начинает перетаскивание, когда мышь с нажатой кнопкой сдвинулась. */
function useDragOut(onError: (message: string) => void) {
  const from = useRef<{ x: number; y: number } | null>(null);
  return (paths: string[], icon: string | null) => ({
    onPointerDown: (e: PointerEvent) => {
      if (e.button === 0) from.current = { x: e.clientX, y: e.clientY };
    },
    onPointerMove: (e: PointerEvent) => {
      const start = from.current;
      if (!start || e.buttons !== 1 || Math.hypot(e.clientX - start.x, e.clientY - start.y) < 6) return;
      from.current = null;
      if (inTauri) startDrag({ item: paths, icon: icon ?? BLANK }).catch((error) => onError(String(error)));
    },
  });
}

export function Shelf({ active, onError }: { active: boolean; onError: (message: string) => void }) {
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
    <p className="empty drop">Перетащите сюда файлы: они подождут, пока понадобятся</p>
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
    <div className="shelf-tab">
      <PhonePanel onError={onError} />
      {list}
    </div>
  );
}
