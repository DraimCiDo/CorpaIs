import { ReactNode, useContext, useEffect, useRef, useState } from "react";
import Markdown from "react-markdown";
import { Bot, ClipboardList, CloudSun, Eye, Keyboard, LayoutGrid, LucideIcon, Mic, Music, PanelBottom, Power, RectangleHorizontal, RefreshCw, Search as SearchIcon, Shapes, Smile, Snowflake, Sparkles, X, Zap } from "lucide-react";
import { AGENT_NAMES } from "./agents";
import { AgentId, AgentStatus, AiConfig, Devices, Player, SpeechStatus, Track, UpdateStatus, call } from "./bridge";
import { CHARACTERS, Character, GROUPS, MOODS, Mood, hasBody } from "./Character";
import { Art } from "./MusicPill";
import { Settings, hotkeyFrom, useSettings } from "./settings";
import { useGlassReady, withBlur } from "./glass";
import { useStore } from "./store";
import { SERVICES, ServiceId } from "./services";
import { cancelSpeechDownload, downloadSpeech, useSpeechDownload } from "./speech";
import { AiSettings, FREE_NOTE } from "./tabs/AiSettings";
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
import { DockPage } from "./window/DockPage";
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
};

const open = (target: string) => void call("open_target", { target, admin: false });

function Players({ hidden, change }: { hidden: string[]; change: (hidden: string[]) => void }) {
  const [players, setPlayers] = useState<Player[]>([]);
  useEffect(() => void call("media_players").then(setPlayers), []);
  const names = Object.fromEntries(players.map((p) => [p.id, p.name]));
  const all = [...new Set([...players.map((p) => p.id), ...hidden])];
  return (
    <>
      <Row title="Какие плееры показывать" note={all.length ? "Выключенные не попадают на остров" : "Сейчас ни один плеер не открыт"} />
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
      <Picks title="Форма острова" value={settings.shape} change={(shape) => save({ shape })}
        options={[["notch", "Вырез", <span className="shape-notch" />], ["capsule", "Капсула", <span className="shape-capsule" />]]} />
      <Card title="Вид">
        <Row title="Тема острова" note={`Цвета самого острова. Тема ${linux ? "системы" : "Windows"} переключается на вкладке «Управление»`}>
          <Choice value={settings.theme} options={[["dark", "Тёмная"], ["light", "Светлая"], ["system", linux ? "Как в системе" : "Как в Windows"]]} change={(theme) => save({ theme })} />
        </Row>
        <Row title="Цвет острова" note="Свой цвет вместо цвета темы; текст сам станет светлым или тёмным" wide>
          <Colors value={settings.islandColor} change={(islandColor) => save({ islandColor })} />
        </Row>
        <Row title="Цвет выделения" note="Пока играет музыка, это окно берёт цвет обложки, если она не серая">
          <input type="color" aria-label="Цвет выделения" value={settings.accent} onChange={(e) => save({ accent: e.target.value })} />
        </Row>
        <Row title="Размер острова" note="На большом мониторе его можно сделать крупнее">
          <Slider label="Размер острова" value={settings.scale} min={80} max={200} unit="%" peek={(scale) => peek({ scale })} change={(scale) => save({ scale })} />
        </Row>
        {transparency("Прозрачность свёрнутого", "opacityClosed", "Пилюля и её карточки")}
        {transparency("Прозрачность раскрытого", "opacityOpen")}
        {!linux && (
          <Switch title="Размытие фона" disabled={glassReady === false} on={settings.blur && glassReady !== false} change={(on) => save(withBlur(settings, on))}
            note={glassReady === false ? "Нужна Windows 11 с включёнными «Эффектами прозрачности»: Параметры → Персонализация → Цвета" : "Остров, панель задач, Пуск, «Диспетчер» и «Файлы» становятся матовым стеклом. Насколько прозрачным — ползунки выше, у панели свой"} />
        )}
      </Card>

      <Card title="Где стоит остров">
        <Row title="Монитор">
          <Select label="Монитор" value={String(settings.monitor)} onChange={(monitor) => save({ monitor: Number(monitor) })}
            options={[["0", "Основной"], ...monitors.map((name, i) => [String(i + 1), name] as const)]} />
        </Row>
        <Row title="Положение вдоль верхнего края" note="0 — посередине, минус — левее, плюс — правее">
          <Slider label="Положение вдоль верхнего края" value={settings.offset} min={-50} max={50} unit="%" change={(offset) => save({ offset })} />
        </Row>
        {settings.shape === "capsule" && (
          <Row title="Отступ от края" note="Насколько низко парит капсула">
            <Slider label="Отступ острова от края" value={settings.gap} min={0} max={30} unit="пкс" peek={(gap) => peek({ gap })} change={(gap) => save({ gap })} />
          </Row>
        )}
        <Switch title="Под панелью задач, если она сверху" note="Иначе поверх её кнопок" on={settings.underTaskbar} change={(underTaskbar) => save({ underTaskbar })} />
      </Card>
    </>
  );
}

