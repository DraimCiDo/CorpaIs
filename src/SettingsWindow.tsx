import { ReactNode, useEffect, useState } from "react";
import { Bot, Info, Keyboard, LucideIcon, Palette, Power, SlidersHorizontal, Smile, Snowflake, X } from "lucide-react";
import { UpdateStatus, call } from "./bridge";
import { CHARACTERS, Character, Mood } from "./Character";
import { Settings, hotkeyFrom, useSettings } from "./settings";

type Save = (change: Partial<Settings>) => void;
type PageProps = { settings: Settings; save: Save; onError: (message: string) => void };

function Row({ title, note, children }: { title: string; note?: string; children: ReactNode }) {
  return (
    <label className="row">
      <span>
        {title}
        {note && <small>{note}</small>}
      </span>
      {children}
    </label>
  );
}

const Toggle = ({ on, change }: { on: boolean; change: (on: boolean) => void }) => (
  <input type="checkbox" role="switch" checked={on} onChange={(e) => change(e.target.checked)} />
);

function Choice<T extends string>({ value, options, change }: { value: T; options: [T, string][]; change: (value: T) => void }) {
  return (
    <span className="switch">
      {options.map(([id, label]) => (
        <button type="button" key={id} aria-pressed={id === value} onClick={() => change(id)}>{label}</button>
      ))}
    </span>
  );
}

/** Значение уходит, когда ползунок отпущен: окно острова не дёргается на каждом шаге. */
function Slider({ value, min, max, unit, change }: { value: number; min: number; max: number; unit: string; change: (v: number) => void }) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  const commit = () => draft !== value && change(draft);
  return (
    <span className="slider">
      <input type="range" min={min} max={max} value={draft} onChange={(e) => setDraft(Number(e.target.value))} onPointerUp={commit} onKeyUp={commit} />
      <output>{draft}{unit}</output>
    </span>
  );
}

function General({ settings, save }: PageProps) {
  const [monitors, setMonitors] = useState<string[]>([]);
  useEffect(() => void call("monitors").then(setMonitors), []);
  return (
    <>
      <Row title="Запускать вместе с Windows">
        <Toggle on={settings.autostart} change={(autostart) => save({ autostart })} />
      </Row>
      <Row title="Прятать в полноэкранных программах" note="Игры, видео на весь экран, презентации">
        <Toggle on={settings.hideFullscreen} change={(hideFullscreen) => save({ hideFullscreen })} />
      </Row>
      <Row title="Автоскрытие" note="Остров уходит за край и возвращается, когда задержать курсор у самого верха">
        <Toggle on={settings.autoHide} change={(autoHide) => save({ autoHide })} />
      </Row>
      <Row title="Сквозной режим" note="Свёрнутый остров пропускает клики и не раскрывается под курсором">
        <Toggle on={settings.through} change={(through) => save({ through })} />
      </Row>
      <Row title="Показывать на скриншотах и в записи">
        <Toggle on={settings.showInCapture} change={(showInCapture) => save({ showInCapture })} />
      </Row>
      <Row title="Монитор">
        <select value={settings.monitor} onChange={(e) => save({ monitor: Number(e.target.value) })}>
          <option value={0}>Основной</option>
          {monitors.map((name, i) => <option key={name} value={i + 1}>{name}</option>)}
        </select>
      </Row>
      <Row title="Сдвиг вдоль края" note="0 — по центру">
        <Slider value={settings.offset} min={-50} max={50} unit=" %" change={(offset) => save({ offset })} />
      </Row>
    </>
  );
}

const TAB_NAMES = [
  ["clipboard", "Буфер"], ["shelf", "Полка"], ["text", "Текст"], ["chat", "Чат"],
  ["note", "Заметка"], ["weather", "Погода"], ["controls", "Управление"],
];

