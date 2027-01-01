import { tr, language } from "../i18n";
// Карта места: что занимает папку или диск.
import { useEffect, useMemo, useRef, useState } from "react";
import { ArrowUp, File, Folder } from "lucide-react";
import { call, subscribe } from "../bridge";
import { bytes } from "../format";
import { newId } from "./model";
import { KINDS, Rect, SpaceMap, TITLE, Tile, hit, insides, pathOf, tiles, without } from "./treemap";

type Props = { folder: string; gone: ReadonlySet<string>; tick: number; show: (path: string) => void; remove: (path: string) => void; onError: (text: string) => void };

export function Space({ folder, gone, tick, show, remove, onError }: Props) {
  const [map, setMap] = useState<SpaceMap | null>(null);
  const [busy, setBusy] = useState(true);
  /** Папка, в которую зашли, и выбранное — путями: пока диск читается, места в списке меняются. */
  const [inside, setInside] = useState(folder);
  const [picked, setPicked] = useState<string | null>(null);
  const [kind, setKind] = useState<number | null>(null);
  const [over, setOver] = useState<Tile | null>(null);
  const [size, setSize] = useState({ w: 0, h: 0 });
  const canvas = useRef<HTMLCanvasElement>(null);
  const room = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const id = newId();
    let old = false;
    setBusy(true);
    const stop = subscribe<SpaceMap>("fx-map", (m) => m.id === id && !old && setMap(m));
    call("fx_map", { id, folder }).then((m) => !old && setMap(m), (e) => !old && onError(String(e))).finally(() => !old && setBusy(false));
    return () => {
      old = true;
      stop();
      void call("fx_stop", { id }).catch(() => {});
    };
  }, [folder, tick]);
  useEffect(() => { setInside(folder); setPicked(null); }, [folder]);
  useEffect(() => {
    const el = room.current!;
    const watcher = new ResizeObserver(() => setSize({ w: el.clientWidth, h: el.clientHeight }));
    watcher.observe(el);
    return () => watcher.disconnect();
  }, []);

  const spots = useMemo(() => (gone.size ? without(map?.spots ?? [], folder, gone) : map?.spots ?? []), [map, gone, folder]);
  const paths = useMemo(() => spots.map((_, i) => pathOf(spots, i, folder)), [spots, folder]);
  const under = useMemo(() => insides(spots), [spots]);
  const root = Math.max(0, paths.indexOf(inside));
  const all = useMemo(() => tiles(spots, under, root, { x: 0, y: 0, w: size.w, h: size.h }), [spots, under, root, size]);
  const here = spots[root];

  useEffect(() => {
    const el = canvas.current;
    const pen = el?.getContext("2d");
    if (!el || !pen) return;
    const scale = devicePixelRatio;
    el.width = size.w * scale;
    el.height = size.h * scale;
    pen.scale(scale, scale);
    const style = getComputedStyle(el);
    const [text, plate] = [style.color, style.getPropertyValue("--fx-plate")];
    pen.textBaseline = "middle";
    const write = (words: string, r: Rect, y: number) => {
      pen.save();
      pen.beginPath();
      pen.rect(r.x, r.y, r.w - 5, r.h);
      pen.clip();
      pen.fillText(words, r.x + 6, y);
      pen.restore();
    };
    for (const t of all) {
      const [name, , , k] = spots[t.spot];
      const dir = k < 0 && !t.rest;
      const group = Math.abs(k);
      pen.globalAlpha = !dir && kind !== null && kind !== group ? 0.12 : t.rest ? 0.45 : 1;
      pen.fillStyle = dir ? plate : KINDS[group - 1].colour;
      pen.beginPath();
      pen.roundRect(t.x, t.y, t.w, t.h, Math.min(4, t.w / 3, t.h / 3));
      pen.fill();
      pen.globalAlpha = 1;
      if (t.titled) {
        pen.font = `600 11px ${style.fontFamily}`;
        pen.fillStyle = text;
        write(name, t, t.y + TITLE / 2);
      } else if (!dir && !t.rest && t.w > 46 && t.h > 18) {
        pen.font = `11px ${style.fontFamily}`;
        pen.fillStyle = kind !== null && kind !== group ? text : "#000";
        write(name, t, t.y + Math.min(t.h / 2, 11));
      }
      if (!t.rest && paths[t.spot] === picked) {
        pen.strokeStyle = text;
        pen.lineWidth = 2;
        pen.strokeRect(t.x + 1, t.y + 1, t.w - 2, t.h - 2);
      }
    }
  }, [all, kind, picked]);

  const find = (e: React.MouseEvent) => hit(all, e.nativeEvent.offsetX, e.nativeEvent.offsetY) ?? null;
  const chosen = picked === null ? -1 : paths.indexOf(picked);
  const told = over ? over.spot : chosen;
  const share = (i: number) => (here?.[2] ? `${((spots[i][2] / here[2]) * 100).toLocaleString(language(), { maximumFractionDigits: 1 })} %` : "");
  const enter = (i: number) => {
    setInside(paths[i]);
    setPicked(null);
    setOver(null);
  };
  return (
    <div className="fx-space">
      <div className="fx-map">
        <div className="fx-legend" role="group" aria-label={tr("Виды файлов", "File types")}>
          {KINDS.map((k, i) => i > 0 && (
            <button key={k.name} aria-pressed={kind === i + 1} onClick={() => setKind(kind === i + 1 ? null : i + 1)}><i style={{ background: k.colour }} />{k.name}</button>
          ))}
        </div>
        <div ref={room} className="fx-canvas">
          <canvas
            ref={canvas} aria-label={tr("Карта места", "Disk space map")} style={{ width: size.w, height: size.h }}
            onMouseMove={(e) => { const t = find(e); if (t !== over) setOver(t); }} onMouseLeave={() => setOver(null)}
            onClick={(e) => { const t = find(e); setPicked(t && !t.rest ? paths[t.spot] : null); }}
            onDoubleClick={(e) => {
              const t = find(e);
              if (!t) return;
              // Двойной щелчок по файлу ведёт в папку, где он лежит.
              const dir = spots[t.spot][3] < 0 ? t.spot : spots[t.spot][1];
              if (dir > 0 && dir !== root) enter(dir);
            }}
          />
          {!all.length && <p className="tm-empty">{busy ? tr("Читаю папки…", "Scanning folders…") : tr("Здесь пусто", "This folder is empty")}</p>}
        </div>
        <p className="fx-told">
          {told >= 0 ? <><b>{over?.rest ? tr(`${spots[told][0]}: мелкие файлы`, `${spots[told][0]}: small files`) : spots[told][0]}</b>{!over?.rest && <span>{bytes(spots[told][2])} · {share(told)}</span>}<small>{paths[told]}</small></> : <small>{map?.part && !busy ? tr("Чтение остановлено: показано не всё", "Scan stopped: partial results") : tr("Щелчок выбирает, двойной щелчок ведёт внутрь папки", "Click to select, double-click to open the folder")}</small>}
        </p>
      </div>
      <aside>
        <header>
          <button aria-label={tr("Наверх", "Up")} title={tr("Наверх", "Up")} disabled={root === 0} onClick={() => enter(spots[root][1])}><ArrowUp size={15} /></button>
          <span><b title={inside}>{here?.[0] ?? folder}</b><small>{here ? bytes(here[2]) : ""}</small></span>
        </header>
        <ul>
          {(under[root] ?? []).slice(0, 200).map((i) => (
            <li key={paths[i]}>
              <button className={picked === paths[i] ? "is-chosen" : undefined} title={paths[i]} onClick={() => setPicked(paths[i])} onDoubleClick={() => spots[i][3] < 0 && enter(i)}>
                {spots[i][3] < 0 ? <Folder size={15} className="fx-folder" /> : <File size={15} style={{ color: KINDS[spots[i][3] - 1].colour }} />}
                <span>{spots[i][0]}</span><small>{bytes(spots[i][2])}</small>
                <i><s style={{ width: share(i).replace(",", ".").replace(" ", "") }} /></i>
              </button>
            </li>
          ))}
        </ul>
        <footer>
          <button className="tm-button" disabled={chosen < 0} onClick={() => show(paths[chosen])}>{tr("Показать в папке", "Show in folder")}</button>
          <button className="tm-button" disabled={chosen <= 0} onClick={() => remove(paths[chosen])}>{tr("Удалить", "Delete")}</button>
        </footer>
      </aside>
    </div>
  );
}
