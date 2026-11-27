import { KeyboardEvent, useCallback, useEffect, useState } from "react";
import { Image, Pin, Search, Trash2, Type, X } from "lucide-react";
import { Clip, call, onClipboard } from "../bridge";
import { typingProps } from "../typing";

function ago(time: number): string {
  const minutes = Math.floor((Date.now() - time) / 60_000);
  if (minutes < 1) return "только что";
  if (minutes < 60) return `${minutes} мин`;
  if (minutes < 60 * 24) return `${Math.floor(minutes / 60)} ч`;
  return `${Math.floor(minutes / 60 / 24)} дн`;
}

export function Clipboard({ active, onError }: { active: boolean; onError: (message: string) => void }) {
  const [query, setQuery] = useState("");
  const [clips, setClips] = useState<Clip[]>([]);
  const [selected, setSelected] = useState(0);
  const [confirming, setConfirming] = useState(false);
  const [copied, setCopied] = useState<number | null>(null);

  const reload = useCallback(async () => {
    setClips(await call("clips", { query }));
  }, [query]);

  useEffect(() => {
    if (!active) return;
    setConfirming(false);
    void reload();
    return onClipboard(() => void reload());
  }, [active, reload]);

  useEffect(() => setSelected(0), [query, active]);

  useEffect(() => {
    if (copied === null) return;
    const timer = setTimeout(() => setCopied(null), 1500);
    return () => clearTimeout(timer);
  }, [copied]);

  const run = async (task: Promise<void>) => {
    try {
      await task;
      await reload();
    } catch (e) {
      onError(String(e));
    }
  };

  // Щелчок только копирует: вставляет человек сам, куда захочет.
  const copy = (clip: Clip) => {
    void run(call("clip_use", { id: clip.id }).then(() => setCopied(clip.id)));
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const next = selected + (e.key === "ArrowDown" ? 1 : -1);
      const index = Math.max(0, Math.min(clips.length - 1, next));
      setSelected(index);
      document.getElementById(`clip-${clips[index]?.id}`)?.scrollIntoView({ block: "nearest" });
    } else if (e.key === "Enter" && clips[selected]) {
      copy(clips[selected]);
    }
  };

  return (
    <div className="column">
      <div className="search">
        <Search size={16} />
        <input
          {...typingProps}
          value={query}
          placeholder="Поиск по истории"
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={onKeyDown}
        />
        <button
          title="Очистить всё, кроме закреплённого"
          className={confirming ? "danger" : undefined}
          onClick={() => {
            if (confirming) void run(call("clip_clear"));
            setConfirming(!confirming);
          }}
        >
          {confirming ? "Точно очистить?" : <Trash2 size={16} />}
        </button>
      </div>

      {clips.length === 0 ? (
        <p className="empty">{query ? "Ничего не нашлось" : "Скопируйте что-нибудь, и оно появится здесь"}</p>
      ) : (
        <ul className="clips">
          {clips.map((clip, index) => (
            <li key={clip.id} id={`clip-${clip.id}`} className={index === selected ? "is-selected" : undefined}>
              <button className="clip" onMouseEnter={() => setSelected(index)} onClick={() => copy(clip)}>
                <span className="kind">
                  {clip.preview ? <img src={clip.preview} alt="" /> : clip.text === null ? <Image size={16} /> : <Type size={16} />}
                </span>
                <span className="body-text">
                  <span className="line">{clip.text?.trim() ?? "Картинка"}</span>
                  <span className="line dim">
                    {copied === clip.id ? "Скопировано" : <>{clip.source && `${clip.source} · `}{ago(clip.created)}</>}
                  </span>
                </span>
              </button>
              <button
                className={clip.pinned ? "row-tool is-on" : "row-tool"}
                aria-label={clip.pinned ? "Открепить" : "Закрепить"}
                onClick={() => void run(call("clip_pin", { id: clip.id }))}
              >
                <Pin size={14} />
              </button>
              <button className="row-tool" aria-label="Удалить" onClick={() => void run(call("clip_remove", { id: clip.id }))}>
                <X size={14} />
              </button>
            </li>
          ))}
        </ul>
      )}
      <footer className="hint">Клик — копировать</footer>
    </div>
  );
}
