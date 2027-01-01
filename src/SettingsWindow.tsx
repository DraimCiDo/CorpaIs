import { tr, language } from "./i18n";
import { ReactNode, useContext, useEffect, useRef, useState } from "react";
import Markdown from "react-markdown";
import { Activity, AppWindow, FolderOpen, Layers, LayoutTemplate, Bot, Globe, ClipboardList, CloudSun, Eye, Keyboard, LayoutGrid, LucideIcon, Mic, Music, PanelBottom, Power, RectangleHorizontal, RefreshCw, Search as SearchIcon, Shapes, Smile, Snowflake, Sparkles, X, Zap } from "lucide-react";
import { AGENT_NAMES } from "./agents";
import { AgentId, AgentStatus, AiConfig, Devices, Player, SpeechStatus, Track, UpdateStatus, call } from "./bridge";
import { CHARACTERS, Character, GROUPS, MOODS, Mood, hasBody } from "./Character";
import { Art } from "./MusicPill";
import { Settings, hotkeyFrom, useSettings } from "./settings";
import { useGlassReady, withBlur } from "./glass";
import { useStore } from "./store";
import { SERVICES, ServiceId } from "./services";
import { cancelSpeechDownload, downloadSpeech, useSpeechDownload } from "./speech";
import { AiSettings, freeNote } from "./tabs/AiSettings";
import { ServiceSettings, isReady } from "./tabs/ServiceSettings";
import { Search } from "./tabs/Weather";
import { useTrack } from "./useTrack";
import { coverColor, isVivid } from "./wave";
import { placesStore } from "./weather";
import Select from "./Select";
import { linux } from "./platform";
import { Card, Choice, Colors, Folder, Lines, Picks, Programs, Query, Row, Slider, Switch, Toggle, matches } from "./window/controls";
import { onSettingsPage } from "./settingsPage";
import { SettingsTitlebar } from "./window/SettingsTitlebar";
import { QbitSettings } from "./window/QbitSettings";
import { DockPage, DockStartPage, DockStartLayoutPage, DockSearchPage, DockSwitcherPage } from "./window/DockPage";
import { DeepSearchSettings } from "./window/DeepSearchSettings";
import { PillPage } from "./window/PillPage";
import { DockScene, DockView, viewOf } from "./window/DockScene";
import { SAMPLE, Stage, StageState } from "./window/Stage";

export type Save = (change: Partial<Settings>) => void;
export type PageProps = {
  settings: Settings;
  save: Save;
  /** Показать в предпросмотре, не сохраняя: пока ползунок в руке. */
  peek: Save;
  mood: Mood;
  setMood: (mood: Mood) => void;
  onError: (message: string) => void;
  /** Что играет сейчас, а в тишине — пример. */
  track: Track;
  go: (page: string) => void;
  instead: InsteadState;
};

const open = (target: string) => void call("open_target", { target, admin: false });

function Players({ hidden, change }: { hidden: string[]; change: (hidden: string[]) => void }) {
  const [players, setPlayers] = useState<Player[]>([]);
  useEffect(() => void call("media_players").then(setPlayers), []);
  const names = Object.fromEntries(players.map((p) => [p.id, p.name]));
  const all = [...new Set([...players.map((p) => p.id), ...hidden])];
  return (
    <>
      <Row title={tr("Какие плееры показывать", "Which media players to show")} note={all.length ? tr("Выключенные не попадают на остров", "Disabled players are not shown on the island") : tr("Сейчас ни один плеер не открыт", "No media player is open right now")} />
      {all.map((id) => (
        <Switch key={id} title={names[id] ?? id} on={!hidden.includes(id)} change={(on) => change(on ? hidden.filter((h) => h !== id) : [...hidden, id])} />
      ))}
    </>
  );
}

function Look({ settings, save, peek }: PageProps) {
  const [monitors, setMonitors] = useState<string[]>([]);
  const glassReady = useGlassReady();
  useEffect(() => void call("monitors").then(setMonitors), []);

  /** Ползунок прозрачности: в настройках хранится непрозрачность. */
  const transparency = (title: string, key: "opacityClosed" | "opacityOpen", note?: string) => (
    <Row title={title} note={note}>
      <Slider
        label={title}
        value={100 - settings[key]}
        min={0}
        max={80}
        unit="%"
        peek={(v) => peek({ [key]: 100 - v })}
        change={(v) => save({ [key]: 100 - v })}
      />
    </Row>
  );

  return (
    <>
      <Picks title={tr("Форма острова", "Island shape")} value={settings.shape} change={(shape) => save({ shape })}
        options={[["notch", tr("Вырез", "Notch"), <span className="shape-notch" />], ["capsule", tr("Капсула", "Capsule"), <span className="shape-capsule" />]]} />
      <Card title={tr("Вид", "Appearance")}>
        <Row title={tr("Тема острова", "Island theme")} note={tr(`Цвета самого острова. Тема ${linux ? tr("системы", "system") : "Windows"} переключается на вкладке «Управление»`, `Colors of the island itself. The ${linux ? tr("системы", "system") : "Windows"} theme is switched in the Quick settings tab`)}>
          <Choice value={settings.theme} options={[["dark", tr("Тёмная", "Dark")], ["light", tr("Светлая", "Light")], ["system", linux ? tr("Как в системе", "Follow system") : tr("Как в Windows", "Follow Windows")]]} change={(theme) => save({ theme })} />
        </Row>
        <Row title={tr("Цвет острова", "Island color")} note={tr("Свой цвет вместо цвета темы; текст сам станет светлым или тёмным", "Use a custom color instead of the theme color; text automatically adjusts for contrast")} wide>
          <Colors value={settings.islandColor} change={(islandColor) => save({ islandColor })} />
        </Row>
        <Row title={tr("Цвет выделения", "Accent color")} note={tr("Пока играет музыка, это окно берёт цвет обложки, если она не серая", "While music plays, this window uses the album artwork color if it is not gray")}>
          <input type="color" aria-label={tr("Цвет выделения", "Accent color")} value={settings.accent} onChange={(e) => save({ accent: e.target.value })} />
        </Row>
        <Row title={tr("Размер острова", "Island size")} note={tr("На большом мониторе его можно сделать крупнее", "Make it larger on a big monitor")}>
          <Slider label={tr("Размер острова", "Island size")} value={settings.scale} min={80} max={200} unit="%" peek={(scale) => peek({ scale })} change={(scale) => save({ scale })} />
        </Row>
        {transparency(tr("Прозрачность свёрнутого", "Collapsed opacity"), "opacityClosed", tr("Пилюля и её карточки", "Pill and its cards"))}
        {transparency(tr("Прозрачность раскрытого", "Expanded opacity"), "opacityOpen")}
        {!linux && (
          <Switch title={tr("Размытие фона", "Background blur")} disabled={!settings.blur && glassReady !== true} on={settings.blur} change={(on) => save(withBlur(settings, on))}
            note={glassReady === false ? tr("Нужна Windows 11 с включёнными «Эффектами прозрачности»: Параметры → Персонализация → Цвета", "Requires Windows 11 with Transparency effects enabled in Settings → Personalization → Colors") : tr("Остров, панель задач, Пуск, «Диспетчер» и «Файлы» становятся матовым стеклом. При включении плотность фона ограничивается 72%, но сохранённые значения прозрачности не меняются", "The island, taskbar, Start, Task Manager and Files get a frosted background. While enabled, background opacity is capped at 72% without changing saved opacity settings")} />
        )}
      </Card>

      <Card title={tr("Где стоит остров", "Island position")}>
        <Row title={tr("Монитор", "Monitor")}>
          <Select label={tr("Монитор", "Monitor")} value={String(settings.monitor)} onChange={(monitor) => save({ monitor: Number(monitor) })}
            options={[["0", tr("Основной", "Primary")], ...monitors.map((name, i) => [String(i + 1), name] as const)]} />
        </Row>
        <Row title={tr("Положение вдоль верхнего края", "Position along the top edge")} note={tr("0 — посередине, минус — левее, плюс — правее", "0 — centered; negative — left; positive — right")}>
          <Slider label={tr("Положение вдоль верхнего края", "Position along the top edge")} value={settings.offset} min={-50} max={50} unit="%" change={(offset) => save({ offset })} />
        </Row>
        {settings.shape === "capsule" && (
          <Row title={tr("Отступ от края", "Edge gap")} note={tr("Насколько низко парит капсула", "How far below the edge the capsule floats")}>
            <Slider label={tr("Отступ острова от края", "Island edge offset")} value={settings.gap} min={0} max={30} unit={tr("пкс", "px")} peek={(gap) => peek({ gap })} change={(gap) => save({ gap })} />
          </Row>
        )}
        <Switch title={tr("Под панелью задач, если она сверху", "Below the taskbar, if the taskbar is at the top")} note={tr("Иначе поверх её кнопок", "Otherwise it appears over the taskbar buttons")} on={settings.underTaskbar} change={(underTaskbar) => save({ underTaskbar })} />
      </Card>
    </>
  );
}

