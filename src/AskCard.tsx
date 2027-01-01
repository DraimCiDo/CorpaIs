import { tr } from "./islandI18n";
// ИИ-агент ждёт разрешения или ответа. Без ответа он спросит сам в своём окне.
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { Bot, Check, MessageCircleQuestion, SquareTerminal, X } from "lucide-react";
import { answersReply, askTitle, isCommand } from "./agents";
import type { Ask, AskReply } from "./bridge";

export const ASK_WIDTH = 556;
/** Карточка появляется сама: щелчок, предназначенный окну под ней, не должен стать ответом. */
const GUARD = 600;

type Props = {
  ask: Ask;
  /** Сколько ещё запросов ждёт за этим. */
  more: number;
  onAnswer: (ask: Ask, reply: AskReply) => void;
  onHeight: (height: number) => void;
};

export function AskCard({ ask, more, onAnswer, onHeight }: Props) {
  const card = useRef<HTMLElement>(null);
  const [ready, setReady] = useState(false);
  const [step, setStep] = useState(0);
  const [chosen, setChosen] = useState<number[][]>([]);

  useEffect(() => {
    const timer = setTimeout(() => setReady(true), GUARD);
    return () => clearTimeout(timer);
  }, []);
  useLayoutEffect(() => {
    const element = card.current!;
    const measure = () => onHeight(element.offsetHeight);
    measure();
    const watcher = new ResizeObserver(measure);
    watcher.observe(element);
    return () => watcher.disconnect();
  }, [onHeight]);

  const { questions } = ask;
  const question = questions[step];
  const marked = chosen[step] ?? [];
  const last = step === questions.length - 1;

  const proceed = (picked: number[]) => {
    const next = [...chosen];
    next[step] = picked;
    setChosen(next);
    if (!last) return setStep(step + 1);
    const reply = answersReply(questions, next);
    if (reply) onAnswer(ask, reply);
  };
  const pick = (n: number) => {
    if (!question.multiple) return proceed([n]);
    const next = [...chosen];
    next[step] = marked.includes(n) ? marked.filter((m) => m !== n) : [...marked, n].sort((a, b) => a - b);
    setChosen(next);
  };

  const terminal = (
    <button className="ask-terminal" disabled={!ready} onClick={() => onAnswer(ask, { choice: "terminal" })}>
      <SquareTerminal size={14} /> {tr("В терминале", "In terminal")}
    </button>
  );
  const Icon = question ? MessageCircleQuestion : Bot;

  return (
    <section ref={card} className="ask" style={{ width: ASK_WIDTH }} role="alertdialog" aria-label={askTitle(ask)}>
      <header>
        <span className="alert-icon"><Icon size={20} /></span>
        <span className="body-text">
          <span className="line">
            <strong>{askTitle(ask)}</strong>
            <span className="dim"> {ask.project}{more > 0 && tr(` · ещё ${more}`, ` · ${more} more`)}</span>
          </span>
          {ask.reason && <span className="line dim">{ask.reason}</span>}
        </span>
        {question ? terminal : (
          <>
            <button className="ask-round" title={tr("Запретить", "Deny")} aria-label={tr("Запретить", "Deny")} disabled={!ready} onClick={() => onAnswer(ask, { choice: "deny" })}>
              <X size={18} />
            </button>
            <button
              className="ask-round is-yes"
              title={ask.cut ? tr("Показано не полностью: разрешите в терминале", "Not shown in full: approve in the terminal") : tr("Разрешить один раз", "Allow once")}
              aria-label={tr("Разрешить", "Allow")}
              disabled={!ready || ask.cut}
              onClick={() => onAnswer(ask, { choice: "allow" })}
            >
              <Check size={19} />
            </button>
          </>
        )}
      </header>

      {question ? (
        <>
          <p className="ask-question">
            {question.text}
            {questions.length > 1 && <span className="dim"> {step + 1} {tr("из", "of")} {questions.length}</span>}
          </p>
          <div className="ask-options" role={question.multiple ? "group" : undefined}>
            {question.options.map(({ label, description }, n) => (
              <button
                key={n}
                className={marked.includes(n) ? "is-marked" : undefined}
                aria-pressed={question.multiple ? marked.includes(n) : undefined}
                disabled={!ready}
                onClick={() => pick(n)}
              >
                <strong>{label}</strong>
                <span className="dim">{description}</span>
                {marked.includes(n) && <Check size={15} />}
              </button>
            ))}
          </div>
          {(question.multiple || step > 0) && (
            <div className="ask-steps">
              {step > 0 && <button onClick={() => setStep(step - 1)}>{tr("Назад", "Back")}</button>}
              {question.multiple && (
                <button className="is-main" disabled={!ready || !marked.length} onClick={() => proceed(marked)}>
                  {last ? tr("Ответить", "Reply") : tr("Дальше", "Next")}
                </button>
              )}
            </div>
          )}
        </>
      ) : (
        <div className="ask-what">
          <pre tabIndex={0}>
            {isCommand(ask.tool) && <span className="dim">$ </span>}
            {isCommand(ask.tool) ? ask.detail : ask.detail.split("\n").map((line, i) => (
              <span key={i} className={/^\+ /.test(line) ? "is-added" : /^- /.test(line) ? "is-removed" : undefined}>{line}{"\n"}</span>
            ))}
            {ask.cut && <span className="ask-cut">{"\n"}{tr("…показано не полностью", "…not shown in full")}</span>}
          </pre>
          {terminal}
        </div>
      )}
      <span className="ask-left" style={{ animationDuration: `${ask.patience}s`, animationDelay: `${startedAgo(ask)}s` }} />
    </section>
  );
}

/** Имя запроса начинается со времени в наносекундах: полоска верна и после смены карточек. */
function startedAgo({ id }: Ask): number {
  const at = Number(id.split("-")[0].slice(0, -6));
  return Number.isFinite(at) && at > 0 ? Math.min(0, (at - Date.now()) / 1000) : 0;
}
