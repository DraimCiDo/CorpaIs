// Живые события: индикаторы пилюли, идущая загрузка и короткие карточки.
import { useCallback, useEffect, useRef, useState } from "react";
import { Indicators, Volume, call, subscribe } from "./bridge";
import { bytes, rgb } from "./format";
import { addToShelf } from "./stores";
import type { Settings } from "./settings";
import { fileName } from "./platform";

export type Notice = {
  id: number;
  kind: "screenshot" | "color" | "qr" | "ocr" | "voice" | "video" | "replay" | "rain" | "agent" | "phone" | "volume" | "update" | "downloaded" | "battery" | "layout" | "lang" | "mic";
  title: string;
  note: string;
  /** Путь к файлу, цвет или картинка — по виду карточки. */
  value?: string;
  preview?: string;
  /** Сколько карточка видна, мс. */
  time: number;
};

export type Downloading = { name: string; size: number; speed: number };
export type AgentEvent = { state: "working" | "waiting" | "done" | "ended"; project: string; message: string };

const COLORS = "colors";
export const colorHistory = (): string[] => JSON.parse(localStorage.getItem(COLORS) ?? "[]");

export type DeviceBattery = { name: string; level: number; kind: string };

const SPEED = { short: 0.6, normal: 1, long: 1.8 };

