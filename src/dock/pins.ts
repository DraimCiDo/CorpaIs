import { call, type Found } from "../bridge";
import type { Pin } from "./groups";
import { pinIndex, pinTarget, type PinScope, type PinOperation } from "./pinModel";
export * from "./pinModel";

export const updatePins = (scope: PinScope, operation: PinOperation) => call("dock_pins_update", { scope, operation });

export async function makePin(app: Found | Pin): Promise<Pin> {
  const target = pinTarget(app);
  const pin = "app" in app && "exe" in app
    ? app
    : await call("dock_pin", { name: app.name, target });
  return { ...pin, name: app.name, target, ...(app.game_url ? { game_url: app.game_url } : {}) };
}

export async function togglePin(scope: PinScope, list: readonly Pin[], app: Found | Pin): Promise<void> {
  const at = pinIndex(list, pinTarget(app));
  if (at >= 0) await updatePins(scope, { kind: "remove", target: list[at].target });
  else await updatePins(scope, { kind: "add", pin: await makePin(app) });
}
