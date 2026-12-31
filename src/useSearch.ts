// Общий поиск для строки острова и Пуска.
import { useEffect, useMemo, useState } from "react";
import { Result, allCommands, askResult, currencyResult, fileSearchConfig, instantResults, searchSource, webResult } from "./commands";
import { latestLane, mergeHits, scheduleSource, type Source } from "./searchFlow";

export type Kind = Source | "commands";

type Batch = { apps: Result[]; files: Result[]; first: Result[] };
const empty: Batch = { apps: [], files: [], first: [] };

export function useSearch(query: string, openTab: (tab: string) => void, onError: (message: string) => void, limit = 6, kind: Kind | null = null): Result[] {
  const text = query.trim();
  const { enabled: filesEnabled, folders } = fileSearchConfig();
  const [found, setFound] = useState({ key: "", ...empty });
  const [lanes] = useState(() => ({ apps: latestLane(), files: latestLane() }));
  const key = JSON.stringify([text, kind, limit, filesEnabled, folders]);
  useEffect(() => {
    if (!text || text.startsWith(">") || /^qr\s/i.test(text)) return;
    const controller = new AbortController();
    const update = (source: keyof Batch) => (rows: Result[]) => {
      if (!controller.signal.aborted) setFound((previous) => ({
        ...(previous.key === key ? previous : empty), key, [source]: rows,
      }));
    };
    // Small independent queues: cached apps are never waiting on filesystem I/O.
    if (!kind || kind === "apps") scheduleSource(lanes.apps, 0, controller.signal,
      () => searchSource("apps", text, limit), update("apps"), onError);
    if ((!kind || kind === "files") && filesEnabled && text.length >= 2) scheduleSource(lanes.files, 35, controller.signal,
      () => searchSource("files", text, limit), update("files"), onError);
    if (!kind || kind === "commands") void currencyResult(text).then((rows) => { if (rows.length) update("first")(rows); });
    return () => controller.abort();
  }, [text, kind, limit, key, filesEnabled, lanes, onError]);

  const batch = found.key === key ? found : empty;
  const rest = useMemo(() => mergeHits(batch.apps, batch.files), [batch.apps, batch.files]);
  const instant = instantResults(query, { openTab });
  if (kind) {
    if (kind === "commands") return text ? [...batch.first, ...instant].slice(0, limit) : allCommands({ openTab });
    return (kind === "apps" ? batch.apps : batch.files).slice(0, limit);
  }
  // Strong full-name/prefix matches precede island commands found only by keyword.
  const strong = (r: Result) => r.rank !== undefined && r.rank < 8;
  const own = (r: Result) => r.hint === "CorpaIs";
  const results = [...batch.first, ...instant.filter((r) => !own(r)), ...rest.filter(strong), ...instant.filter(own), ...rest.filter((r) => !strong(r))].slice(0, limit);
  if (text && !text.startsWith(">")) results.push(askResult(text, { openTab }), webResult(text));
  return results;
}
