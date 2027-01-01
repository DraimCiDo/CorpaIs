import { tr, localizeLabels } from "../islandI18n";
import { useState } from "react";
import { ClipboardPaste, Copy, Undo2 } from "lucide-react";
import QRCode from "qrcode";
import { ACTIONS, transform } from "../ai";
import { call } from "../bridge";
import * as t from "../text";
import { typingProps } from "../typing";

const TOOLS: [label: string, apply: (text: string) => string][] = [
  localizeLabels(["Раскладка", t.fixLayout], [[0,"Раскладка","Keyboard layout"]]),
  localizeLabels(["ВЕРХНИЙ", t.upper], [[0,"ВЕРХНИЙ","UPPERCASE"]]),
  localizeLabels(["нижний", t.lower], [[0,"нижний","lowercase"]]),
  localizeLabels(["Каждое Слово", t.titleCase], [[0,"Каждое Слово","Title Case"]]),
  localizeLabels(["Предложение", t.sentenceCase], [[0,"Предложение","Sentence case"]]),
  localizeLabels(["Транслит", t.translit], [[0,"Транслит","Transliterate"]]),
  localizeLabels(["Убрать переносы", t.joinLines], [[0,"Убрать переносы","Join lines"]]),
  localizeLabels(["Лишние пробелы", t.squeezeSpaces], [[0,"Лишние пробелы","Trim extra spaces"]]),
  localizeLabels(["JSON красиво", t.jsonPretty], [[0,"JSON красиво","Pretty JSON"]]),
  localizeLabels(["JSON в строку", t.jsonCompact], [[0,"JSON в строку","Compact JSON"]]),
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
      onError(tr("Этот текст так преобразовать нельзя", "This text cannot be converted that way"));
    }
  };

  const showQr = async () => {
    try {
      setQr(await QRCode.toDataURL(text, { margin: 2, width: 280, errorCorrectionLevel: "M" }));
    } catch {
      onError(tr("Текст слишком длинный для QR-кода", "Text too long for QR code"));
    }
  };

  return (
    <div className="text-tools">
      <div className="column">
        {qr ? (
          <button className="card qr" title={tr("Вернуться к тексту", "Back to text")} onClick={() => setQr(null)}>
            <img src={qr} alt={tr("QR-код текста", "Text QR code")} />
          </button>
        ) : (
          <textarea
            {...typingProps}
            className="card"
            value={text}
            placeholder={tr("Вставьте текст кнопкой внизу или щёлкните и печатайте", "Paste text using the button below, or click and type")}
            spellCheck={false}
            onChange={(e) => setText(e.target.value)}
          />
        )}
        <footer className="text-footer">
          <span className="dim">
            {count.characters} {tr("симв. ·", "chars ·")} {count.withoutSpaces} {tr("без пробелов ·", "non-space ·")} {count.words} {tr("слов ·", "words ·")} {count.lines} {tr("стр.", "lines")}
          </span>
          <button
            title={tr("Отменить", "Cancel")}
            disabled={previous === null}
            onClick={() => {
              setText(previous!);
              setPrevious(null);
              setQr(null);
            }}
          >
            <Undo2 size={16} />
          </button>
          <button title={tr("Вставить из буфера", "Paste from clipboard")} onClick={() => void call("clipboard_text").then(replace)}>
            <ClipboardPaste size={16} />
          </button>
          <button title={tr("Копировать", "Copy")} disabled={!text} onClick={() => call("copy_text", { text }).catch((e) => onError(String(e)))}>
            <Copy size={16} />
          </button>
        </footer>
      </div>
      <div className="column">
        <div className="switch">
          <button aria-pressed={!ai} onClick={() => setAi(false)}>{tr("Инструменты", "Tools")}</button>
          <button aria-pressed={ai} onClick={() => setAi(true)}>{tr("ИИ", "AI")}</button>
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
                {tr("QR-код", "QR code")}
              </button>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
