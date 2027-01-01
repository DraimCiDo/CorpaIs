import { tr } from "../i18n";
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Minus, Square, Copy, X } from "lucide-react";
import appIcon from "../../src-tauri/icons/32x32.png";
import { inTauri } from "../bridge";

const settingsWindow = inTauri ? getCurrentWindow() : null;

/** Заголовок — часть окна настроек. Сами оконные операции остаются у Windows. */
export function SettingsTitlebar({ search, onError }: { search: ReactNode; onError: (message: string) => void }) {
  const [maximized, setMaximized] = useState(false);
  const mounted = useRef(false);
  const latest = useRef(0);

  const sync = useCallback(async () => {
    if (!settingsWindow || !mounted.current) return;
    const generation = ++latest.current;
    try {
      const state = await settingsWindow.isMaximized();
      if (mounted.current && generation === latest.current) setMaximized(state);
    } catch (error) {
      if (mounted.current && generation === latest.current) onError(String(error));
    }
  }, [onError]);

  useEffect(() => {
    if (!settingsWindow) return;
    mounted.current = true;
    const subscription = settingsWindow.onResized(() => void sync());
    // Проверяем ещё раз после регистрации, чтобы не потерять разворот между запросом и подпиской.
    void subscription.then(() => sync(), (error) => {
      if (mounted.current) onError(String(error));
    });
    void sync();
    return () => {
      mounted.current = false;
      latest.current++;
      void subscription.then((unlisten) => unlisten()).catch(() => {});
    };
  }, [sync, onError]);

  const perform = (operation: "minimize" | "toggleMaximize" | "close") => {
    if (!settingsWindow) return;
    void settingsWindow[operation]().then(() => {
      if (operation === "toggleMaximize") void sync();
    }, (error) => {
      if (mounted.current) onError(String(error));
    });
  };

  const resizeLabel = maximized ? tr("Восстановить окно", "Restore window") : tr("Развернуть окно", "Maximize window");
  return (
    <header className="settings-titlebar">
      <div className="settings-title" data-tauri-drag-region>
        <img src={appIcon} width={16} height={16} alt="" draggable={false} />
        <span>{tr("CorpaIs — настройки", "CorpaIS — Settings")}</span>
      </div>
      {search}
      <div className="settings-heading-right">
        <div className="settings-drag-space" data-tauri-drag-region aria-hidden="true" />
        <div className="settings-caption-buttons">
          <button type="button" title={tr("Свернуть окно", "Minimize window")} aria-label={tr("Свернуть окно", "Minimize window")} disabled={!settingsWindow} onClick={() => perform("minimize")}><Minus size={16} /></button>
          <button type="button" title={resizeLabel} aria-label={resizeLabel} disabled={!settingsWindow} onClick={() => perform("toggleMaximize")}>
            {maximized ? <Copy size={13} /> : <Square size={13} />}
          </button>
          <button type="button" className="settings-close" title={tr("Закрыть окно", "Close window")} aria-label={tr("Закрыть окно", "Close window")} disabled={!settingsWindow} onClick={() => perform("close")}><X size={16} /></button>
        </div>
      </div>
    </header>
  );
}
