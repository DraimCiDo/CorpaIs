// Подписи и поведение, различающиеся у Windows и Linux.

export const linux = typeof navigator !== "undefined" && navigator.userAgent.includes("Linux");

/** Имя файла из пути любой из двух систем. */
export const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;
