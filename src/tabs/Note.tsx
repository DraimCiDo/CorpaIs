import { tr, language } from "../islandI18n";
import { FormEvent, useEffect, useRef, useState } from "react";
import { Editor, EditorContent, useEditor, useEditorState } from "@tiptap/react";
import StarterKit from "@tiptap/starter-kit";
import Highlight from "@tiptap/extension-highlight";
import { TaskItem, TaskList } from "@tiptap/extension-list";
import {
  Bell,
  BellPlus,
  Bold,
  Check,
  Copy,
  Highlighter,
  Italic,
  List,
  ListChecks,
  ListOrdered,
  Pause,
  Pencil,
  Play,
  Plus,
  Strikethrough,
  Trash2,
  RotateCcw,
  X,
} from "lucide-react";
import { call } from "../bridge";
import { parseDuration, parseReminder } from "../phrase";
import * as s from "../schedule";
import { useStore } from "../store";
import { Folder, notesStore, scheduleStore } from "../stores";
import { startTyping, typingProps } from "../typing";

const dateTime = () => new Intl.DateTimeFormat(language(), {
  day: "numeric",
  month: "short",
  hour: "2-digit",
  minute: "2-digit",
});
export const formatWhen = (time: number) => dateTime().format(time);

const setFolder = (id: number, change: Partial<Folder>) =>
  notesStore.set((n) => ({
    ...n,
    folders: n.folders.map((f) => (f.id === id ? { ...f, ...change } : f)),
  }));

/** Удаляет открытую заметку, а единственную — очищает. */
function DeleteNote({ editor }: { editor: Editor }) {
  const { folders } = useStore(notesStore);
  const [confirming, setConfirming] = useState(false);
  useEffect(() => {
    if (!confirming) return;
    const timer = setTimeout(() => setConfirming(false), 3000);
    return () => clearTimeout(timer);
  }, [confirming]);
  const only = folders.length === 1;
  const remove = () => {
    if (only) return void editor.commands.clearContent(true);
    notesStore.set((n) => {
      const rest = n.folders.filter((f) => f.id !== n.current);
      return { folders: rest, current: rest[0].id };
    });
  };
  return (
    <button
      className={confirming ? "danger with-label" : undefined}
      title={only ? tr("Очистить заметку", "Clear note") : tr("Удалить заметку", "Delete note")}
      onClick={() => {
        if (confirming) remove();
        setConfirming(!confirming);
      }}
    >
      {confirming ? (only ? tr("Очистить?", "Clear?") : tr("Удалить?", "Delete?")) : <Trash2 size={15} />}
    </button>
  );
}

function Toolbar({ editor, onRemind, saved }: { editor: Editor; onRemind: (text: string) => void; saved: boolean }) {
  const on = useEditorState({
    editor,
    selector: ({ editor }) => ({
      bold: editor.isActive("bold"),
      italic: editor.isActive("italic"),
      strike: editor.isActive("strike"),
      highlight: editor.isActive("highlight"),
      bulletList: editor.isActive("bulletList"),
      orderedList: editor.isActive("orderedList"),
      taskList: editor.isActive("taskList"),
    }),
  });
  const chain = () => editor.chain().focus();
  const tools = [
    ["bold", tr("Жирный", "Bold"), Bold, () => chain().toggleBold().run()],
    ["italic", tr("Курсив", "Italic"), Italic, () => chain().toggleItalic().run()],
    ["strike", tr("Зачёркнутый", "Strikethrough"), Strikethrough, () => chain().toggleStrike().run()],
    ["highlight", tr("Выделить цветом", "Highlight"), Highlighter, () => chain().toggleHighlight().run()],
    ["bulletList", tr("Список", "Bullet list"), List, () => chain().toggleBulletList().run()],
    ["orderedList", tr("Нумерованный список", "Numbered list"), ListOrdered, () => chain().toggleOrderedList().run()],
    ["taskList", tr("Задачи", "Tasks"), ListChecks, () => chain().toggleTaskList().run()],
  ] as const;

  return (
    <footer className="toolbar" onMouseDown={(e) => e.preventDefault()}>
      {tools.map(([key, label, Icon, run]) => (
        <button
          key={key}
          className={key === "bulletList" ? "after-line" : undefined}
          title={label}
          aria-pressed={on[key]}
          onClick={() => void startTyping(editor.view.dom).then(run)}
        >
          <Icon size={15} />
        </button>
      ))}
      <span className="spacer" />
      <Check size={15} className={saved ? "note-saved" : "note-saved is-busy"} aria-label={saved ? tr("Сохранено", "Saved") : tr("Сохраняется", "Saving")} />
      <button className="with-label" title={tr("Напомнить об этой строке", "Remind me about this line")} onClick={() => onRemind(editor.state.selection.$from.parent.textContent)}>
        <BellPlus size={15} /> {tr("Напомнить", "Remind")}
      </button>
      <button title={tr("Копировать всю заметку", "Copy entire note")} onClick={() => void call("copy_text", { text: editor.getText({ blockSeparator: "\n" }) })}>
        <Copy size={15} />
      </button>
      <DeleteNote editor={editor} />
    </footer>
  );
}