function Look({ settings, save }: PageProps) {
  return (
    <>
      <Row title="Тема">
        <Choice value={settings.theme} options={[["dark", "Тёмная"], ["light", "Светлая"], ["system", "Как в Windows"]]} change={(theme) => save({ theme })} />
      </Row>
      <Row title="Цвет">
        <input type="color" value={settings.accent} onChange={(e) => save({ accent: e.target.value })} />
      </Row>
      <Row title="Размер">
        <Slider value={settings.scale} min={80} max={200} unit=" %" change={(scale) => save({ scale })} />
      </Row>
      <Row title="Непрозрачность свёрнутого">
        <Slider value={settings.opacityClosed} min={30} max={100} unit=" %" change={(opacityClosed) => save({ opacityClosed })} />
      </Row>
      <Row title="Непрозрачность раскрытого">
        <Slider value={settings.opacityOpen} min={50} max={100} unit=" %" change={(opacityOpen) => save({ opacityOpen })} />
      </Row>
      <Row title="Секунды на часах">
        <Toggle on={settings.seconds} change={(seconds) => save({ seconds })} />
      </Row>
      <h2>Вкладки</h2>
      {TAB_NAMES.map(([id, name]) => (
        <Row key={id} title={name}>
          <Toggle
            on={!settings.hiddenTabs.includes(id)}
            change={(on) => save({ hiddenTabs: on ? settings.hiddenTabs.filter((t) => t !== id) : [...settings.hiddenTabs, id] })}
          />
        </Row>
      ))}
    </>
  );
}

function Characters({ settings, save }: PageProps) {
  const [mood, setMood] = useState<Mood>("idle");
  return (
    <>
      <Row title="Посмотреть реакцию">
        <Choice value={mood} options={[["idle", "Покой"], ["music", "Музыка"], ["alert", "Внимание"], ["sleep", "Сон"]]} change={setMood} />
      </Row>
      <div className="gallery">
        {CHARACTERS.map(([id, name]) => (
          <button key={id} aria-pressed={settings.character === id} onClick={() => save({ character: id })}>
            <span className="preview"><Character kind={id} mood={mood} size={56} /></span>
            {name}
          </button>
        ))}
      </div>
    </>
  );
}

function Holidays({ settings, save }: PageProps) {
  return (
    <Row title="Гирлянда и снег" note="«Зимой» — в декабре и январе">
      <Choice value={settings.holiday} options={[["off", "Выключены"], ["winter", "Зимой"], ["on", "Всегда"]]} change={(holiday) => save({ holiday })} />
    </Row>
  );
}

const ACTIONS: [string, string][] = [
  ["toggle", "Открыть или закрыть остров"], ["command", "Командная строка"], ["history", "История буфера"],
  ["paste-plain", "Вставить без форматирования"], ["shot", "Снимок области"], ["screen", "Снимок экрана"],
  ["color", "Пипетка"], ["qr", "QR с экрана"], ["ocr", "Текст с экрана"], ["voice", "Голос в текст"],
  ["record", "Запись экрана"], ["mic", "Микрофон"], ["through", "Сквозной режим"], ["auto-hide", "Автоскрытие"],
];

function Hotkeys({ settings, onError }: PageProps) {
  const [waiting, setWaiting] = useState<string | null>(null);
  const [current, setCurrent] = useState(settings.hotkeys);
  useEffect(() => setCurrent(settings.hotkeys), [settings.hotkeys]);

  const assign = async (action: string, keys: string) => {
    const hotkeys = { ...current, [action]: keys };
    // Одно сочетание — одно действие.
    for (const other of Object.keys(hotkeys)) if (keys && other !== action && hotkeys[other] === keys) hotkeys[other] = "";
    setCurrent(hotkeys);
    setWaiting(null);
    const failed = await call("settings_save", { settings: { ...settings, hotkeys } });
    if (failed.includes(keys)) onError(`Сочетание ${keys} занято другой программой`);
  };

  useEffect(() => {
    if (!waiting) return;
    void call("hotkeys_pause", { paused: true });
    const key = (e: KeyboardEvent) => {
      e.preventDefault();
      if (e.key === "Escape") return setWaiting(null);
      const keys = hotkeyFrom(e);
      if (keys) void assign(waiting, keys).catch((error) => onError(String(error)));
    };
    window.addEventListener("keydown", key);
    return () => {
      window.removeEventListener("keydown", key);
      void call("hotkeys_pause", { paused: false });
    };
  }, [waiting]);

  return (
    <>
      {ACTIONS.map(([action, name]) => (
        <div className="row" key={action}>
          <span>{name}</span>
          <span className="hotkey">
            <button onClick={() => setWaiting(action)}>
              {waiting === action ? "Нажмите сочетание…" : current[action] || "не задано"}
            </button>
            <button aria-label="Убрать сочетание" disabled={!current[action]} onClick={() => void assign(action, "")}>
              <X size={13} />
            </button>
          </span>
        </div>
      ))}
    </>
  );
}