type InsteadKind = "folders" | "tasks";
type InsteadStatus = Record<InsteadKind, boolean>;
type InsteadState = { now: InsteadStatus | null; busy: boolean; set: (what: InsteadKind, on: boolean) => Promise<void> };

/** Состояние хранит сама Windows. Обе страницы делят один запрос и блокировку,
 * чтобы переход между ними во время системного диалога не запускал вторую замену. */
function useInstead(active: boolean, onError: (message: string) => void): InsteadState {
  const [now, setNow] = useState<InsteadStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const pending = useRef(false);
  const reading = useRef(false);
  const revision = useRef(0);
  const read = async () => {
    const at = ++revision.current;
    reading.current = true;
    setNow(null);
    try {
      const current = await call("instead_now");
      if (at === revision.current) setNow(current);
    } catch (e) {
      if (at === revision.current) { setNow(null); onError(String(e)); }
    } finally {
      if (at === revision.current) reading.current = false;
    }
  };
  useEffect(() => {
    if (active && !pending.current) void read();
  }, [active]);
  const set = async (what: InsteadKind, on: boolean) => {
    if (pending.current || reading.current) return;
    pending.current = true;
    ++revision.current;
    setBusy(true);
    try {
      await call("instead_set", { what, on });
    } catch (e) {
      onError(String(e));
    } finally {
      await read();
      pending.current = false;
      setBusy(false);
    }
  };
  return { now, busy, set };
}

function FilesReplacement({ instead }: PageProps) {
  return (
    <Card title={tr("Вместо программ Windows", "Replace Windows apps")}>
      <Switch title={tr("Открывать папки в «Файлах»", "Open folders in Files")} note={tr("Папки, диски, Win+E и значок Проводника на панели задач. Корзина, Сеть и Панель управления остаются в Проводнике", "Folders, drives, Win+E, and the Explorer taskbar icon. Recycle Bin, Network, and Control Panel remain in Explorer")} disabled={!instead.now || instead.busy} on={instead.now?.folders ?? false} change={(on) => void instead.set("folders", on)} />
    </Card>
  );
}

function TasksReplacement({ instead }: PageProps) {
  return (
    <Card title={tr("Вместо программ Windows", "Replace Windows apps")}>
      <Switch title={tr("Диспетчер CorpaIs вместо диспетчера Windows", "Use CorpaIS Task Manager instead of Windows Task Manager")} note={tr("Ctrl+Shift+Esc и меню панели задач, для всех на этом компьютере. Windows спросит разрешения. Её диспетчер остаётся на кнопке в нашем", "Ctrl+Shift+Esc and the taskbar menu, for everyone on this computer. Windows will ask for permission. You can still open its task manager from ours")} disabled={!instead.now || instead.busy} on={instead.now?.tasks ?? false} change={(on) => void instead.set("tasks", on)} />
    </Card>
  );
}

function LanguagePage({ onError }: PageProps) {
  const [pending, setPending] = useState(false);
  return <Card>
    <Row title={tr("Язык интерфейса", "Interface language")}
      note={tr("Применяется ко всем окнам CorpaIS. Не влияет на язык диктовки и содержимое файлов.", "Applies to all CorpaIS windows. Does not change dictation language or file contents.")}>
      <Select label={tr("Язык интерфейса", "Interface language")} value={language()}
        options={[["ru", "Русский"], ["en", "English"]]} enabled={!pending}
        onChange={(value) => {
          if (value !== "en" && value !== "ru") return;
          setPending(true);
          void call("settings_set_language", { language: value }).catch((e) => onError(String(e))).finally(() => setPending(false));
        }} />
    </Row>
  </Card>;
}

function Behavior({ settings, save }: PageProps) {
  return (
    <>
      <Card title={tr("Запуск и поведение", "Startup and behavior")}>
        <Switch title={linux ? tr("Запускать при входе в систему", "Launch at sign-in") : tr("Запускать вместе с Windows", "Launch when Windows starts")} on={settings.autostart} change={(autostart) => save({ autostart })} />
        <Switch title={tr("Показывать на скриншотах и в записи", "Show in screenshots and recordings")} note={linux ? tr("Недоступно в Linux: другие программы видят остров всегда, а из своих снимков CorpaIs его убирает", "Unavailable on Linux: other apps always see the island, while CorpaIS excludes it from its own captures") : tr("Обычно остров на них не попадает", "Usually the island is excluded from them")} disabled={linux} on={settings.showInCapture} change={(showInCapture) => save({ showInCapture })} />
        <Switch title={tr("Ускорение видеокартой", "Hardware acceleration")} note={tr("Выключите, если остров мигает или тормозит рядом с тяжёлыми программами. Действует после перезапуска", "Turn off if the island flickers or slows down near demanding apps. Takes effect after restarting")} on={settings.gpu} change={(gpu) => save({ gpu })} />
      </Card>
      <Card title={tr("Открытие", "Opening")}>
        <Row title={tr("Раскрывать остров", "Expand island")} note={tr("Щелчком — не раскроется, если курсор просто прошёл мимо. Закрывается сам, когда курсор уйдёт", "On click — moving the pointer across the island won't expand it. It collapses automatically when the pointer leaves")}>
          <Choice value={settings.openOn} options={[["hover", tr("Наведением", "On hover")], ["click", tr("Щелчком", "On click")]]} change={(openOn) => save({ openOn })} />
        </Row>
        <Switch title={tr("Сквозной режим", "Click-through mode")} note={tr("Свёрнутый остров пропускает клики и не раскрывается под курсором. Открывается клавишами", "The collapsed island passes clicks through and does not expand on hover. Open it using its shortcut")} on={settings.through} change={(through) => save({ through })} />
        <Row title={tr("Прозрачность в сквозном режиме", "Click-through opacity")}>
          <Slider label={tr("Прозрачность в сквозном режиме", "Click-through opacity")} value={100 - settings.throughOpacity} min={0} max={80} unit="%" change={(v) => save({ throughOpacity: 100 - v })} />
        </Row>
        <Row title={tr("Задержка открытия", "Open delay")} note={tr("Сколько держать курсор на острове", "How long to hover over the island")}>
          <Slider label={tr("Задержка открытия", "Open delay")} value={settings.openDelay} min={0} max={600} unit={tr("мс", "ms")} change={(openDelay) => save({ openDelay })} />
        </Row>
        <Row title={tr("Задержка закрытия", "Close delay")} note={tr("Сколько ждать после ухода курсора", "How long to wait after the pointer leaves")}>
          <Slider label={tr("Задержка закрытия", "Close delay")} value={settings.closeDelay} min={100} max={1500} unit={tr("мс", "ms")} change={(closeDelay) => save({ closeDelay })} />
        </Row>
      </Card>
      <Card title={tr("Когда прятаться", "When to hide")}>
        <Switch title={tr("Прятать в полноэкранных программах", "Hide over full-screen apps")} note={tr("Игры, видео на весь экран, презентации", "Games, full-screen videos, presentations")} on={settings.hideFullscreen} change={(hideFullscreen) => save({ hideFullscreen })} />
        <Switch title={tr("Выходить над ними по курсору", "Reveal over full-screen apps on hover")} note={tr("Задержите курсор у верхнего края, и остров выйдет поверх. В играх лучше не включать", "Hover at the top edge to reveal the island. Best left off in games")} on={settings.revealOverFullscreen} change={(revealOverFullscreen) => save({ revealOverFullscreen })} />
        <Switch title={tr("Отдавать им горячие клавиши", "Let full-screen apps use their shortcuts")} note={tr("Пока программа на весь экран, сочетания CorpaIs не перехватываются", "CorpaIS shortcuts are not intercepted while an app is full-screen")} on={settings.yieldHotkeys} change={(yieldHotkeys) => save({ yieldHotkeys })} />
        <Switch title={tr("Автоскрытие", "Auto-hide")} note={tr("Свёрнутый остров уходит за край и возвращается, когда задержать курсор у самого верха над ним", "The collapsed island hides beyond the edge; hover at the very top to reveal it")} on={settings.autoHide} change={(autoHide) => save({ autoHide })} />
        <Switch title={tr("Не прятать на рабочем столе", "Keep visible on desktop")} note={tr("Для автоскрытия: пока нет окон программ впереди", "During auto-hide: while no app windows are in front")} on={settings.keepOnDesktop} change={(keepOnDesktop) => save({ keepOnDesktop })} />
        <Switch title={tr("Не прятать, пока играет музыка", "Keep visible while music plays")} note={tr("Для автоскрытия", "For auto-hide")} on={settings.keepOnMusic} change={(keepOnMusic) => save({ keepOnMusic })} />
        <Switch title={tr("Прятать, только когда окно под островом", "Hide only when an app overlaps the island")} note={tr("Окно в стороне от острова его не прячет", "A window beside the island does not hide it")} on={settings.onlyWhenCovering} change={(onlyWhenCovering) => save({ onlyWhenCovering })} />
        <Row title={tr("Выбранные программы", "Selected apps")} note={tr("Имя процесса, по одному на строку", "Process name, one per line")}
          below={<Programs apps={settings.apps} change={(apps) => save({ apps })} />}>
          <Choice value={settings.appMode} options={[["hide", tr("Прятать", "Hide")], ["keep", tr("Оставлять", "Keep visible")]]} change={(appMode) => save({ appMode })} />
        </Row>
      </Card>
    </>
  );
}

