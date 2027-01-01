import { tr } from "./islandI18n";
// Живые события: индикаторы пилюли, идущая загрузка и короткие карточки.
import { useCallback, useEffect, useRef, useState } from "react";
import { AGENT_NAMES, AgentEvent, Sessions, expire, foremost, nextExpiry, record } from "./agents";
import { Ask, AskReply, Indicators, PhoneNotice, ReplayState, Volume, call, subscribe } from "./bridge";
import { isWanted } from "./behavior";
import { Downloading, TorrentDownload, pollTorrent, shownDownload } from "./downloads";
export type { Downloading } from "./downloads";
import { bytes, rgb } from "./format";
import { addToShelf } from "./stores";
import type { Settings } from "./settings";
import { fileName } from "./platform";

export type Notice = {
  id: number;
  kind: "screenshot" | "color" | "qr" | "ocr" | "voice" | "video" | "replay" | "rain" | "agent" | "phone" | "copied" | "volume" | "update" | "downloaded" | "battery" | "layout" | "lang" | "mic";
  title: string;
  note: string;
  /** Путь к файлу, цвет или картинка — по виду карточки. */
  value?: string;
  preview?: string;
  /** Сколько карточка видна, мс. */
  time: number;
};

/** Что попало в буфер обмена. */
type Copied =
  | { kind: "text"; text: string }
  | { kind: "image"; preview: string | null; width: number; height: number }
  | { kind: "files"; names: string[] };

function copiedNotice(copied: Copied): Pick<Notice, "title" | "note" | "preview"> {
  switch (copied.kind) {
    case "text":
      return { title: tr("Скопировано", "Copied"), note: copied.text };
    case "image":
      return { title: tr("Скопирована картинка", "Image copied"), note: `${copied.width}×${copied.height}`, preview: copied.preview ?? undefined };
    case "files":
      return copied.names.length === 1
        ? { title: tr("Скопирован файл", "File copied"), note: copied.names[0] }
        : { title: tr(`Скопировано файлов: ${copied.names.length}`, `Files copied: ${copied.names.length}`), note: copied.names.join(", ") };
  }
}

const COLORS = "colors";
export const colorHistory = (): string[] => JSON.parse(localStorage.getItem(COLORS) ?? "[]");

export type DeviceBattery = { name: string; level: number; kind: string };

const SPEED = { short: 0.6, normal: 1, long: 1.8 };

