// Снег по всему экрану: отдельное прозрачное окно, клики проходят сквозь него.
import { useEffect, useRef } from "react";
import { useSettings } from "./settings";

export function ScreenSnow() {
  const canvas = useRef<HTMLCanvasElement>(null);
  const { settings } = useSettings();

  useEffect(() => {
    const target = canvas.current!;
    const ctx = target.getContext("2d")!;
    const count = Math.round(120 * (settings.snowDensity / 100));
    const flakes = Array.from({ length: count }, () => ({
      x: Math.random(),
      y: Math.random(),
      size: 1 + Math.random() * 2.5,
      drift: Math.random() * Math.PI * 2,
    }));
    let last = 0;
    let frame = 0;
    const draw = (now: number) => {
      frame = requestAnimationFrame(draw);
      // 30 кадров в секунду достаточно для снега.
      if (now - last < 33) return;
      const dt = Math.min(now - last, 100) / 1000;
      last = now;
      if (target.width !== window.innerWidth || target.height !== window.innerHeight) {
        target.width = window.innerWidth;
        target.height = window.innerHeight;
      }
      ctx.clearRect(0, 0, target.width, target.height);
      ctx.fillStyle = "rgba(255,255,255,0.85)";
      for (const f of flakes) {
        f.y = (f.y + (dt * (20 + f.size * 12)) / target.height) % 1;
        f.drift += dt;
        const x = f.x * target.width + Math.sin(f.drift) * 18;
        ctx.beginPath();
        ctx.arc(x, f.y * target.height, f.size, 0, Math.PI * 2);
        ctx.fill();
      }
    };
    frame = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(frame);
  }, [settings.snowDensity]);

  return <canvas ref={canvas} style={{ position: "fixed", inset: 0 }} />;
}
