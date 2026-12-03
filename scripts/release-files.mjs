// Файлы релиза. Запускается из .github/workflows/release.yml.
//   node scripts/release-files.mjs version
//   node scripts/release-files.mjs assemble <папка со сборками> <куда сложить>
import { createHash } from "node:crypto";
import { copyFileSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";

const REPO = process.env.GITHUB_REPOSITORY || "DraimCiDo/CorpaIs";
const read = (path) => readFileSync(path, "utf8");
const config = JSON.parse(read("src-tauri/tauri.conf.json"));
const version = config.version;

function checkedVersion() {
  const others = {
    "package.json": JSON.parse(read("package.json")).version,
    "src-tauri/Cargo.toml": read("src-tauri/Cargo.toml").match(/^version = "(.+)"$/m)?.[1],
  };
  for (const [file, other] of Object.entries(others)) {
    if (other !== version) throw new Error(`Версия в ${file} (${other}) не равна ${version}`);
  }
  return version;
}

// Номер ключа minisign: байты 2–9 второй строки. Подпись чужим ключом
// сломала бы обновление у всех, поэтому он сверяется с открытым ключом.
function keyId(base64) {
  const line = Buffer.from(base64, "base64").toString("utf8").split("\n")[1];
  return Buffer.from(line, "base64").subarray(2, 10).toString("hex");
}

function assemble(from, to) {
  const files = readdirSync(from, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => join(entry.parentPath, entry.name))
    .sort();
  const one = (ending) => {
    const found = files.filter((file) => file.endsWith(ending));
    if (found.length !== 1) throw new Error(`Нужен ровно один файл *${ending}, найдено: ${found.length}`);
    if (!basename(found[0]).includes(version)) throw new Error(`${basename(found[0])}: не та версия`);
    return found[0];
  };

  const platform = (ending) => {
    const file = one(ending);
    const signature = read(one(`${ending}.sig`)).trim();
    if (keyId(signature) !== keyId(config.plugins.updater.pubkey)) {
      throw new Error("Подпись сделана не тем ключом, что указан в tauri.conf.json");
    }
    return { signature, url: `https://github.com/${REPO}/releases/download/v${version}/${basename(file)}` };
  };

  const notes = read("RELEASE_NOTES.md").trim();
  if (!notes.startsWith(`## ${version}\n`)) throw new Error(`RELEASE_NOTES.md должен начинаться с «## ${version}»`);
  const text = notes.slice(notes.indexOf("\n") + 1).trim();
  const latest = {
    version,
    notes: text,
    pub_date: new Date().toISOString().replace(/\.\d+Z$/, "Z"),
    // Ключ Linux — как APPIMAGE_TARGET в src-tauri/src/update.rs.
    platforms: { "windows-x86_64": platform("-setup.exe"), "linux-x86_64-glibc239": platform(".AppImage") },
  };
  one(".deb");
  one(".rpm");

  mkdirSync(to, { recursive: true });
  const sums = files.map((file) => {
    copyFileSync(file, join(to, basename(file)));
    return `${createHash("sha256").update(readFileSync(file)).digest("hex")}  ${basename(file)}`;
  });
  writeFileSync(join(to, "latest.json"), `${JSON.stringify(latest, null, 2)}\n`);
  writeFileSync(join(to, "SHA256SUMS.txt"), `${sums.join("\n")}\n`);
  writeFileSync(join(to, "release-notes.md"), `${text}\n`);
}

const [command, from, to] = process.argv.slice(2);
if (command === "version") console.log(checkedVersion());
else if (command === "assemble" && from && to) {
  checkedVersion();
  assemble(from, to);
} else throw new Error("Использование: release-files.mjs version | assemble <откуда> <куда>");