export function useLive(onFailure: (message: string) => void, settings: Settings) {
  const autoUpdate = settings.autoUpdate;
  const failure = useRef(onFailure);
  failure.current = onFailure;
  const latest = useRef(settings);
  latest.current = settings;
  const [indicators, setIndicators] = useState<Indicators | null>(null);
  const [download, setDownload] = useState<Downloading | null>(null);
  const [steam, setSteam] = useState<Downloading | null>(null);
  const [torrent, setTorrent] = useState<TorrentDownload | null>(null);
  const [qbitVersion, setQbitVersion] = useState(0);
  useEffect(() => subscribe("qbit-changed", () => setQbitVersion((n) => n + 1)), []);
  useEffect(() => {
    setTorrent(null);
    if (settings.evQbittorrent) return pollTorrent(() => call("qbit_download"), setTorrent);
  }, [settings.evQbittorrent, qbitVersion]);
  const [devices, setDevices] = useState<DeviceBattery[]>([]);
  const [replay, setReplay] = useState<ReplayState | null>(null);
  const [notice, setNotice] = useState<Notice | null>(null);
  const [sessions, setSessions] = useState<Sessions>({});
  const [asks, setAsks] = useState<Ask[]>([]);
  const waiting = useRef(asks);
  waiting.current = asks;

  useEffect(() => {
    const left = nextExpiry(sessions, Date.now());
    if (left === null) return;
    const timer = setTimeout(() => setSessions((s) => expire(s, Date.now())), left + 50);
    return () => clearTimeout(timer);
  }, [sessions]);

  /** Отвечает агенту. Карточка убирается сразу: повторный щелчок не нужен. */
  const answer = useCallback((ask: Ask, reply: AskReply) => {
    setAsks((list) => list.filter((a) => a.id !== ask.id));
    if (reply.choice !== "terminal") {
      const { agent, session, project } = ask;
      setSessions((s) => record(s, { agent, session, project, state: "working", message: "" }, Date.now()));
    }
    call("agent_reply", { id: ask.id, reply }).catch((error) => failure.current(String(error)));
  }, []);
  // Новая версия: при запуске и раз в 6 часов. О каждой версии напоминаем один раз.
  const announced = useRef("");
  useEffect(() => {
    if (!autoUpdate) return;
    const check = () =>
      call("update_check").then(
        ({ available }) => {
          if (!available || available.version === announced.current || !latest.current.islandEnabled || !latest.current.popups) return;
          announced.current = available.version;
          setNotice({
            id: Date.now(),
            kind: "update",
            title: tr(`Доступна версия ${available.version}`, `Version ${available.version} available`),
            note: tr("Обновить и перезапустить", "Update and restart"),
            time: 60_000,
          });
        },
        // Нет сети — не повод беспокоить.
        (error) => console.warn(error),
      );
    const first = setTimeout(check, 8000);
    const next = setInterval(check, 6 * 3_600_000);
    return () => {
      clearTimeout(first);
      clearInterval(next);
    };
  }, [autoUpdate]);

  useEffect(() => { if (!settings.islandEnabled) { setNotice(null); setAsks([]); } }, [settings.islandEnabled]);

  useEffect(() => {
    if (!notice) return;
    const timer = setTimeout(() => setNotice(null), notice.time);
    return () => clearTimeout(timer);
  }, [notice]);

  useEffect(() => {
    let last: Indicators | null = null;
    const wants = () => latest.current;
    // Снимок, цвет и текст с экрана тоже попадают в буфер: их карточка важнее «Скопировано».
    let important = 0;
    const show = (next: Omit<Notice, "id" | "time">, time = 6000) => {
      if (!wants().islandEnabled || !isWanted(next.kind, wants().popups)) return;
      if (!["copied", "volume", "lang"].includes(next.kind)) important = Date.now();
      setNotice({ ...next, id: Date.now(), time: time * SPEED[wants().cardTime] });
    };
    let volumeSeen: string | null = null;
    const showVolume = (v: Volume) =>
      show({ kind: "volume", title: v.muted ? tr("Звук выключен", "Muted") : tr(`Громкость ${v.level}`, `Volume ${v.level}`), note: v.device, value: String(v.muted ? 0 : v.level) }, 1500);
    // Громкость могли изменить и не через остров: об этом тоже сообщается.
    const volumeWatch = setInterval(() => {
      if (!wants().islandEnabled || !wants().evVolume || !wants().popups) return void (volumeSeen = null);
      void call("volume").then((v) => {
        if (!v) return;
        const now = `${v.level}:${v.muted}`;
        if (volumeSeen !== null && now !== volumeSeen) {
          showVolume(v);
        }
        volumeSeen = now;
      });
    }, 700);

    const apply = (next: Indicators) => {
      const capsChanged = last !== null && next.caps !== last.caps;
      const layoutChanged = Boolean(last?.layout && next.layout) && next.layout !== last!.layout;
      if (last && wants().evVpn && next.vpn !== last.vpn) {
        const title = next.vpn ? tr("VPN подключён", "VPN connected") : tr("VPN отключён", "VPN disconnected");
        const note = next.vpn || last.vpn;
        show({ kind: "layout", title, note }, 4000);
        if (next.vpn && wants().vpnGeo && wants().islandEnabled) {
          void fetch("https://ipwho.is/")
            .then((r) => r.json())
            .then((d: { country?: string; ip?: string }) => show({ kind: "layout", title, note: [d.country, d.ip, note].filter(Boolean).join(" · ") }, 5000))
            .catch(() => {});
        }
      }
      // Раскладка и Caps Lock — маленькая пилюля, а не карточка.
      // Если их и так видно в пилюле, она сама отметит перемену.
      const seen = !wants().autoHide && !wants().through;
      if (capsChanged && wants().evCaps && !(seen && wants().pillCaps)) {
        show({ kind: "lang", title: next.caps ? tr("⇪ ВКЛ", "⇪ ON") : tr("⇪ выкл", "⇪ off"), note: "Caps Lock" }, 1100);
      } else if (layoutChanged && wants().evLayout && !(seen && wants().pillLayout)) {
        show({ kind: "lang", title: next.layout, note: tr("Раскладка", "Keyboard layout") }, 1100);
      }
      last = next;
      setIndicators(next);
    };
    void call("indicators").then(apply);
    // Окно могло открыться, когда агент уже ждёт.
    void call("agent_asks").then((list) => setAsks(wants().islandEnabled && wants().evAgents && wants().agentAsk ? list : []));

    void call("replay_state").then(setReplay);

    const stops = [
      subscribe<ReplayState | null>("replay-state", setReplay),
      // Клавиша показывает полоску и тогда, когда громкость уже на краю.
      subscribe<Volume>("volume-key", (v) => {
        volumeSeen = `${v.level}:${v.muted}`;
        showVolume(v);
      }),
      subscribe<Indicators>("indicators", apply),
      subscribe<Downloading | null>("download", (next) => setDownload(wants().evDownloads ? next : null)),
      subscribe<Downloading | null>("steam", (next) => setSteam(wants().evSteam ? next : null)),
      subscribe<string>("steam-done", (name) => {
        if (wants().evSteam) show({ kind: "downloaded", title: tr("Steam скачал", "Steam download complete"), note: name }, 8000);
      }),
      subscribe<DeviceBattery[]>("device-batteries", setDevices),
      subscribe<DeviceBattery>("device-connected", (device) => {
        if (wants().evDevices && !wants().hiddenDevices.includes(device.name)) show({ kind: "battery", title: device.name, note: tr(`Подключено · ${device.level} %`, `Connected · ${device.level}%`) }, 5000);
      }),
      subscribe<{ name: string; size: number; path: string }>("downloaded", (file) => {
        if (wants().evDownloads) show({ kind: "downloaded", title: tr("Загружено", "Download complete"), note: `${file.name} · ${bytes(file.size)}`, value: file.path });
      }),
      subscribe<{ path: string; preview: string | null }>("replay", ({ path, preview }) =>
        show({ kind: "replay", title: tr("Повтор сохранён", "Replay saved"), note: fileName(path), value: path, preview: preview ?? undefined }, 12_000),
      ),
      subscribe<{ path: string; preview: string; width: number; height: number }>("screenshot", (shot) =>
        show(
          { kind: "screenshot", title: tr("Скриншот готов", "Screenshot ready"), note: tr(`${shot.width}×${shot.height} · в буфере`, `${shot.width}×${shot.height} · copied`), value: shot.path, preview: shot.preview },
          8000,
        ),
      ),
      subscribe<string>("picked-color", (color) => {
        localStorage.setItem(COLORS, JSON.stringify([color, ...colorHistory().filter((c) => c !== color)].slice(0, 6)));
        show({ kind: "color", title: color, note: rgb(color), value: color });
      }),
      subscribe<string>("picked-qr", (text) =>
        show({ kind: "qr", title: text, note: tr("Из QR-кода · в буфере", "From QR code · copied"), value: text }, 10_000),
      ),
      subscribe<string>("picked-ocr", (text) =>
        show({ kind: "ocr", title: text, note: tr("Текст с экрана · в буфере", "Screen text · copied"), value: text }, 10_000),
      ),
      subscribe<DeviceBattery>("low-battery", (device) => {
        if (wants().batteryMode !== "off" && !wants().hiddenDevices.includes(device.name)) show({ kind: "battery", title: device.name, note: tr(`Мало заряда · ${device.level} %`, `Low battery · ${device.level}%`) }, 8000);
      }),
      subscribe<AgentEvent>("agent", (event) => {
        if (!wants().evAgents) return;
        setSessions((s) => record(s, event, Date.now()));
        // Запрос уже на острове своей карточкой.
        if (waiting.current.some((a) => a.session === event.session)) return;
        if (event.state === "waiting" || event.state === "done") {
          show(
            {
              kind: "agent",
              title: `${AGENT_NAMES[event.agent]} ${event.state === "waiting" ? tr("ждёт ответа", "awaiting input") : tr("закончил", "finished")}`,
              note: [event.project, event.message].filter(Boolean).join(" · "),
            },
            9000,
          );
        }
      }),
      subscribe<Ask[]>("agent-asks", (list) => setAsks(wants().islandEnabled && wants().evAgents && wants().agentAsk ? list : [])),
      subscribe<Copied>("copied", (copied) => {
        // Событие о снимке может прийти чуть позже самой записи в буфер.
        if (wants().evCopy) setTimeout(() => {
          if (Date.now() - important > 3000) show({ kind: "copied", ...copiedNotice(copied) }, 2200);
        }, 120);
      }),
      subscribe<PhoneNotice>("phone-notice", ({ title, text }) => show({ kind: "phone", title, note: text }, 7000)),
      subscribe<PhoneNotice>("app-notice", ({ app, title, text }) => show({ kind: "phone", title: app && app !== title ? `${app}: ${title}` : title, note: text }, 6000)),
      subscribe<string>("phone-file", (path) => {
        addToShelf([path]);
        show({ kind: "phone", title: tr("Файл с телефона", "File from phone"), note: fileName(path), value: path });
      }),
      subscribe<string>("phone-text", (text) =>
        show({ kind: "phone", title: text, note: tr("С телефона · в буфере", "From phone · copied") }),
      ),
      subscribe<boolean>("mic-toggled", (muted) =>
        show({ kind: "mic", title: muted ? tr("Микрофон выключен", "Microphone muted") : tr("Микрофон включён", "Microphone unmuted"), note: "Ctrl+Alt+M" }, 1800),
      ),
      subscribe<string>("failure", (message) => failure.current(message)),
    ];
    return () => {
      clearInterval(volumeWatch);
      stops.forEach((stop) => stop());
    };
  }, []);

  const show = useCallback(
    (next: Omit<Notice, "id">) => {
      if (latest.current.islandEnabled && isWanted(next.kind, latest.current.popups)) setNotice({ ...next, id: Date.now() });
    },
    [],
  );

  const shownDevices = devices.filter((d) => !settings.hiddenDevices.includes(d.name));

  return { indicators, replay, download: shownDownload(download, steam, settings.evQbittorrent ? torrent : null), devices: shownDevices, agent: foremost(sessions), asks, answer, notice, show, dismiss: () => setNotice(null) };
}