/** Как плеер выглядит на вкладке «Главная». */
const HomePicture = ({ kind, track }: { kind: string; track: Track }) => (
  <span className={`home-picture is-${kind}`}>
    {kind !== "compact" && track.art && <img className="backdrop" src={track.art} alt="" />}
    {kind !== "fill" && <Art track={track} className="home-art" />}
    <b className="line">{track.title}</b>
    <i />
  </span>
);

function MusicPage({ settings, save, track }: PageProps) {
  const [devices, setDevices] = useState<Devices | null>(null);
  useEffect(() => void call("audio_devices").then(setDevices), []);
  const select = (label: string, value: string, list: Devices["outputs"], auto: string, change: (id: string) => void) => (
    <Select label={label} value={value} onChange={change} options={[["", auto], ...list.map((d) => [d.id, d.name] as const)]} />
  );
  return (
    <>
      <Picks title={tr("Плеер на «Главной»", "Player on Home")} value={settings.homePlayer} change={(homePlayer) => save({ homePlayer })}
        options={[["mirror", tr("Мягкое зеркало", "Soft mirror"), <HomePicture kind="mirror" track={track} />], ["fill", tr("Заливка", "Filled"), <HomePicture kind="fill" track={track} />], ["compact", tr("Компактный", "Compact"), <HomePicture kind="compact" track={track} />]]} />
      <Card title={tr("Плееры", "Media players")}>
        <Players hidden={settings.hiddenPlayers} change={(hiddenPlayers) => save({ hiddenPlayers })} />
      </Card>
      <Card title={tr("Звук", "Audio")}>
        <Row title={tr("Чью громкость регулирует остров", "Which volume the island controls")} note={tr("Звук никуда не переключается: меняется только то, чью громкость показывают ползунок и колесо", "Audio routing is unchanged; only the endpoint used by the slider and wheel changes")} wide>
          {select(tr("Устройство громкости", "Volume device"), settings.volumeDevice, devices?.outputs ?? [], linux ? tr("То, что выбрано в системе", "System default") : tr("То, что выбрано в Windows", "Windows default"), (volumeDevice) => save({ volumeDevice }))}
        </Row>
        <Row title={tr("Какой микрофон выключает остров", "Which microphone the island mutes")} note={tr("Пока не выбран, выключаются все подключённые микрофоны сразу", "If not selected, all connected microphones are muted at once")} wide>
          {select(tr("Микрофон", "Microphone"), settings.micDevice, devices?.inputs ?? [], tr("Все микрофоны", "All microphones"), (micDevice) => save({ micDevice }))}
        </Row>
      </Card>
    </>
  );
}

function Characters({ settings, save, mood, setMood }: PageProps) {
  const query = useContext(Query);
  return (
    <>
      <Card>
        <Row title={tr("Пока играет музыка", "While music plays")} note={tr("Другой персонаж на это время: например, котик в покое, а танцует медуза", "Use a different character during music, for example a cat at rest and a dancing jellyfish")}>
          <Select label={tr("Персонаж во время музыки", "Character while music plays")} value={settings.characterMusic} onChange={(characterMusic) => save({ characterMusic })}
            options={[["", tr("Тот же, что всегда", "Same as usual")], ...CHARACTERS.filter(([id]) => hasBody(id)).map(([id, name]) => [id, name] as const)]} />
        </Row>
        <Switch title={tr("Жидкий край под персонажем", "Liquid edge below the character")} note={tr("Край тянется к курсору и колышется", "The edge stretches toward the cursor and ripples")} on={settings.liquidUnder} change={(liquidUnder) => save({ liquidUnder })} />
        <Row title={tr("Размер в пилюле", "Pill character size")} note={tr("Крупному персонажу нужна пилюля повыше", "A larger character needs a taller pill")}>
          <Choice value={settings.characterLarge ? "large" : "normal"} options={[["normal", tr("Обычный", "Regular")], ["large", tr("Крупный", "Large")]]} change={(size) => save({ characterLarge: size === "large" })} />
        </Row>
      </Card>
      <Card>
        <Row title={tr("Посмотреть реакцию", "Preview reaction")} wide>
          <Choice value={mood} options={MOODS} change={setMood} />
        </Row>
        {GROUPS.filter(([group, list]) => matches(query, tr("персонаж", "character"), group, ...list.map(([, name]) => name))).map(([group, list]) => (
          <div key={group} className="found">
            <h3>{group}</h3>
            <div className="gallery">
              {list.map(([id, name]) => (
                <button key={id} aria-pressed={settings.character === id} onClick={() => save({ character: id })}>
                  <span className="preview">
                    {hasBody(id) ? <Character kind={id} mood={mood} size={64} /> : <span className={`island-sample is-${id}`} />}
                  </span>
                  {name}
                </button>
              ))}
            </div>
          </div>
        ))}
      </Card>
    </>
  );
}

const MONTHS = () => [tr("января", "January"), tr("февраля", "February"), tr("марта", "March"), tr("апреля", "April"), tr("мая", "May"), tr("июня", "June"), tr("июля", "July"), tr("августа", "August"), tr("сентября", "September"), tr("октября", "October"), tr("ноября", "November"), tr("декабря", "December")];
const pad = (n: number) => String(n).padStart(2, "0");

function DayPicker({ label, value, change }: { label: string; value: string; change: (value: string) => void }) {
  const [month, day] = value.split("-").map(Number);
  const days = new Date(2028, month, 0).getDate();
  return (
    <span className="links">
      <Select label={tr(`${label}: день`, `${label}: day`)} value={String(day)} onChange={(next) => change(`${pad(month)}-${pad(Number(next))}`)}
        options={Array.from({ length: days }, (_, i) => [String(i + 1), String(i + 1)] as const)} />
      <Select
        label={tr(`${label}: месяц`, `${label}: month`)}
        value={String(month)}
        onChange={(picked) => {
          const next = Number(picked);
          change(`${pad(next)}-${pad(Math.min(day, new Date(2028, next, 0).getDate()))}`);
        }}
        options={MONTHS().map((name, i) => [String(i + 1), name] as const)}
      />
    </span>
  );
}

