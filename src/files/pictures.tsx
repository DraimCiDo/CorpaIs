// Значки и миниатюры: просит их пачками и только для видимых строк.
import { useEffect, useState } from "react";
import { File, Folder, FolderSymlink } from "lucide-react";
import { call } from "../bridge";
import { Entry, ending } from "./model";

/** У этих файлов значок свой у каждого, у остальных — один на вид. */
const OWN = ["exe", "lnk", "ico", "url", "cur", "msc", "appref-ms", "scr"];
const PICTURED = ["jpg", "jpeg", "png", "gif", "bmp", "webp", "heic", "avif", "tif", "tiff", "svg", "psd", "mp4", "mkv", "mov", "avi", "webm", "wmv", "pdf", "mp3", "flac", "m4a"];
const MOST = 1500;
const ready = new Map<string, string | null>();
const waiting = new Map<string, { path: string; size: number; tell: Set<() => void> }>();
let busy = false;

function keyOf(e: Entry, size: number): string {
  const end = ending(e.name);
  const own = OWN.includes(end) || (size > 48 && PICTURED.includes(end));
  // Из облака миниатюра скачала бы файл: ему хватит общего значка.
  return own && !e.away ? `${size}|${e.path}|${e.modified}` : `${size}|.${end}`;
}

async function work() {
  if (busy) return;
  busy = true;
  while (waiting.size) {
    const [first] = waiting.values();
    const batch = [...waiting].filter(([, w]) => w.size === first.size).slice(0, 24);
    batch.forEach(([key]) => waiting.delete(key));
    const made = await call("fx_pictures", { paths: batch.map(([, w]) => w.path), size: first.size }).catch(() => []);
    batch.forEach(([key, w], i) => {
      ready.set(key, made[i] ?? null);
      w.tell.forEach((tell) => tell());
    });
    for (const key of ready.keys()) {
      if (ready.size <= MOST) break;
      ready.delete(key);
    }
  }
  busy = false;
}

export function Picture({ entry, size }: { entry: Entry; size: number }) {
  // Вдвое крупнее показанного: на мелком масштабе и так чётко.
  const asked = size > 48 ? 128 : 32;
  const key = keyOf(entry, asked);
  const [, redraw] = useState(0);
  useEffect(() => {
    if (entry.dir || ready.has(key)) return;
    const tell = () => redraw((n) => n + 1);
    const one = waiting.get(key) ?? { path: entry.path, size: asked, tell: new Set() };
    one.tell.add(tell);
    waiting.set(key, one);
    const timer = setTimeout(work, 30);
    return () => {
      clearTimeout(timer);
      one.tell.delete(tell);
      // Прокрутили дальше: уже не нужна.
      if (!one.tell.size && waiting.get(key) === one) waiting.delete(key);
      else if (waiting.size) void work();
    };
  }, [key, entry.dir]);
  if (entry.dir) return entry.link ? <FolderSymlink className="fx-folder" size={size} strokeWidth={size > 48 ? 1 : 1.8} /> : <Folder className="fx-folder" size={size} strokeWidth={size > 48 ? 1 : 1.8} />;
  const picture = ready.get(key);
  return picture ? <img src={picture} width={size} height={size} alt="" draggable={false} /> : <File size={size} strokeWidth={size > 48 ? 1 : 1.5} />;
}