export function useLive(onFailure: (message: string) => void, settings: Settings) {
  const autoUpdate = settings.autoUpdate;
  const latest = useRef(settings);
  latest.current = settings;
  const [indicators, setIndicators] = useState<Indicators | null>(null);
  const [download, setDownload] = useState<Downloading | null>(null);
  const [steam, setSteam] = useState<Downloading | null>(null);
  const [devices, setDevices] = useState<DeviceBattery[]>([]);
  const [notice, setNotice] = useState<Notice | null>(null);
  const [agent, setAgent] = useState<AgentEvent | null>(null);

  // «Готово» висит недолго; «работает» и «ждёт» — пока не сменится.
  useEffect(() => {
    if (!agent) return;
    const timer = setTimeout(() => setAgent(null), agent.state === "done" ? 20_000 : 30 * 60_000);
    return () => clearTimeout(timer);
  }, [agent]);
  // Новая версия: при запуске и раз в 6 часов. О каждой версии напоминаем один раз.
  const announced = useRef("");
  useEffect(() => {
    if (!autoUpdate) return;
    const check = () =>
      call("update_check").then(
        ({ available }) => {
          if (!available || available.version === announced.current) return;
          announced.current = available.version;
          setNotice({
            id: Date.now(),
            kind: "update",
            title: `Доступна версия ${available.version}`,
            note: "Обновить и перезапустить",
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
  const failure = useRef(onFailure);
  failure.current = onFailure;

  useEffect(() => {
    if (!notice) return;
    const timer = setTimeout(() => setNotice(null), notice.time);
    return () => clearTimeout(timer);
  }, [notice]);

  useEffect(() => {
    let last: Indicators | null = null;
    const wants = () => latest.current;
    const show = (next: Omit<Notice, "id" | "time">, time = 6000) =>
      setNotice({ ...next, id: Date.now(), time: time * SPEED[wants().cardTime] });
    let volumeSeen: string | null = null;
    const showVolume = (v: Volume) =>
      show({ kind: "volume", title: v.muted ? "Звук выключен" : `Громкость ${v.level}`, note: v.device, value: String(v.muted ? 0 : v.level) }, 1500);
    // Громкость могли изменить и не через остров: об этом тоже сообщается.
    const volumeWatch = setInterval(() => {
      if (!wants().evVolume) return void (volumeSeen = null);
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
        const title = next.vpn ? "VPN подключён" : "VPN отключён";
        const note = next.vpn || last.vpn;
        show({ kind: "layout", title, note }, 4000);
        if (next.vpn && wants().vpnGeo) {
          void fetch("https://ipwho.is/")
            .then((r) => r.json())
            .then((d: { country?: string; ip?: string }) => show({ kind: "layout", title, note: [d.country, d.ip, note].filter(Boolean).join(" · ") }, 5000))
            .catch(() => {});
        }
      }
      // Раскладка и Caps Lock — маленькая пилюля, а не карточка.
      if (capsChanged && wants().evCaps) {
        show({ kind: "lang", title: next.caps ? "⇪ ВКЛ" : "⇪ выкл", note: "Caps Lock" }, 1100);
      } else if (layoutChanged && wants().evLayout) {
        show({ kind: "lang", title: next.layout, note: "Раскладка" }, 1100);
      }
      last = next;
      setIndicators(next);
    };
    void call("indicators").then(apply);

    const stops = [
      // Клавиша показывает полоску и тогда, когда громкость уже на краю.
      subscribe<Volume>("volume-key", (v) => {
        volumeSeen = `${v.level}:${v.muted}`;
        showVolume(v);
      }),
      subscribe<Indicators>("indicators", apply),
      subscribe<Downloading | null>("download", (next) => setDownload(wants().evDownloads ? next : null)),
      subscribe<Downloading | null>("steam", (next) => setSteam(wants().evSteam ? next : null)),
      subscribe<string>("steam-done", (name) => {
        if (wants().evSteam) show({ kind: "downloaded", title: "Steam скачал", note: name }, 8000);
      }),
      subscribe<DeviceBattery[]>("device-batteries", setDevices),
      subscribe<DeviceBattery>("device-connected", (device) => {
        if (wants().batteryMode !== "off" && !wants().hiddenDevices.includes(device.name)) show({ kind: "battery", title: device.name, note: `Подключено · ${device.level} %` }, 5000);
      }),
      subscribe<{ name: string; size: number; path: string }>("downloaded", (file) => {
        if (wants().evDownloads) show({ kind: "downloaded", title: "Загружено", note: `${file.name} · ${bytes(file.size)}`, value: file.path });
      }),
      subscribe<{ path: string; preview: string | null }>("replay", ({ path, preview }) =>
        show({ kind: "replay", title: "Повтор сохранён", note: fileName(path), value: path, preview: preview ?? undefined }, 12_000),
      ),
      subscribe<{ path: string; preview: string; width: number; height: number }>("screenshot", (shot) =>
        show(
          { kind: "screenshot", title: "Скриншот готов", note: `${shot.width}×${shot.height} · в буфере`, value: shot.path, preview: shot.preview },
          8000,
        ),
      ),
      subscribe<string>("picked-color", (color) => {
        localStorage.setItem(COLORS, JSON.stringify([color, ...colorHistory().filter((c) => c !== color)].slice(0, 6)));
        show({ kind: "color", title: color, note: rgb(color), value: color });
      }),
      subscribe<string>("picked-qr", (text) =>
        show({ kind: "qr", title: text, note: "Из QR-кода · в буфере", value: text }, 10_000),
      ),
      subscribe<string>("picked-ocr", (text) =>
        show({ kind: "ocr", title: text, note: "Текст с экрана · в буфере", value: text }, 10_000),
      ),
      subscribe<DeviceBattery>("low-battery", (device) => {
        if (wants().batteryMode !== "off" && !wants().hiddenDevices.includes(device.name)) show({ kind: "battery", title: device.name, note: `Мало заряда · ${device.level} %` }, 8000);
      }),
      subscribe<AgentEvent>("agent", (event) => {
        if (!wants().evAgents) return;
        setAgent(event.state === "ended" ? null : event);
        if (event.state === "waiting" || event.state === "done") {
          show(
            {
              kind: "agent",
              title: event.state === "waiting" ? "Claude Code ждёт ответа" : "Claude Code закончил",
              note: [event.project, event.message].filter(Boolean).join(" · "),
            },
            9000,
          );
        }
      }),
      subscribe<string>("phone-file", (path) => {
        addToShelf([path]);
        show({ kind: "phone", title: "Файл с телефона", note: fileName(path), value: path });
      }),
      subscribe<string>("phone-text", (text) =>
        show({ kind: "phone", title: text, note: "С телефона · в буфере" }),
      ),
      subscribe<boolean>("mic-toggled", (muted) =>
        show({ kind: "mic", title: muted ? "Микрофон выключен" : "Микрофон включён", note: "Ctrl+Alt+M" }, 1800),
      ),
      subscribe<string>("failure", (message) => failure.current(message)),
    ];
    return () => {
      clearInterval(volumeWatch);
      stops.forEach((stop) => stop());
    };
  }, []);

  const show = useCallback(
    (next: Omit<Notice, "id">) => setNotice({ ...next, id: Date.now() }),
    [],
  );

  const shownDevices = devices.filter((d) => !settings.hiddenDevices.includes(d.name));

  return { indicators, download: download ?? steam, devices: shownDevices, agent, notice, show, dismiss: () => setNotice(null) };
}
