import { tr } from "../islandI18n";
import { Activity, Bell, ClipboardList, CloudSun, Hourglass, House, MessageCircle, NotebookPen, RefreshCw, SlidersHorizontal, Smartphone, Type } from "lucide-react";
import { linux } from "../platform";

/** Вкладки раскрытого острова. */
const ALL = [
  { id: "home", get label() { return tr("Главная", "Home"); }, icon: House },
  { id: "clipboard", get label() { return tr("Буфер", "Clipboard"); }, icon: ClipboardList },
  { id: "shelf", get label() { return tr("Телефон", "Phone"); }, icon: Smartphone },
  { id: "text", get label() { return tr("Текст", "Text"); }, icon: Type },
  { id: "chat", get label() { return tr("Чат", "Chat"); }, icon: MessageCircle },
  { id: "note", get label() { return tr("Заметка", "Note"); }, icon: NotebookPen },
  { id: "weather", get label() { return tr("Погода", "Weather"); }, icon: CloudSun },
  { id: "notices", get label() { return tr("Уведомления", "Notifications"); }, icon: Bell },
  { id: "time", get label() { return tr("Время", "Time"); }, icon: Hourglass },
  { id: "tasks", get label() { return tr("Диспетчер", "Task Manager"); }, icon: Activity },
  { id: "convert", get label() { return tr("Файлы", "Files"); }, icon: RefreshCw },
  { id: "controls", get label() { return tr("Управление", "Controls"); }, icon: SlidersHorizontal },
] as const;

/** Уведомления других программ в Linux прочитать нечем. */
export const TABS = ALL.filter((t) => !linux || t.id !== "notices");
