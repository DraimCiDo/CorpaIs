import { tr } from "../islandI18n";
// Преобразование файлов: видео в звук, звук и картинки в другой формат.
import { useEffect, useRef, useState } from "react";
import { Check, FolderOpen, Plus, RefreshCw, TriangleAlert, X } from "lucide-react";
import { call, subscribe } from "../bridge";
import { commonTargets, extensionOf, targetsOf } from "../convert";
import { useDragOut } from "../drag";
import { fileName } from "../platform";
import "./tools.css";

type Job = { path: string; state: "ready" | "busy" | "done" | "failed"; made?: string; error?: string };
type Props = { incoming: string[]; taken: () => void; show: () => void; onError: (message: string) => void };

export function Convert({ incoming, taken, show, onError }: Props) {
  const [jobs, setJobs] = useState<Job[]>([]);
  const [target, setTarget] = useState("");
  const [percent, setPercent] = useState(0);
  const [running, setRunning] = useState(false);
  const stopped = useRef(false);
  const drag = useDragOut(onError);
  useEffect(() => subscribe<number>("convert-progress", (p) => setPercent(Math.round(p))), []);

  const add = (paths: string[]) => {
    if (!paths.length) return;
    const good = paths.filter((p) => targetsOf(p).length > 0);
    if (good.length < paths.length) onError(tr("Преобразуются только видео, звук и картинки", "Only video, audio and images can be converted"));
    setJobs((list) => [...list, ...good.filter((p) => !list.some((j) => j.path === p)).map((path): Job => ({ path, state: "ready" }))]);
  };
  // Файлы, которые перетащили на остров с открытой вкладкой.
  useEffect(() => {
    if (!incoming.length) return;
    add(incoming);
    taken();
  }, [incoming]);

  const choose = async () => {
    const picked = await call("convert_pick");
    // Пока было открыто окно выбора, остров мог закрыться.
    if (picked.length) show();
    add(picked);
  };
  const formats = commonTargets(jobs.map((j) => j.path));
  const to = formats.includes(target) ? target : formats[0] ?? "";
  const change = (path: string, next: Partial<Job>) => setJobs((list) => list.map((j) => (j.path === path ? { ...j, ...next } : j)));

  const start = async () => {
    stopped.current = false;
    setRunning(true);
    // По одному: иначе они мешали бы друг другу и всему компьютеру.
    for (const { path } of jobs) {
      if (stopped.current) break;
      setPercent(0);
      change(path, { state: "busy", made: undefined, error: undefined });
      try {
        change(path, { state: "done", made: await call("convert", { path, to }) });
      } catch (error) {
        change(path, stopped.current ? { state: "ready" } : { state: "failed", error: String(error) });
      }
    }
    setRunning(false);
  };
  const stop = () => {
    stopped.current = true;
    void call("convert_stop");
  };

  if (!jobs.length) {
    return (
      <div className="tool-empty">
        <RefreshCw size={26} />
        <p>{tr("Перетащите сюда видео, звук или картинки. Например, из mp4 получится wav, из webp — png. Новый файл появится рядом с исходным.", "Drop video, audio or images here. For example, convert MP4 to WAV or WebP to PNG. The new file is saved next to the original.")}</p>
        <button className="tool-main" onClick={() => void choose().catch((e) => onError(String(e)))}>{tr("Выбрать файлы", "Choose files")}</button>
      </div>
    );
  }
  return (
    <div className="tool-page">
      <ul className="tool-scroll convert-list">
        {jobs.map((job) => (
          <li key={job.path} className="card" title={job.path}>
            <span className="convert-kind">{extensionOf(job.path)}</span>
            <span className="body-text">
              <b className="line">{fileName(job.made ?? job.path)}</b>
              <small className="line dim">{job.state === "busy" ? tr(`Преобразуется · ${percent} %`, `Converting · ${percent}%`) : job.state === "done" ? tr("Готово. Тяните файл в любое окно", "Ready. Drag the file into any window") : job.state === "failed" ? job.error : tr("Ждёт", "Waiting")}</small>
              {job.state === "busy" && <i style={{ width: `${percent}%` }} />}
            </span>
            {job.state === "failed" && <TriangleAlert size={17} />}
            {job.made && (
              <>
                <button aria-label={tr("Перетащить готовый файл", "Drag converted file")} {...drag([job.made], null)}><Check size={16} /></button>
                <button aria-label={tr("Показать в папке", "Show in folder")} title={tr("Показать в папке", "Show in folder")} onClick={() => void call("reveal", { path: job.made! }).catch((e) => onError(String(e)))}><FolderOpen size={16} /></button>
              </>
            )}
            {!running && <button aria-label={tr(`Убрать: ${fileName(job.path)}`, `Remove: ${fileName(job.path)}`)} onClick={() => setJobs((list) => list.filter((j) => j !== job))}><X size={15} /></button>}
          </li>
        ))}
      </ul>
      <footer className="convert-foot">
        <button disabled={running} onClick={() => void choose().catch((e) => onError(String(e)))}><Plus size={15} />{tr("Ещё", "More")}</button>
        <span className="convert-formats">
          {formats.length ? formats.map((f) => <button key={f} disabled={running} aria-pressed={f === to} onClick={() => setTarget(f)}>{f}</button>) : <span className="dim">{tr("У этих файлов нет общего формата", "These files have no common format")}</span>}
        </span>
        {running ? <button className="tool-main" onClick={stop}>{tr("Остановить", "Stop")}</button> : <button className="tool-main" disabled={!to} onClick={() => void start()}>{tr("Преобразовать", "Convert")}</button>}
      </footer>
    </div>
  );
}
