import { useState } from "react";
import { ClipboardPaste, Copy, Undo2 } from "lucide-react";
import QRCode from "qrcode";
import { ACTIONS, transform } from "../ai";
import { call } from "../bridge";
import * as t from "../text";
import { typingProps } from "../typing";

const TOOLS: [label: string, apply: (text: string) => string][] = [
  ["Раскладка", t.fixLayout],
  ["ВЕРХНИЙ", t.upper],
  ["нижний", t.lower],
  ["Каждое Слово", t.titleCase],
  ["Предложение", t.sentenceCase],
  ["Транслит", t.translit],
  ["Убрать переносы", t.joinLines],
  ["Лишние пробелы", t.squeezeSpaces],
  ["JSON красиво", t.jsonPretty],
  ["JSON в строку", t.jsonCompact],
  ["→ Base64", t.toBase64],
  ["Base64 →", t.fromBase64],
  ["→ URL", t.urlEncode],
  ["URL →", t.urlDecode],
];

export function TextTools({ onError }: { onError: (message: string) => void }) {
  const [text, setText] = useState("");
  const [previous, setPrevious] = useState<string | null>(null);
  const [qr, setQr] = useState<string | null>(null);
  const [ai, setAi] = useState(false);
  const [working, setWorking] = useState(false);
  const count = t.stats(text);

  const ask = async (instruction: string) => {
    const source = text;
    setPrevious(source);
    setQr(null);
    setWorking(true);
    try {
      await transform(instruction, source, setText);
    } catch (error) {
      setText(source);
      onError(String(error));
    } finally {
      setWorking(false);
    }
  };

  const replace = (next: string) => {
    setPrevious(text);
    setText(next);
    setQr(null);
  };

  const apply = (tool: (text: string) => string) => {
    try {
      replace(tool(text));
    } catch {
      onError("Этот текст так преобразовать нельзя");
    }
  };

  const showQr = async () => {
    try {
      setQr(await QRCode.toDataURL(text, { margin: 2, width: 280, errorCorrectionLevel: "M" }));
    } catch {
      onError("Текст слишком длинный для QR-кода");
    }
  };

  return (
    <div className="text-tools">
      <div className="column">
        {qr ? (
          <button className="card qr" title="Вернуться к тексту" onClick={() => setQr(null)}>
            <img src={qr} alt="QR-код текста" />
          </button>
        ) : (
          <textarea
            {...typingProps}
            className="card"
            value={text}
            placeholder="Вставьте текст кнопкой внизу или щёлкните и печатайте"
            spellCheck={false}
            onChange={(e) => setText(e.target.value)}
          />
        )}
        <footer className="text-footer">
          <span className="dim">
            {count.characters} симв. · {count.withoutSpaces} без пробелов · {count.words} слов · {count.lines} стр.
          </span>
          <button
            title="Отменить"
            disabled={previous === null}
            onClick={() => {
              setText(previous!);
              setPrevious(null);
              setQr(null);
            }}
          >
            <Undo2 size={16} />
          </button>
          <button title="Вставить из буфера" onClick={() => void call("clipboard_text").then(replace)}>
            <ClipboardPaste size={16} />
          </button>
          <button title="Копировать" disabled={!text} onClick={() => call("copy_text", { text }).catch((e) => onError(String(e)))}>
            <Copy size={16} />
          </button>
        </footer>
      </div>
      <div className="column">
        <div className="switch">
          <button aria-pressed={!ai} onClick={() => setAi(false)}>Инструменты</button>
          <button aria-pressed={ai} onClick={() => setAi(true)}>ИИ</button>
        </div>
        <div className="tool-grid">
          {ai ? (
            ACTIONS.map(([label, instruction]) => (
              <button key={label} className="card" disabled={!text || working} onClick={() => void ask(instruction)}>
                {label}
              </button>
            ))
          ) : (
            <>
              {TOOLS.map(([label, tool]) => (
                <button key={label} className="card" disabled={!text || working} onClick={() => apply(tool)}>
                  {label}
                </button>
              ))}
              <button className="card" disabled={!text} onClick={() => void showQr()}>
                QR-код
              </button>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
