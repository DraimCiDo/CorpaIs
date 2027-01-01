import { tr } from "./islandI18n";
import {
  BatteryLow,
  Bot,
  ClipboardCheck,
  Smartphone,
  RefreshCw,
  Volume1,
  Volume2,
  VolumeX,
  CloudRain,
  Copy,
  ScanText,
  Video,
  Download,
  FolderOpen,
  Keyboard,
  LucideIcon,
  Mic,
  PencilLine,
  Pipette,
  QrCode,
  Scissors,
  X,
} from "lucide-react";
import { useState } from "react";
import { call } from "./bridge";
import { useDragOut } from "./drag";
import { Notice, colorHistory } from "./live";

const ICONS: Record<Notice["kind"], LucideIcon> = {
  screenshot: PencilLine,
  color: Pipette,
  qr: QrCode,
  downloaded: Download,
  battery: BatteryLow,
  layout: Keyboard,
  // Раскладка показывается своей маленькой пилюлей, значок ей не нужен.
  lang: Keyboard,
  mic: Mic,
  ocr: ScanText,
  voice: Mic,
  video: Video,
  replay: Scissors,
  rain: CloudRain,
  agent: Bot,
  phone: Smartphone,
  update: RefreshCw,
  volume: Volume2,
  copied: ClipboardCheck,
};

type Props = {
  notice: Notice;
  dismiss: () => void;
  onError: (message: string) => void;
  onTranslate: (text: string) => void;
  onTrim: (path: string) => void;
};

export function NoticeCard({ notice, dismiss, onError, onTranslate, onTrim }: Props) {
  const { kind, title, note, value, preview } = notice;
  const Icon = ICONS[kind];
  const [installing, setInstalling] = useState(false);
  const drag = useDragOut(onError);
  const run = (task: Promise<void>) => {
    dismiss();
    task.catch((e) => onError(String(e)));
  };
  const isLink = kind === "qr" && /^https?:\/\//i.test(value ?? "");

  // Громкость — только значок и полоска.
  if (kind === "volume") {
    const level = Number(value ?? 0);
    const Speaker = level === 0 ? VolumeX : level < 50 ? Volume1 : Volume2;
    return (
      <div className="level-card" role="status" aria-label={title}>
        <Speaker size={18} />
        <span className="volume-bar"><span style={{ width: `${level}%` }} /></span>
      </div>
    );
  }

  // О скопированном — коротко и без кнопок.
  if (kind === "copied") {
    return (
      <div className="copied-card" role="status">
        {preview ? <img src={preview} alt="" /> : <span className="copied-icon"><Icon size={18} /></span>}
        <span className="body-text">
          <strong className="line">{title}</strong>
          <span className="line dim">{note}</span>
        </span>
      </div>
    );
  }

  return (
    <div className="alert" role="status">
      {kind === "replay" ? (
        <span className="replay-grip" title={tr("Перетащите в любое окно", "Drag into any window")} {...drag([value!], null)}>
          {preview ? <img className="alert-preview" src={preview} alt="" draggable={false} /> : <span className="alert-icon"><Video size={20} /></span>}
        </span>
      ) : preview ? (
        <img className="alert-preview" src={preview} alt="" />
      ) : kind === "color" ? (
        <span className="alert-icon" style={{ background: value }} />
      ) : (
        <span className="alert-icon"><Icon size={20} /></span>
      )}
      <span className="body-text">
        <strong className="line">{title}</strong>
        <span className="line dim">{note}</span>
      </span>

      {kind === "color" &&
        colorHistory().slice(1, 5).map((color) => (
          <button
            key={color}
            className="swatch"
            style={{ background: color }}
            title={tr(`Копировать ${color}`, `Copy ${color}`)}
            onClick={() => run(call("copy_text", { text: color }))}
          />
        ))}
      {kind === "replay" && !/\.gif$/i.test(value!) && (
        <button
          className="alert-again"
          onClick={() => {
            dismiss();
            onTrim(value!);
          }}
        >
          {tr("Обрезать", "Trim")}
        </button>
      )}
      {kind === "screenshot" && (
        <button className="alert-again" onClick={() => run(call("capture_edit", { path: value! }))}>
          {tr("Разметить", "Annotate")}
        </button>
      )}
      {kind === "update" && (
        <button
          className="alert-again"
          disabled={installing}
          onClick={() => {
            setInstalling(true);
            // Карточка остаётся, пока идёт скачивание.
            call("update_install").catch((e) => {
              setInstalling(false);
              onError(String(e));
            });
          }}
        >
          {installing ? tr("Скачиваю…", "Downloading…") : tr("Обновить", "Update")}
        </button>
      )}
      {kind === "ocr" && (
        <button
          className="alert-again"
          onClick={() => {
            dismiss();
            onTranslate(value!);
          }}
        >
          {tr("Перевести", "Translate")}
        </button>
      )}
      {(kind === "screenshot" || (kind === "downloaded" && value) || kind === "video" || kind === "replay" || (kind === "phone" && value)) && (
        <button className="alert-round" aria-label={tr("Показать в папке", "Show in folder")} onClick={() => run(call("reveal", { path: value! }))}>
          <FolderOpen size={16} />
        </button>
      )}
      {isLink && (
        <button className="alert-again" onClick={() => run(call("open_target", { target: value!, admin: false }))}>
          {tr("Открыть", "Open")}
        </button>
      )}
      {(kind === "color" || kind === "qr" || kind === "ocr" || kind === "voice") && (
        <button className="alert-round" aria-label={tr("Копировать", "Copy")} onClick={() => run(call("copy_text", { text: value! }))}>
          <Copy size={16} />
        </button>
      )}
      <button className="alert-round" aria-label={tr("Закрыть", "Close")} onClick={dismiss}>
        <X size={16} />
      </button>
    </div>
  );
}
