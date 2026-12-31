// Производительность: процессор, память и каждый диск, сеть и видеокарта.
import { useState } from "react";
import { bytes } from "../format";
import { linux } from "../platform";
import { Choice } from "../window/controls";
import { Graph, Series, Spark } from "./Graph";
import { About, Fact, Totals, ceiling, duration, ghz, percent, rate } from "./model";
import { Head } from "./parts";

const share = (part: number, all: number) => (all ? (part * 100) / all : 0);

type Part = { id: string; name: string; note: string; value: string; spark: (number | null)[]; top: number };

/** Верх общий для всех линий: у одной величины одна шкала. */
const topOf = (...lines: (number | null)[][]) => ceiling(Math.max(0, ...lines.flat().map((v) => v ?? 0)));

function partsOf(history: Totals[], about: About | null): Part[] {
  const now = history.at(-1)!;
  const { memory } = now;
  const parts: Part[] = [
    { id: "cpu", name: "Процессор", note: now.mhz ? ghz(now.mhz) : "", value: percent(now.cpu), spark: history.map((t) => t.cpu), top: 100 },
    { id: "memory", name: "Память", note: linux ? "" : `${bytes(memory.used)} из ${bytes(memory.total)}`, value: percent(share(memory.used, memory.total)), spark: history.map((t) => share(t.memory.used, t.memory.total)), top: 100 },
  ];
  for (const d of now.disks) {
    parts.push({ id: d.part, name: `Диск ${d.letters || d.part.slice(5)}`, note: rate(d.read + d.write), value: percent(d.busy), spark: history.map((t) => t.disks.find((x) => x.part === d.part)?.busy ?? null), top: 100 });
  }
  for (const n of now.nets) {
    const spark = history.map((t) => t.nets.find((x) => x.part === n.part)).map((x) => (x ? x.down + x.up : null));
    parts.push({ id: n.part, name: n.wifi ? "Wi-Fi" : "Сеть", note: n.name === "Сеть" ? "" : n.name, value: rate(n.down + n.up), spark, top: topOf(spark) });
  }
  for (const c of now.cards) {
    const name = about?.cards.find((x) => x.part === c.part)?.name ?? "";
    parts.push({ id: c.part, name: c.part.startsWith("npu") ? "Нейропроцессор" : "Видеокарта", note: name, value: percent(c.busy), spark: history.map((t) => t.cards.find((x) => x.part === c.part)?.busy ?? null), top: 100 });
  }
  if (linux && now.gpu !== null) parts.push({ id: "gpu", name: "Видеокарта", note: "", value: percent(now.gpu), spark: history.map((t) => t.gpu), top: 100 });
  return parts;
}

const Facts = ({ facts }: { facts: Fact[] }) => (
  <dl className="tm-facts">
    {facts.map((f) => <div key={f.name} className={f.wide ? "is-wide" : undefined}><dt>{f.name}</dt><dd>{f.value}</dd></div>)}
  </dl>
);

export function Performance({ history, about }: { history: Totals[]; about: About | null }) {
  const [chosen, setChosen] = useState("cpu");
  const parts = partsOf(history, about);
  // Диск могли вынуть, а сеть — отключить.
  const part = parts.find((p) => p.id === chosen) ?? parts[0];
  return (
    <>
      <Head title="Производительность" note={part.id === "cpu" ? about?.cpu : part.note} />
      <div className="tm-perf">
        <nav aria-label="Части компьютера">
          {parts.map((p) => (
            <button key={p.id} aria-current={p === part || undefined} onClick={() => setChosen(p.id)}>
              <Spark values={p.spark} top={p.top} />
              <span><b>{p.name}</b><strong>{p.value}</strong><small title={p.note}>{p.note}</small></span>
            </button>
          ))}
        </nav>
        <section>
          <Part id={part.id} name={part.name} history={history} />
          <Facts facts={about?.facts[part.id] ?? []} />
        </section>
      </div>
    </>
  );
}

