import { tr, localizeLabels } from "../islandI18n";
import { ClipboardEvent, FormEvent, KeyboardEvent, ReactNode, isValidElement, useEffect, useRef, useState } from "react";
import Markdown from "react-markdown";
import { ArrowUp, Check, Copy, FileText, LoaderCircle, Mic, Paperclip, RotateCcw, Settings2, Sparkles, Square, SquarePen, X } from "lucide-react";
import { clearChat, retry, send, stop, useBusy, useChat } from "../ai";
import { call } from "../bridge";
import { readDocument } from "../documents";
import { Service, enabled, serviceOf, setService, useService } from "../services";
import { useSettings } from "../settings";
import { prepareSpeech, useSpeechDownload } from "../speech";
import { startTyping, stopTyping, typingProps } from "../typing";
import { AiSettings, freeNote } from "./AiSettings";
import { ServiceSettings, isReady } from "./ServiceSettings";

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

const copy = (text: string) => void call("copy_text", { text });

/** Кнопка, которая после нажатия ненадолго отвечает «готово». */
function CopyButton({ text, label }: { text: string; label?: string }) {
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    if (!copied) return;
    const timer = setTimeout(() => setCopied(false), 1500);
    return () => clearTimeout(timer);
  }, [copied]);
  const Icon = copied ? Check : Copy;
  return (
    <button type="button" title={tr("Скопировать", "Copy")} onClick={() => { copy(text); setCopied(true); }}>
      <Icon size={13} /> {label && (copied ? tr("Скопировано", "Copied") : label)}
    </button>
  );
}

/** Код с языком и кнопкой копирования. */
function Code({ children }: { children?: ReactNode }) {
  const inner = isValidElement<{ className?: string; children?: ReactNode }>(children) ? children.props : null;
  const text = String(inner?.children ?? "").replace(/\n$/, "");
  const language = /language-(\S+)/.exec(inner?.className ?? "")?.[1] ?? tr("код", "code");
  return (
    <figure className="code">
      <figcaption><span>{language}</span><CopyButton text={text} label={tr("Скопировать", "Copy")} /></figcaption>
      <pre><code>{text}</code></pre>
    </figure>
  );
}

const Answer = ({ text }: { text: string }) => (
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
        pre: ({ children }) => <Code>{children}</Code>,
      }}
    >
      {text}
    </Markdown>
  </div>
);

type Dictation = "off" | "loading" | "ready" | "listening" | "recognizing";

/** Диктовка прямо в поле сообщения. */
function useDictation(active: boolean, onText: (text: string) => void, onError: (message: string) => void) {
  const [phase, setPhase] = useState<Dictation>("off");
  const now = useRef(phase);
  now.current = phase;
  const epoch = useRef(0);
  const showing = useRef(active);
  showing.current = active;
  const toggle = async () => {
    const generation = epoch.current;
    const stale = () => !showing.current || epoch.current !== generation;
    try {
      if (phase === "off" || phase === "ready") {
        setPhase("loading");
        const ready = await prepareSpeech();
        if (stale()) return;
        if (!ready) return setPhase("ready");
        await call("voice_start");
        if (stale()) { await call("voice_cancel"); return; }
        setPhase("listening");
      } else if (phase === "listening") {
        setPhase("recognizing");
        onText(await call("voice_stop"));
        setPhase("off");
      }
    } catch (error) {
      if (stale()) return;
      setPhase("off");
      onError(String(error));
    }
  };
  // Остров закрыли: микрофон не должен остаться включённым.
  useEffect(() => {
    const cancel = () => {
      epoch.current++;
      if (now.current === "listening") void call("voice_cancel");
      if (now.current === "listening" || now.current === "loading") setPhase("off");
    };
    if (!active) cancel();
    return cancel;
  }, [active]);
  return { phase, toggle };
}

const IDEAS = localizeLabels(["Объясни простыми словами: ", "Переведи на английский: ", "Напиши вежливый ответ на письмо: "], [[0,"Объясни простыми словами: ","Explain in simple terms: "],[1,"Переведи на английский: ","Translate into English: "],[2,"Напиши вежливый ответ на письмо: ","Write a polite reply to this email: "]]);

const Dot = ({ service }: { service: Service }) => <i className="service-dot" style={{ background: service.color }} aria-hidden />;

