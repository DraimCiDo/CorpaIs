// Живые события: индикаторы пилюли, идущая загрузка и короткие карточки.
import { useCallback, useEffect, useRef, useState } from "react";
import { Indicators, call, subscribe } from "./bridge";
import { bytes, rgb } from "./format";
import { addToShelf } from "./stores";

export type Notice = {
  id: number;
  kind: "screenshot" | "color" | "qr" | "ocr" | "voice" | "video" | "rain" | "agent" | "phone" | "volume" | "update" | "downloaded" | "battery" | "layout" | "mic";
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

export function useLive(onFailure: (message: string) => void, autoUpdate: boolean) {
  const [indicators, setIndicators] = useState<Indicators | null>(null);
  const [download, setDownload] = useState<Downloading | null>(null);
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
    const show = (next: Omit<Notice, "id" | "time">, time = 6000) =>
      setNotice({ ...next, id: Date.now(), time });

    const apply = (next: Indicators) => {
      if (last && next.layout && (next.layout !== last.layout || next.caps !== last.caps)) {
        const capsChanged = next.caps !== last.caps;
        show(
          {
            kind: "layout",
            title: capsChanged ? `Caps Lock ${next.caps ? "включён" : "выключен"}` : `Раскладка: ${next.layout}`,
            note: next.layout,
          },
          1300,
        );
      }
      last = next;
      setIndicators(next);
    };
    void call("indicators").then(apply);

    const stops = [
      subscribe<Indicators>("indicators", apply),
      subscribe<Downloading | null>("download", setDownload),
      subscribe<{ name: string; size: number; path: string }>("downloaded", (file) =>
        show({ kind: "downloaded", title: "Загружено", note: `${file.name} · ${bytes(file.size)}`, value: file.path }),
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
      subscribe<{ name: string; level: number }>("low-battery", (device) =>
        show({ kind: "battery", title: device.name, note: `Мало заряда · ${device.level} %` }, 8000),
      ),
      subscribe<AgentEvent>("agent", (event) => {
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
        show({ kind: "phone", title: "Файл с телефона", note: path.split("\\").pop()!, value: path });
      }),
      subscribe<string>("phone-text", (text) =>
        show({ kind: "phone", title: text, note: "С телефона · в буфере" }),
      ),
      subscribe<boolean>("mic-toggled", (muted) =>
        show({ kind: "mic", title: muted ? "Микрофон выключен" : "Микрофон включён", note: "Ctrl+Alt+M" }, 1800),
      ),
      subscribe<string>("failure", (message) => failure.current(message)),
    ];
    return () => stops.forEach((stop) => stop());
  }, []);

  const show = useCallback(
    (next: Omit<Notice, "id">) => setNotice({ ...next, id: Date.now() }),
    [],
  );

  return { indicators, download, agent, notice, show, dismiss: () => setNotice(null) };
}
