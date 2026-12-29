import { Activity, Bell, ClipboardList, CloudSun, Hourglass, House, MessageCircle, NotebookPen, RefreshCw, SlidersHorizontal, Smartphone, Type } from "lucide-react";
import { linux } from "../platform";

/** Вкладки раскрытого острова. */
const ALL = [
  { id: "home", label: "Главная", icon: House },
  { id: "clipboard", label: "Буфер", icon: ClipboardList },
  { id: "shelf", label: "Телефон", icon: Smartphone },
  { id: "text", label: "Текст", icon: Type },
  { id: "chat", label: "Чат", icon: MessageCircle },
  { id: "note", label: "Заметка", icon: NotebookPen },
  { id: "weather", label: "Погода", icon: CloudSun },
  { id: "notices", label: "Уведомления", icon: Bell },
  { id: "time", label: "Время", icon: Hourglass },
  { id: "tasks", label: "Диспетчер", icon: Activity },
  { id: "convert", label: "Файлы", icon: RefreshCw },
  { id: "controls", label: "Управление", icon: SlidersHorizontal },
] as const;

/** Уведомления других программ в Linux прочитать нечем. */
export const TABS = ALL.filter((t) => !linux || t.id !== "notices");
