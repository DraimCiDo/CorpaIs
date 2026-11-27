import { ClipboardEvent, FormEvent, useEffect, useRef, useState } from "react";
import Markdown from "react-markdown";
import { ArrowUp, Copy, Paperclip, RotateCcw, Settings2, Square, SquarePen, X } from "lucide-react";
import { chatStore, clearChat, retry, send, stop, useBusy } from "../ai";
import { call } from "../bridge";
import { useStore } from "../store";
import { typingProps } from "../typing";
import { AiSettings } from "./AiSettings";

const SITES = [
  ["Gemini", "https://gemini.google.com/"],
  ["DeepSeek", "https://chat.deepseek.com/"],
  ["ChatGPT", "https://chatgpt.com/"],
] as const;

const open = (target: string) => void call("open_target", { target, admin: false });

/** Картинка уменьшается перед отправкой, чтобы не гонять мегабайты. */
async function shrink(file: Blob): Promise<string> {
  const image = await createImageBitmap(file);
  const scale = Math.min(1, 1280 / Math.max(image.width, image.height));
  const canvas = document.createElement("canvas");
  canvas.width = Math.round(image.width * scale);
  canvas.height = Math.round(image.height * scale);
  canvas.getContext("2d")!.drawImage(image, 0, 0, canvas.width, canvas.height);
  return canvas.toDataURL("image/jpeg", 0.85);
}

export function Chat({ onError }: { onError: (message: string) => void }) {
  const messages = useStore(chatStore);
  const busy = useBusy();
  const [text, setText] = useState("");
  const [image, setImage] = useState<string | null>(null);
  const [setup, setSetup] = useState<boolean | null>(null);
  const list = useRef<HTMLDivElement>(null);
  const picker = useRef<HTMLInputElement>(null);

  useEffect(() => {
    void call("ai_config").then((c) => setSetup(!c.baseUrl));
  }, []);
  useEffect(() => {
    list.current?.scrollTo({ top: list.current.scrollHeight });
  }, [messages]);

  const [document_, setDocument] = useState<{ name: string; text: string } | null>(null);
  const attach = (file: File | null | undefined) => {
    if (!file) return;
    if (file.type.startsWith("image/")) return void shrink(file).then(setImage, () => onError("Не удалось прочитать картинку"));
    if (file.size > 200_000) return onError("Файл больше 200 КБ");
    void file.text().then((text) => {
      // Нулевые байты — признак двоичного файла.
      if (text.includes("\u0000")) return onError("Можно приложить картинку или текстовый файл");
      setDocument({ name: file.name, text });
    });
  };

  const submit = (e: FormEvent) => {
    e.preventDefault();
    const content = text.trim();
    if (busy || (!content && !image && !document_)) return;
    const body = document_ ? `${content || "Что в этом файле?"}\n\nФайл «${document_.name}»:\n\`\`\`\n${document_.text}\n\`\`\`` : content;
    void send(body || "Что на картинке?", image ?? undefined);
    setText("");
    setImage(null);
    setDocument(null);
  };

  const paste = (e: ClipboardEvent) => {
    const file = [...e.clipboardData.files].find((f) => f.type.startsWith("image/"));
    if (file) {
      e.preventDefault();
      attach(file);
    }
  };

  if (setup === null) return <div />;
  if (setup) return <AiSettings onDone={() => setSetup(false)} onError={onError} />;

  return (
    <div className="column chat">
      <nav className="chat-top">
        {SITES.map(([name, url]) => (
          <button key={name} title="Открыть сайт в браузере" onClick={() => open(url)}>{name} ↗</button>
        ))}
        <span className="spacer" />
        <button title="Новый разговор" disabled={busy || !messages.length} onClick={clearChat}><SquarePen size={15} /></button>
        <button title="Настройки ИИ" onClick={() => setSetup(true)}><Settings2 size={15} /></button>
      </nav>

      <div className="messages" ref={list}>
        {messages.length === 0 && <p className="empty">Спросите что-нибудь. Картинку можно вставить из буфера.</p>}
        {messages.map((m, i) => (
          <div key={i} className={`message ${m.role}${m.failed ? " failed" : ""}`}>
            {m.image && <img src={m.image} alt="Приложенная картинка" />}
            {m.role === "user" ? (
              <p>{m.content}</p>
            ) : (
              <div className="markdown">
                <Markdown
                  components={{
                    // Ссылка открывается в браузере, а не внутри острова.
                    a: ({ href, children }) => (
                      <button type="button" className="link" title={href} onClick={() => /^https?:\/\//i.test(href ?? "") && open(href!)}>
                        {children}
                      </button>
                    ),
                    img: () => null,
                  }}
                >
                  {m.content || "…"}
                </Markdown>
              </div>
            )}
            {m.role === "assistant" && !busy && i === messages.length - 1 && (
              <span className="message-tools">
                <button title="Копировать" onClick={() => void call("copy_text", { text: m.content })}><Copy size={13} /></button>
                <button title="Ответить заново" onClick={() => void retry()}><RotateCcw size={13} /></button>
              </span>
            )}
          </div>
        ))}
      </div>

      {image && (
        <div className="attached">
          <img src={image} alt="" />
          <button aria-label="Убрать картинку" onClick={() => setImage(null)}><X size={13} /></button>
        </div>
      )}
      {document_ && (
        <div className="attached">
          <span className="dim">{document_.name}</span>
          <button aria-label="Убрать файл" onClick={() => setDocument(null)}><X size={13} /></button>
        </div>
      )}
      <form className="composer" onSubmit={submit}>
        <button type="button" title="Приложить картинку или текстовый файл" onClick={() => picker.current?.click()}><Paperclip size={16} /></button>
        <input ref={picker} type="file" accept="image/*,text/*,.md,.json,.csv,.log,.ts,.js,.py,.rs,.toml,.yml,.xml" hidden onChange={(e) => attach(e.target.files?.[0])} />
        <input {...typingProps} value={text} placeholder="Сообщение для ИИ…" onChange={(e) => setText(e.target.value)} onPaste={paste} />
        {busy ? (
          <button type="button" className="send" aria-label="Остановить" onClick={stop}><Square size={13} /></button>
        ) : (
          <button type="submit" className="send" aria-label="Отправить"><ArrowUp size={16} /></button>
        )}
      </form>
    </div>
  );
}
