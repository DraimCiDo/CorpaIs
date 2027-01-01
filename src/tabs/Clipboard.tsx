import { tr } from "../islandI18n";
import { KeyboardEvent, useCallback, useEffect, useState } from "react";
import { Image, Pin, Search, Trash2, Type, X } from "lucide-react";
import { Clip, call, onClipboard } from "../bridge";
import { typingProps } from "../typing";

function ago(time: number): string {
  const minutes = Math.floor((Date.now() - time) / 60_000);
  if (minutes < 1) return tr("только что", "just now");
  if (minutes < 60) return tr(`${minutes} мин`, `${minutes} min`);
  if (minutes < 60 * 24) return tr(`${Math.floor(minutes / 60)} ч`, `${Math.floor(minutes / 60)} h`);
  return tr(`${Math.floor(minutes / 60 / 24)} дн`, `${Math.floor(minutes / 60 / 24)} d`);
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
          placeholder={tr("Поиск по истории", "Search history")}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={onKeyDown}
        />
        <button
          title={tr("Очистить всё, кроме закреплённого", "Clear all except pinned")}
          className={confirming ? "danger" : undefined}
          onClick={() => {
            if (confirming) void run(call("clip_clear"));
            setConfirming(!confirming);
          }}
        >
          {confirming ? tr("Точно очистить?", "Clear history?") : <Trash2 size={16} />}
        </button>
      </div>

      {clips.length === 0 ? (
        <p className="empty">{query ? tr("Ничего не нашлось", "No results") : tr("Скопируйте что-нибудь, и оно появится здесь", "Copy something to see it here")}</p>
      ) : (
        <ul className="clips">
          {clips.map((clip, index) => (
            <li key={clip.id} id={`clip-${clip.id}`} className={index === selected ? "is-selected" : undefined}>
              <button className="clip" onMouseEnter={() => setSelected(index)} onClick={() => copy(clip)}>
                <span className="kind">
                  {clip.preview ? <img src={clip.preview} alt="" /> : clip.text === null ? <Image size={16} /> : <Type size={16} />}
                </span>
                <span className="body-text">
                  <span className="line">{clip.text?.trim() ?? tr("Картинка", "Image")}</span>
                  <span className="line dim">
                    {copied === clip.id ? tr("Скопировано", "Copied") : <>{clip.source && `${clip.source} · `}{ago(clip.created)}</>}
                  </span>
                </span>
              </button>
              <button
                className={clip.pinned ? "row-tool is-on" : "row-tool"}
                aria-label={clip.pinned ? tr("Открепить", "Unpin") : tr("Закрепить", "Pin")}
                onClick={() => void run(call("clip_pin", { id: clip.id }))}
              >
                <Pin size={14} />
              </button>
              <button className="row-tool" aria-label={tr("Удалить", "Delete")} onClick={() => void run(call("clip_remove", { id: clip.id }))}>
                <X size={14} />
              </button>
            </li>
          ))}
        </ul>
      )}
      <footer className="hint">{tr("Клик — копировать", "Click to copy")}</footer>
    </div>
  );
}
