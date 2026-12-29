// Что во что можно преобразовать.
export type Kind = "video" | "audio" | "picture";

const EXTENSIONS: Record<Kind, string[]> = {
  video: ["mp4", "mov", "mkv", "avi", "wmv", "webm", "m4v", "3gp", "mpg", "mpeg", "ts"],
  audio: ["mp3", "wav", "m4a", "flac", "aac", "wma", "ogg", "opus"],
  picture: ["png", "jpg", "jpeg", "bmp", "tif", "tiff", "gif", "webp", "heic", "avif", "ico"],
};

const TARGETS: Record<Kind, string[]> = {
  video: ["mp4", "mp3", "wav", "m4a", "flac"],
  audio: ["mp3", "wav", "m4a", "flac"],
  picture: ["png", "jpg", "bmp", "tiff", "gif"],
};

const SAME: Record<string, string> = { jpeg: "jpg", tif: "tiff" };

export const extensionOf = (path: string) => /\.([^.\\/]+)$/.exec(path)?.[1].toLowerCase() ?? "";

export const kindOf = (path: string): Kind | null =>
  (Object.keys(EXTENSIONS) as Kind[]).find((kind) => EXTENSIONS[kind].includes(extensionOf(path))) ?? null;

/** Форматы для файла; свой собственный не предлагается. */
export function targetsOf(path: string): string[] {
  const kind = kindOf(path);
  const own = SAME[extensionOf(path)] ?? extensionOf(path);
  return kind ? TARGETS[kind].filter((format) => format !== own) : [];
}

/** Общие для всех выбранных. */
export function commonTargets(paths: string[]): string[] {
  const [first = [], ...rest] = paths.map(targetsOf);
  return first.filter((format) => rest.every((list) => list.includes(format)));
}
