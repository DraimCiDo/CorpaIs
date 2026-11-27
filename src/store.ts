// Небольшие данные в JSON-файлах: полка, заметки, таймер и напоминания.
import { useSyncExternalStore } from "react";
import { call, subscribe } from "./bridge";

export type StoreName = "shelf" | "notes" | "schedule" | "weather" | "chat";

export type Store<T> = {
  get: () => T;
  set: (change: (value: T) => T) => void;
  subscribe: (listener: () => void) => () => void;
  ready: Promise<void>;
};

export function createStore<T>(name: StoreName, initial: T): Store<T> {
  let value = initial;
  let timer = 0;
  const listeners = new Set<() => void>();
  const notify = () => listeners.forEach((listener) => listener());

  const read = () =>
    call("load", { name }).then((data) => {
      if (!data) return;
      try {
        value = JSON.parse(data) as T;
        notify();
      } catch (error) {
        console.error(`Не удалось прочитать ${name}`, error);
      }
    });
  const ready = read();
  // Другое окно изменило эти данные.
  subscribe<string>("data-changed", (changed) => changed === name && void read());

  return {
    ready,
    get: () => value,
    set(change) {
      // Изменения до окончания чтения не должны затереть сохранённое.
      void ready.then(() => {
        value = change(value);
        notify();
        clearTimeout(timer);
        timer = window.setTimeout(() => void call("save", { name, data: JSON.stringify(value) }), 300);
      });
    },
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  };
}

export const useStore = <T>(store: Store<T>): T => useSyncExternalStore(store.subscribe, store.get);