function Holidays({ settings, save }: PageProps) {
  return (
    <>
      <Card>
        <Row title={tr("Новый год", "New Year")} note={tr("Снег и гирлянда: по датам, всегда или никогда", "Snow and lights: by dates, always, or never")}>
          <Choice value={settings.holiday} options={[["dates", tr("По датам", "By dates")], ["always", tr("Всегда", "Always")], ["off", tr("Нет", "No")]]} change={(holiday) => save({ holiday })} />
        </Row>
        {!linux && (
          <Row title={tr("Где показывать", "Where to show")} note={tr("На панели задач — когда включена своя панель", "On the taskbar when the custom taskbar is enabled")}>
            <Choice value={settings.holidayPlace} options={[["island", tr("Остров", "Island")], ["dock", tr("Панель задач", "Taskbar")], ["both", tr("Везде", "Everywhere")]]} change={(holidayPlace) => save({ holidayPlace })} />
          </Row>
        )}
        <Row title={tr("С", "From")} note={tr("Каждый год, обе даты включительно", "Every year, both dates inclusive")}>
          <DayPicker label={tr("Начало", "Start")} value={settings.holidayFrom} change={(holidayFrom) => save({ holidayFrom })} />
        </Row>
        <Row title={tr("По", "To")}>
          <DayPicker label={tr("Конец", "End")} value={settings.holidayTo} change={(holidayTo) => save({ holidayTo })} />
        </Row>
      </Card>
      <Card title={tr("Что показывать", "What to show")}>
        <Switch title={tr("Снег", "Snow")} note={tr("Идёт из-под острова, а на панели задач — внутри неё", "Falls below the island or within the taskbar")} on={settings.snow} change={(snow) => save({ snow })} />
        <Switch title={tr("Шапка снега", "Snow cap")} note={tr("Только у формы «Капсула»: на вырезе снегу лежать не на чем", "Capsule shape only: snow cannot rest on the notch")} on={settings.snowCap} change={(snowCap) => save({ snowCap })} />
        <Row title={tr("Гирлянда", "Holiday lights")} note={tr("«Под музыку» мигает чаще, пока что-то играет", "The Music mode blinks faster while something is playing")} wide>
          <Choice value={settings.garland} options={[["off", tr("Нет", "No")], ["blink", tr("Мигает", "Blink")], ["wave", tr("Волна", "Wave")], ["music", tr("Под музыку", "To music")]]} change={(garland) => save({ garland })} />
        </Row>
        <Row title={tr("Сколько снега", "Snow amount")} note={tr("100 % — как обычно", "100% — normal")}>
          <Slider label={tr("Сколько снега", "Snow amount")} value={settings.snowDensity} min={25} max={300} unit="%" change={(snowDensity) => save({ snowDensity })} />
        </Row>
        <Switch title={tr("Снег по всему экрану", "Snow across the screen")} note={tr("Идёт поверх окон, щелчки проходят сквозь него. Над программами на весь экран его нет", "Appears over windows; clicks pass through. Hidden over full-screen apps")} on={settings.screenSnow} change={(screenSnow) => save({ screenSnow })} />
      </Card>
    </>
  );
}
const ACTIONS = (): [string, string][] => [
  ["toggle", tr("Открыть или закрыть остров", "Open or close island")], ["command", tr("Командная строка", "Command bar")], ["history", tr("История буфера", "Clipboard history")],
  ["paste-plain", tr("Вставить без форматирования", "Paste without formatting")], ["shot", tr("Снимок области", "Region screenshot")], ["screen", tr("Снимок экрана", "Full screenshot")],
  ["color", tr("Пипетка", "Color picker")], ["qr", tr("QR с экрана", "Scan QR from screen")], ["ocr", tr("Текст с экрана", "Text from screen")], ["voice", tr("Голос в текст", "Speech to text")],
  ["record", tr("Запись экрана", "Screen recording")], ["mic", tr("Микрофон", "Microphone")], ["through", tr("Сквозной режим", "Click-through mode")], ["auto-hide", tr("Автоскрытие", "Auto-hide")],
  ["chat", tr("Чат с ИИ", "AI chat")], ["voice-command", tr("Голосовая команда", "Voice command")], ["pill-style", tr("Пилюля во время музыки: следующий вид", "Music pill: next style")],
  ["theme", tr("Тема острова: тёмная / светлая", "Island theme: dark / light")], ["fullscreen-hide", tr("Прятать над полноэкранными: вкл. / выкл.", "Hide over full-screen apps: on / off")], ["web-ai", tr("Веб-версия ИИ", "AI website")],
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
    if (failed.includes(keys)) onError(tr(`Сочетание ${keys} занято другой программой`, `Shortcut ${keys} is used by another app`));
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
    <Card>
      {ACTIONS().map(([action, name]) => (
        <Row key={action} title={name}>
          <span className="hotkey">
            <button onClick={() => setWaiting(action)}>
              {waiting === action ? tr("Нажмите сочетание…", "Press a shortcut…") : current[action] || tr("не назначено", "unassigned")}
            </button>
            <button aria-label={tr(`Убрать сочетание: ${name}`, `Clear shortcut: ${name}`)} disabled={!current[action]} onClick={() => void assign(action, "")}>
              <X size={13} />
            </button>
          </span>
        </Row>
      ))}
    </Card>
  );
}

function Ai({ settings, save, onError }: PageProps) {
  const [configs, setConfigs] = useState<Partial<Record<ServiceId, AiConfig>>>({});
  const [opened, setOpened] = useState<ServiceId | null>(null);
  useEffect(() => {
    void Promise.all(SERVICES.map(async ({ id }) => [id, await call("ai_config", { service: id })] as const)).then((all) => setConfigs(Object.fromEntries(all)));
  }, [opened]);

  const flip = (id: ServiceId, on: boolean) => save({ chats: on ? [...settings.chats, id] : settings.chats.filter((c) => c !== id) });
  const state = (id: ServiceId): string => {
    const service = SERVICES.find((s) => s.id === id)!;
    const config = configs[id];
    if (!config) return service.note;
    if (id === "island") return config.baseUrl ? tr(`Свой сервис · ${config.model}`, `Custom service · ${config.model}`) : freeNote();
    return isReady(service, config) ? tr(`Подключён · ${config.model}`, `Connected · ${config.model}`) : service.note;
  };

  return (
    <Card title={tr("ИИ в чате", "AI in chat")}>
      {SERVICES.map((service) => (
        <div key={service.id}>
          <Row title={service.name} note={state(service.id)}>
            <span className="links">
              <button className="plain" aria-expanded={opened === service.id} onClick={() => setOpened(opened === service.id ? null : service.id)}>
                {opened === service.id ? tr("Свернуть", "Collapse") : tr("Настроить", "Configure")}
              </button>
              <Toggle label={service.name} disabled={service.id === "island"} on={service.id === "island" || settings.chats.includes(service.id)} change={(on) => flip(service.id, on)} />
            </span>
          </Row>
          {opened === service.id && (
            <div className="form-box">
              {service.id === "island" ? <AiSettings onError={onError} /> : <ServiceSettings service={service} />}
            </div>
          )}
        </div>
      ))}
    </Card>
  );
}

function Voice({ onError }: PageProps) {
  const [config, setConfig] = useState<AiConfig | null>(null);
  const [status, setStatus] = useState<SpeechStatus | null>(null);
  const percent = useSpeechDownload();
  const refresh = () => void call("speech_status").then(setStatus);
  useEffect(() => void call("ai_config", { service: "island" }).then(setConfig), []);
  useEffect(refresh, [percent === null]);

  const change = (next: Partial<AiConfig>) => {
    if (!config) return;
    const updated = { ...config, ...next };
    setConfig(updated);
    const { hasKey: _, ...stored } = updated;
    call("ai_save", { service: "island", config: stored, key: null }).then(refresh, (e) => onError(String(e)));
  };

  if (!config || !status) return null;
  const service = Boolean(config.baseUrl && config.speechModel);

  return (
    <Card>
      <Row title={tr("Как диктовать", "How to dictate")} note={tr("Нажмите сочетание, скажите и нажмите ещё раз. Сочетание меняется в разделе «Клавиши». На вкладке «Чат» есть кнопка с микрофоном", "Press the shortcut, speak, then press it again. Change the shortcut under Hotkeys. The Chat tab also has a microphone button")} />
      <Row title={tr("Где распознавать", "Where to transcribe")} note={status.local ? tr("Звук не покидает компьютер, ничего настраивать не нужно", "Audio never leaves your computer; no configuration needed") : tr(`Запись уходит сервису «Острова»: ${config.baseUrl}`, `Recording is sent to the Island service: ${config.baseUrl}`)}>
        <Choice value={status.local ? "local" : "service"} options={service ? [["local", tr("На этом компьютере", "On this computer")], ["service", tr("Через сервис", "Through a service")]] : [["local", tr("На этом компьютере", "On this computer")]]} change={(speechEngine) => change({ speechEngine })} />
      </Row>
      {status.local && (
        <Row title={tr("Модель речи", "Speech model")} note={status.downloaded ? tr("Whisper small, скачана", "Whisper small, downloaded") : tr("Whisper small, 190 МБ. Скачается сама при первой диктовке", "Whisper small, 190 MB. Downloads automatically on first dictation")}>
          {percent !== null ? (
            <button className="plain" onClick={cancelSpeechDownload}>{percent}{tr("% · отменить", "% · cancel")}</button>
          ) : status.downloaded ? (
            <button className="plain" onClick={() => call("speech_remove").then(refresh, (e) => onError(String(e)))}>{tr("Удалить", "Remove")}</button>
          ) : (
            <button className="plain" onClick={() => downloadSpeech().catch((e) => /отменена|cancelled|canceled/i.test(String(e)) || onError(String(e)))}>{tr("Скачать сейчас", "Download now")}</button>
          )}
        </Row>
      )}
      <Row title={tr("Язык речи", "Speech language")} note={tr("С подсказкой реже путает языки", "Providing a hint helps distinguish languages")}>
        <Choice value={config.speechLanguage} options={[["", tr("Сам определит", "Detect automatically")], ["ru", "Русский"], ["en", "English"]]} change={(speechLanguage) => change({ speechLanguage })} />
      </Row>
      <Switch title={tr("Сразу вставлять текст", "Insert text immediately")} note={tr("В окно, где стоял курсор. В буфере текст остаётся в любом случае", "Into the window where the cursor was. Text is also kept in the clipboard")} on={config.autoInsert} change={(autoInsert) => change({ autoInsert })} />
    </Card>
  );
}

