import { KeyboardEvent, useEffect, useRef, useState } from "react";
import { CornerDownLeft, Search } from "lucide-react";
import QRCode from "qrcode";
import { Result, askResult, instantResults, searchResults, webResult } from "./commands";
import { startTyping, typingProps } from "./typing";

type Props = {
  /** Сказанное голосом: подставляется в строку. */
  initial?: string;
  /** `launched` — запущена программа, фокус забрала она. */
  close: (launched: boolean) => void;
  openTab: (tab: string) => void;
  onError: (message: string) => void;
};

export function CommandBar({ initial = "", close, openTab, onError }: Props) {
  const input = useRef<HTMLInputElement>(null);
  const [query, setQuery] = useState(initial);
  const [found, setFound] = useState<{ query: string; first: Result[]; rest: Result[] }>({ query: "", first: [], rest: [] });
  const [selected, setSelected] = useState(0);
  const [armed, setArmed] = useState<string | null>(null);
  const [qr, setQr] = useState<string | null>(null);

  useEffect(() => void startTyping(input.current!), []);

  useEffect(() => {
    setSelected(0);
    setArmed(null);
    setQr(null);
    let stale = false;
    const timer = setTimeout(() => {
      searchResults(query)
        .then((next) => !stale && setFound({ query, ...next }))
        .catch((e) => !stale && onError(String(e)));
    }, 120);
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  }, [query, onError]);

  const current = found.query === query ? found : { first: [], rest: [] };
  const text = query.trim();
  const results = [
    ...current.first,
    ...instantResults(query, { openTab }),
    ...current.rest,
  ].slice(0, 6);
  // Вопрос ИИ и поиск есть всегда и не вытесняются находками.
  if (text && !text.startsWith(">")) results.push(askResult(text, { openTab }), webResult(text));

  const run = async (result: Result, admin: boolean, folder: boolean) => {
    if (result.confirm && armed !== result.id) return setArmed(result.id);
    try {
      if (result.qr) {
        return setQr(await QRCode.toDataURL(result.qr, { margin: 2, width: 280 }));
      }
      await result.run({ admin, folder });
      // Переход на вкладку сам меняет вид острова.
      if (!result.id.startsWith("tab-")) close(Boolean(result.launches));
    } catch (e) {
      onError(String(e));
    }
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const step = e.key === "ArrowDown" ? 1 : -1;
      setSelected((selected + step + results.length) % (results.length || 1));
      setArmed(null);
    } else if (e.key === "Enter" && results[selected]) {
      e.preventDefault();
      void run(results[selected], e.ctrlKey && e.shiftKey, e.ctrlKey && !e.shiftKey);
    }
  };

  return (
    <div className="command">
      <div className="command-input">
        <Search size={18} />
        <input
          ref={input}
          {...typingProps}
          value={query}
          placeholder="Программа, файл, пример, «таймер 10 мин»…"
          aria-label="Команда"
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={onKeyDown}
        />
        <kbd>Alt+Space</kbd>
      </div>
      {qr ? (
        <div className="qr command-qr"><img src={qr} alt="QR-код" /></div>
      ) : (
        <ul>
          {results.map((result, index) => (
            <li key={result.id}>
              <button
                className={index === selected ? "is-selected" : undefined}
                onMouseEnter={() => setSelected(index)}
                onClick={() => void run(result, false, false)}
              >
                <result.icon size={18} />
                <span className="line">{result.title}</span>
                <span className="line dim">{armed === result.id ? "Нажмите ещё раз" : result.hint}</span>
                {index === selected && <CornerDownLeft size={13} />}
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
