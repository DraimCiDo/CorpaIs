import { tr } from "./islandI18n";
export type Downloading = {
  name: string;
  /** У браузера — сколько скачано; у Steam и qBittorrent — полный размер. */
  size: number;
  speed: number;
  percent: number | null;
  /** Только qBittorrent: скорость отдачи и известное время до окончания. */
  uploadSpeed?: number;
  eta?: number | null;
};

export type TorrentDownload = Downloading & { percent: number; uploadSpeed: number; eta: number | null };

export const shownDownload = (browser: Downloading | null, steam: Downloading | null, torrent: TorrentDownload | null) =>
  browser ?? steam ?? torrent;

/** Нет параллельных запросов. При паузе, ошибке или выключении не оставляем старые цифры. */
export function pollTorrent(read: () => Promise<TorrentDownload | null>, show: (value: TorrentDownload | null) => void) {
  let stopped = false;
  let timer: ReturnType<typeof setTimeout>;
  const poll = async () => {
    let value: TorrentDownload | null = null;
    let delay = 2000;
    try {
      value = await read();
    } catch {
      delay = 15000; // Клиент может быть закрыт: без всплывающих ошибок.
    }
    if (!stopped) {
      show(value);
      timer = setTimeout(poll, delay);
    }
  };
  void poll();
  return () => { stopped = true; clearTimeout(timer); };
}

export function remaining(seconds: number): string {
  if (seconds < 60) return tr(`${seconds} с`, `${seconds} s`);
  const minutes = Math.ceil(seconds / 60);
  if (minutes < 60) return tr(`${minutes} мин`, `${minutes} min`);
  const hours = Math.floor(minutes / 60);
  return minutes % 60 ? tr(`${hours} ч ${minutes % 60} мин`, `${hours} h ${minutes % 60} min`) : tr(`${hours} ч`, `${hours} h`);
}