/** Проводник и Диспетчер Windows: что включено, помнит сама Windows. */
function Instead({ onError }: Pick<PageProps, "onError">) {
  const [now, setNow] = useState<{ folders: boolean; tasks: boolean } | null>(null);
  const [busy, setBusy] = useState(false);
  const read = () => call("instead_now").then(setNow, (e) => onError(String(e)));
  useEffect(() => void read(), []);
  const set = async (what: "folders" | "tasks", on: boolean) => {
    setBusy(true);
    await call("instead_set", { what, on }).catch((e) => onError(String(e)));
    await read();
    setBusy(false);
  };
  return (
    <Card title="Вместо программ Windows">
      <Switch title="Открывать папки в «Файлах»" note="Папки, диски, Win+E и значок Проводника на панели задач. Корзина, Сеть и Панель управления остаются в Проводнике" disabled={!now || busy} on={now?.folders ?? false} change={(on) => void set("folders", on)} />
      <Switch title="Диспетчер CorpaIs вместо диспетчера Windows" note="Ctrl+Shift+Esc и меню панели задач, для всех на этом компьютере. Windows спросит разрешения. Её диспетчер остаётся на кнопке в нашем" disabled={!now || busy} on={now?.tasks ?? false} change={(on) => void set("tasks", on)} />
    </Card>
  );
}

