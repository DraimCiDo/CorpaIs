import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, expect, it, vi } from "vitest";
import { DownloadLine } from "./DownloadLine";
import { TorrentDownload, pollTorrent, remaining, shownDownload } from "./downloads";

const torrent: TorrentDownload = {
  name: "Открытый архив.part", percent: 14.8, size: 10 * 1024 ** 3,
  speed: 56 * 1024 ** 2, uploadSpeed: 5 * 1024 ** 2, eta: 3420,
};
const browser = { name: "Видео.part", size: 1818, speed: 333, percent: null };
const steam = { name: "Игра", size: 233333, speed: 3000, percent: 23 };

afterEach(() => vi.useRealTimers());

it("сохраняет приоритет браузера и Steam и использует qBittorrent, когда они не заняты", () => {
  expect(shownDownload(browser, steam, torrent)).toBe(browser);
  expect(shownDownload(null, steam, torrent)).toBe(steam);
  expect(shownDownload(null, null, torrent)).toBe(torrent);
  expect(shownDownload(null, null, null)).toBeNull();
});

it("показывает процент и скорость в обоих режимах, ETA и отдачу только если известны", () => {
  for (const alone of [true, false]) {
    const html = renderToStaticMarkup(<DownloadLine download={torrent} alone={alone} />);
    for (const text of ["qBittorrent", "Открытый архив.part", "14,8 %", "56,0 МБ/с", "↑ 5,0 МБ/с", "57 мин"]) {
      expect(html).toContain(text);
    }
    expect(html.includes("width:14.8%")).toBe(alone);
  }
  expect(renderToStaticMarkup(<DownloadLine download={{ ...torrent, eta: null }} />)).not.toContain("Осталось");
  expect(renderToStaticMarkup(<DownloadLine download={browser} />)).not.toContain("qb</span>");
  expect(remaining(3600)).toBe("1 ч");
});

it("пауза и ошибка убирают старые данные; после закрытия запроса нет наложения и обновлений", async () => {
  vi.useFakeTimers();
  let resolve!: (value: TorrentDownload) => void;
  const read = vi.fn<() => Promise<TorrentDownload | null>>()
    .mockResolvedValueOnce(torrent).mockResolvedValueOnce(null).mockRejectedValueOnce(Error("offline"))
    .mockImplementationOnce(() => new Promise((ok) => { resolve = ok; }));
  const show = vi.fn();
  const stop = pollTorrent(read, show);
  await vi.advanceTimersByTimeAsync(0);
  expect(show).toHaveBeenLastCalledWith(torrent);
  await vi.advanceTimersByTimeAsync(2000);
  expect(show).toHaveBeenLastCalledWith(null);
  await vi.advanceTimersByTimeAsync(2000);
  expect(show.mock.calls).toEqual([[torrent], [null], [null]]);
  await vi.advanceTimersByTimeAsync(60000);
  expect(read).toHaveBeenCalledTimes(4);
  stop(); resolve(torrent);
  await vi.advanceTimersByTimeAsync(60000);
  expect(show).toHaveBeenCalledTimes(3);
  expect(read).toHaveBeenCalledTimes(4);
});