function Part({ id, name, history }: { id: string; name: string; history: Totals[] }) {
  const [cores, setCores] = useState<"all" | "each">("all");
  const now = history.at(-1)!;
  const line = (name: string, pick: (t: Totals) => number | null | undefined, dashed?: boolean): Series => ({ name, dashed, values: history.map((t) => pick(t) ?? null) });
  if (id === "cpu") {
    const facts: Fact[] = [
      ...(now.mhz ? [{ name: "Частота сейчас", value: ghz(now.mhz) }] : []),
      { name: "Процессы", value: String(now.processes) },
      ...(linux ? [] : [{ name: "Потоки", value: String(now.threads) }, { name: "Дескрипторы", value: String(now.handles) }, { name: "Работает", value: duration(now.uptime) }]),
      ...(now.watts !== null ? [{ name: "Потребление", value: `${now.watts.toFixed(0)} Вт` }] : []),
      // Многие платы всегда отвечают 17 °C: это не температура.
      ...(now.warmth !== null && now.warmth > 20 ? [{ name: "Температура внутри", value: `${now.warmth.toFixed(0)} °C` }] : []),
      ...(now.slowed ? [{ name: "Охлаждение", value: "Замедляется, чтобы остыть" }] : []),
    ];
    return (
      <>
        {now.cores.length > 1 && <Choice value={cores} options={[["all", "Вместе"], ["each", "По ядрам"]]} change={setCores} />}
        {cores === "all" || now.cores.length < 2
          ? <Graph title={name} series={[line("Занят", (t) => t.cpu)]} top={100} format={percent} />
          : <div className="tm-many">{now.cores.map((_, i) => <Graph key={i} small title={`${i}`} series={[line("Занято", (t) => t.cores[i])]} top={100} format={percent} />)}</div>}
        <Facts facts={facts} />
      </>
    );
  }
  if (id === "memory") {
    const m = now.memory;
    if (linux) return <Graph title={name} series={[line("Занято", (t) => t.memory.used)]} top={100} format={percent} />;
    const pieces: [string, number][] = m.free === null ? [] : [["Занято", m.used], ["Изменено", m.modified ?? 0], ["В запасе", m.standby ?? 0], ["Свободно", m.free]];
    return (
      <>
        <Graph title={name} series={[line("Занято", (t) => t.memory.used)]} top={m.total} format={bytes} />
        {pieces.length > 0 && (
          <div className="tm-pieces">
            <div>{pieces.map(([title, size]) => <i key={title} title={`${title}: ${bytes(size)}`} style={{ flexGrow: size }} />)}</div>
            <ul>{pieces.map(([title, size]) => <li key={title}><i />{title} <strong>{bytes(size)}</strong></li>)}</ul>
          </div>
        )}
        <Facts facts={[
          { name: "Сжато", value: bytes(m.compressed) },
          { name: "Выделено", value: `${bytes(m.committed)} из ${bytes(m.limit)}` },
          { name: "Файл подкачки", value: `${bytes(m.pageFile[0])} из ${bytes(m.pageFile[1])}` },
          { name: "В кэше", value: bytes(m.cached) },
          { name: "Выгружаемый пул", value: bytes(m.paged) },
          { name: "Невыгружаемый пул", value: bytes(m.fixed) },
        ]} />
      </>
    );
  }
  const disk = now.disks.find((d) => d.part === id);
  if (disk) {
    const of = (t: Totals) => t.disks.find((d) => d.part === id);
    const lines = [line("Чтение", (t) => of(t)?.read), line("Запись", (t) => of(t)?.write, true)];
    return (
      <>
        <Graph title="Занят" series={[line("Занят", (t) => of(t)?.busy)]} top={100} format={percent} />
        <Graph title="Скорость" series={lines} top={topOf(...lines.map((l) => l.values))} format={rate} />
        <Facts facts={[{ name: "Время ответа", value: `${disk.wait.toFixed(1).replace(".", ",")} мс` }, { name: "Очередь", value: String(disk.queue) }]} />
      </>
    );
  }
  const net = now.nets.find((n) => n.part === id);
  if (net) {
    const of = (t: Totals) => t.nets.find((n) => n.part === id);
    const lines = [line("Приём", (t) => of(t)?.down), line("Отдача", (t) => of(t)?.up, true)];
    return (
      <>
        <Graph title={net.name} series={lines} top={topOf(...lines.map((l) => l.values))} format={rate} />
        {!linux && <Facts facts={[{ name: "Принято", value: bytes(net.received) }, { name: "Отдано", value: bytes(net.sent) }]} />}
      </>
    );
  }
  const card = now.cards.find((c) => c.part === id);
  if (card) {
    const of = (t: Totals) => t.cards.find((c) => c.part === id);
    const lines = [line("Своя", (t) => of(t)?.own), line("Общая", (t) => of(t)?.shared, true)];
    return (
      <>
        <Graph title="Занята" series={[line("Занята", (t) => of(t)?.busy)]} top={100} format={percent} />
        <div className="tm-many">
          {card.engines.map(([engine]) => <Graph key={engine} small title={engine} series={[line("Занято", (t) => of(t)?.engines.find((e) => e[0] === engine)?.[1])]} top={100} format={percent} />)}
        </div>
        <Graph title="Память видеокарты" series={lines} top={topOf(...lines.map((l) => l.values))} format={bytes} />
        <Facts facts={[
          ...(card.celsius !== null ? [{ name: "Температура", value: `${card.celsius} °C` }] : []),
          ...(card.fan !== null ? [{ name: "Вентилятор", value: `${card.fan} об/мин` }] : []),
          ...(card.power !== null ? [{ name: "Мощность", value: percent(card.power) }] : []),
        ]} />
      </>
    );
  }
  return <Graph title={name} series={[line("Занята", (t) => t.gpu)]} top={100} format={percent} />;
}