function Behavior({ settings, save, onError }: PageProps) {
  return (
    <>
      <Card title="Запуск и поведение">
        <Switch title={linux ? "Запускать при входе в систему" : "Запускать вместе с Windows"} on={settings.autostart} change={(autostart) => save({ autostart })} />
        <Switch title="Показывать на скриншотах и в записи" note={linux ? "Недоступно в Linux: другие программы видят остров всегда, а из своих снимков CorpaIs его убирает" : "Обычно остров на них не попадает"} disabled={linux} on={settings.showInCapture} change={(showInCapture) => save({ showInCapture })} />
        <Switch title="Ускорение видеокартой" note="Выключите, если остров мигает или тормозит рядом с тяжёлыми программами. Действует после перезапуска" on={settings.gpu} change={(gpu) => save({ gpu })} />
      </Card>
      {!linux && <Instead onError={onError} />}
      <Card title="Открытие">
        <Row title="Раскрывать остров" note="Щелчком — не раскроется, если курсор просто прошёл мимо. Закрывается сам, когда курсор уйдёт">
          <Choice value={settings.openOn} options={[["hover", "Наведением"], ["click", "Щелчком"]]} change={(openOn) => save({ openOn })} />
        </Row>
        <Switch title="Сквозной режим" note="Свёрнутый остров пропускает клики и не раскрывается под курсором. Открывается клавишами" on={settings.through} change={(through) => save({ through })} />
        <Row title="Прозрачность в сквозном режиме">
          <Slider label="Прозрачность в сквозном режиме" value={100 - settings.throughOpacity} min={0} max={80} unit="%" change={(v) => save({ throughOpacity: 100 - v })} />
        </Row>
        <Row title="Задержка открытия" note="Сколько держать курсор на острове">
          <Slider label="Задержка открытия" value={settings.openDelay} min={0} max={600} unit="мс" change={(openDelay) => save({ openDelay })} />
        </Row>
        <Row title="Задержка закрытия" note="Сколько ждать после ухода курсора">
          <Slider label="Задержка закрытия" value={settings.closeDelay} min={100} max={1500} unit="мс" change={(closeDelay) => save({ closeDelay })} />
        </Row>
      </Card>
      <Card title="Когда прятаться">
        <Switch title="Прятать в полноэкранных программах" note="Игры, видео на весь экран, презентации" on={settings.hideFullscreen} change={(hideFullscreen) => save({ hideFullscreen })} />
        <Switch title="Выходить над ними по курсору" note="Задержите курсор у верхнего края, и остров выйдет поверх. В играх лучше не включать" on={settings.revealOverFullscreen} change={(revealOverFullscreen) => save({ revealOverFullscreen })} />
        <Switch title="Отдавать им горячие клавиши" note="Пока программа на весь экран, сочетания CorpaIs не перехватываются" on={settings.yieldHotkeys} change={(yieldHotkeys) => save({ yieldHotkeys })} />
        <Switch title="Автоскрытие" note="Свёрнутый остров уходит за край и возвращается, когда задержать курсор у самого верха над ним" on={settings.autoHide} change={(autoHide) => save({ autoHide })} />
        <Switch title="Не прятать на рабочем столе" note="Для автоскрытия: пока нет окон программ впереди" on={settings.keepOnDesktop} change={(keepOnDesktop) => save({ keepOnDesktop })} />
        <Switch title="Не прятать, пока играет музыка" note="Для автоскрытия" on={settings.keepOnMusic} change={(keepOnMusic) => save({ keepOnMusic })} />
        <Switch title="Прятать, только когда окно под островом" note="Окно в стороне от острова его не прячет" on={settings.onlyWhenCovering} change={(onlyWhenCovering) => save({ onlyWhenCovering })} />
        <Row title="Выбранные программы" note="Имя процесса, по одному на строку"
          below={<Programs apps={settings.apps} change={(apps) => save({ apps })} />}>
          <Choice value={settings.appMode} options={[["hide", "Прятать"], ["keep", "Оставлять"]]} change={(appMode) => save({ appMode })} />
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
      <Picks title="Плеер на «Главной»" value={settings.homePlayer} change={(homePlayer) => save({ homePlayer })}
        options={[["mirror", "Мягкое зеркало", <HomePicture kind="mirror" track={track} />], ["fill", "Заливка", <HomePicture kind="fill" track={track} />], ["compact", "Компактный", <HomePicture kind="compact" track={track} />]]} />
      <Card title="Плееры">
        <Players hidden={settings.hiddenPlayers} change={(hiddenPlayers) => save({ hiddenPlayers })} />
      </Card>
      <Card title="Звук">
        <Row title="Чью громкость регулирует остров" note="Звук никуда не переключается: меняется только то, чью громкость показывают ползунок и колесо" wide>
          {select("Устройство громкости", settings.volumeDevice, devices?.outputs ?? [], linux ? "То, что выбрано в системе" : "То, что выбрано в Windows", (volumeDevice) => save({ volumeDevice }))}
        </Row>
        <Row title="Какой микрофон выключает остров" note="Пока не выбран, выключаются все подключённые микрофоны сразу" wide>
          {select("Микрофон", settings.micDevice, devices?.inputs ?? [], "Все микрофоны", (micDevice) => save({ micDevice }))}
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
        <Row title="Пока играет музыка" note="Другой персонаж на это время: например, котик в покое, а танцует медуза">
          <Select label="Персонаж во время музыки" value={settings.characterMusic} onChange={(characterMusic) => save({ characterMusic })}
            options={[["", "Тот же, что всегда"], ...CHARACTERS.filter(([id]) => hasBody(id)).map(([id, name]) => [id, name] as const)]} />
        </Row>
        <Switch title="Жидкий край под персонажем" note="Край тянется к курсору и колышется" on={settings.liquidUnder} change={(liquidUnder) => save({ liquidUnder })} />
        <Row title="Размер в пилюле" note="Крупному персонажу нужна пилюля повыше">
          <Choice value={settings.characterLarge ? "large" : "normal"} options={[["normal", "Обычный"], ["large", "Крупный"]]} change={(size) => save({ characterLarge: size === "large" })} />
        </Row>
      </Card>
      <Card>
        <Row title="Посмотреть реакцию" wide>
          <Choice value={mood} options={MOODS} change={setMood} />
        </Row>
        {GROUPS.filter(([group, list]) => matches(query, "персонаж", group, ...list.map(([, name]) => name))).map(([group, list]) => (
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

const MONTHS = ["января", "февраля", "марта", "апреля", "мая", "июня", "июля", "августа", "сентября", "октября", "ноября", "декабря"];
const pad = (n: number) => String(n).padStart(2, "0");

function DayPicker({ label, value, change }: { label: string; value: string; change: (value: string) => void }) {
  const [month, day] = value.split("-").map(Number);
  const days = new Date(2028, month, 0).getDate();
  return (
    <span className="links">
      <Select label={`${label}: день`} value={String(day)} onChange={(next) => change(`${pad(month)}-${pad(Number(next))}`)}
        options={Array.from({ length: days }, (_, i) => [String(i + 1), String(i + 1)] as const)} />
      <Select
        label={`${label}: месяц`}
        value={String(month)}
        onChange={(picked) => {
          const next = Number(picked);
          change(`${pad(next)}-${pad(Math.min(day, new Date(2028, next, 0).getDate()))}`);
        }}
        options={MONTHS.map((name, i) => [String(i + 1), name] as const)}
      />
    </span>
  );
}

function Holidays({ settings, save }: PageProps) {
  return (
    <>
      <Card>
        <Row title="Новый год" note="Снег и гирлянда: по датам, всегда или никогда">
          <Choice value={settings.holiday} options={[["dates", "По датам"], ["always", "Всегда"], ["off", "Нет"]]} change={(holiday) => save({ holiday })} />
        </Row>
        {!linux && (
          <Row title="Где показывать" note="На панели задач — когда включена своя панель">
            <Choice value={settings.holidayPlace} options={[["island", "Остров"], ["dock", "Панель задач"], ["both", "Везде"]]} change={(holidayPlace) => save({ holidayPlace })} />
          </Row>
        )}
        <Row title="С" note="Каждый год, обе даты включительно">
          <DayPicker label="Начало" value={settings.holidayFrom} change={(holidayFrom) => save({ holidayFrom })} />
        </Row>
        <Row title="По">
          <DayPicker label="Конец" value={settings.holidayTo} change={(holidayTo) => save({ holidayTo })} />
        </Row>
      </Card>
      <Card title="Что показывать">
        <Switch title="Снег" note="Идёт из-под острова, а на панели задач — внутри неё" on={settings.snow} change={(snow) => save({ snow })} />
        <Switch title="Шапка снега" note="Только у формы «Капсула»: на вырезе снегу лежать не на чем" on={settings.snowCap} change={(snowCap) => save({ snowCap })} />
        <Row title="Гирлянда" note="«Под музыку» мигает чаще, пока что-то играет" wide>
          <Choice value={settings.garland} options={[["off", "Нет"], ["blink", "Мигает"], ["wave", "Волна"], ["music", "Под музыку"]]} change={(garland) => save({ garland })} />
        </Row>
        <Row title="Сколько снега" note="100 % — как обычно">
          <Slider label="Сколько снега" value={settings.snowDensity} min={25} max={300} unit="%" change={(snowDensity) => save({ snowDensity })} />
        </Row>
        <Switch title="Снег по всему экрану" note="Идёт поверх окон, щелчки проходят сквозь него. Над программами на весь экран его нет" on={settings.screenSnow} change={(screenSnow) => save({ screenSnow })} />
      </Card>
    </>
  );
}
const ACTIONS: [string, string][] = [
  ["toggle", "Открыть или закрыть остров"], ["command", "Командная строка"], ["history", "История буфера"],
  ["paste-plain", "Вставить без форматирования"], ["shot", "Снимок области"], ["screen", "Снимок экрана"],
  ["color", "Пипетка"], ["qr", "QR с экрана"], ["ocr", "Текст с экрана"], ["voice", "Голос в текст"],
  ["record", "Запись экрана"], ["mic", "Микрофон"], ["through", "Сквозной режим"], ["auto-hide", "Автоскрытие"],
  ["chat", "Чат с ИИ"], ["voice-command", "Голосовая команда"], ["pill-style", "Пилюля во время музыки: следующий вид"],
  ["theme", "Тема острова: тёмная / светлая"], ["fullscreen-hide", "Прятать над полноэкранными: вкл. / выкл."], ["web-ai", "Веб-версия ИИ"],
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
    <Card>
      {ACTIONS.map(([action, name]) => (
        <Row key={action} title={name}>
          <span className="hotkey">
            <button onClick={() => setWaiting(action)}>
              {waiting === action ? "Нажмите сочетание…" : current[action] || "не назначено"}
            </button>
            <button aria-label={`Убрать сочетание: ${name}`} disabled={!current[action]} onClick={() => void assign(action, "")}>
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
    if (id === "island") return config.baseUrl ? `Свой сервис · ${config.model}` : FREE_NOTE;
    return isReady(service, config) ? `Подключён · ${config.model}` : service.note;
  };

  return (
    <Card title="ИИ в чате">
      {SERVICES.map((service) => (
        <div key={service.id}>
          <Row title={service.name} note={state(service.id)}>
            <span className="links">
              <button className="plain" aria-expanded={opened === service.id} onClick={() => setOpened(opened === service.id ? null : service.id)}>
                {opened === service.id ? "Свернуть" : "Настроить"}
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
      <Row title="Как диктовать" note="Нажмите сочетание, скажите и нажмите ещё раз. Сочетание меняется в разделе «Клавиши». На вкладке «Чат» есть кнопка с микрофоном" />
      <Row title="Где распознавать" note={status.local ? "Звук не покидает компьютер, ничего настраивать не нужно" : `Запись уходит сервису «Острова»: ${config.baseUrl}`}>
        <Choice value={status.local ? "local" : "service"} options={service ? [["local", "На этом компьютере"], ["service", "Через сервис"]] : [["local", "На этом компьютере"]]} change={(speechEngine) => change({ speechEngine })} />
      </Row>
      {status.local && (
        <Row title="Модель речи" note={status.downloaded ? "Whisper small, скачана" : "Whisper small, 190 МБ. Скачается сама при первой диктовке"}>
          {percent !== null ? (
            <button className="plain" onClick={cancelSpeechDownload}>{percent} % · отменить</button>
          ) : status.downloaded ? (
            <button className="plain" onClick={() => call("speech_remove").then(refresh, (e) => onError(String(e)))}>Удалить</button>
          ) : (
            <button className="plain" onClick={() => downloadSpeech().catch((e) => String(e).includes("отменена") || onError(String(e)))}>Скачать сейчас</button>
          )}
        </Row>
      )}
      <Row title="Язык речи" note="С подсказкой реже путает языки">
        <Choice value={config.speechLanguage} options={[["", "Сам определит"], ["ru", "Русский"], ["en", "English"]]} change={(speechLanguage) => change({ speechLanguage })} />
      </Row>
      <Switch title="Сразу вставлять текст" note="В окно, где стоял курсор. В буфере текст остаётся в любом случае" on={config.autoInsert} change={(autoInsert) => change({ autoInsert })} />
    </Card>
  );
}

function WeatherPage({ settings, save, onError }: PageProps) {
  const { cities, current } = useStore(placesStore);
  return (
    <>
      <Card title="Единицы">
        <Row title="Температура и ветер">
          <Choice value={settings.units} options={[["c", "°C · м/с"], ["f", "°F · mph"]]} change={(units) => save({ units })} />
        </Row>
      </Card>
      <Card title="Города">
        {cities.map((city, index) => (
          <Row key={`${city.lat},${city.lon}`} title={city.name} note={city.region}>
            <span className="links">
              <button className="plain" aria-pressed={index === current} onClick={() => placesStore.set((p) => ({ ...p, current: index }))}>
                {index === current ? "Показывается" : "Показывать"}
              </button>
              <button
                className="plain"
                aria-label={`Убрать ${city.name}`}
                onClick={() => placesStore.set((p) => ({ cities: p.cities.filter((_, i) => i !== index), current: 0 }))}
              >
                <X size={13} />
              </button>
            </span>
          </Row>
        ))}
        <Row title="Добавить город" below={<div className="form-box"><Search onDone={() => {}} onError={onError} /></div>} />
      </Card>
      <Card title="На острове">
        <Switch title="Предупреждать о дожде и снеге" note="Карточка примерно за час до начала" on={settings.rainWarning} change={(rainWarning) => save({ rainWarning })} />
      </Card>
      <p className="credit">Прогноз и поиск городов — Open-Meteo.com. Город по сетевому адресу не определяется.</p>
    </>
  );
}

const TAB_NAMES = [
  ["clipboard", "Буфер"], ["shelf", "Телефон и полка"], ["text", "Текст"], ["chat", "Чат"],
  ["note", "Заметка"], ["weather", "Погода"], ...(linux ? [] : [["notices", "Уведомления"]]), ["time", "Экранное время"],
  ["tasks", "Диспетчер задач"], ["convert", "Преобразование файлов"], ["controls", "Управление"],
];

const BLOCKS: [string, [string, string][]][] = [
  ["«Главная»: слева", [["player", "Плеер"], ["recent", "Недавно скопировано"], ["volume", "Громкость"]]],
  ["«Главная»: плитки", ["Область", "Весь экран", "Текст с экрана", "QR-код", "Пипетка", "Чистый текст", "Запись экрана", "Команда"].map((n) => [n, n] as [string, string])],
  ["«Главная»: снизу", [["launcher", "Ярлыки"]]],
  ["Командная строка", [["files", "Поиск файлов по имени"]]],
];

function Modules({ settings, save }: PageProps) {
  const flip = (id: string, on: boolean) =>
    save({ hiddenBlocks: on ? settings.hiddenBlocks.filter((b) => b !== id) : [...settings.hiddenBlocks, id] });
  // Пустой список блоков «recent» по умолчанию показывается: его можно убрать здесь.
  return (
    <>
      {BLOCKS.map(([title, list]) => (
        <Card key={title} title={title}>
          {list.map(([id, name]) => (
            <Switch key={id} title={name} on={!settings.hiddenBlocks.includes(id)} change={(on) => flip(id, on)} />
          ))}
        </Card>
      ))}
      {!linux && <DeepSearchSettings />}
      <Card title="Поиск">
        <Row title="Где искать файлы" note="Полные пути папок по одной на строку. Пусто — стандартные папки пользователя"
          below={<Lines label="Папки поиска" value={settings.searchFolders} placeholder={"D:\\Work"} change={(searchFolders) => save({ searchFolders })} />} />
        <Row title="Поиск в браузере">
          <Select label="Поисковик" value={settings.searchEngine} onChange={(engine) => save({ searchEngine: engine as Settings["searchEngine"] })}
            options={[["google", "Google"], ["yandex", "Яндекс"], ["bing", "Bing"], ["duckduckgo", "DuckDuckGo"]]} />
        </Row>
      </Card>
    <Card title="Вкладки острова">
      {TAB_NAMES.map(([id, name]) => (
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
      <Card title="История">
        <Row title="Размер истории" note="Закреплённые записи не считаются">
          <Choice value={String(settings.historySize)} options={[["50", "50"], ["200", "200"], ["500", "500"], ["1000", "1000"]]} change={(size) => save({ historySize: Number(size) })} />
        </Row>
        <Row title="Не запоминать из программ" note="Имя процесса по одному на строку. Копии, помеченные приватными, пропускаются всегда"
          below={<Lines label="Программы-исключения" value={settings.clipboardIgnore} placeholder={linux ? "keepassxc" : "keepass.exe"} change={(clipboardIgnore) => save({ clipboardIgnore })} />} />
      </Card>
      <Card title="Запись экрана">
        <Row title="Кадров в секунду">
          <Choice value={String(settings.recordFps)} options={[["30", "30"], ["60", "60"]]} change={(fps) => save({ recordFps: Number(fps) })} />
        </Row>
        <Row title="Качество" note="Высокое чётче, файл до двух раз больше">
          <Choice value={settings.recordHigh ? "high" : "normal"} options={[["normal", "Обычное"], ["high", "Высокое"]]} change={(q) => save({ recordHigh: q === "high" })} />
        </Row>
        <Switch title="Звук компьютера" on={settings.recordSound} change={(recordSound) => save({ recordSound })} />
        <Folder label="Папка для записей" value={settings.recordFolder} change={(recordFolder) => save({ recordFolder })} />
      </Card>
      <Card title="Снимки">
        <Switch title="Размечать перед сохранением" note="Выключено — снимок уходит сразу после выделения" on={settings.shotMarkup} change={(shotMarkup) => save({ shotMarkup })} />
        <Folder label="Папка для снимков" value={settings.shotFolder} change={(shotFolder) => save({ shotFolder })} />
      </Card>
    </>
  );
}

const AGENT_NOTES: Record<AgentId, string> = {
  claude: "Работа, ожидание, разрешения и вопросы с вариантами. Новые сеансы подхватят хуки сами",
  codex: "Работа и разрешения. После подключения откройте в Codex «/hooks» и подтвердите хуки CorpaIs: до этого он их не запускает",
  opencode: "Работа и разрешения. Перезапустите opencode после подключения. Нужна версия 2 или новее",
};

function Agents({ settings, save, onError }: PageProps) {
  const [agents, setAgents] = useState<AgentStatus[]>([]);
  const refresh = () => call("agent_status").then(setAgents, (error) => onError(String(error)));
  useEffect(() => void refresh(), []);
  const change = (id: AgentId, on: boolean) =>
    call("agent_connect", { id, on }).catch((error) => onError(String(error))).then(refresh);
  return (
    <>
      <Card title="Подключение">
        {agents.map(({ id, installed, state, file }) => (
          <Row
            key={id}
            title={id === "claude" ? "Claude Code" : AGENT_NAMES[id]}
            note={!installed && state === "off" ? "На этом компьютере не найден"
              : state === "old" ? "Подключён прежней версией острова: обновите, чтобы отвечать с острова"
              : AGENT_NOTES[id]}
          >
            <span className="agent-buttons" title={file}>
              {state === "on" && <span className="agent-on">Подключён</span>}
              {state !== "off" && <button className="plain" onClick={() => void change(id, false)}>Отключить</button>}
              {state !== "on" && (
                <button className="primary" disabled={!installed && state === "off"} onClick={() => void change(id, true)}>
                  {state === "old" ? "Обновить" : "Подключить"}
                </button>
              )}
            </span>
          </Row>
        ))}
      </Card>
      <Card title="На острове">
        <Switch title="Показывать, что делают агенты" note="Работает, ждёт ответа или закончил" on={settings.evAgents} change={(evAgents) => save({ evAgents })} />
        <Switch
          title="Отвечать с острова"
          note="Разрешить, запретить или выбрать вариант. Не ответите за две минуты — агент спросит сам, как обычно"
          on={settings.agentAsk}
          change={(agentAsk) => save({ agentAsk })}
        />
        <Row title="Что меняется в файлах агентов" note="В Claude Code и Codex добавляются только хуки CorpaIs, копия прежнего файла остаётся рядом. В opencode — один модуль corpais.js. Отключение убирает только добавленное" />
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
      .then(() => setCopied("Скопировано"), (e) => setCopied(String(e)));
  useEffect(() => void call("peripherals").then(setFound), []);
  const names = [...new Set([...found.map((d) => d.name), ...hidden])];
  return (
    <>
      <Row title="Нет вашего устройства или заряд неверный?" note={copied || "Отчёт о подключённых HID-устройствах попадёт в буфер: пришлите его разработчику"}>
        <button className="plain" onClick={() => void report()}>Скопировать отчёт</button>
      </Row>
      {names.map((name) => {
        const level = found.find((d) => d.name === name)?.level;
        return (
          <Switch key={name} title={name} note={level === undefined ? "Сейчас не отвечает" : `Заряд ${level} %`} on={!hidden.includes(name)} change={(on) => change(on ? hidden.filter((h) => h !== name) : [...hidden, name])} />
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
      <Card title="Карточки">
        <Row title="Сколько держится карточка" note="Напоминания и таймер ждут ответа всегда">
          <Choice value={settings.cardTime} options={[["short", "Короче"], ["normal", "Обычно"], ["long", "Дольше"]]} change={(cardTime) => save({ cardTime })} />
        </Row>
        <Switch title="Всплывающие карточки" note="Выключено — остров молчит обо всём сразу. Напоминания, таймер, запросы ИИ-агентов и ошибки остаются" on={settings.popups} change={(popups) => save({ popups })} />
        {toggle("Громкость", "evVolume", "Полоска при изменении громкости")}
        {!linux && toggle("Только на острове", "volumeOnlyIsland", "Остров сам обрабатывает клавиши громкости, и полоска Windows не появляется")}
        {toggle("Скопированное", "evCopy", "Что попало в буфер обмена. Пароли из менеджеров паролей не показываются")}
        {toggle("Смена раскладки", "evLayout")}
        {toggle("Caps Lock", "evCaps", "Выключено — остров о нём не сообщает нигде")}
        {toggle("Устройства", "evDevices", "Подключились наушники, мышь или геймпад")}
        {!linux && toggle("Уведомления программ", "evNotices", "Мессенджеры, почта и остальные. Доступ к ним Windows спрашивает на вкладке «Уведомления»")}
        <Row title="Звук таймера и напоминаний">
          <span className="links">
            <Select label="Звук таймера" value={settings.timerSound} onChange={(sound) => save({ timerSound: sound as Settings["timerSound"] })}
              options={[["asterisk", "Звонкий"], ["exclamation", "Восклицание"], ["hand", "Настойчивый"], ["none", "Без звука"]]} />
            <button className="plain" onClick={() => void call("beep", { sound: settings.timerSound })}>Прослушать</button>
          </span>
        </Row>
      </Card>

      <Card title="Загрузки">
        <Row title="Не показывать эти файлы" note="Маски имён по одной на строку: *.torrent, setup-*.exe"
          below={<Lines label="Маски файлов" value={settings.downloadIgnore} placeholder={linux ? "*.part" : "setup-*.exe"} change={(downloadIgnore) => save({ downloadIgnore })} />} />
        <Row title="Папка загрузок" note="Пусто — системная папка «Загрузки»" wide>
          <input className="path" aria-label="Папка загрузок" value={folder} onChange={(e) => setFolder(e.target.value)} onBlur={() => save({ downloadFolder: folder.trim() })} />
        </Row>
        {toggle("Загрузки Steam", "evSteam", "Игры и обновления, которые качает Steam")}
        {toggle("Загрузки qBittorrent", "evQbittorrent", "Прогресс торрента в пилюле. Для qBittorrent 5.2 и новее, только на этом компьютере.")}
        {settings.evQbittorrent && <QbitSettings />}
      </Card>

      {!linux && (
        <Card title="ReplayLite">
          {toggle("Повторы", "evReplays", "Карточка с новым клипом: обрезать, сделать GIF, перетащить в другое окно")}
          {toggle("Управление записью", "replayControl", "Состояние записи в пилюле и кнопки на «Главной»: сохранить, метка, начать, остановить. Нужен ReplayLite 0.5.0 или новее")}
          <Row title="Папка программы" note="Пусто — установленная версия. Для portable укажите папку с ReplayLite.exe" wide>
            <input className="path" aria-label="Папка ReplayLite" defaultValue={settings.replayApp} onBlur={(e) => save({ replayApp: e.target.value.trim() })} />
          </Row>
        </Card>
      )}

      <Card title="Устройства">
        <Devices hidden={settings.hiddenDevices} change={(hiddenDevices) => save({ hiddenDevices })} />
        <Row title="Мало заряда — это">
          <Slider label="Порог заряда" value={settings.btThreshold} min={5} max={50} unit="%" change={(btThreshold) => save({ btThreshold })} />
        </Row>
      </Card>

      <Card title="OBS">
        <Switch title="Запись и трансляция OBS" note="Пока идёт, в пилюле горит REC или LIVE. Включите в OBS: Сервис → Настройки сервера WebSocket" on={settings.obs} change={(obs) => save({ obs })} />
        <Row title="Порт">
          <input className="port" type="number" aria-label="Порт OBS" min={1} max={65535} defaultValue={settings.obsPort} onBlur={(e) => save({ obsPort: Math.max(1, Math.min(65535, Number(e.target.value) || 4455)) })} />
        </Row>
        <Row title="Пароль сервера" note="Хранится в настройках на этом компьютере" wide>
          <input className="path" type="password" aria-label="Пароль OBS" autoComplete="off" defaultValue={settings.obsPassword} onBlur={(e) => save({ obsPassword: e.target.value })} />
        </Row>
      </Card>

      <Card title="Экранное время">
        {toggle("Считать время в программах", "screenTime", "Записываются только имя программы и минуты, за 30 дней и только на этом компьютере")}
        {!linux && toggle("Вести историю нагрузки", "loadHistory", "Раз в минуту записывается, сколько процессор и диск заняла каждая программа. Видна в «Диспетчере»")}
      </Card>

      <Card title="Сеть">
        {toggle("Узнавать страну и IP", "vpnGeo", "Запрос к ipwho.is при подключении VPN")}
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
    setBusy("Проверяю…");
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
    setBusy("Скачиваю…");
    call("update_install").catch((e) => {
      setBusy("");
      onError(String(e));
    });
  };

  return (
    <>
      <Card>
        <Row
          title={status ? `Версия ${status.current}` : "Версия"}
          note={busy || (status?.available ? `Доступна ${status.available.version}` : status ? "Стоит последняя версия" : "")}
        >
          <button className="primary" disabled={Boolean(busy)} onClick={status?.available ? install : check}>
            {status?.available ? "Обновить" : "Проверить сейчас"}
          </button>
        </Row>
        <Switch title="Проверять новые версии" note="При запуске и раз в 6 часов" on={settings.autoUpdate} change={(autoUpdate) => save({ autoUpdate })} />
      </Card>
      <Card title="Что нового">
        {releases === null && <Row title="Загружаю…" />}
        {releases?.length === 0 && <Row title="Список версий сейчас недоступен" />}
        {releases?.map((release, i) => (
          <details key={release.tag_name} className="release" open={i === 0}>
            <summary>Версия {release.tag_name.replace(/^v/, "")}</summary>
            <Markdown components={{ a: ({ href, children }) => <button className="link" onClick={() => href?.startsWith("https://") && open(href)}>{children}</button>, img: () => null }}>
              {release.body}
            </Markdown>
          </details>
        ))}
        <Row title="Все версии">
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
  group: "Остров" | "Windows" | "События" | "Инструменты" | "Программа";
};

const PAGES: Page[] = [
  { id: "look", name: "Внешний вид", icon: Shapes, body: Look, stage: "idle", group: "Остров" },
  { id: "pill", name: "Пилюля", icon: RectangleHorizontal, body: PillPage, stage: "music", group: "Остров" },
  { id: "characters", name: "Персонаж", icon: Smile, body: Characters, stage: "idle", group: "Остров" },
  { id: "holidays", name: "Праздники", icon: Snowflake, body: Holidays, stage: "idle", group: "Остров" },
  { id: "modules", name: "Вкладки и блоки", icon: LayoutGrid, body: Modules, stage: "open", group: "Остров" },
  // Панель задач Linux принадлежит рабочей среде.
  ...(linux ? [] : [{ id: "dock", name: "Панель задач", icon: PanelBottom, body: DockPage, group: "Windows" } satisfies Page]),
  { id: "music", name: "Музыка и звук", icon: Music, body: MusicPage, stage: "open", group: "События" },
  { id: "events", name: "Живые события", icon: Zap, body: Events, group: "События" },
  { id: "weather", name: "Погода", icon: CloudSun, body: WeatherPage, stage: "idle", group: "События" },
  { id: "agents", name: "ИИ-агенты", icon: Bot, body: Agents, group: "События" },
  { id: "ai", name: "Чат и ИИ", icon: Sparkles, body: Ai, group: "Инструменты" },
  { id: "voice", name: "Голос в текст", icon: Mic, body: Voice, group: "Инструменты" },
  { id: "clipboard", name: "Буфер и запись", icon: ClipboardList, body: ClipboardPage, group: "Инструменты" },
  { id: "hotkeys", name: "Клавиши", icon: Keyboard, body: Hotkeys, group: "Инструменты" },
  { id: "behavior", name: "Поведение", icon: Eye, body: Behavior, group: "Программа" },
  { id: "updates", name: "Обновления", icon: RefreshCw, body: Updates, group: "Программа" },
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
  const page = PAGES.find((p) => p.id === id)!;
  const wanted = query.trim();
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
    setStage(PAGES.find((p) => p.id === next)!.stage ?? "idle");
  };
  useEffect(() => onSettingsPage((page) => PAGES.some((p) => p.id === page) && go(page)), []);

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
    settings, mood, setMood, go,
    save: change,
    peek: (next) => {
      watchDock(next);
      if (next.opacityOpen !== undefined) setStage("open");
      if (next.opacityClosed !== undefined && stage === "open") setStage("idle");
      setDraft((d) => ({ ...d, ...next }));
    },
    onError: setError,
    track: track ?? SAMPLE,
  };

  const search = (
    <label className="find">
      <SearchIcon size={15} />
      <input
        ref={field}
        type="search"
        placeholder="Поиск"
        aria-label="Найти настройку"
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
        {PAGES.map((p, i) => (
          <div key={p.id} className="nav-item">
            {p.group !== PAGES[i - 1]?.group && <h6>{p.group}</h6>}
            <button aria-current={!wanted && p.id === id ? "page" : undefined} onClick={() => go(p.id)}>
              <p.icon size={16} /> {p.name}
            </button>
          </div>
        ))}
        <span className="spacer" />
        <button className="danger" onClick={() => void call("quit")}>
          <Power size={16} /> Выйти из CorpaIs
        </button>
        <small>Всё сохраняется сразу{version && <><br />Версия {version}</>}</small>
      </nav>
      <main>
        {!wanted && page.stage && (
          <Stage settings={{ ...settings, ...draft }} mood={mood} state={stage} setState={setStage} track={props.track} />
        )}
        {!wanted && id === "dock" && <DockScene settings={{ ...settings, ...draft }} view={dockView} setView={setDockView} />}
        <div className="settings-page" key={wanted ? "search" : id}>
          <div className={wanted ? "page-width is-search" : "page-width"}>
            {error && <p className="error" role="alert">{error}</p>}
            {wanted ? (
              <>
                {/* «Обновления» ходят в сеть при открытии: из поиска туда ведёт только имя. */}
                {PAGES.map((p) => p.id === "updates" ? null : (
                  <Query.Provider key={p.id} value={matches(wanted, p.name) ? "" : wanted}>
                    <section className="found-page">
                      <button className="found-name" onClick={() => go(p.id)}><p.icon size={16} /> {p.name}</button>
                      <p.body {...props} />
                    </section>
                  </Query.Provider>
                ))}
                <p className="nothing">Ничего не нашлось. Попробуйте другое слово.</p>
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
