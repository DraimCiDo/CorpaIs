// Преобразования для вкладки «Текст». Чистые функции, проверяются в text.test.ts.

const EN = "`qwertyuiop[]asdfghjkl;'zxcvbnm,./~QWERTYUIOP{}ASDFGHJKL:\"ZXCVBNM<>?@#$^&";
const RU = "ёйцукенгшщзхъфывапролджэячсмитьбю.ЁЙЦУКЕНГШЩЗХЪФЫВАПРОЛДЖЭЯЧСМИТЬБЮ,\"№;:?";

const toRu = new Map([...EN].map((c, i) => [c, RU[i]]));
const toEn = new Map([...RU].map((c, i) => [c, EN[i]]));

/**
 * Исправляет текст, набранный не в той раскладке. Каждое слово переводится
 * по своим буквам, поэтому уже правильные слова на другом языке остаются.
 */
export function fixLayout(text: string): string {
  const latin = (text.match(/[a-z]/gi) ?? []).length;
  const cyrillic = (text.match(/[а-яё]/gi) ?? []).length;
  if (!latin && !cyrillic) return text;

  // В смешанном тексте исправляется меньшая часть: это и есть набранное по ошибке.
  const fromLatin = cyrillic === 0 || (latin > 0 && latin < cyrillic);
  const map = fromLatin ? toRu : toEn;
  const own = fromLatin ? /[a-z]/i : /[а-яё]/i;
  const other = fromLatin ? /[а-яё]/i : /[a-z]/i;

  return text.replace(/\S+/g, (word) =>
    own.test(word) && !other.test(word)
      ? [...word].map((c) => map.get(c) ?? c).join("")
      : word,
  );
}

export const upper = (text: string) => text.toLocaleUpperCase("ru");
export const lower = (text: string) => text.toLocaleLowerCase("ru");

export const titleCase = (text: string) =>
  lower(text).replace(/(^|[^\p{L}\p{N}'’])(\p{L})/gu, (_, before, letter) => before + upper(letter));

export const sentenceCase = (text: string) =>
  lower(text).replace(/(^\s*|[.!?…]\s+|\n\s*)(\p{L})/gu, (_, before, letter) => before + upper(letter));

const TRANSLIT: Record<string, string> = {
  а: "a", б: "b", в: "v", г: "g", д: "d", е: "e", ё: "yo", ж: "zh", з: "z", и: "i", й: "y",
  к: "k", л: "l", м: "m", н: "n", о: "o", п: "p", р: "r", с: "s", т: "t", у: "u", ф: "f",
  х: "kh", ц: "ts", ч: "ch", ш: "sh", щ: "shch", ъ: "", ы: "y", ь: "", э: "e", ю: "yu", я: "ya",
};

export const translit = (text: string) =>
  text.replace(/[а-яё]/gi, (letter) => {
    const result = TRANSLIT[letter.toLowerCase()];
    if (letter === letter.toLowerCase()) return result;
    return result.charAt(0).toUpperCase() + result.slice(1);
  });

/** Склеивает строки абзаца. Пустая строка между абзацами сохраняется. */
export const joinLines = (text: string) =>
  text
    .replace(/\r\n?/g, "\n")
    .split(/\n\s*\n/)
    .map((paragraph) => paragraph.split("\n").map((l) => l.trim()).filter(Boolean).join(" "))
    .join("\n\n");

export const squeezeSpaces = (text: string) =>
  text.split("\n").map((line) => line.replace(/[^\S\n]+/g, " ").trim()).join("\n");

export const jsonPretty = (text: string) => JSON.stringify(JSON.parse(text), null, 2);
export const jsonCompact = (text: string) => JSON.stringify(JSON.parse(text));

export function toBase64(text: string): string {
  const bytes = new TextEncoder().encode(text);
  return btoa(Array.from(bytes, (b) => String.fromCharCode(b)).join(""));
}

export function fromBase64(text: string): string {
  const binary = atob(text.trim());
  const bytes = Uint8Array.from(binary, (c) => c.charCodeAt(0));
  return new TextDecoder("utf-8", { fatal: true }).decode(bytes);
}

export const urlEncode = (text: string) => encodeURIComponent(text);
export const urlDecode = (text: string) => decodeURIComponent(text);

export function stats(text: string) {
  return {
    characters: [...text].length,
    withoutSpaces: [...text.replace(/\s/g, "")].length,
    words: text.match(/[\p{L}\p{N}]+(?:[-'’][\p{L}\p{N}]+)*/gu)?.length ?? 0,
    lines: text ? text.split("\n").length : 0,
  };
}
