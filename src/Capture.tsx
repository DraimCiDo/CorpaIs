import { tr, localizeLabels } from "./islandI18n";
// Окно поверх замороженного кадра: выделение с разметкой, пипетка и чтение QR.
import { PointerEvent, useCallback, useEffect, useRef, useState } from "react";
import { ArrowUpRight, Check, Droplets, Highlighter, Pencil, Square, Type, Undo2, X } from "lucide-react";
import jsQR from "jsqr";
import { CaptureMode, call, recognizeText, saveCapture } from "./bridge";
import { hex } from "./format";
import "./capture.css";

type Point = { x: number; y: number };
type Box = { x: number; y: number; width: number; height: number };
type Tool = "arrow" | "pencil" | "box" | "marker" | "text" | "blur";
type Shape = { tool: Tool; from: Point; to: Point; color: string; text?: string; points?: Point[] };

const TOOLS = [
  localizeLabels(["arrow", "Стрелка", ArrowUpRight], [[1,"Стрелка","Arrow"]]),
  localizeLabels(["pencil", "Карандаш", Pencil], [[1,"Карандаш","Pencil"]]),
  localizeLabels(["box", "Рамка", Square], [[1,"Рамка","Rectangle"]]),
  localizeLabels(["marker", "Маркер", Highlighter], [[1,"Маркер","Highlighter"]]),
  localizeLabels(["text", "Текст", Type], [[1,"Текст","Text"]]),
  localizeLabels(["blur", "Размытие", Droplets], [[1,"Размытие","Blur"]]),
] as const;
const COLORS = ["#ff453a", "#ffd60a", "#32d74b", "#0a84ff", "#ffffff", "#000000"];

const box = (a: Point, b: Point): Box => ({
  x: Math.min(a.x, b.x),
  y: Math.min(a.y, b.y),
  width: Math.abs(a.x - b.x),
  height: Math.abs(a.y - b.y),
});

function draw(ctx: CanvasRenderingContext2D, image: CanvasImageSource, shape: Shape, scale: number) {
  const { tool, from, to, color } = shape;
  const area = box(from, to);
  ctx.save();
  ctx.strokeStyle = ctx.fillStyle = color;
  ctx.lineWidth = 3 * scale;
  ctx.lineCap = ctx.lineJoin = "round";

  if (tool === "pencil") {
    ctx.beginPath();
    ctx.moveTo(from.x, from.y);
    for (const p of shape.points ?? [to]) ctx.lineTo(p.x, p.y);
    ctx.stroke();
  } else if (tool === "box") {
    ctx.strokeRect(area.x, area.y, area.width, area.height);
  } else if (tool === "marker") {
    ctx.globalAlpha = 0.4;
    ctx.fillRect(area.x, area.y, area.width, area.height);
  } else if (tool === "arrow") {
    const angle = Math.atan2(to.y - from.y, to.x - from.x);
    const head = 16 * scale;
    ctx.beginPath();
    ctx.moveTo(from.x, from.y);
    ctx.lineTo(to.x, to.y);
    for (const side of [-0.45, 0.45]) {
      ctx.moveTo(to.x, to.y);
      ctx.lineTo(to.x - head * Math.cos(angle + side), to.y - head * Math.sin(angle + side));
    }
    ctx.stroke();
  } else if (tool === "text") {
    ctx.font = `600 ${20 * scale}px "Segoe UI", sans-serif`;
    ctx.textBaseline = "top";
    ctx.fillText(shape.text ?? "", from.x, from.y);
  } else if (area.width >= 1 && area.height >= 1) {
    // Крупные квадраты вместо букв: по ним исходный текст не прочитать.
    const cell = 14 * scale;
    const small = document.createElement("canvas");
    small.width = Math.max(1, Math.round(area.width / cell));
    small.height = Math.max(1, Math.round(area.height / cell));
    small.getContext("2d")!.drawImage(image, area.x, area.y, area.width, area.height, 0, 0, small.width, small.height);
    ctx.imageSmoothingEnabled = false;
    ctx.drawImage(small, area.x, area.y, area.width, area.height);
  }
  ctx.restore();
}