export function Chat({ active, onError }: { active: boolean; onError: (message: string) => void }) {
  const { settings } = useSettings(false);
  const list = enabled(settings.chats);
  const service = serviceOf(useService(settings.chats));
  const [setup, setSetup] = useState(false);
  const [ready, setReady] = useState<boolean | null>(null);
  const [free, setFree] = useState(false);
  const row = useRef<HTMLDivElement>(null);
  // Выбранный ИИ не должен оставаться за краем ряда.
  useEffect(() => {
    row.current?.querySelector('[aria-pressed="true"]')?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [service, active]);

  // Подключить или отключить ИИ могли и в окне настроек: проверяется при каждом открытии.
  useEffect(() => {
    let gone = false;
    setReady(null);
    void call("ai_config", { service: service.id }).then((config) => {
      if (gone) return;
      setReady(isReady(service, config));
      setFree(service.id === "island" && !config.baseUrl);
    });
    return () => {
      gone = true;
    };
  }, [service, active, setup]);

  return (
    <div className="column chat">
      <nav className="chat-top">
        <div className="chat-sources" ref={row} onWheel={(e) => { e.currentTarget.scrollLeft += e.deltaY + e.deltaX; }}>
          {list.map((s) => (
            <button key={s.id} aria-pressed={s === service} title={s.note} onClick={() => { stopTyping(); setSetup(false); setService(s.id); }}>
              <Dot service={s} /> {s.name}
            </button>
          ))}
        </div>
        <span className="spacer" />
        {ready && <button title={tr(`Настройки: ${service.name}`, `Settings: ${service.name}`)} aria-pressed={setup} onClick={() => setSetup(!setup)}><Settings2 size={15} /></button>}
      </nav>
      {ready === null ? <div /> : setup || !ready ? (
        service.id === "island"
          ? <AiSettings onDone={() => setSetup(false)} onError={onError} />
          : <ServiceSettings service={service} onDone={() => { setSetup(false); setReady(true); }} />
      ) : (
        <Conversation key={service.id} service={service} free={free} active={active} onError={onError} />
      )}
    </div>
  );
}

type ConversationProps = { service: Service; free: boolean; active: boolean; onError: (message: string) => void };

function Conversation({ service, free, active, onError }: ConversationProps) {
  const messages = useChat(service.id);
  const answering = useBusy();
  const busy = answering !== null;
  const loaded = useSpeechDownload();
  const [text, setText] = useState("");
  const [image, setImage] = useState<string | null>(null);
  const list = useRef<HTMLDivElement>(null);
  const picker = useRef<HTMLInputElement>(null);

  useEffect(() => {
    list.current?.scrollTo({ top: list.current.scrollHeight });
  }, [messages]);

  const [document_, setDocument] = useState<{ name: string; text: string } | null>(null);
  const attach = (file: File | null | undefined) => {
    if (!file) return;
    if (file.type.startsWith("image/")) return void shrink(file).then(setImage, () => onError(tr("Не удалось прочитать картинку", "Could not read the image")));
    void readDocument(file).then(
      (text) => setDocument({ name: file.name, text }),
      (error) => onError(error instanceof Error ? error.message : String(error)),
    );
  };

  const field = useRef<HTMLTextAreaElement>(null);
  const dictation = useDictation(active, (said) => setText((old) => (old ? `${old.trimEnd()} ${said}` : said)), onError);

  const submit = (e?: FormEvent) => {
    e?.preventDefault();
    const content = text.trim();
    if (busy || (!content && !image && !document_)) return;
    const body = document_ ? tr(`${content || tr("Что в этом файле?", "What is in this file?")}

Файл «${document_.name}»:
\`\`\`
${document_.text}
\`\`\``, `${content || tr("Что в этом файле?", "What is in this file?")}

File "${document_.name}":
\`\`\`
${document_.text}
\`\`\``) : content;
    void send(service.id, body || tr("Что на картинке?", "What is in this image?"), image ?? undefined);
    setText("");
    setImage(null);
    setDocument(null);
  };

  const key = (e: KeyboardEvent) => {
    if (e.key !== "Enter" || e.shiftKey || e.nativeEvent.isComposing) return;
    e.preventDefault();
    submit();
  };

  const paste = (e: ClipboardEvent) => {
    const file = [...e.clipboardData.files].find((f) => f.type.startsWith("image/"));
    if (file) {
      e.preventDefault();
      attach(file);
    }
  };

  return (
    <>
      <div className="messages" ref={list}>
        {messages.length === 0 && (
          <div className="chat-hello">
            <span className="avatar"><Sparkles size={17} /></span>
            <p>{service.id === "island" ? tr("Спросите что-нибудь", "Ask something") : tr(`Спросите ${service.name}`, `Ask ${service.name}`)}</p>
            <span className="dim">{free ? freeNote() : tr("Картинку можно вставить из буфера, файл — приложить", "Paste an image from the clipboard or attach a file")}</span>
            <div>
              {IDEAS.map((idea) => (
                <button key={idea} onClick={() => { setText(idea); if (field.current) void startTyping(field.current); }}>{idea.replace(/: $/, "")}</button>
              ))}
            </div>
          </div>
        )}
        {messages.map((m, i) => m.role === "user" ? (
          <div key={i} className="message user">
            {m.image && <img src={m.image} alt={tr("Приложенная картинка", "Attached image")} />}
            <p>{m.content}</p>
          </div>
        ) : (
          <div key={i} className={m.failed ? "message assistant failed" : "message assistant"}>
            <span className="avatar"><Sparkles size={13} /></span>
            <div>
              {m.content ? <Answer text={m.content} /> : <span className="thinking" aria-label={tr("Думает", "Thinking")}><i /><i /><i /></span>}
              {m.content && !(answering === service.id && i === messages.length - 1) && (
                <span className="message-tools">
                  <CopyButton text={m.content} />
                  {i === messages.length - 1 && <button title={tr("Ответить заново", "Retry response")} onClick={() => void retry(service.id)}><RotateCcw size={13} /></button>}
                </span>
              )}
            </div>
          </div>
        ))}
      </div>

      <form className="composer-row" onSubmit={submit}>
        <button type="button" className="chat-new" title={tr("Новый разговор", "New conversation")} disabled={busy || !messages.length} onClick={() => clearChat(service.id)}><SquarePen size={17} /></button>
        <div className="composer">
          {(image || document_) && (
            <div className="attached">
              {image && <span><img src={image} alt="" /><button type="button" aria-label={tr("Убрать картинку", "Remove image")} onClick={() => setImage(null)}><X size={12} /></button></span>}
              {document_ && <span><FileText size={14} /> <b className="line">{document_.name}</b><button type="button" aria-label={tr("Убрать файл", "Remove file")} onClick={() => setDocument(null)}><X size={12} /></button></span>}
            </div>
          )}
          <div className="composer-line">
            <button type="button" title={tr("Приложить картинку или документ", "Attach image or document")} onClick={() => picker.current?.click()}><Paperclip size={16} /></button>
            <input ref={picker} type="file" accept="image/*,text/*,.pdf,.docx,.xlsx,.pptx,.md,.json,.csv,.log,.ts,.js,.py,.rs,.toml,.yml,.xml" hidden onChange={(e) => { attach(e.target.files?.[0]); e.target.value = ""; }} />
            <textarea
              {...typingProps}
              ref={field}
              rows={1}
              value={text}
              placeholder={
                dictation.phase === "listening" ? tr("Слушаю… нажмите микрофон ещё раз", "Listening… click the microphone again")
                  : dictation.phase === "recognizing" ? tr("Распознаю…", "Recognizing…")
                  : loaded !== null ? tr(`Скачиваю модель для голоса, один раз: ${loaded} %`, `Downloading voice model (one time): ${loaded}%`)
                  : dictation.phase === "ready" ? tr("Готово: нажмите микрофон и говорите", "Ready: click the microphone and speak")
                  : tr(`Сообщение: ${service.name}…`, `Message: ${service.name}…`)
              }
              onChange={(e) => setText(e.target.value)}
              onKeyDown={key}
              onPaste={paste}
            />
            <button
              type="button"
              className={dictation.phase === "listening" ? "is-listening" : undefined}
              title={tr("Надиктовать", "Dictate")}
              aria-pressed={dictation.phase === "listening"}
              disabled={dictation.phase === "recognizing" || dictation.phase === "loading"}
              onClick={() => void dictation.toggle()}
            >
              {dictation.phase === "recognizing" || dictation.phase === "loading" ? <LoaderCircle size={16} className="spin" /> : <Mic size={16} />}
            </button>
            {busy ? (
              <button type="button" className="send is-ready" aria-label={tr("Остановить", "Stop")} onClick={stop}><Square size={12} fill="currentColor" /></button>
            ) : (
              <button type="submit" className={text.trim() || image || document_ ? "send is-ready" : "send"} aria-label={tr("Отправить", "Send")}><ArrowUp size={17} /></button>
            )}
          </div>
        </div>
      </form>
    </>
  );
}
