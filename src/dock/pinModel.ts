import type { Pin } from "./groups";
import type { DockSettings } from "../settings";

/** Each Windows surface owns its own list. Empty never means another list. */
export type PinScope = "taskbar" | "start" | "search";
export type PinOperation =
  | { kind: "add"; pin: Pin }
  | { kind: "remove"; target: string }
  | { kind: "move"; target: string; before: string | null }
  | { kind: "import" };
export const pinKey = (scope: PinScope): "pins" | "startPins" | "searchPins" =>
  scope === "taskbar" ? "pins" : scope === "start" ? "startPins" : "searchPins";
export const pinsOf = (dock: Pick<DockSettings, "pins" | "startPins" | "searchPins">, scope: PinScope): Pin[] => dock[pinKey(scope)];

// Keep arbitrary URIs, custom shortcuts and arguments exact. Match plain
// Windows shell identities as the native command does (ASCII case folding).
const asciiLower = (value: string) => value.replace(/[A-Z]/g, (c) => c.toLowerCase());
export function canonicalPinTarget(target: string): string | null {
  const lower = asciiLower(target);
  const prefix = "shell:appsfolder\\";
  if (lower.startsWith(prefix)) {
    const id = target.slice(prefix.length);
    return /^[A-Za-z0-9._!\-~{}]+$/.test(id) ? lower : null;
  }
  if (!/^[A-Za-z]:[\\/]/.test(target) || !/\.(exe|lnk|url)$/i.test(target) ||
      /[:<>"|?*\x00-\x1f\x7f-\x9f]/.test(target.slice(2)) || / [\-/@]/.test(target)) return null;
  return lower.replaceAll("/", "\\");
}

export function pinIndex(pins: readonly Pin[], target: string): number {
  const exact = pins.findIndex((pin) => pin.target === target);
  if (exact >= 0) return exact;
  const canonical = canonicalPinTarget(target);
  if (!canonical) return -1;
  let found = -1;
  for (let i = 0; i < pins.length; i++) {
    if (canonicalPinTarget(pins[i].target) !== canonical) continue;
    if (found >= 0) return -1;
    found = i;
  }
  return found;
}
export const hasPin = (pins: readonly Pin[], target: string) => pinIndex(pins, target) >= 0;
export const pinTarget = (app: Pick<Pin, "target" | "game_url">) => app.target;
export const pinLaunch = (pin: Pin) => pin.game_url || pin.target;

/** Express a one-item reorder by a stable target/anchor, never replace a list. */
export function reorderPin(pins: readonly Pin[], from: number, to: number): PinOperation | null {
  if (from < 0 || from >= pins.length || to < 0 || to >= pins.length || from === to) return null;
  const reordered = [...pins];
  const [picked] = reordered.splice(from, 1);
  reordered.splice(to, 0, picked);
  return { kind: "move", target: picked.target, before: reordered[to + 1]?.target ?? null };
}