const noteName = (folder: Folder) => !folder.defaultName ? folder.name :
  folder.id === 1 ? tr("Заметка", "Note") : tr(`Заметка ${folder.id}`, `Note ${folder.id}`);

function NoteEditor({ folder, onRemind }: { folder: Folder; onRemind: (text: string) => void }) {
  const [saved, setSaved] = useState(true);
  useEffect(() => {
    if (saved) return;
    // Чуть дольше, чем хранилище ждёт перед записью.
    const timer = setTimeout(() => setSaved(true), 450);
    return () => clearTimeout(timer);
  }, [saved, folder.html]);
  const editor = useEditor({
    extensions: [
      StarterKit.configure({ link: false }),
      Highlight,
      TaskList,
      TaskItem.configure({ nested: true }),
    ],
    content: folder.html,
    editorProps: { attributes: { class: "note-text", "aria-label": noteName(folder), spellcheck: "false" } },
    onUpdate: ({ editor }) => {
      setSaved(false);
      setFolder(folder.id, { html: editor.getHTML() });
    },
  });
  const label = noteName(folder);
  useEffect(() => { editor?.view.dom.setAttribute("aria-label", label); }, [editor, label]);
  if (!editor) return null;

  return (
    <>
      <div
        className="card note-box"
        onPointerDown={(e) => {
          const onText = (e.target as HTMLElement).closest(".note-text");
          void startTyping(editor.view.dom).then(() => !onText && editor.commands.focus("end"));
        }}
      >
        <EditorContent editor={editor} />
      </div>
      <Toolbar editor={editor} onRemind={onRemind} saved={saved} />
    </>
  );
}

function Folders() {
  const { folders, current } = useStore(notesStore);
  const [renaming, setRenaming] = useState(false);

  const add = () =>
    notesStore.set((n) => {
      const id = Math.max(...n.folders.map((f) => f.id)) + 1;
      return { current: id, folders: [...n.folders, { id, name: `Заметка ${id}`, defaultName: true, html: "" }] };
    });

  return (
    <nav className="folders">
      {folders.map((f) =>
        f.id === current && renaming ? (
          <input
            key={f.id}
            autoFocus
            {...typingProps}
            ref={(el) => void (el && startTyping(el))}
            defaultValue={noteName(f)}
            maxLength={24}
            onBlur={(e) => {
              const edited = e.target.value.trim();
              if (edited && edited !== noteName(f)) setFolder(f.id, { name: edited, defaultName: false });
              setRenaming(false);
            }}
            onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
          />
        ) : (
          <button
            key={f.id}
            className={f.id === current ? "is-active" : undefined}
            title={tr("Двойной клик — переименовать", "Double-click to rename")}
            onClick={() => notesStore.set((n) => ({ ...n, current: f.id }))}
            onDoubleClick={() => setRenaming(true)}
          >
            {noteName(f)}
          </button>
        ),
      )}
      <button className="folder-add" title={tr("Новая заметка", "New note")} aria-label={tr("Новая заметка", "New note")} onClick={add}>
        <Plus size={14} />
      </button>
    </nav>
  );
}

