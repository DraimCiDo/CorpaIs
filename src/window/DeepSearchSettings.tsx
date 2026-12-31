import { useEffect, useRef, useState } from "react";
import { call, subscribe, type DeepSearchStatus } from "../bridge";
import { Card, Row } from "./controls";
const initial: DeepSearchStatus = { supported: true, ready: false, phase: "loading", roots: [], rows: 0, examined: 0, skipped: 0, partial: false, revision: -1, error: null };
const number = new Intl.NumberFormat("ru-RU");
export function DeepSearchSettings() {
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
  const description = status.phase === "building" ? "В фоне проверено: " + number.format(status.examined) + ", добавлено: " + number.format(status.rows) + ". Обычный поиск работает."
    : status.phase === "cancelling" ? "Остановка и удаление незавершённого индекса…"
    : status.ready ? "Готово: " + number.format(status.rows) + " записей" + (status.partial ? " · достигнут предел, индекс неполный" : "") + ". Пропущено: " + number.format(status.skipped) + "."
    : status.phase === "loading" ? "Проверяем сохранённый индекс…" : "Выключен. Диски без вашего выбора не сканируются.";
  return <Card title="Быстрый поиск по диску">
    <Row title="Локальный индекс имён файлов" note="Первый обход может занять несколько минут; затем поиск идёт по индексу. Содержимое не читается. Пропускаются недоступные, скрытые, системные и сетевые папки, ссылки, офлайн-файлы, имена с точки/$, node_modules и target. Индекс хранится на этом устройстве." />
    <Row title="Диски и папки" note="По одному полному пути на строку (не более 16). Нажмите «Построить индекс» для подтверждения."
      below={<div className="form-box programs"><textarea aria-label="Корни быстрого поиска" placeholder={"C:\\ или D:\\Games"} value={roots} spellCheck={false} disabled={busy} onChange={(e) => setRoots(e.target.value)} /></div>} />
    <Row title={description} note={error || status.error || "До 1,5 млн записей, 3 млн проверенных путей, 150 МиБ на готовый индекс. Для обновления нужно 512 МиБ свободного места. Новые файлы появляются после обновления."}>
      <button className="plain" disabled={busy || !paths.length || paths.length > 16} onClick={() => void run(true)}>{status.ready ? "Обновить индекс" : "Построить индекс"}</button>
      <button className="plain" disabled={pending || status.phase === "loading" || status.phase === "cancelling"} onClick={() => void run(false)}>{status.phase === "building" ? "Отменить и очистить" : "Выключить и очистить индекс"}</button>
    </Row>
  </Card>;
}
