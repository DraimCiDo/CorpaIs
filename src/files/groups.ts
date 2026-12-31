/** Одинаковые файлы: первый в группе — самый старый. */
export type Group = { size: number; files: [path: string, modified: number][] };
export type Same = { groups: Group[]; part: boolean };

/** Без удалённых; где остался один, повторов больше нет. */
export const left = (groups: Group[], gone: ReadonlySet<string>): Group[] =>
  gone.size ? groups.map((g) => ({ ...g, files: g.files.filter(([p]) => !gone.has(p)) })).filter((g) => g.files.length > 1) : groups;

/** Все, кроме самого старого в каждой группе. */
export const extra = (groups: Group[]): string[] => groups.flatMap((g) => g.files.slice(1).map(([p]) => p));
