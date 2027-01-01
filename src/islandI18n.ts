import { tr } from "./i18n";
export { tr, language } from "./i18n";
/** Module-level label tuples preserve their stable indexes and update on every read. */
export function localizeLabels<const T extends readonly unknown[]>(tuple: T, labels: readonly (readonly [number, string, string])[]): T {
  for (const [index, ru, en] of labels) {
    Object.defineProperty(tuple, index, { enumerable: true, configurable: true, get: () => tr(ru, en) });
  }
  return tuple;
}
