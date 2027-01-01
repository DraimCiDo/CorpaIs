import { tr, locale } from "../i18n";
import { useEffect, useRef, useState } from "react";
import { call, subscribe, type DeepSearchStatus } from "../bridge";
import { Card, Row } from "./controls";
const initial: DeepSearchStatus = { supported: true, ready: false, phase: "loading", roots: [], rows: 0, examined: 0, skipped: 0, partial: false, revision: -1, error: null };

export function DeepSearchSettings() {
  const number = new Intl.NumberFormat(locale());
  const [status, setStatus] = useState(initial);
  const [roots, setRoots] = useState("");
  const initialized = useRef(false);
  const [error, setError] = useState("");
  const [pending, setPending] = useState(false);
  useEffect(() => {
    let active = true;
    const apply = (value: DeepSearchStatus) => {
      if (!active || !value) return;
      setStatus((old) => value.revision >= old.revision ? value : old);
      if (!initialized.current && value.phase !== "loading") { initialized.current = true; setRoots(value.roots.join("\n")); }
    };
    const poll = () => void call("deep_search_status").then(apply, () => {});
    const stop = subscribe<DeepSearchStatus>("deep-search", apply);
    poll(); const timer = setInterval(poll, 750);
    return () => { active = false; stop(); clearInterval(timer); };
  }, []);
  if (!status.supported) return null;
  const paths = roots.split("\n").map((p) => p.trim()).filter(Boolean);
  const busy = pending || ["loading", "building", "cancelling"].includes(status.phase);
  const run = async (build: boolean) => {
    setError(""); setPending(true);
    try {
      if (build) await call("deep_search_build", { roots: paths });
      else { await call("deep_search_clear"); setRoots(""); }
      const next = await call("deep_search_status");
      setStatus((old) => next.revision >= old.revision ? next : old);
    } catch (e) { setError(String(e)); }
    finally { setPending(false); }
  };
  const description = status.phase === "building" ? tr("В фоне проверено: ", "Scanned in background: ") + number.format(status.examined) + tr(", добавлено: ", ", indexed: ") + number.format(status.rows) + tr(". Обычный поиск работает.", ". Standard search remains available.")
    : status.phase === "cancelling" ? tr("Остановка и удаление незавершённого индекса…", "Stopping and removing unfinished index…")
    : status.ready ? tr("Готово: ", "Ready: ") + number.format(status.rows) + tr(" записей", " entries") + (status.partial ? tr(" · достигнут предел, индекс неполный", " · limit reached, partial index") : "") + tr(". Пропущено: ", ". Skipped: ") + number.format(status.skipped) + "."
    : status.phase === "loading" ? tr("Проверяем сохранённый индекс…", "Checking saved index…") : tr("Выключен. Диски без вашего выбора не сканируются.", "Off. Drives are not scanned without your selection.");
  return <Card title={tr("Быстрый поиск по диску", "Fast disk search")}>
    <Row title={tr("Локальный индекс имён файлов", "Local filename index")} note={tr("Первый обход может занять несколько минут; затем поиск идёт по индексу. Содержимое не читается. Пропускаются недоступные, скрытые, системные и сетевые папки, ссылки, офлайн-файлы, имена с точки/$, node_modules и target. Индекс хранится на этом устройстве.", "The first scan may take a few minutes; subsequent searches use the index. File contents are not read. Inaccessible, hidden, system, network and offline files, links, dot/$ names, node_modules and target folders are excluded. The index stays on this device.")} />
    <Row title={tr("Диски и папки", "Drives and folders")} note={tr("По одному полному пути на строку (не более 16). Нажмите «Построить индекс» для подтверждения.", "One complete path per line (up to 16). Select Build index to confirm.")}
      below={<div className="form-box programs"><textarea aria-label={tr("Корни быстрого поиска", "Fast search roots")} placeholder={tr("C:\\ или D:\\Games", "C:\\ or D:\\Games")} value={roots} spellCheck={false} disabled={busy} onChange={(e) => setRoots(e.target.value)} /></div>} />
    <Row title={description} note={error || status.error || tr("До 1,5 млн записей, 3 млн проверенных путей, 150 МиБ на готовый индекс. Для обновления нужно 512 МиБ свободного места. Новые файлы появляются после обновления.", "Up to 1.5 million entries, 3 million scanned paths, and 150 MiB for the finished index. Updating requires 512 MiB of free space. New files appear after updating.")}>
      <button className="plain" disabled={busy || !paths.length || paths.length > 16} onClick={() => void run(true)}>{status.ready ? tr("Обновить индекс", "Update index") : tr("Построить индекс", "Build index")}</button>
      <button className="plain" disabled={pending || status.phase === "loading" || status.phase === "cancelling"} onClick={() => void run(false)}>{status.phase === "building" ? tr("Отменить и очистить", "Cancel and clear") : tr("Выключить и очистить индекс", "Disable and clear index")}</button>
    </Row>
  </Card>;
}