function WeatherPage({ settings, save, onError }: PageProps) {
  const { cities, current } = useStore(placesStore);
  return (
    <>
      <Card title={tr("Единицы", "Units")}>
        <Row title={tr("Температура и ветер", "Temperature and wind")}>
          <Choice value={settings.units} options={[["c", tr("°C · м/с", "°C · m/s")], ["f", "°F · mph"]]} change={(units) => save({ units })} />
        </Row>
      </Card>
      <Card title={tr("Города", "Cities")}>
        {cities.map((city, index) => (
          <Row key={`${city.lat},${city.lon}`} title={city.name} note={city.region}>
            <span className="links">
              <button className="plain" aria-pressed={index === current} onClick={() => placesStore.set((p) => ({ ...p, current: index }))}>
                {index === current ? tr("Показывается", "Currently shown") : tr("Показывать", "Show")}
              </button>
              <button
                className="plain"
                aria-label={tr(`Убрать ${city.name}`, `Remove ${city.name}`)}
                onClick={() => placesStore.set((p) => ({ cities: p.cities.filter((_, i) => i !== index), current: 0 }))}
              >
                <X size={13} />
              </button>
            </span>
          </Row>
        ))}
        <Row title={tr("Добавить город", "Add city")} below={<div className="form-box"><Search onDone={() => {}} onError={onError} /></div>} />
      </Card>
      <Card title={tr("На острове", "On the island")}>
        <Switch title={tr("Предупреждать о дожде и снеге", "Rain and snow warnings")} note={tr("Карточка примерно за час до начала", "A card about an hour before precipitation begins")} on={settings.rainWarning} change={(rainWarning) => save({ rainWarning })} />
      </Card>
      <p className="credit">{tr("Прогноз и поиск городов — Open-Meteo.com. Город по сетевому адресу не определяется.", "Forecasts and city search by Open-Meteo.com. The city is not identified from your network address.")}</p>
    </>
  );
}

const TAB_NAMES = () => [
  ["clipboard", tr("Буфер", "Clipboard")], ["shelf", tr("Телефон и полка", "Phone and shelf")], ["text", tr("Текст", "Text")], ["chat", tr("Чат", "Chat")],
  ["note", tr("Заметка", "Note")], ["weather", tr("Погода", "Weather")], ...(linux ? [] : [["notices", tr("Уведомления", "Notifications")]]), ["time", tr("Экранное время", "Screen time")],
  ["tasks", tr("Диспетчер задач", "Task Manager")], ["convert", tr("Преобразование файлов", "File conversion")], ["controls", tr("Управление", "Quick settings")],
];

const BLOCKS = (): [string, [string, string][]][] => [
  [tr("«Главная»: слева", "Home: left"), [["player", tr("Плеер", "Player")], ["recent", tr("Недавно скопировано", "Recently copied")], ["volume", tr("Громкость", "Volume")]]],
  [tr("«Главная»: плитки", "Home: tiles"), [
    ["Область", tr("Область", "Region")], ["Весь экран", tr("Весь экран", "Full screen")],
    ["Текст с экрана", tr("Текст с экрана", "Text from screen")], ["QR-код", tr("QR-код", "QR code")],
    ["Пипетка", tr("Пипетка", "Color picker")], ["Чистый текст", tr("Чистый текст", "Plain text")],
    ["Запись экрана", tr("Запись экрана", "Screen recording")], ["Команда", tr("Команда", "Command")],
  ]],
  [tr("«Главная»: снизу", "Home: bottom"), [["launcher", tr("Ярлыки", "Shortcuts")]]],
  [tr("Командная строка", "Command bar"), [["files", tr("Поиск файлов по имени", "Search files by name")]]],
];

function Modules({ settings, save }: PageProps) {
  const flip = (id: string, on: boolean) =>
    save({ hiddenBlocks: on ? settings.hiddenBlocks.filter((b) => b !== id) : [...settings.hiddenBlocks, id] });
  // Пустой список блоков «recent» по умолчанию показывается: его можно убрать здесь.
  return (
    <>
      {BLOCKS().map(([title, list]) => (
        <Card key={title} title={title}>
          {list.map(([id, name]) => (
            <Switch key={id} title={name} on={!settings.hiddenBlocks.includes(id)} change={(on) => flip(id, on)} />
          ))}
        </Card>
      ))}
      {!linux && <DeepSearchSettings />}
      <Card title={tr("Поиск", "Search")}>
        <Row title={tr("Где искать файлы", "Where to search for files")} note={tr("Полные пути папок по одной на строку. Пусто — стандартные папки пользователя", "Full folder paths, one per line. Leave empty for standard user folders")}
          below={<Lines label={tr("Папки поиска", "Search folders")} value={settings.searchFolders} placeholder={"D:\\Work"} change={(searchFolders) => save({ searchFolders })} />} />
        <Row title={tr("Поиск в браузере", "Web search")}>
          <Select label={tr("Поисковик", "Search engine")} value={settings.searchEngine} onChange={(engine) => save({ searchEngine: engine as Settings["searchEngine"] })}
            options={[["google", "Google"], ["yandex", tr("Яндекс", "Yandex")], ["bing", "Bing"], ["duckduckgo", "DuckDuckGo"]]} />
        </Row>
      </Card>
    <Card title={tr("Вкладки острова", "Island tabs")}>
      {TAB_NAMES().map(([id, name]) => (
        <Switch
          key={id}
          title={name}
          on={!settings.hiddenTabs.includes(id)}
          change={(on) => save({ hiddenTabs: on ? settings.hiddenTabs.filter((t) => t !== id) : [...settings.hiddenTabs, id] })}
        />
      ))}
    </Card>
    </>
  );
}

function ClipboardPage({ settings, save }: PageProps) {
  return (
    <>
      <Card title={tr("История", "History")}>
        <Row title={tr("Размер истории", "History size")} note={tr("Закреплённые записи не считаются", "Pinned items are not counted")}>
          <Choice value={String(settings.historySize)} options={[["50", "50"], ["200", "200"], ["500", "500"], ["1000", "1000"]]} change={(size) => save({ historySize: Number(size) })} />
        </Row>
        <Row title={tr("Не запоминать из программ", "Do not keep history from these apps")} note={tr("Имя процесса по одному на строку. Копии, помеченные приватными, пропускаются всегда", "Process name, one per line. Clipboard items marked private are always skipped")}
          below={<Lines label={tr("Программы-исключения", "Excluded apps")} value={settings.clipboardIgnore} placeholder={linux ? "keepassxc" : "keepass.exe"} change={(clipboardIgnore) => save({ clipboardIgnore })} />} />
      </Card>
      <Card title={tr("Запись экрана", "Screen recording")}>
        <Row title={tr("Кадров в секунду", "Frames per second")}>
          <Choice value={String(settings.recordFps)} options={[["30", "30"], ["60", "60"]]} change={(fps) => save({ recordFps: Number(fps) })} />
        </Row>
        <Row title={tr("Качество", "Quality")} note={tr("Высокое чётче, файл до двух раз больше", "High quality is sharper; files can be twice as large")}>
          <Choice value={settings.recordHigh ? "high" : "normal"} options={[["normal", tr("Обычное", "Normal")], ["high", tr("Высокое", "High")]]} change={(q) => save({ recordHigh: q === "high" })} />
        </Row>
        <Switch title={tr("Звук компьютера", "Computer audio")} on={settings.recordSound} change={(recordSound) => save({ recordSound })} />
        <Folder label={tr("Папка для записей", "Recording folder")} value={settings.recordFolder} change={(recordFolder) => save({ recordFolder })} />
      </Card>
      <Card title={tr("Снимки", "Screenshots")}>
        <Switch title={tr("Размечать перед сохранением", "Annotate before saving")} note={tr("Выключено — снимок уходит сразу после выделения", "Off — the screenshot is saved as soon as the region is selected")} on={settings.shotMarkup} change={(shotMarkup) => save({ shotMarkup })} />
        <Folder label={tr("Папка для снимков", "Screenshot folder")} value={settings.shotFolder} change={(shotFolder) => save({ shotFolder })} />
      </Card>
    </>
  );
}

