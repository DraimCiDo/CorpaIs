import { tr } from "./islandI18n";
import { KeyboardEvent, useEffect, useRef, useState } from "react";
import { CornerDownLeft, Search } from "lucide-react";
import QRCode from "qrcode";
import { AppIcon, iconSource, isGameTarget } from "./dock/AppIcon";
import type { Result } from "./commands";
import { useSearch } from "./useSearch";
import { useResultSelection } from "./useResultSelection";
import { startTyping, typingProps } from "./typing";

type Props = {
  /** Сказанное голосом: подставляется в строку. */
  initial?: string;
  /** `launched` — запущена программа, фокус забрала она. */
  close: (launched: boolean) => void;
  openTab: (tab: string) => void;
  onError: (message: string) => void;
};

function ResultIcon({ result }: { result: Result }) {
  if (result.source === "apps" && result.target && isGameTarget(result.gameUrl ?? result.target)) {
    const [app, exe] = iconSource(result.target, result.gameUrl);
    return <AppIcon app={app} exe={exe} size={18} />;
  }
  return <result.icon size={18} />;
}

export function CommandBar({ initial = "", close, openTab, onError }: Props) {
  const input = useRef<HTMLInputElement>(null);
  const [query, setQuery] = useState(initial);
  const [armed, setArmed] = useState<string | null>(null);
  const [qr, setQr] = useState<string | null>(null);

  useEffect(() => void startTyping(input.current!), []);

  useEffect(() => {
    setArmed(null);
    setQr(null);
  }, [query]);

  const results = useSearch(query, openTab, onError);
  const { selected, select, move } = useResultSelection(results, query);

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
      move(step);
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
          placeholder={tr("Программа, файл, пример, «таймер 10 мин»…", "App, file, calculation, \"timer 10 min\"…")}
          aria-label={tr("Команда", "Command")}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={onKeyDown}
        />
        <kbd>Alt+Space</kbd>
      </div>
      {qr ? (
        <div className="qr command-qr"><img src={qr} alt={tr("QR-код", "QR code")} /></div>
      ) : (
        <ul>
          {results.map((result, index) => (
            <li key={result.id}>
              <button
                className={index === selected ? "is-selected" : undefined}
                onPointerMove={() => select(index)}
                onClick={() => void run(result, false, false)}
              >
                <ResultIcon result={result} />
                <span className="line">{result.title}</span>
                <span className="line dim">{armed === result.id ? tr("Нажмите ещё раз", "Press again") : result.hint}</span>
                {index === selected && <CornerDownLeft size={13} />}
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
