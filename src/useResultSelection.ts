import { useEffect, useState } from "react";

type Choice = { key: string; id: string };
type Row = { id: string };

/** No explicit choice: follow the best hit. An explicit choice that was removed
 * (e.g. a redundant shortcut) must not silently activate its replacement. */
export function selectedIndex(rows: Row[], key: string, choice: Choice | null) {
  return choice?.key === key ? rows.findIndex((r) => r.id === choice.id) : rows.length ? 0 : -1;
}

export function useResultSelection(rows: Row[], key: string) {
  const [choice, setChoice] = useState<Choice | null>(null);
  useEffect(() => setChoice(null), [key]);
  const selected = selectedIndex(rows, key, choice);
  const select = (i: number) => {
    const row = rows[i];
    if (row && (choice?.key !== key || choice.id !== row.id)) setChoice({ key, id: row.id });
  };
  const move = (step: number) => {
    if (!rows.length) return;
    if (selected < 0) select(step > 0 ? 0 : rows.length - 1);
    else select((selected + step + rows.length) % rows.length);
  };
  return { selected, select, move };
}