const AGENT_NOTES = (): Record<AgentId, string> => ({
  claude: tr("Работа, ожидание, разрешения и вопросы с вариантами. Новые сеансы подхватят хуки сами", "Activity, waiting, permissions and multiple-choice prompts. New sessions pick up the hooks automatically"),
  codex: tr("Работа и разрешения. После подключения откройте в Codex «/hooks» и подтвердите хуки CorpaIs: до этого он их не запускает", "Activity and permissions. After connecting, open /hooks in Codex and approve the CorpaIS hooks; they will not run until approved"),
  opencode: tr("Работа и разрешения. Перезапустите opencode после подключения. Нужна версия 2 или новее", "Activity and permissions. Restart opencode after connecting. Version 2 or later required"),
});

function Agents({ settings, save, onError }: PageProps) {
  const [agents, setAgents] = useState<AgentStatus[]>([]);
  const refresh = () => call("agent_status").then(setAgents, (error) => onError(String(error)));
  useEffect(() => void refresh(), []);
  const change = (id: AgentId, on: boolean) =>
    call("agent_connect", { id, on }).catch((error) => onError(String(error))).then(refresh);
  return (
    <>
      <Card title={tr("Подключение", "Connection")}>
        {agents.map(({ id, installed, state, file }) => (
          <Row
            key={id}
            title={id === "claude" ? "Claude Code" : AGENT_NAMES[id]}
            note={!installed && state === "off" ? tr("На этом компьютере не найден", "Not installed on this computer")
              : state === "old" ? tr("Подключён прежней версией острова: обновите, чтобы отвечать с острова", "Connected by an older island version; update to respond from the island")
              : AGENT_NOTES()[id]}
          >
            <span className="agent-buttons" title={file}>
              {state === "on" && <span className="agent-on">{tr("Подключён", "Connected")}</span>}
              {state !== "off" && <button className="plain" onClick={() => void change(id, false)}>{tr("Отключить", "Disconnect")}</button>}
              {state !== "on" && (
                <button className="primary" disabled={!installed && state === "off"} onClick={() => void change(id, true)}>
                  {state === "old" ? tr("Обновить", "Update") : tr("Подключить", "Connect")}
                </button>
              )}
            </span>
          </Row>
        ))}
      </Card>
      <Card title={tr("На острове", "On the island")}>
        <Switch title={tr("Показывать, что делают агенты", "Show agent activity")} note={tr("Работает, ждёт ответа или закончил", "Working, waiting for reply, or finished")} on={settings.evAgents} change={(evAgents) => save({ evAgents })} />
        <Switch
          title={tr("Отвечать с острова", "Respond from the island")}
          note={tr("Разрешить, запретить или выбрать вариант. Не ответите за две минуты — агент спросит сам, как обычно", "Approve, deny, or choose an option. If you do not answer within two minutes, the agent will ask as usual")}
          on={settings.agentAsk}
          change={(agentAsk) => save({ agentAsk })}
        />
        <Row title={tr("Что меняется в файлах агентов", "What changes in agent files")} note={tr("В Claude Code и Codex добавляются только хуки CorpaIs, копия прежнего файла остаётся рядом. В opencode — один модуль corpais.js. Отключение убирает только добавленное", "Only CorpaIS hooks are added to Claude Code and Codex; a copy of the previous file is kept. In opencode, a single corpais.js module is added. Disconnecting removes only the added entries")} />
      </Card>
    </>
  );
}

function Devices({ hidden, change }: { hidden: string[]; change: (hidden: string[]) => void }) {
  const [found, setFound] = useState<{ name: string; level: number }[]>([]);
  const [copied, setCopied] = useState("");
  const report = () =>
    call("device_report")
      .then((text) => call("copy_text", { text }))
      .then(() => setCopied(tr("Скопировано", "Copied")), (e) => setCopied(String(e)));
  useEffect(() => void call("peripherals").then(setFound), []);
  const names = [...new Set([...found.map((d) => d.name), ...hidden])];
  return (
    <>
      <Row title={tr("Нет вашего устройства или заряд неверный?", "Device missing or battery level incorrect?")} note={copied || tr("Отчёт о подключённых HID-устройствах попадёт в буфер: пришлите его разработчику", "A report of connected HID devices is copied to the clipboard so you can send it to the developer")}>
        <button className="plain" onClick={() => void report()}>{tr("Скопировать отчёт", "Copy report")}</button>
      </Row>
      {names.map((name) => {
        const level = found.find((d) => d.name === name)?.level;
        return (
          <Switch key={name} title={name} note={level === undefined ? tr("Сейчас не отвечает", "Not responding now") : tr(`Заряд ${level} %`, `Battery ${level}%`)} on={!hidden.includes(name)} change={(on) => change(on ? hidden.filter((h) => h !== name) : [...hidden, name])} />
        );
      })}
    </>
  );
}

type Flag = "evQbittorrent" | "evVolume" | "evSteam" | "evReplays" | "replayControl" | "evLayout" | "evCaps" | "vpnGeo" | "volumeOnlyIsland" | "evCopy" | "evDevices" | "evNotices" | "screenTime" | "loadHistory";

