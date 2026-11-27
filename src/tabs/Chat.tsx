import { ClipboardEvent, FormEvent, Fragment, useEffect, useRef, useState } from "react";
import Markdown from "react-markdown";
import { ArrowUp, Copy, ExternalLink, Paperclip, RotateCcw, Settings2, Square, SquarePen, X } from "lucide-react";
import { chatStore, clearChat, retry, send, stop, useBusy } from "../ai";
import { call } from "../bridge";
import { readDocument } from "../documents";
import { useStore } from "../store";
import { SITES, setSource, useSource } from "../sites";
import { stopTyping, typingProps } from "../typing";
import { AiSettings } from "./AiSettings";
import { SiteView } from "./SiteView";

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

export function Chat({ active, onError }: { active: boolean; onError: (message: string) => void }) {
  const messages = useStore(chatStore);
  const busy = useBusy();
  const [text, setText] = useState("");
  const [image, setImage] = useState<string | null>(null);
  const [setup, setSetup] = useState<boolean | null>(null);
  const [configured, setConfigured] = useState<boolean | null>(null);
  const source = useSource(configured === true);
  const sources = useRef<HTMLDivElement>(null);
  // Выбранный сайт не должен оставаться за краем ряда.
  useEffect(() => {
    sources.current?.querySelector('[aria-pressed="true"]')?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [source, setup, active]);
  const list = useRef<HTMLDivElement>(null);
  const picker = useRef<HTMLInputElement>(null);

  useEffect(() => {
    void call("ai_config").then((c) => {
      setConfigured(Boolean(c.baseUrl));
      setSetup(!c.baseUrl);
    });
  }, []);
  useEffect(() => {
    list.current?.scrollTo({ top: list.current.scrollHeight });
  }, [messages]);

  const [document_, setDocument] = useState<{ name: string; text: string } | null>(null);
  const attach = (file: File | null | undefined) => {
    if (!file) return;
    if (file.type.startsWith("image/")) return void shrink(file).then(setImage, () => onError("Не удалось прочитать картинку"));
    void readDocument(file).then(
      (text) => setDocument({ name: file.name, text }),
      (error) => onError(error instanceof Error ? error.message : String(error)),
    );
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

  if (setup === null || configured === null) return <div />;

  const top = (
    <nav className="chat-top">
      {/* Сайтов много: ряд прокручивается колесом. */}
      <div className="chat-sources" ref={sources} onWheel={(e) => { e.currentTarget.scrollLeft += e.deltaY + e.deltaX; }}>
        <button aria-pressed={source === "own"} title="Чат через ваш ключ" onClick={() => setSource("own")}>Свой ключ</button>
        {SITES.map(([id, name, login], i) => (
          <Fragment key={id}>
            {login && !SITES[i - 1]?.[2] && <span className="chat-group">Со входом</span>}
            <button aria-pressed={source === id} title={login ? "Нужно войти в учётную запись" : "Можно без входа"} onClick={() => { stopTyping(); setSource(id); }}>{name}</button>
          </Fragment>
        ))}
      </div>
      <span className="spacer" />
      {source === "own" ? (
        <>
          <button title="Новый разговор" disabled={busy || !messages.length} onClick={clearChat}><SquarePen size={15} /></button>
          <button title="Настройки ИИ" onClick={() => setSetup(true)}><Settings2 size={15} /></button>
        </>
      ) : (
        <>
          <button title="Открыть сайт заново" onClick={() => call("site_reload", { site: source }).catch((e) => onError(String(e)))}><RotateCcw size={15} /></button>
          <button title="Открыть в отдельном окне" onClick={() => call("open_ai_site", { site: source }).catch((e) => onError(String(e)))}><ExternalLink size={15} /></button>
        </>
      )}
    </nav>
  );

  if (source !== "own") {
    return (
      <div className="column chat">
        {top}
        <SiteView site={source} active={active} onError={onError} />
      </div>
    );
  }
  if (setup) {
    return (
      <div className="column chat">
        {top}
        <AiSettings onDone={() => { setConfigured(true); setSetup(false); }} onError={onError} />
      </div>
    );
  }

  return (
    <div className="column chat">
      {top}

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
        <button type="button" title="Приложить картинку или документ" onClick={() => picker.current?.click()}><Paperclip size={16} /></button>
        <input ref={picker} type="file" accept="image/*,text/*,.pdf,.docx,.xlsx,.pptx,.md,.json,.csv,.log,.ts,.js,.py,.rs,.toml,.yml,.xml" hidden onChange={(e) => attach(e.target.files?.[0])} />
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