/** Кольцо остатка времени: `share` от 0 до 1. */
function Ring({ share, children }: { share: number; children: string }) {
  return (
    <div className="ring">
      <svg viewBox="0 0 80 80" aria-hidden>
        <circle cx="40" cy="40" r="36" />
        <circle className="left" cx="40" cy="40" r="36" pathLength={100} strokeDasharray={`${Math.max(0, Math.min(1, share)) * 100} 100`} />
      </svg>
      <span className={children.length > 5 ? "is-long" : undefined}>{children}</span>
    </div>
  );
}

function TimerPanel({ active, onError }: { active: boolean; onError: (message: string) => void }) {
  const { timer } = useStore(scheduleStore);
  const [now, setNow] = useState(Date.now);
  const [seconds, setSeconds] = useState(5 * 60);
  const [label, setLabel] = useState("");
  /** `null` — время берётся из кнопок. */
  const [custom, setCustom] = useState<string | null>(null);
  const own = useRef<HTMLInputElement>(null);
  useEffect(() => void (own.current && startTyping(own.current)), [custom === null]);

  const endsAt = timer?.endsAt;
  useEffect(() => {
    if (!active || endsAt == null) return;
    setNow(Date.now());
    const clock = setInterval(() => setNow(Date.now()), 250);
    return () => clearInterval(clock);
  }, [active, endsAt]);

  const start = (e?: FormEvent) => {
    e?.preventDefault();
    let wanted = { seconds, label: label.trim() };
    if (custom !== null) {
      const parsed = parseDuration(custom);
      if (!parsed) return onError(tr("Например: 30 мин отчёт", "For example: 30 min report"));
      wanted = { seconds: parsed.seconds, label: parsed.label || wanted.label };
    }
    scheduleStore.set((v) => s.startTimer(v, wanted, Date.now()));
    setCustom(null);
  };

  if (!timer) {
    const typed = custom === null ? null : parseDuration(custom);
    return (
      <form className="timer" onSubmit={start}>
        <Ring share={1}>{s.countdown((typed?.seconds ?? seconds) * 1000)}</Ring>
        <div className="timer-buttons">
          <button className="is-main" type="submit"><Play size={14} fill="currentColor" /> {tr("Старт", "Start")}</button>
          <button type="button" aria-pressed={custom !== null} onClick={() => setCustom(custom === null ? "" : null)}>
            <Pencil size={13} /> {tr("Своё время", "Custom duration")}
          </button>
        </div>
        {custom === null ? (
          <div className="field"><input {...typingProps} value={label} placeholder={tr("Название, например: чай", "Name, e.g. tea")} maxLength={60} onChange={(e) => setLabel(e.target.value)} /></div>
        ) : (
          <div className="field">
            <input {...typingProps} ref={own} value={custom} placeholder={tr("30 мин отчёт", "30 min report")} onChange={(e) => setCustom(e.target.value)} />
          </div>
        )}
        <div className="presets">
          {[5, 10, 15, 25, 45].map((minutes) => (
            <button
              type="button"
              key={minutes}
              aria-pressed={custom === null && seconds === minutes * 60}
              onClick={() => {
                setCustom(null);
                setSeconds(minutes * 60);
              }}
            >
              {minutes}
            </button>
          ))}
          <span className="dim">{tr("мин", "min")}</span>
        </div>
      </form>
    );
  }

  const left = s.timeLeft(timer, now);
  return (
    <div className="timer">
      <Ring share={left / (timer.seconds * 1000)}>{s.countdown(left)}</Ring>
      <div className="timer-buttons">
        <button className="is-main" onClick={() => scheduleStore.set((v) => s.toggleTimer(v, Date.now()))}>
          {timer.endsAt === null ? <Play size={14} fill="currentColor" /> : <Pause size={14} fill="currentColor" />}
          {timer.endsAt === null ? tr("Дальше", "Resume") : tr("Пауза", "Pause")}
        </button>
        <button onClick={() => scheduleStore.set((v) => ({ ...v, timer: null }))}><RotateCcw size={13} /> {tr("Сброс", "Reset")}</button>
      </div>
      <p className="line dim">{timer.label || tr("Таймер", "Timer")}</p>
      <div className="presets">
        {[1, 5, 10].map((minutes) => (
          <button key={minutes} onClick={() => scheduleStore.set((v) => s.extendTimer(v, minutes * 60_000))}>+{minutes}</button>
        ))}
        <span className="dim">{tr("мин", "min")}</span>
      </div>
    </div>
  );
}

