import { tr } from "../islandI18n";
import { useState, useRef, type CSSProperties } from "react";
import { typingProps } from "../typing";

/** Drag locally; send one hardware write on release, including a keyboard or AT commit. */
export function QuickLevel({ label, level, disabled, onCommit }: {
  label: string; level: number | null; disabled: boolean; onCommit: (n: number) => void;
}) {
  const [draft, setDraft] = useState<number | null>(null);
  const editing = useRef(false);
  const dirty = useRef<number | null>(null);
  const finish = (save: boolean) => {
    const next = dirty.current;
    editing.current = false;
    dirty.current = null;
    setDraft(null);
    if (save && next !== null && next !== level) onCommit(next);
  };
  return <div className="quick-level" style={{ "--level": (draft ?? level ?? 0) + "%" } as CSSProperties}>
    <output aria-hidden="true">{draft ?? level ?? "—"}{(draft ?? level) !== null && "%"}</output>
    <input type="range" min="0" max="100" step="1" aria-label={label} aria-valuetext={level === null ? tr("Недоступно", "Unavailable") : undefined}
      // A slow write must not remove keyboard focus. Disable the HTML input only
      // when the device is absent; block additional writes while it's busy.
      disabled={level === null} aria-busy={disabled && level !== null || undefined}
      aria-disabled={disabled || undefined} value={draft ?? level ?? 0}
      onPointerDown={(e) => { if (disabled) { e.preventDefault(); return; } editing.current = true; e.currentTarget.dataset.dragging = "true"; e.currentTarget.setPointerCapture(e.pointerId); typingProps.onPointerDown(e); }}
      onPointerUp={(e) => { delete e.currentTarget.dataset.dragging; finish(true); }}
      onPointerCancel={(e) => { delete e.currentTarget.dataset.dragging; finish(false); }}
      onLostPointerCapture={(e) => { if (e.currentTarget.dataset.dragging) { delete e.currentTarget.dataset.dragging; finish(false); } }}
      onBlur={(e) => { delete e.currentTarget.dataset.dragging; finish(true); }}
      onKeyDown={(e) => {
        if (["ArrowLeft","ArrowRight","ArrowUp","ArrowDown","Home","End","PageUp","PageDown"].includes(e.key)) {
          if (disabled) e.preventDefault(); else editing.current = true;
        }
      }}
      onKeyUp={() => finish(true)}
      onChange={(e) => { if (disabled) return; const n = Number(e.currentTarget.value); if (editing.current) { dirty.current = n; setDraft(n); } else onCommit(n); }} />
  </div>;
}