function Events({ settings, save }: PageProps) {
  const [folder, setFolder] = useState(settings.downloadFolder);
  useEffect(() => setFolder(settings.downloadFolder), [settings.downloadFolder]);
  const toggle = (title: string, key: Flag, note?: string) => (
    <Switch title={title} note={note} on={settings[key]} change={(on) => save({ [key]: on })} />
  );
  return (
    <>
      <Card title={tr("Карточки", "Cards")}>
        <Row title={tr("Сколько держится карточка", "Card duration")} note={tr("Напоминания и таймер ждут ответа всегда", "Reminders and timers always wait for a response")}>
          <Choice value={settings.cardTime} options={[["short", tr("Короче", "Shorter")], ["normal", tr("Обычно", "Normal")], ["long", tr("Дольше", "Longer")]]} change={(cardTime) => save({ cardTime })} />
        </Row>
        <Switch title={tr("Всплывающие карточки", "Pop-up cards")} note={tr("Выключено — остров молчит обо всём сразу. Напоминания, таймер, запросы ИИ-агентов и ошибки остаются", "Off — all island cards are muted. Reminders, timers, AI agent requests, and errors remain")} on={settings.popups} change={(popups) => save({ popups })} />
        {toggle(tr("Громкость", "Volume"), "evVolume", tr("Полоска при изменении громкости", "Volume overlay"))}
        {!linux && toggle(tr("Только на острове", "Only on the island"), "volumeOnlyIsland", tr("Остров сам обрабатывает клавиши громкости, и полоска Windows не появляется", "The island handles volume keys itself, so the Windows volume overlay is not shown"))}
        {toggle(tr("Скопированное", "Copied items"), "evCopy", tr("Что попало в буфер обмена. Пароли из менеджеров паролей не показываются", "Clipboard contents. Passwords from password managers are not displayed"))}
        {toggle(tr("Смена раскладки", "Keyboard layout change"), "evLayout")}
        {toggle("Caps Lock", "evCaps", tr("Выключено — остров о нём не сообщает нигде", "Off — the island never reports it"))}
        {toggle(tr("Устройства", "Devices"), "evDevices", tr("Подключились наушники, мышь или геймпад", "Headphones, mouse, or gamepad connected"))}
        {!linux && toggle(tr("Уведомления программ", "App notifications"), "evNotices", tr("Мессенджеры, почта и остальные. Доступ к ним Windows спрашивает на вкладке «Уведомления»", "Messaging, mail, and other apps. Windows requests access from the Notifications tab"))}
        <Row title={tr("Звук таймера и напоминаний", "Timer and reminder sounds")}>
          <span className="links">
            <Select label={tr("Звук таймера", "Timer sound")} value={settings.timerSound} onChange={(sound) => save({ timerSound: sound as Settings["timerSound"] })}
              options={[["asterisk", tr("Звонкий", "Chime")], ["exclamation", tr("Восклицание", "Exclamation")], ["hand", tr("Настойчивый", "Insistent")], ["none", tr("Без звука", "Silent")]]} />
            <button className="plain" onClick={() => void call("beep", { sound: settings.timerSound })}>{tr("Прослушать", "Preview")}</button>
          </span>
        </Row>
      </Card>

      <Card title={tr("Загрузки", "Downloads")}>
        <Row title={tr("Не показывать эти файлы", "Hide these files")} note={tr("Маски имён по одной на строку: *.torrent, setup-*.exe", "Filename patterns, one per line: *.torrent, setup-*.exe")}
          below={<Lines label={tr("Маски файлов", "File patterns")} value={settings.downloadIgnore} placeholder={linux ? "*.part" : "setup-*.exe"} change={(downloadIgnore) => save({ downloadIgnore })} />} />
        <Row title={tr("Папка загрузок", "Download folder")} note={tr("Пусто — системная папка «Загрузки»", "Empty — system Downloads folder")} wide>
          <input className="path" aria-label={tr("Папка загрузок", "Download folder")} value={folder} onChange={(e) => setFolder(e.target.value)} onBlur={() => save({ downloadFolder: folder.trim() })} />
        </Row>
        {toggle(tr("Загрузки Steam", "Steam downloads"), "evSteam", tr("Игры и обновления, которые качает Steam", "Games and updates downloaded by Steam"))}
        {toggle(tr("Загрузки qBittorrent", "qBittorrent downloads"), "evQbittorrent", tr("Прогресс торрента в пилюле. Для qBittorrent 5.2 и новее, только на этом компьютере.", "Torrent progress in the pill. qBittorrent 5.2 or newer, on this computer only."))}
        {settings.evQbittorrent && <QbitSettings />}
      </Card>

      {!linux && (
        <Card title="ReplayLite">
          {toggle(tr("Повторы", "Replays"), "evReplays", tr("Карточка с новым клипом: обрезать, сделать GIF, перетащить в другое окно", "New clip card: trim, create GIF, drag into another window"))}
          {toggle(tr("Управление записью", "Recording controls"), "replayControl", tr("Состояние записи в пилюле и кнопки на «Главной»: сохранить, метка, начать, остановить. Нужен ReplayLite 0.5.0 или новее", "Recording status in the pill and Home buttons: save, mark, start, stop. Requires ReplayLite 0.5.0 or newer"))}
          <Row title={tr("Папка программы", "App folder")} note={tr("Пусто — установленная версия. Для portable укажите папку с ReplayLite.exe", "Empty — installed version. For portable, specify the folder containing ReplayLite.exe")} wide>
            <input className="path" aria-label={tr("Папка ReplayLite", "ReplayLite folder")} defaultValue={settings.replayApp} onBlur={(e) => save({ replayApp: e.target.value.trim() })} />
          </Row>
        </Card>
      )}

      <Card title={tr("Устройства", "Devices")}>
        <Devices hidden={settings.hiddenDevices} change={(hiddenDevices) => save({ hiddenDevices })} />
        <Row title={tr("Мало заряда — это", "Low battery threshold")}>
          <Slider label={tr("Порог заряда", "Battery threshold")} value={settings.btThreshold} min={5} max={50} unit="%" change={(btThreshold) => save({ btThreshold })} />
        </Row>
      </Card>

      <Card title="OBS">
        <Switch title={tr("Запись и трансляция OBS", "OBS recording and streaming")} note={tr("Пока идёт, в пилюле горит REC или LIVE. Включите в OBS: Сервис → Настройки сервера WebSocket", "REC or LIVE is shown in the pill while active. In OBS, enable Tools → WebSocket Server Settings")} on={settings.obs} change={(obs) => save({ obs })} />
        <Row title={tr("Порт", "Port")}>
          <input className="port" type="number" aria-label={tr("Порт OBS", "OBS port")} min={1} max={65535} defaultValue={settings.obsPort} onBlur={(e) => save({ obsPort: Math.max(1, Math.min(65535, Number(e.target.value) || 4455)) })} />
        </Row>
        <Row title={tr("Пароль сервера", "Server password")} note={tr("Хранится в настройках на этом компьютере", "Stored in settings on this computer")} wide>
          <input className="path" type="password" aria-label={tr("Пароль OBS", "OBS password")} autoComplete="off" defaultValue={settings.obsPassword} onBlur={(e) => save({ obsPassword: e.target.value })} />
        </Row>
      </Card>

      <Card title={tr("Экранное время", "Screen time")}>
        {toggle(tr("Считать время в программах", "Track time spent in apps"), "screenTime", tr("Записываются только имя программы и минуты, за 30 дней и только на этом компьютере", "Only app names and minutes are recorded, for 30 days, on this computer only"))}
        {!linux && toggle(tr("Вести историю нагрузки", "Keep resource history"), "loadHistory", tr("Раз в минуту записывается, сколько процессор и диск заняла каждая программа. Видна в «Диспетчере»", "CPU and disk use per app recorded once a minute; visible in Task Manager"))}
      </Card>

      <Card title={tr("Сеть", "Network")}>
        {toggle(tr("Узнавать страну и IP", "Look up country and IP"), "vpnGeo", tr("Запрос к ipwho.is при подключении VPN", "Request to ipwho.is when VPN connects"))}
      </Card>
    </>
  );
}

type Release = { tag_name: string; body: string };

function Updates({ settings, save, onError }: PageProps) {
  const [status, setStatus] = useState<UpdateStatus | null>(null);
  const [busy, setBusy] = useState("");
  const [releases, setReleases] = useState<Release[] | null>(null);

  const check = () => {
    setBusy(tr("Проверяю…", "Checking…"));
    call("update_check")
      .then(setStatus, (e) => onError(String(e)))
      .finally(() => setBusy(""));
  };
  useEffect(check, []);
  useEffect(() => {
    fetch("https://api.github.com/repos/DraimCiDo/CorpaIs/releases?per_page=8")
      .then((r) => (r.ok ? r.json() : Promise.reject(new Error(String(r.status)))))
      .then(setReleases, () => setReleases([]));
  }, []);

  const install = () => {
    setBusy(tr("Скачиваю…", "Downloading…"));
    call("update_install").catch((e) => {
      setBusy("");
      onError(String(e));
    });
  };

  return (
    <>
      <Card>
        <Row
          title={status ? tr(`Версия ${status.current}`, `Version ${status.current}`) : tr("Версия", "Version")}
          note={busy || (status?.available ? tr(`Доступна ${status.available.version}`, `${status.available.version} available`) : status ? tr("Стоит последняя версия", "You have the latest version") : "")}
        >
          <button className="primary" disabled={Boolean(busy)} onClick={status?.available ? install : check}>
            {status?.available ? tr("Обновить", "Update") : tr("Проверить сейчас", "Check now")}
          </button>
        </Row>
        <Switch title={tr("Проверять новые версии", "Check for updates")} note={tr("При запуске и раз в 6 часов", "At startup and every 6 hours")} on={settings.autoUpdate} change={(autoUpdate) => save({ autoUpdate })} />
      </Card>
      <Card title={tr("Что нового", "What's new")}>
        {releases === null && <Row title={tr("Загружаю…", "Loading…")} />}
        {releases?.length === 0 && <Row title={tr("Список версий сейчас недоступен", "Release list is currently unavailable")} />}
        {releases?.map((release, i) => (
          <details key={release.tag_name} className="release" open={i === 0}>
            <summary>{tr("Версия ", "Version ")}{release.tag_name.replace(/^v/, "")}</summary>
            <Markdown components={{ a: ({ href, children }) => <button className="link" onClick={() => href?.startsWith("https://") && open(href)}>{children}</button>, img: () => null }}>
              {release.body}
            </Markdown>
          </details>
        ))}
        <Row title={tr("Все версии", "All releases")}>
          <button className="plain" onClick={() => open("https://github.com/DraimCiDo/CorpaIs/releases")}>GitHub</button>
        </Row>
      </Card>
    </>
  );
}

type Page = {
  id: string;
  name: string;
  icon: LucideIcon;
  body: (props: PageProps) => ReactNode;
  /** Каким показать остров на сцене. Нет — раздел обходится без неё. */
  stage?: StageState;
  dockPreview?: DockView;
  group: string;
};