function Agents({ onError }: PageProps) {
  const [connected, setConnected] = useState<boolean | null>(null);
  useEffect(() => void call("agent_connected").then(setConnected), []);
  const change = async (on: boolean) => {
    try {
      await call("agent_connect", { on });
      setConnected(on);
    } catch (error) {
      onError(String(error));
    }
  };
  return (
    <>
      <p>
        Остров может показывать, что Claude Code работает, ждёт вашего ответа или закончил. Отвечать на запросы
        разрешений с острова нельзя: это остаётся в терминале.
      </p>
      <p>
        При подключении в <code>%USERPROFILE%\.claude\settings.json</code> добавляются четыре хука. Копия прежнего файла
        остаётся рядом, отключение убирает только добавленное.
      </p>
      <button className="primary" disabled={connected === null} onClick={() => void change(!connected)}>
        {connected ? "Отключить Claude Code" : "Подключить Claude Code"}
      </button>
    </>
  );
}

function Updates({ onError }: { onError: (message: string) => void }) {
  const [status, setStatus] = useState<UpdateStatus | null>(null);
  const [busy, setBusy] = useState("Проверяю…");

  const check = () => {
    setBusy("Проверяю…");
    call("update_check")
      .then(setStatus, (e) => onError(String(e)))
      .finally(() => setBusy(""));
  };
  useEffect(check, []);

  const install = () => {
    setBusy("Скачиваю…");
    call("update_install").catch((e) => {
      setBusy("");
      onError(String(e));
    });
  };

  return (
    <div className="row">
      <span>
        {status ? `Версия ${status.current}` : "Обновления"}
        <small>
          {busy || (status?.available ? `Доступна ${status.available.version}` : status ? "Это последняя версия" : "")}
        </small>
      </span>
      <button className="primary" disabled={Boolean(busy)} onClick={status?.available ? install : check}>
        {status?.available ? "Обновить" : "Проверить"}
      </button>
    </div>
  );
}

function About({ onError }: PageProps) {
  return (
    <>
      <Updates onError={onError} />
      <p>CorpaIs — «динамический остров» для Windows. Открытый код, лицензия MIT.</p>
      <button className="link" onClick={() => void call("open_target", { target: "https://github.com/DraimCiDo/CorpaIs", admin: false })}>
        github.com/DraimCiDo/CorpaIs
      </button>
      <p>Настройки ИИ находятся на вкладке «Чат» острова.</p>
    </>
  );
}

const PAGES: [string, LucideIcon, (props: PageProps) => ReactNode][] = [
  ["Общее", SlidersHorizontal, General],
  ["Вид", Palette, Look],
  ["Персонажи", Smile, Characters],
  ["Праздники", Snowflake, Holidays],
  ["Клавиши", Keyboard, Hotkeys],
  ["ИИ-агенты", Bot, Agents],
  ["О программе", Info, About],
];

export function SettingsWindow() {
  const { settings, save } = useSettings();
  const [page, setPage] = useState(0);
  const [error, setError] = useState("");
  const [title, , Page] = PAGES[page];

  const change: Save = (next) => void save(next).catch((e) => setError(String(e)));

  return (
    <div className="settings">
      <nav>
        <strong>CorpaIs</strong>
        {PAGES.map(([name, Icon], i) => (
          <button key={name} aria-current={i === page ? "page" : undefined} onClick={() => { setPage(i); setError(""); }}>
            <Icon size={16} /> {name}
          </button>
        ))}
        <span className="spacer" />
        <small>Изменения сохраняются сразу</small>
        <button className="danger" onClick={() => void call("quit")}>
          <Power size={16} /> Выйти
        </button>
      </nav>
      <main>
        <h1>{title}</h1>
        {error && <p className="error" role="alert">{error}</p>}
        <Page key={title} settings={settings} save={change} onError={setError} />
      </main>
    </div>
  );
}