function Reminders({ draft, setDraft, onError }: {
  draft: string;
  setDraft: (text: string) => void;
  onError: (message: string) => void;
}) {
  const { reminders } = useStore(scheduleStore);
  const preview = draft ? parseReminder(draft, new Date()) : null;

  const submit = (e: FormEvent) => {
    e.preventDefault();
    const parsed = parseReminder(draft, new Date());
    if (!parsed) return onError(tr("Не вижу времени. Например: завтра в 9", "No time detected. For example: tomorrow at 9"));
    scheduleStore.set((v) => s.addReminder(v, parsed, Date.now()));
    setDraft("");
  };

  return (
    <div className="reminders">
      <h2><Bell size={13} /> {tr("Напоминания", "Reminders")} {reminders.length || ""}</h2>
      {reminders.length === 0 && (
        <p className="reminders-hint">
          {tr("Напишите ниже, о чём и когда:", "Enter what and when below:")}<br />{tr("«позвонить маме завтра в 9»,", "\"call mom tomorrow at 9\",")}<br />{tr("«таблетки каждый день в 23:00»,", "\"medicine every day at 23:00\",")}<br />{tr("«через 20 минут выключить плиту»", "\"turn off the stove in 20 minutes\"")}
        </p>
      )}
      <ul hidden={!reminders.length}>
        {reminders.map((r) => (
          <li key={r.id}>
            <span className="body-text">
              <span className="line">{r.text}</span>
              <span className="line dim">{formatWhen(r.at)}{r.days.length ? tr(" · повтор", " · repeats") : ""}</span>
            </span>
            <button aria-label={tr("Удалить напоминание", "Delete reminder")} onClick={() => scheduleStore.set((v) => s.removeReminder(v, r.id))}>
              <X size={13} />
            </button>
          </li>
        ))}
      </ul>
      {preview && <p className="line dim preview">{preview.text} — {formatWhen(preview.at)}</p>}
      <form className="field" onSubmit={submit}>
        <input {...typingProps} value={draft} placeholder={tr("Позвонить маме завтра в 9", "Call mom tomorrow at 9")} onChange={(e) => setDraft(e.target.value)} />
      </form>
    </div>
  );
}

export function Note({ active, onError }: { active: boolean; onError: (message: string) => void }) {
  const notes = useStore(notesStore);
  const [loaded, setLoaded] = useState(false);
  const [draft, setDraft] = useState("");
  useEffect(() => void notesStore.ready.then(() => setLoaded(true)), []);

  const folder = notes.folders.find((f) => f.id === notes.current) ?? notes.folders[0];

  return (
    <div className="note">
      <div className="column">
        <Folders />
        {loaded && <NoteEditor key={folder.id} folder={folder} onRemind={(text) => setDraft(`${text.trim()} `)} />}
      </div>
      <aside className="card side-panel">
        <TimerPanel active={active} onError={onError} />
        <Reminders draft={draft} setDraft={setDraft} onError={onError} />
      </aside>
    </div>
  );
}
