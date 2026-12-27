import { ClipboardList, CloudSun, House, MessageCircle, NotebookPen, SlidersHorizontal, Smartphone, Type } from "lucide-react";

/** Вкладки раскрытого острова. */
export const TABS = [
  { id: "home", label: "Главная", icon: House },
  { id: "clipboard", label: "Буфер", icon: ClipboardList },
  { id: "shelf", label: "Телефон", icon: Smartphone },
  { id: "text", label: "Текст", icon: Type },
  { id: "chat", label: "Чат", icon: MessageCircle },
  { id: "note", label: "Заметка", icon: NotebookPen },
  { id: "weather", label: "Погода", icon: CloudSun },
  { id: "controls", label: "Управление", icon: SlidersHorizontal },
] as const;
