// Место под сайт ИИ. Сам сайт — отдельное окно, которое Rust кладёт точно сюда.
import { useEffect, useRef } from "react";
import { call } from "../bridge";
import type { Source } from "../sites";

type Props = { site: Exclude<Source, "own">; active: boolean; onError: (message: string) => void };

export function SiteView({ site, active, onError }: Props) {
  const place = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!active) return;
    let timer = 0;
    const show = () => {
      const box = place.current?.getBoundingClientRect();
      if (!box || box.width < 40) return;
      const scale = window.devicePixelRatio;
      call("site_show", {
        site,
        x: Math.round(box.left * scale),
        y: Math.round(box.top * scale),
        width: Math.round(box.width * scale),
        height: Math.round(box.height * scale),
      }).catch((e) => onError(String(e)));
    };
    // Сначала остров должен доехать до своего размера.
    const later = () => {
      clearTimeout(timer);
      timer = window.setTimeout(show, 320);
    };
    later();
    window.addEventListener("resize", later);
    return () => {
      clearTimeout(timer);
      window.removeEventListener("resize", later);
      void call("site_hide");
    };
  }, [site, active]);

  return (
    <div className="site-place" ref={place}>
      <p className="dim">Открываю сайт…</p>
    </div>
  );
}
