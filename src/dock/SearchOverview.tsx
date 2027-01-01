import type { ReactNode } from "react";
import type { Recent } from "../bridge";
import type { Result } from "../commands";
import { tr } from "../i18n";
import type { Pin } from "./groups";
import { hasPin } from "./pinModel";

/** Favorites in the Windows replacement search are explicit, not inherited
 * from the taskbar or Start, and don't alter relevance/order of normal hits. */
export function pinnedSearchResult(pins: readonly Pin[], hit: Pick<Result, "source" | "target" | "gameUrl">) {
  return hit.source === "apps" && !!hit.target && hasPin(pins, hit.target);
}

export function SearchOverview({ pins, recent, showRecent, renderPin, renderRecent }: {
  pins: readonly Pin[];
  recent: readonly Recent[];
  showRecent: boolean;
  renderPin: (pin: Pin, index: number) => ReactNode;
  renderRecent: (file: Recent) => ReactNode;
}) {
  // Avoid repeating exactly the same destination in the Recent strip, but
  // never infer identity from display names (e.g. two different applications).
  const files = showRecent ? recent.filter((file) => !hasPin(pins, file.path)).slice(0, 7) : [];
  if (!pins.length && !files.length) return null;
  return (
    <section className="start-isle start-strip search-overview">
      {pins.length > 0 && (
        <section aria-label={tr("Закреплено в Поиске", "Pinned in Search")} data-search-pins>
          <h2>{tr("Закреплено в Поиске", "Pinned in Search")}</h2>
          <div className="search-strip-grid">{pins.map(renderPin)}</div>
        </section>
      )}
      {files.length > 0 && (
        <section aria-label={tr("Недавно открытые", "Recently opened")} data-search-recent>
          <h2>{tr("Недавно открытые", "Recently opened")}</h2>
          <div className="search-strip-grid">{files.map(renderRecent)}</div>
        </section>
      )}
    </section>
  );
}
