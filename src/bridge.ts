// Связь с Rust. В обычном браузере (npm run dev) вместо системы отвечают примеры из mock.ts,
// чтобы интерфейс можно было смотреть без сборки приложения.
import { invoke } from "@tauri-apps/api/core";
import { emit, listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { answers, mock } from "./mock";
import type { TorrentDownload } from "./downloads";
import type { Settings } from "./settings";
import type { Front } from "./behavior";
import type { Day } from "./screenTime";
import type { ServiceId } from "./services";
import type { DockState, TaskTarget, Pin } from "./dock/groups";
import type { PinScope, PinOperation } from "./dock/pinModel";
import type * as Manager from "./taskmgr/model";
import type * as Past from "./taskmgr/history";
import type * as Explorer from "./files/model";
import type { Same } from "./files/groups";
import type * as Pairs from "./files/pairs";
import type * as Glass from "./glass";
import type * as Transfers from "./files/transfer";
import type { SpaceMap } from "./files/treemap";

export const inTauri = "__TAURI_INTERNALS__" in window;

/** Положение курсора в логических пикселях относительно окна. */
export type Cursor = { x: number; y: number };
export type Rect = { x: number; y: number; width: number; height: number };
export type DockViewport = { width: number; height: number; scale: number };
export type Battery = { percent: number; charging: boolean };
export type Clip = {
  id: number;
  text: string | null;
  preview: string | null;
  source: string;
  created: number;
  pinned: boolean;
};
export type Track = {
  key: string;
  source: string;
  title: string;
  artist: string;
  playing: boolean;
  position: number;
  duration: number;
  art: string | null;
};
export type Volume = { level: number; muted: boolean; device: string };
export type Shortcut = { name: string; target: string; icon: string | null };
export type FileInfo = { path: string; name: string; exists: boolean; size: number; icon: string | null };
export type Reel = { duration: number; strip: string | null };
/** Что сообщает ReplayLite; `null` — он не запущен. */
export type ReplayState = {
  recording: boolean;
  waiting: boolean;
  busy: boolean;
  canSave: boolean;
  game: string | null;
  marks: number;
  length: number;
  status: string;
};
export type Found = { name: string; target: string; game_url?: string };
export type SearchHit = Found & { rank: number };
export type DeepSearchStatus = { supported: boolean; ready: boolean; phase: "off" | "loading" | "building" | "ready" | "error" | "cancelling"; roots: string[]; rows: number; examined: number; skipped: number; partial: boolean; revision: number; error: string | null };
export type Switches = { wifi: boolean | null; bluetooth: boolean | null; network: string; wifiName?: string | null; energySaver?: boolean | null; dark: boolean };
export type Device = { name: string; connected: boolean; battery: number | null };
export type Screen = { name: string; level: number };
export type Load = { cpu: number; memory: number; gpu: number | null; down: number; up: number };
export type Indicators = {
  mic: boolean;
  camera: boolean;
  muted: boolean;
  layout: string;
  caps: boolean;
  desktop: string;
  vpn: string;
};
export type UpdateStatus = { current: string; available: { version: string; notes: string } | null };
export type AudioDevice = { id: string; name: string; default: boolean };
export type Devices = { outputs: AudioDevice[]; inputs: AudioDevice[] };
export type AppVolume = { pid: number; name: string; level: number; muted: boolean };
export type Player = { id: string; name: string };
export type CaptureMode = "shot" | "color" | "qr" | "ocr" | "edit";
export type AiConfig = {
  baseUrl: string;
  model: string;
  speechModel: string;
  /** Пусто — решает остров: свой сервис с распознаванием, иначе этот компьютер. */
  speechEngine: "" | "local" | "service";
  proxy: string;
  speechLanguage: string;
  autoInsert: boolean;
  hasKey: boolean;
};

export type SpeechStatus = { ready: boolean; local: boolean; downloaded: boolean; size: number };

export type AgentId = "claude" | "codex" | "opencode";
export type AgentStatus = { id: AgentId; installed: boolean; state: "off" | "old" | "on"; file: string };
export type Question = { text: string; multiple: boolean; options: { label: string; description: string }[] };
/** ИИ-агент ждёт разрешения или ответа. */
export type Ask = {
  id: string;
  agent: AgentId;
  session: string;
  project: string;
  tool: string;
  reason: string;
  detail: string;
  /** `detail` показан не полностью: разрешить такое с острова нельзя. */
  cut: boolean;
  questions: Question[];
  /** Сколько всего ждём, секунды. */
  patience: number;
};
export type AskReply = { choice: "allow" | "deny" | "terminal" } | { choice: "answers"; answers: string[] };

export type PhoneNotice = { id: number; title: string; text: string; time: number; app: string; source: string };
export type PhoneLink = { installed: boolean; allowed: boolean; notices: PhoneNotice[] };

/** Значок программы рядом с часами. */
export type TrayView = { key: string; legacyKey?: string | null; aliasKey?: string | null; movable: boolean; id: string; tip: string; picture: string | null; promoted: boolean };
/** Ряд своего Alt+Tab. `ratio` 0 — окно свёрнуто. */
export type SwitcherView = { open: boolean; windows: { id: number; title: string; app: string; exe: string; ratio: number }[]; step: number };
export type Recent = { name: string; path: string; time: number };
export type Account = { name: string; picture: string | null; hibernate: boolean; folders: [name: string, target: string][] };

export type AppNotices = { allowed: boolean; list: PhoneNotice[] };
export type Member = { pid: number; name: string };
/** Программа со всеми своими процессами. */
export type Task = { name: string; path: string; cpu: number; memory: number; members: Member[]; vital: boolean; kind: "app" | "background" | "system" | "" };

type Commands = {
  notices: [undefined, AppNotices];
  notices_remove: [{ ids: number[] }, void];
  screen_time: [undefined, Day[]];
  screen_time_clear: [undefined, void];
  task_list: [undefined, Task[]];
  task_end: [{ members: Member[] }, void];
  tm_open: [undefined, void];
  tm_read: [undefined, Manager.View | null];
  tm_about: [undefined, Manager.About];
  tm_details: [{ id: string }, Manager.Details];
  tm_threads: [{ id: string }, Manager.Threads];
  tm_files: [{ id: string }, string[] | null];
  tm_signed: [{ path: string }, string];
  tm_startup: [undefined, Manager.StartupEntry[]];
  tm_services: [undefined, Manager.Service[]];
  tm_tasks: [undefined, Manager.Scheduled[]];
  tm_sockets: [undefined, Manager.Socket[]];
  tm_disks: [undefined, Manager.DiskInfo[]];
  tm_holders: [{ query: string }, { rows: Manager.Holder[]; cut: boolean }];
  tm_pick: [{ folder: boolean }, string | null];
  tm_act: [{ act: Manager.Act }, void];
  tm_windows: [undefined, void];
  instead_now: [undefined, { folders: boolean; tasks: boolean }];
  instead_set: [{ what: "folders" | "tasks"; on: boolean }, void];
  tm_history: [undefined, Past.History];
  tm_history_net: [{ day: number | null }, void];
  tm_history_clear: [undefined, void];
  fx_open: [{ folder: string | null }, void];
  fx_places: [undefined, Explorer.Places];
  fx_list: [{ folder: string }, Explorer.Row[]];
  fx_watch: [{ pane: number; folder: string | null }, void];
  fx_pictures: [{ paths: string[]; size: number }, (string | null)[]];
  fx_peek: [{ path: string }, Explorer.Peek];
  fx_size: [{ paths: string[] }, [bytes: number, files: number]];
  fx_find: [{ typed: string }, void];
  fx_copy: [{ paths: string[]; cut: boolean }, void];
  fx_held: [undefined, { paths: string[]; cut: boolean; number: number }];
  fx_forget: [undefined, void];
  fx_act: [{ id: number; act: Explorer.Act; sure: boolean }, Explorer.Outcome];
  fx_stop: [{ id: number }, void];
  fx_names: [{ names: string[]; pattern: string; taken: string[] }, string[]];
  fx_far_list: [{ folder: string }, Explorer.Answer];
  fx_far: [{ id: number; far: Explorer.Far; sure: boolean }, Explorer.Answer];
  fx_servers: [undefined, Explorer.Server[]];
  fx_server_enter: [{ address: string; user: string | null; password: string | null; keep: boolean }, string];
  fx_server_trust: [{ address: string; print: string }, void];
  fx_server_forget: [{ address: string }, void];
  fx_away: [undefined, Transfers.Table];
  fx_away_send: [{ files: string[] }, void];
  fx_away_get: [{ code: string; into: string }, void];
  fx_away_again: [{ id: string }, void];
  fx_away_forget: [{ id: string }, void];
  fx_away_end: [{ id: number }, void];
  fx_map: [{ id: number; folder: string }, SpaceMap];
  fx_same: [{ id: number; folder: string }, Same];
  fx_tags: [undefined, string[]];
  fx_tag: [{ paths: string[]; tag: string | null }, void];
  fx_pairs: [undefined, Pairs.Couple[]];
  fx_pair_forget: [{ id: string }, void];
  fx_compare: [{ id: number; a: string; b: string }, Pairs.Compared];
  fx_sync: [{ id: number; a: string; b: string; much: "ask" | "go" | "back" }, Pairs.Synced];
  fx_shell: [{ path: string; verb: "properties" | "openas" }, void];
  convert: [{ path: string; to: string }, string];
  convert_pick: [undefined, string[]];
  convert_stop: [undefined, void];
  dock_status: [undefined, { rival: string }];
  dock_state: [undefined, DockState | null];
  dock_region: [{ rects: Rect[]; viewport: DockViewport }, void];
  dock_icon: [{ app: string; exe: string; window: number }, string | null];
  dock_window: [{ id: number; action: "activate" | "minimize" | "close" }, void];
  dock_end_task: [{ targets: TaskTarget[] }, void];
  dock_tray: [undefined, TrayView[]];
  dock_tray_click: [{ id: string; kind: "left" | "right" | "double" }, void];
  dock_tray_place: [{ id: string; key: string; shown: boolean }, void];
  dock_pin: [{ name: string; target: string }, Pin];
  dock_windows_pins: [undefined, Pin[]];
  dock_pins_update: [{ scope: PinScope; operation: PinOperation }, void];
  dock_system: [{ what: "start" | "search" | "desktop" | "network" | "sound" | "clock" | "taskmgr" }, void];
  dock_watch_outside: [{ on: boolean; dragging?: boolean; revision?: number }, void];
  start_toggle: [{ view: "start" | "search"; x: number; inset: number; viewport: DockViewport }, void];
  start_reposition: [{ x: number; inset: number; viewport: DockViewport }, void];
  start_view: [undefined, "start" | "search"];
  start_hidden: [undefined, void];
  recent_files: [undefined, Recent[]];
  account: [undefined, Account];
  wallpaper: [{ known: string }, { key: string; picture: string } | null];
  apps_added: [undefined, Found[]];
  switcher_view: [undefined, SwitcherView];
  pictures_place: [{ places: { id: number; x: number; y: number; width: number; height: number; opacity: number }[]; clip: Rect | null }, void];
  pictures_ratio: [{ ids: number[] }, number[]];
  switcher_mouse: [{ action: "pick" | "close" | "next" | "back" | "cancel"; id: number }, void];
  all_apps: [undefined, Found[]];
  set_hit_area: [{ area: Rect }, void];
  glass_ready: [undefined, boolean];
  glass_set: [{ shapes: Glass.GlassShape[]; fill: boolean }, void];
  set_typing: [{ on: boolean; giveBack: boolean }, void];
  load: [{ name: string }, string | null];
  save: [{ name: string; data: string }, void];
  file_info: [{ paths: string[] }, FileInfo[]];
  find_apps: [{ query: string; limit: number }, SearchHit[]];
  find_files: [{ query: string; limit: number }, SearchHit[]];
  find_deep_files: [{ query: string; limit: number }, SearchHit[]];
  deep_search_status: [undefined, DeepSearchStatus];
  deep_search_build: [{ roots: string[] }, void];
  deep_search_clear: [undefined, void];
  deep_open: [{ target: string; folder: boolean }, void];
  open_target: [{ target: string; admin: boolean }, void];
  reveal: [{ path: string }, void];
  run_console: [{ line: string }, void];
  power_action: [{ action: "shutdown" | "restart" | "cancel" | "lock" | "hibernate" | "signout"; seconds: number }, void];
  beep: [{ sound: string }, void];
  switches: [undefined, Switches];
  set_radio: [{ kind: "wifi" | "bluetooth"; on: boolean }, void];
  set_dark: [{ on: boolean }, void];
  bluetooth_devices: [undefined, Device[]];
  brightness: [undefined, Screen[]];
  set_brightness: [{ index: number | null; level: number }, void];
  load_meter: [undefined, Load];
  sleep_computer: [undefined, void];
  indicators: [undefined, Indicators];
  toggle_mic: [undefined, boolean];
  capture_start: [{ mode: "shot" | "screen" | "color" | "qr" | "ocr" }, void];
  ai_config: [{ service: ServiceId }, AiConfig];
  ai_save: [{ service: ServiceId; config: Omit<AiConfig, "hasKey">; key: string | null }, void];
  ai_remove_key: [{ service: ServiceId }, void];
  ai_models: [{ service: ServiceId }, string[]];
  ai_chat: [{ service: ServiceId; messages: unknown; onText: unknown }, void];
  ai_stop: [undefined, void];
  speech_status: [undefined, SpeechStatus];
  speech_download: [undefined, void];
  speech_cancel: [undefined, void];
  speech_remove: [undefined, void];
  voice_start: [undefined, void];
  voice_stop: [undefined, string];
  voice_cancel: [undefined, void];
  record_start: [undefined, void];
  record_stop: [undefined, string];
  replay_open: [{ path: string }, Reel];
  replay_cut: [{ path: string; from: number; to: number; gif: boolean }, string];
  replay_state: [undefined, ReplayState | null];
  replay_control: [{ action: "save" | "mark" | "start" | "stop" }, void];
  qbit_port: [undefined, number | null];
  qbit_connect: [{ port: number; key: string }, void];
  qbit_forget: [undefined, void];
  qbit_download: [undefined, TorrentDownload | null];
  settings_get: [undefined, Settings];
  settings_save: [{ settings: Settings }, string[]];
  settings_set_language: [{ language: Settings["language"] }, void];
  settings_set_island_enabled: [{ enabled: boolean }, void];
  settings_open: [undefined, void];
  hotkeys_pause: [{ paused: boolean }, void];
  monitors: [undefined, string[]];
  quit: [undefined, void];
  snow_set: [{ on: boolean }, void];
  system_24h: [undefined, boolean];
  front_window: [undefined, Front];
  set_window_visible: [{ on: boolean }, void];
  open_programs: [undefined, string[]];
  set_above_fullscreen: [{ on: boolean }, void];
  next_layout: [undefined, void];
  agent_asks: [undefined, Ask[]];
  agent_reply: [{ id: string; reply: AskReply }, void];
  agent_status: [undefined, AgentStatus[]];
  agent_connect: [{ id: AgentId; on: boolean }, void];
  phone_link: [undefined, PhoneLink];
  phone_link_ask: [undefined, boolean];
  phone_start: [undefined, string];
  phone_stop: [undefined, void];
  phone_status: [undefined, string | null];
  phone_share: [{ paths: string[] }, void];
  update_check: [undefined, UpdateStatus];
  update_install: [undefined, void];
  capture_edit: [{ path: string }, void];
  capture_mode: [undefined, CaptureMode];
  capture_frame: [undefined, ArrayBuffer];
  capture_close: [{ result: [string, string] | null }, void];
  battery: [undefined, Battery | null];
  clips: [{ query: string }, Clip[]];
  clip_use: [{ id: number }, void];
  clip_pin: [{ id: number }, void];
  clip_remove: [{ id: number }, void];
  clip_clear: [undefined, void];
  clipboard_text: [undefined, string];
  copy_text: [{ text: string }, void];
  paste_plain: [undefined, void];
  media: [{ known: string }, Track | null];
  media_control: [{ action: "toggle" | "next" | "previous" }, void];
  volume: [undefined, Volume | null];
  set_volume: [{ level?: number; muted?: boolean }, void];
  audio_devices: [undefined, Devices];
  set_default_output: [{ id: string }, void];
  app_volumes: [undefined, AppVolume[]];
  set_app_volume: [{ pid: number; level?: number; muted?: boolean }, void];
  spectrum_set: [{ on: boolean }, void];
  media_players: [undefined, Player[]];
  peripherals: [undefined, { name: string; level: number; kind: string }[]];
  device_report: [undefined, string];
  connected_devices: [undefined, { name: string; kind: string; level: number | null }[]];
  shortcuts: [undefined, Shortcut[]];
  shortcut_open: [{ index: number }, void];
  shortcut_pick: [undefined, void];
  shortcut_link: [{ link: string }, void];
  shortcut_remove: [{ index: number }, void];
};

export function call<K extends keyof Commands>(
  command: K,
  ...args: Commands[K][0] extends undefined ? [] : [Commands[K][0]]
): Promise<Commands[K][1]> {
  const payload = args[0] as Record<string, unknown> | undefined;
  return (inTauri ? invoke(command, payload) : mock(command, payload).then((value) => {
    if (command === "dock_pins_update" || command === "dock_tray_place" || command === "settings_set_language" || command === "settings_set_island_enabled" || command === "settings_save") announce("settings", answers.settings_get);
    return value;
  })) as Promise<Commands[K][1]>;
}

/** Снимок уходит телом запроса, без превращения в JSON. */
export const saveCapture = (png: Uint8Array): Promise<void> =>
  inTauri ? invoke("capture_save", png) : Promise.resolve();

export const recognizeText = (png: Uint8Array): Promise<string> =>
  inTauri ? invoke("ocr", png) : Promise.resolve("Пример распознанного текста");

// В браузере событие можно прислать самому: `emit("copied", { kind: "text", text: "…" })`.
const local = new EventTarget();
if (!inTauri && import.meta.env.DEV) {
  Object.assign(window, { answers, emit: (name: string, detail: unknown) => local.dispatchEvent(new CustomEvent(name, { detail })) });
}

export function subscribe<T>(name: string, handler: (payload: T) => void, ready?: () => void): () => void {
  if (!inTauri) {
    const listener = (e: Event) => handler((e as CustomEvent<T>).detail);
    local.addEventListener(name, listener);
    ready?.();
    return () => local.removeEventListener(name, listener);
  }
  let stopped = false;
  const unlisten = listen<T>(name, (event) => handler(event.payload));
  void unlisten.then(() => {
    if (!stopped) ready?.();
  }, (e) => {
    console.error(name, e);
    if (!stopped) ready?.();
  });
  return () => {
    if (!stopped) {
      stopped = true;
      // После получения unlisten ровно один раз снимаем подписку.
      void unlisten.then((stop) => stop(), () => {});
    }
  };
}

/** Событие остальным окнам программы. */
export const announce = (name: string, payload?: unknown): void => {
  if (inTauri) void emit(name, payload);
  else local.dispatchEvent(new CustomEvent(name, { detail: payload }));
};

export function onCursor(handler: (cursor: Cursor) => void): () => void {
  if (inTauri) return subscribe("cursor", handler);
  const move = (e: MouseEvent) => handler({ x: e.clientX, y: e.clientY });
  window.addEventListener("mousemove", move);
  return () => window.removeEventListener("mousemove", move);
}

export const onCommand = (handler: () => void) => subscribe("command", handler);

/** Точка — в координатах страницы. */
export type FileDrag = { x: number; y: number } & ({ type: "over" } | { type: "drop"; paths: string[] });

/** Файлы, которые тянут на остров или бросают на него. */
export function onFileDrag(handler: (event: FileDrag) => void): () => void {
  if (!inTauri) return () => {};
  const unlisten = getCurrentWebview().onDragDropEvent(({ payload }) => {
    if (payload.type === "leave") return;
    const at = { x: payload.position.x / devicePixelRatio, y: payload.position.y / devicePixelRatio };
    handler(payload.type === "drop" ? { ...at, type: "drop", paths: payload.paths } : { ...at, type: "over" });
  });
  return () => void unlisten.then((stop) => stop());
}

export const onToggle =(handler: () => void) => subscribe("toggle", handler);
export const onClipboard = (handler: () => void) => subscribe("clipboard-changed", handler);
