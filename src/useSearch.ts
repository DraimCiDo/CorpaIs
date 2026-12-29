// Находки по набранному: общие для командной строки острова и своего Поиска.
import { useEffect, useState } from "react";
import { Result, allCommands, askResult, instantResults, searchResults, webResult } from "./commands";

/** Чем ограничен свой Поиск. */
export type Kind = "apps" | "files" | "commands";

export const kindOf = (result: Pick<Result, "target">): Kind =>
  !result.target ? "commands" : result.target.startsWith("shell:") ? "apps" : "files";

export function useSearch(query: string, openTab: (tab: string) => void, onError: (message: string) => void, limit = 6, kind: Kind | null = null): Result[] {
  const [found, setFound] = useState<{ query: string; first: Result[]; rest: Result[] }>({ query: "", first: [], rest: [] });
  useEffect(() => {
    let stale = false;
    const timer = setTimeout(() => {
      searchResults(query)
        .then((next) => !stale && setFound({ query, ...next }))
        .catch((e) => !stale && onError(String(e)));
    }, 120);
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  }, [query, onError]);

  const current = found.query === query ? found : { first: [], rest: [] };
  const text = query.trim();
  const instant = instantResults(query, { openTab });
  // Программа, чьё имя так и начинается, важнее команды острова с таким словом.
  const named = current.rest.filter((r) => kindOf(r) === "apps" && r.title.toLowerCase().startsWith(text.toLowerCase()));
  const own = (r: Result) => r.hint === "CorpaIs";
  const everything = [...new Set([...current.first, ...instant.filter((r) => !own(r)), ...named, ...instant.filter(own), ...current.rest])];
  if (kind) return !text && kind === "commands" ? allCommands({ openTab }) : everything.filter((r) => kindOf(r) === kind);
  const results = everything.slice(0, limit);
  // Вопрос ИИ и поиск есть всегда и не вытесняются находками.
  if (text && !text.startsWith(">")) results.push(askResult(text, { openTab }), webResult(text));
  return results;
}
