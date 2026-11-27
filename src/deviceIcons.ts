// Значок и подпись по виду устройства.
import { Bluetooth, Camera, Gamepad2, HardDrive, Headphones, Keyboard, LucideIcon, Mic, Monitor, Mouse, Printer, Smartphone, Usb, Volume2 } from "lucide-react";

export const DEVICE_ICONS: Record<string, LucideIcon> = {
  mouse: Mouse,
  keyboard: Keyboard,
  headphones: Headphones,
  speaker: Volume2,
  microphone: Mic,
  camera: Camera,
  gamepad: Gamepad2,
  phone: Smartphone,
  monitor: Monitor,
  printer: Printer,
  storage: HardDrive,
  other: Usb,
};

export const deviceIcon = (kind: string): LucideIcon => DEVICE_ICONS[kind] ?? Bluetooth;
