import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import { createPortal } from "react-dom";
import { Check, ChevronDown } from "lucide-react";
import { placeList, type Place } from "./place";

type Props = {
  label: string;
  value: string;
  options: readonly (readonly [string, string])[];
  onChange: (value: string) => void;
  className?: string;
  title?: string;
  enabled?: boolean;
};

/**
 * Выпадающий список в виде самой программы: системный `<select>` рисует Windows.
 * Список не выходит за край острова (`data-popup-bounds`), иначе щелчок ушёл бы сквозь окно.
 */
export default function Select({ label, value, options, onChange, className, title, enabled = true }: Props) {
  const anchor = useRef<HTMLButtonElement>(null);
  const list = useRef<HTMLUListElement>(null);
  const [expanded, setOpen] = useState(false);
  const open = enabled && expanded;
  const [at, setAt] = useState<Place | null>(null);
  const [active, setActive] = useState(0);
  const chosen = options.findIndex(([id]) => id === value);

  useLayoutEffect(() => {
    if (!enabled) setOpen(false);
  }, [enabled]);

  const show = () => {
    setActive(Math.max(0, chosen));
    setAt(null);
    setOpen(true);
  };
  const pick = (id: string) => {
    setOpen(false);
    if (id !== value) onChange(id);
  };

  useLayoutEffect(() => {
    if (!open || !anchor.current || !list.current) return;
    const bounds = anchor.current.closest("[data-popup-bounds]")?.getBoundingClientRect()
      ?? { left: 0, top: 0, right: window.innerWidth, bottom: window.innerHeight };
    setAt(placeList(anchor.current.getBoundingClientRect(), { width: list.current.scrollWidth, height: list.current.scrollHeight }, bounds));
  }, [open, options.length]);

  useLayoutEffect(() => {
    if (open && at) list.current?.children[active]?.scrollIntoView({ block: "nearest" });
  }, [open, at, active]);

  useEffect(() => {
    if (!open) return;
    const outside = (e: Event) => {
      const target = e.target as Node;
      if (!list.current?.contains(target) && !anchor.current?.contains(target)) setOpen(false);
    };
    const gone = () => setOpen(false);
    document.addEventListener("pointerdown", outside, true);
    document.addEventListener("scroll", outside, true);
    window.addEventListener("blur", gone);
    window.addEventListener("resize", gone);
    return () => {
      document.removeEventListener("pointerdown", outside, true);
      document.removeEventListener("scroll", outside, true);
      window.removeEventListener("blur", gone);
      window.removeEventListener("resize", gone);
    };
  }, [open]);

  const keys = (e: KeyboardEvent) => {
    if (!open) {
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        show();
      }
      return;
    }
    if (e.key === "Escape" || e.key === "Tab") {
      setOpen(false);
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      setActive((i) => (i + (e.key === "ArrowDown" ? 1 : options.length - 1)) % options.length);
    } else if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      if (options[active]) pick(options[active][0]);
    }
  };

  return (
    <>
      <button
        ref={anchor}
        type="button"
        className={className ? `select ${className}` : "select"}
        aria-label={label}
        disabled={!enabled}
        aria-haspopup="listbox"
        aria-expanded={open}
        title={open ? undefined : title}
        onClick={() => (open ? setOpen(false) : show())}
        onKeyDown={keys}
      >
        <span>{options[chosen]?.[1] ?? ""}</span>
        <ChevronDown size={12} />
      </button>
      {open && createPortal(
        <ul
          ref={list}
          className="select-list"
          role="listbox"
          aria-label={label}
          // Через портал события всплывают к карточке: колесо там меняет громкость.
          onClick={(e) => e.stopPropagation()}
          onWheel={(e) => e.stopPropagation()}
          style={at ? { left: at.left, top: at.top, width: at.width, maxHeight: at.maxHeight } : { visibility: "hidden", left: 0, top: 0 }}
        >
          {options.map(([id, name], i) => (
            <li
              key={id}
              role="option"
              aria-selected={id === value}
              className={i === active ? "is-active" : undefined}
              onPointerEnter={(e) => {
                setActive(i);
                // Подсказка нужна только обрезанному названию: иначе она закрывает список.
                const text = e.currentTarget.firstElementChild!;
                e.currentTarget.title = text.scrollWidth > text.clientWidth ? name : "";
              }}
              onClick={() => pick(id)}
            >
              <span>{name}</span>
              {id === value && <Check size={13} />}
            </li>
          ))}
        </ul>,
        document.body,
      )}
    </>
  );
}
