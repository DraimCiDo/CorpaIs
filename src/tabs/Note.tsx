import { FormEvent, useEffect, useState } from "react";
import { Editor, EditorContent, useEditor, useEditorState } from "@tiptap/react";
import StarterKit from "@tiptap/starter-kit";
import Highlight from "@tiptap/extension-highlight";
import { TaskItem, TaskList } from "@tiptap/extension-list";
import {
  Bell,
  BellPlus,
  Bold,
  Copy,
  Highlighter,
  Italic,
  List,
  ListChecks,
  ListOrdered,
  Pause,
  Play,
  Plus,
  Strikethrough,
  Trash2,
  X,
} from "lucide-react";
import { call } from "../bridge";
import { parseDuration, parseReminder } from "../phrase";
import * as s from "../schedule";
import { useStore } from "../store";
import { Folder, notesStore, scheduleStore } from "../stores";
import { startTyping, typingProps } from "../typing";

const dateTime = new Intl.DateTimeFormat("ru-RU", {
  day: "numeric",
  month: "short",
  hour: "2-digit",
  minute: "2-digit",
});
export const formatWhen = (time: number) => dateTime.format(time);

const setFolder = (id: number, change: Partial<Folder>) =>
  notesStore.set((n) => ({
    ...n,
    folders: n.folders.map((f) => (f.id === id ? { ...f, ...change } : f)),
  }));

function Toolbar({ editor, onRemind }: { editor: Editor; onRemind: (text: string) => void }) {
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
    ["bold", "Жирный", Bold, () => chain().toggleBold().run()],
    ["italic", "Курсив", Italic, () => chain().toggleItalic().run()],
    ["strike", "Зачёркнутый", Strikethrough, () => chain().toggleStrike().run()],
    ["highlight", "Выделить цветом", Highlighter, () => chain().toggleHighlight().run()],
    ["bulletList", "Список", List, () => chain().toggleBulletList().run()],
    ["orderedList", "Нумерованный список", ListOrdered, () => chain().toggleOrderedList().run()],
    ["taskList", "Задачи", ListChecks, () => chain().toggleTaskList().run()],
  ] as const;

  return (
    <footer className="toolbar" onMouseDown={(e) => e.preventDefault()}>
      {tools.map(([key, label, Icon, run]) => (
        <button
          key={key}
          title={label}
          aria-pressed={on[key]}
          onClick={() => void startTyping(editor.view.dom).then(run)}
        >
          <Icon size={15} />
        </button>
      ))}
      <span className="spacer" />
      <button title="Напомнить об этой строке" onClick={() => onRemind(editor.state.selection.$from.parent.textContent)}>
        <BellPlus size={15} />
      </button>
      <button title="Копировать всю заметку" onClick={() => void call("copy_text", { text: editor.getText({ blockSeparator: "\n" }) })}>
        <Copy size={15} />
      </button>
    </footer>
  );
}

function NoteEditor({ folder, onRemind }: { folder: Folder; onRemind: (text: string) => void }) {
  const editor = useEditor({
    extensions: [
      StarterKit.configure({ link: false }),
      Highlight,
      TaskList,
      TaskItem.configure({ nested: true }),
    ],
    content: folder.html,
    editorProps: { attributes: { class: "note-text", "aria-label": folder.name, spellcheck: "false" } },
    onUpdate: ({ editor }) => setFolder(folder.id, { html: editor.getHTML() }),
  });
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
      <Toolbar editor={editor} onRemind={onRemind} />
    </>
  );
}