export function Capture() {
  const canvas = useRef<HTMLCanvasElement>(null);
  const loupe = useRef<HTMLCanvasElement>(null);
  const [mode, setMode] = useState<CaptureMode | null>(null);
  const [image, setImage] = useState<ImageBitmap | null>(null);
  const [selection, setSelection] = useState<Box | null>(null);
  const [shapes, setShapes] = useState<Shape[]>([]);
  const [draft, setDraft] = useState<Shape | null>(null);
  const [tool, setTool] = useState<Tool>("arrow");
  const [color, setColor] = useState(COLORS[0]);
  const [pointer, setPointer] = useState<{ x: number; y: number; hex: string } | null>(null);
  const [typing, setTyping] = useState<Point | null>(null);
  const [message, setMessage] = useState("");
  const start = useRef<Point | null>(null);
  const markup = useRef(true);
  const [quick, setQuick] = useState<Box | null>(null);
  useEffect(() => void call("settings_get").then((s) => (markup.current = s.shotMarkup)), []);

  const cancel = useCallback(() => void call("capture_close", { result: null }), []);

  useEffect(() => {
    void (async () => {
      const next = await call("capture_mode");
      const bitmap = await createImageBitmap(new Blob([await call("capture_frame")], { type: "image/png" }));
      setImage(bitmap);
      setMode(next);
      if (next === "edit") setSelection({ x: 0, y: 0, width: bitmap.width, height: bitmap.height });
    })().catch((e) => setMessage(String(e)));
  }, []);

  // Пикселей кадра на один пиксель страницы.
  const scale = image ? image.width / window.innerWidth : 1;
  const at = (e: { clientX: number; clientY: number }): Point => ({
    x: Math.round((e.clientX * (image?.width ?? 0)) / window.innerWidth),
    y: Math.round((e.clientY * (image?.height ?? 0)) / window.innerHeight),
  });

  useEffect(() => {
    const target = canvas.current;
    if (!target || !image) return;
    target.width = image.width;
    target.height = image.height;
    const ctx = target.getContext("2d", { willReadFrequently: true })!;
    ctx.drawImage(image, 0, 0);
    [...shapes, ...(draft ? [draft] : [])].forEach((s) => draw(ctx, image, s, scale));
  }, [image, shapes, draft, scale]);

  const save = useCallback(async () => {
    if (!canvas.current || !selection) return;
    const out = document.createElement("canvas");
    out.width = selection.width;
    out.height = selection.height;
    out.getContext("2d")!.drawImage(canvas.current, selection.x, selection.y, selection.width, selection.height, 0, 0, out.width, out.height);
    const blob = await new Promise<Blob | null>((resolve) => out.toBlob(resolve, "image/png"));
    if (!blob) return setMessage(tr("Не удалось сохранить", "Could not save"));
    await saveCapture(new Uint8Array(await blob.arrayBuffer())).catch((e) => setMessage(String(e)));
  }, [selection]);

  useEffect(() => {
    if (quick && selection === quick) void save();
  }, [quick, selection, save]);

  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") cancel();
      else if (typing) return;
      else if (e.key === "Enter" || (e.ctrlKey && (e.code === "KeyC" || e.code === "KeyS"))) {
        e.preventDefault();
        void save();
      } else if (e.ctrlKey && e.code === "KeyZ") setShapes((s) => s.slice(0, -1));
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [save, cancel, typing]);

  const readQr = (area: Box) => {
    const data = canvas.current!.getContext("2d")!.getImageData(area.x, area.y, area.width, area.height);
    const code = jsQR(data.data, data.width, data.height);
    if (code?.data) void call("capture_close", { result: ["qr", code.data] });
    else {
      setSelection(null);
      setMessage(tr("QR-код не найден. Выделите его или нажмите Esc", "QR code not found. Select it or press Esc"));
    }
  };

  const readText = async (area: Box) => {
    // Мелкий текст распознаётся заметно лучше, если картинку увеличить.
    const zoom = Math.max(area.width, area.height) * 2 <= 4000 ? 2 : 1;
    const out = document.createElement("canvas");
    out.width = area.width * zoom;
    out.height = area.height * zoom;
    out.getContext("2d")!.drawImage(canvas.current!, area.x, area.y, area.width, area.height, 0, 0, out.width, out.height);
    const blob = await new Promise<Blob | null>((resolve) => out.toBlob(resolve, "image/png"));
    setMessage(tr("Распознаю…", "Recognizing…"));
    try {
      const text = await recognizeText(new Uint8Array(await blob!.arrayBuffer()));
      if (text.trim()) await call("capture_close", { result: ["ocr", text] });
      else {
        setSelection(null);
        setMessage(tr("Текст не найден. Выделите другую область или нажмите Esc", "No text found. Select another area or press Esc"));
      }
    } catch (error) {
      setSelection(null);
      setMessage(String(error));
    }
  };

  const down = (e: PointerEvent) => {
    if (e.button === 2) return cancel();
    if (!image || e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    const point = at(e);
    if (mode === "color") {
      if (pointer) void call("capture_close", { result: ["color", pointer.hex] });
      return;
    }
    start.current = point;
    if (selection && (mode === "shot" || mode === "edit")) {
      if (tool === "text") {
        start.current = null;
        setTyping(point);
      } else setDraft({ tool, from: point, to: point, color });
    }
  };

  const move = (e: PointerEvent) => {
    if (!image || !canvas.current) return;
    const point = at(e);
    if (mode === "color") {
      const [r, g, b] = canvas.current.getContext("2d")!.getImageData(point.x, point.y, 1, 1).data;
      setPointer({ x: e.clientX, y: e.clientY, hex: hex(r, g, b) });
      const zoom = loupe.current?.getContext("2d");
      if (zoom) {
        zoom.imageSmoothingEnabled = false;
        zoom.drawImage(image, point.x - 5, point.y - 5, 11, 11, 0, 0, 110, 110);
        zoom.strokeStyle = "#fff";
        zoom.strokeRect(50, 50, 10, 10);
      }
      return;
    }
    if (!start.current) return;
    if (draft) setDraft({ ...draft, to: point, points: draft.tool === "pencil" ? [...(draft.points ?? []), point] : undefined });
    else setSelection(box(start.current, point));
  };

  const up = (e: PointerEvent) => {
    const from = start.current;
    start.current = null;
    if (!from || !image) return;
    if (draft) {
      // Конец берётся из точки отпускания; щелчок без движения фигуры не даёт.
      const to = at(e);
      // Карандашный росчерк может вернуться в начало: ему важна длина пути.
      if ((draft.points?.length ?? 0) > 2 || Math.hypot(to.x - from.x, to.y - from.y) >= 5) setShapes((s) => [...s, { ...draft, to }]);
      setDraft(null);
      return;
    }
    const area = box(from, at(e));
    const tiny = area.width < 5 || area.height < 5;
    const whole = { x: 0, y: 0, width: image.width, height: image.height };
    if (mode === "qr") return readQr(tiny ? whole : area);
    setSelection(tiny ? null : area);
    if (mode === "ocr" && !tiny) void readText(area);
    // Быстрый режим: снимок уходит сразу после выделения.
    if (mode === "shot" && !tiny && !markup.current) setQuick(area);
  };

  const css = (b: Box) => ({
    left: b.x / scale,
    top: b.y / scale,
    width: b.width / scale,
    height: b.height / scale,
  });
  const marking = selection && (mode === "shot" || mode === "edit") && !start.current;
  const hint =
    message ||
    (mode === "color" ? tr("Щёлкните по нужному цвету · Esc — отмена", "Click a color · Esc to cancel")
      : mode === "qr" ? tr("Выделите QR-код или щёлкните по экрану · Esc — отмена", "Select the QR code or click the screen · Esc to cancel")
      : mode === "ocr" && !selection ? tr("Выделите текст · Esc — отмена", "Select text · Esc to cancel")
      : !selection ? tr("Выделите область · Esc — отмена", "Select an area · Esc to cancel") : "");

  return (
    <div className="capture" onContextMenu={(e) => e.preventDefault()}>
      <canvas ref={canvas} onPointerDown={down} onPointerMove={move} onPointerUp={up} />
      {mode !== "color" && (selection ? <div className="selection" style={css(selection)} /> : <div className="veil" />)}
      {hint && <p className="capture-hint">{hint}</p>}

      <div className="loupe" hidden={!pointer} style={pointer ? { left: Math.min(pointer.x + 20, window.innerWidth - 130), top: Math.min(pointer.y + 20, window.innerHeight - 160) } : undefined}>
        <canvas ref={loupe} width={110} height={110} />
        <span>{pointer?.hex}</span>
      </div>

      {typing && (
        <input
          autoFocus
          className="capture-text"
          style={{ left: typing.x / scale, top: typing.y / scale, color }}
          onBlur={(e) => {
            const text = e.target.value.trim();
            if (text) setShapes((s) => [...s, { tool: "text", from: typing, to: typing, color, text }]);
            setTyping(null);
          }}
          onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
        />
      )}

      {marking && (
        <div
          className="capture-bar"
          style={{
            left: Math.max(8, Math.min(selection.x / scale, window.innerWidth - 480)),
            top: Math.min((selection.y + selection.height) / scale + 8, window.innerHeight - 52),
          }}
        >
          {TOOLS.map(([id, label, Icon]) => (
            <button key={id} title={label} aria-pressed={tool === id} onClick={() => setTool(id)}>
              <Icon size={17} />
            </button>
          ))}
          {COLORS.map((c) => (
            <button key={c} className="dot" style={{ background: c }} title={c} aria-pressed={color === c} onClick={() => setColor(c)} />
          ))}
          <button title={tr("Отменить (Ctrl+Z)", "Undo (Ctrl+Z)")} disabled={!shapes.length} onClick={() => setShapes((s) => s.slice(0, -1))}>
            <Undo2 size={17} />
          </button>
          <button title={tr("Отмена (Esc)", "Cancel (Esc)")} onClick={cancel}>
            <X size={17} />
          </button>
          <button className="done" title={tr("В буфер и в папку (Enter)", "Copy and save (Enter)")} onClick={() => void save()}>
            <Check size={17} />
          </button>
        </div>
      )}
    </div>
  );
}
