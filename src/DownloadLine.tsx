import { tr } from "./islandI18n";
import { Download } from "lucide-react";
import { bytes } from "./format";
import { Downloading, remaining } from "./downloads";

export function DownloadLine({ download, alone }: { download: Downloading; alone?: boolean }) {
  const { name, size, speed, percent, uploadSpeed, eta } = download;
  const torrent = uploadSpeed !== undefined;
  const left = eta != null ? remaining(eta) : null;
  const title = torrent ? [`qBittorrent: ${name}`, bytes(size), tr(`↓ ${bytes(speed)}/с`, `↓ ${bytes(speed)}/s`), tr(`↑ ${bytes(uploadSpeed)}/с`, `↑ ${bytes(uploadSpeed)}/s`), left && tr(`Осталось: ${left}`, `Remaining: ${left}`)].filter(Boolean).join(" · ") : name;
  return (
    <span className={alone ? "pill-download is-alone" : "pill-download"} title={title}>
      {torrent ? <span className="qbit-mark" aria-label="qBittorrent">qb</span> : <Download size={14} />}
      <span className="line">{percent === null ? name.replace(/\.(crdownload|part|partial|opdownload|download)$/i, "") : name}</span>
      {percent !== null ? <strong>{String(percent).replace(".", ",")} %</strong> : alone && <strong>{bytes(size)}</strong>}
      <span className="dim">{bytes(speed)}{tr("/с", "/s")}</span>
      {alone && left && <span className="dim">{left}</span>}
      {alone && percent !== null && <i style={{ width: `${percent}%` }} />}
    </span>
  );
}
