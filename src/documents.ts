import { tr } from "./islandI18n";
// Текст из документов для чата. Всё читается на этом компьютере.
import JSZip from "jszip";

const LIMIT = 60_000;

/** Содержимое всех узлов с таким местным именем по порядку. */
const texts = (xml: Document, name: string) =>
  Array.from(xml.getElementsByTagNameNS("*", name), (node) => node.textContent ?? "");

const parse = (source: string) => new DOMParser().parseFromString(source, "application/xml");

const numbered = (zip: JSZip, pattern: RegExp) =>
  Object.keys(zip.files)
    .filter((name) => pattern.test(name))
    .sort((a, b) => a.localeCompare(b, undefined, { numeric: true }));

async function office(data: ArrayBuffer, extension: string): Promise<string> {
  const zip = await JSZip.loadAsync(data);
  const read = async (name: string) => parse(await zip.file(name)!.async("string"));

  if (extension === "docx") {
    const xml = await read("word/document.xml");
    return Array.from(xml.getElementsByTagNameNS("*", "p"), (p) => texts(p as unknown as Document, "t").join("")).join("\n");
  }
  if (extension === "pptx") {
    const slides = numbered(zip, /^ppt\/slides\/slide\d+\.xml$/);
    const parts = await Promise.all(slides.map(async (name, i) => `${tr("Слайд", "Slide")} ${i + 1}:\n${texts(await read(name), "t").join("\n")}`));
    return parts.join("\n\n");
  }
  // xlsx: строки ячеек лежат отдельно и ссылаются по номеру.
  const shared = zip.file("xl/sharedStrings.xml")
    ? Array.from((await read("xl/sharedStrings.xml")).getElementsByTagNameNS("*", "si"), (si) => si.textContent ?? "")
    : [];
  const sheets = numbered(zip, /^xl\/worksheets\/sheet\d+\.xml$/);
  const parts = await Promise.all(
    sheets.map(async (name, i) => {
      const rows = Array.from((await read(name)).getElementsByTagNameNS("*", "row"), (row) =>
        Array.from(row.getElementsByTagNameNS("*", "c"), (cell) => {
          const value = cell.textContent ?? "";
          return cell.getAttribute("t") === "s" ? (shared[Number(value)] ?? "") : value;
        }).join("\t"),
      );
      return tr(`Лист ${i + 1}:
${rows.join("\n")}`, `Sheet ${i + 1}:
${rows.join("\n")}`);
    }),
  );
  return parts.join("\n\n");
}

async function pdf(data: ArrayBuffer): Promise<string> {
  const lib = await import("pdfjs-dist");
  const worker = await import("pdfjs-dist/build/pdf.worker.min.mjs?url");
  lib.GlobalWorkerOptions.workerSrc = worker.default;
  const document_ = await lib.getDocument({ data }).promise;
  const pages: string[] = [];
  for (let n = 1; n <= document_.numPages && pages.join("").length < LIMIT; n++) {
    const content = await (await document_.getPage(n)).getTextContent();
    pages.push(content.items.map((item) => ("str" in item ? item.str + (item.hasEOL ? "\n" : "") : "")).join(""));
  }
  return pages.join("\n\n");
}

export async function readDocument(file: File): Promise<string> {
  const extension = file.name.split(".").pop()?.toLowerCase() ?? "";
  if (file.size > 15_000_000) throw new Error(tr("Файл больше 15 МБ", "File exceeds 15 MB"));

  let text: string;
  if (extension === "pdf") text = await pdf(await file.arrayBuffer());
  else if (["docx", "xlsx", "pptx"].includes(extension)) text = await office(await file.arrayBuffer(), extension);
  else {
    text = await file.text();
    // Нулевые байты — признак двоичного файла.
    if (text.includes("\u0000")) throw new Error(tr("Этот вид файлов прочитать нельзя", "This file type cannot be read"));
  }
  if (!text.trim()) throw new Error(tr("В файле не нашлось текста. Если это скан, приложите снимок страницы", "No text found in the file. If it is a scan, attach a screenshot of the page"));
  return text.length > LIMIT ? tr(`${text.slice(0, LIMIT)}
…(обрезано)`, `${text.slice(0, LIMIT)}
…(truncated)`) : text;
}