const PAGES = (): Page[] => [
  { id: "look", name: tr("Внешний вид", "Appearance"), icon: Shapes, body: Look, stage: "idle", group: tr("Остров", "Island") },
  { id: "pill", name: tr("Пилюля", "Pill"), icon: RectangleHorizontal, body: PillPage, stage: "music", group: tr("Остров", "Island") },
  { id: "characters", name: tr("Персонаж", "Character"), icon: Smile, body: Characters, stage: "idle", group: tr("Остров", "Island") },
  { id: "holidays", name: tr("Праздники", "Holidays"), icon: Snowflake, body: Holidays, stage: "idle", group: tr("Остров", "Island") },
  { id: "modules", name: tr("Вкладки и блоки", "Tabs and blocks"), icon: LayoutGrid, body: Modules, stage: "open", group: tr("Остров", "Island") },
  // Панель задач Linux принадлежит рабочей среде.
  ...(linux ? [] : ([
    { id: "dock", name: tr("Панель задач", "Taskbar"), icon: PanelBottom, body: DockPage, dockPreview: "dock", group: "Windows" },
    { id: "dock-start", name: tr("Пуск", "Start"), icon: AppWindow, body: DockStartPage, dockPreview: "start", group: "Windows" },
    { id: "dock-start-layout", name: tr("Вид Пуска", "Start layout"), icon: LayoutTemplate, body: DockStartLayoutPage, dockPreview: "start", group: "Windows" },
    { id: "dock-search", name: tr("Поиск", "Search"), icon: SearchIcon, body: DockSearchPage, dockPreview: "search", group: "Windows" },
    { id: "dock-switcher", name: "Alt+Tab", icon: Layers, body: DockSwitcherPage, dockPreview: "switcher", group: "Windows" },
    { id: "win-files", name: tr("Файлы", "Files"), icon: FolderOpen, body: FilesReplacement, group: "Windows" },
    { id: "win-taskmgr", name: tr("Диспетчер", "Task Manager"), icon: Activity, body: TasksReplacement, group: "Windows" },
  ] satisfies Page[])),
  { id: "music", name: tr("Музыка и звук", "Music and sound"), icon: Music, body: MusicPage, stage: "open", group: tr("События", "Events") },
  { id: "events", name: tr("Живые события", "Live events"), icon: Zap, body: Events, group: tr("События", "Events") },
  { id: "weather", name: tr("Погода", "Weather"), icon: CloudSun, body: WeatherPage, stage: "idle", group: tr("События", "Events") },
  { id: "agents", name: tr("ИИ-агенты", "AI agents"), icon: Bot, body: Agents, group: tr("События", "Events") },
  { id: "ai", name: tr("Чат и ИИ", "Chat and AI"), icon: Sparkles, body: Ai, group: tr("Инструменты", "Tools") },
  { id: "voice", name: tr("Голос в текст", "Speech to text"), icon: Mic, body: Voice, group: tr("Инструменты", "Tools") },
  { id: "clipboard", name: tr("Буфер и запись", "Clipboard and recording"), icon: ClipboardList, body: ClipboardPage, group: tr("Инструменты", "Tools") },
  { id: "hotkeys", name: tr("Клавиши", "Hotkeys"), icon: Keyboard, body: Hotkeys, group: tr("Инструменты", "Tools") },
  { id: "language", name: tr("Язык", "Language"), icon: Globe, body: LanguagePage, group: tr("Программа", "Application") },
  { id: "behavior", name: tr("Поведение", "Behavior"), icon: Eye, body: Behavior, group: tr("Программа", "Application") },
  { id: "updates", name: tr("Обновления", "Updates"), icon: RefreshCw, body: Updates, group: tr("Программа", "Application") },
];

/** Пока играет музыка, окно красится в цвет обложки. */
function useCoverAccent(track: Track | null, accent: string) {
  const [cover, setCover] = useState("");
  const art = track?.playing ? track.art : null;
  useEffect(() => {
    let gone = false;
    setCover("");
    if (art) void coverColor(art).then((color) => !gone && setCover(isVivid(color) ? color : ""), () => {});
    return () => {
      gone = true;
    };
  }, [art]);
  // Цвет стоит на всей странице: выпадающие списки живут вне окна настроек.
  useEffect(() => document.documentElement.style.setProperty("--accent", cover || accent), [cover, accent]);
}

export function SettingsWindow() {
  const { settings, save } = useSettings(false);
  const [id, setId] = useState("pill");
  const [query, setQuery] = useState("");
  const [draft, setDraft] = useState<Partial<Settings>>({});
  const [mood, setMood] = useState<Mood>("idle");
  const [stage, setStage] = useState<StageState>("music");
  const [dockView, setDockView] = useState<DockView>("dock");
  const [error, setError] = useState("");
  const [version, setVersion] = useState("");
  const { track } = useTrack(2000);
  const field = useRef<HTMLInputElement>(null);
  const pages = PAGES();
  const page = pages.find((p) => p.id === id)!;
  const wanted = query.trim();
  const instead = useInstead(!linux && (Boolean(wanted) || id === "win-files" || id === "win-taskmgr"), setError);
  useCoverAccent(track, settings.accent);

  useEffect(() => void call("update_check").then((s) => setVersion(s.current), () => {}), []);
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (!(e.ctrlKey && e.code === "KeyF")) return;
      e.preventDefault();
      field.current?.select();
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, []);

  const go = (next: string) => {
    setId(next);
    setQuery("");
    setError("");
    setDraft({});
    setMood("idle");
    const selected = pages.find((p) => p.id === next);
    setStage(selected?.stage ?? "idle");
    if (selected?.dockPreview) setDockView(selected.dockPreview);
  };
  useEffect(() => onSettingsPage((page) => pages.some((p) => p.id === page) && go(page)), []);

  const watchDock = (next: Partial<Settings>) => {
    const view = next.dock && viewOf({ ...settings, ...draft }.dock, next.dock);
    if (view) setDockView(view);
  };
  const change: Save = (next) => {
    setDraft({});
    watchDock(next);
    // Вид выбирают, глядя на него.
    if (next.pillMusic || next.characterMusic !== undefined) setStage("music");
    if (next.downloadStyle) setStage("download");
    void save(next).catch((e) => setError(String(e)));
  };

  const props: PageProps = {
    settings, mood, setMood, go, instead,
    save: change,
    peek: (next) => {
      watchDock(next);
      if (next.opacityOpen !== undefined) setStage("open");
      if (next.opacityClosed !== undefined && stage === "open") setStage("idle");
      setDraft((d) => ({ ...d, ...next }));
    },
    onError: setError,
    track: track ?? SAMPLE(),
  };

  const search = (
    <label className="find">
      <SearchIcon size={15} />
      <input
        ref={field}
        type="search"
        placeholder={tr("Поиск", "Search")}
        aria-label={tr("Найти настройку", "Find a setting")}
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        onKeyDown={(e) => e.key === "Escape" && setQuery("")}
      />
      {!query && <kbd>Ctrl F</kbd>}
    </label>
  );
  // Вне Windows заголовок остаётся у оконного менеджера.
  const customFrame = navigator.userAgent.includes("Windows");

  return (
    <div className={`settings${customFrame ? " is-custom-frame" : ""}`}>
      {customFrame && <SettingsTitlebar search={search} onError={setError} />}
      <nav>
        {!customFrame && search}
        {pages.map((p, i) => (
          <div key={p.id} className="nav-item">
            {p.group !== pages[i - 1]?.group && <h6>{p.group}</h6>}
            <button aria-current={!wanted && p.id === id ? "page" : undefined} onClick={() => go(p.id)}>
              <p.icon size={16} /> {p.name}
            </button>
          </div>
        ))}
        <span className="spacer" />
        <button className="danger" onClick={() => void call("quit")}>
          <Power size={16} />{tr("Выйти из CorpaIs ", "Exit CorpaIS ")}</button>
        <small>{tr("Всё сохраняется сразу", "Changes are saved automatically")}{version && <><br />{tr("Версия ", "Version ")}{version}</>}</small>
      </nav>
      <main>
        {!wanted && page.stage && (
          <Stage settings={{ ...settings, ...draft }} mood={mood} state={stage} setState={setStage} track={props.track} />
        )}
        {!wanted && page.dockPreview && <DockScene settings={{ ...settings, ...draft }} view={dockView} setView={setDockView} />}
        <div className="settings-page" key={wanted ? "search" : id}>
          <div className={wanted ? "page-width is-search" : "page-width"}>
            {error && <p className="error" role="alert">{error}</p>}
            {wanted ? (
              <>
                {/* «Обновления» ходят в сеть при открытии: из поиска туда ведёт только имя. */}
                {pages.map((p) => p.id === "updates" ? null : (
                  <Query.Provider key={p.id} value={matches(wanted, p.name) ? "" : wanted}>
                    <section className="found-page">
                      <button className="found-name" onClick={() => go(p.id)}><p.icon size={16} /> {p.name}</button>
                      <p.body {...props} />
                    </section>
                  </Query.Provider>
                ))}
                <p className="nothing">{tr("Ничего не нашлось. Попробуйте другое слово.", "Nothing found. Try another word.")}</p>
              </>
            ) : (
              <>
                <h1>{page.name}</h1>
                <page.body {...props} />
              </>
            )}
          </div>
        </div>
      </main>
    </div>
  );
}