function Folders() {
  const { folders, current } = useStore(notesStore);
  const [renaming, setRenaming] = useState(false);
  const [confirming, setConfirming] = useState(false);
  useEffect(() => setConfirming(false), [current]);

  const add = () =>
    notesStore.set((n) => {
      const id = Math.max(...n.folders.map((f) => f.id)) + 1;
      return { current: id, folders: [...n.folders, { id, name: `Папка ${id}`, html: "" }] };
    });
  const remove = () =>
    notesStore.set((n) => {
      const rest = n.folders.filter((f) => f.id !== n.current);
      return { folders: rest, current: rest[0].id };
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
            defaultValue={f.name}
            maxLength={24}
            onBlur={(e) => {
              setFolder(f.id, { name: e.target.value.trim() || f.name });
              setRenaming(false);
            }}
            onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
          />
        ) : (
          <button
            key={f.id}
            className={f.id === current ? "is-active" : undefined}
            title="Двойной клик — переименовать"
            onClick={() => notesStore.set((n) => ({ ...n, current: f.id }))}
            onDoubleClick={() => setRenaming(true)}
          >
            {f.name}
          </button>
        ),
      )}
      <button aria-label="Новая папка" onClick={add}>
        <Plus size={14} />
      </button>
      {folders.length > 1 && (
        <button
          className={confirming ? "danger" : undefined}
          aria-label="Удалить папку"
          title="Удалить текущую папку"
          onClick={() => {
            if (confirming) remove();
            setConfirming(!confirming);
          }}
        >
          {confirming ? "Удалить?" : <Trash2 size={14} />}
        </button>
      )}
    </nav>
  );
}

function TimerPanel({ active, onError }: { active: boolean; onError: (message: string) => void }) {
  const { timer } = useStore(scheduleStore);
  const [now, setNow] = useState(Date.now);
  const [custom, setCustom] = useState("");

  const endsAt = timer?.endsAt;
  useEffect(() => {
    if (!active || endsAt == null) return;
    setNow(Date.now());
    const clock = setInterval(() => setNow(Date.now()), 250);
    return () => clearInterval(clock);
  }, [active, endsAt]);

  const start = (seconds: number, label: string) =>
    scheduleStore.set((v) => s.startTimer(v, { seconds, label }, Date.now()));

  if (!timer) {
    const submit = (e: FormEvent) => {
      e.preventDefault();
      const parsed = parseDuration(custom);
      if (!parsed) return onError("Например: 30 мин отчёт");
      start(parsed.seconds, parsed.label);
      setCustom("");
    };
    return (
      <div className="timer-setup">
        <div className="presets">
          {[5, 10, 15, 25, 45, 60].map((minutes) => (
            <button key={minutes} onClick={() => start(minutes * 60, "")}>{minutes} мин</button>
          ))}
        </div>
        <form className="field" onSubmit={submit}>
          <input {...typingProps} value={custom} placeholder="30 мин отчёт" onChange={(e) => setCustom(e.target.value)} />
        </form>
      </div>
    );
  }

  const left = s.timeLeft(timer, now);
  const done = 1 - left / (timer.seconds * 1000);
  return (
    <div className="timer">
      <div className="ring" style={{ background: `conic-gradient(#333 ${done * 360}deg, #ff9f0a 0)` }}>
        <span>{s.countdown(left)}</span>
      </div>
      <div className="timer-buttons">
        <button onClick={() => scheduleStore.set((v) => s.toggleTimer(v, Date.now()))}>
          {timer.endsAt === null ? <Play size={14} /> : <Pause size={14} />}
          {timer.endsAt === null ? "Дальше" : "Пауза"}
        </button>
        <button onClick={() => scheduleStore.set((v) => s.extendTimer(v, 60_000))}>+1 мин</button>
        <button onClick={() => scheduleStore.set((v) => ({ ...v, timer: null }))}>Сброс</button>
      </div>
      {timer.label && <p className="line dim">{timer.label}</p>}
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
    if (!parsed) return onError("Не вижу времени. Например: завтра в 9");
    scheduleStore.set((v) => s.addReminder(v, parsed, Date.now()));
    setDraft("");
  };

  return (
    <div className="reminders">
      <h2><Bell size={13} /> Напоминания {reminders.length || ""}</h2>
      <ul>
        {reminders.map((r) => (
          <li key={r.id}>
            <span className="body-text">
              <span className="line">{r.text}</span>
              <span className="line dim">{formatWhen(r.at)}{r.days.length ? " · повтор" : ""}</span>
            </span>
            <button aria-label="Удалить напоминание" onClick={() => scheduleStore.set((v) => s.removeReminder(v, r.id))}>
              <X size={13} />
            </button>
          </li>
        ))}
      </ul>
      <p className="line dim preview">{preview ? `${preview.text} — ${formatWhen(preview.at)}` : " "}</p>
      <form className="field" onSubmit={submit}>
        <input {...typingProps} value={draft} placeholder="Позвонить маме завтра в 9" onChange={(e) => setDraft(e.target.value)} />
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
