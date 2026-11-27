// Статус OBS через его сервер WebSocket на этом же компьютере (протокол v5).
import { useEffect, useState } from "react";

export type ObsState = { recording: boolean; streaming: boolean };

const sha = async (text: string) => {
  const hash = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
  return btoa(String.fromCharCode(...new Uint8Array(hash)));
};

/** Ответ на запрос пароля, как его описывает obs-websocket. */
export const authentication = async (password: string, salt: string, challenge: string) =>
  sha((await sha(password + salt)) + challenge);

export function useObs(enabled: boolean, port: number, password: string): ObsState {
  const [state, setState] = useState<ObsState>({ recording: false, streaming: false });

  useEffect(() => {
    setState({ recording: false, streaming: false });
    if (!enabled) return;
    let socket: WebSocket | null = null;
    let retry = 0;
    let stopped = false;

    const connect = () => {
      socket = new WebSocket(`ws://127.0.0.1:${port}`);
      socket.onmessage = async (message) => {
        const { op, d } = JSON.parse(message.data as string);
        if (op === 0) {
          const auth = d.authentication
            ? await authentication(password, d.authentication.salt, d.authentication.challenge)
            : undefined;
          // 64 — только события о выводе: запись и трансляция.
          socket?.send(JSON.stringify({ op: 1, d: { rpcVersion: 1, authentication: auth, eventSubscriptions: 64 } }));
        } else if (op === 2) {
          for (const type of ["GetRecordStatus", "GetStreamStatus"]) {
            socket?.send(JSON.stringify({ op: 6, d: { requestType: type, requestId: type } }));
          }
        } else if (op === 7) {
          const active = Boolean(d.responseData?.outputActive);
          if (d.requestId === "GetRecordStatus") setState((s) => ({ ...s, recording: active }));
          else setState((s) => ({ ...s, streaming: active }));
        } else if (op === 5 && (d.eventType === "RecordStateChanged" || d.eventType === "StreamStateChanged")) {
          const key = d.eventType === "RecordStateChanged" ? "recording" : "streaming";
          setState((s) => ({ ...s, [key]: Boolean(d.eventData?.outputActive) }));
        }
      };
      socket.onclose = () => {
        setState({ recording: false, streaming: false });
        if (!stopped) retry = window.setTimeout(connect, 10_000);
      };
    };
    connect();
    return () => {
      stopped = true;
      clearTimeout(retry);
      socket?.close();
    };
  }, [enabled, port, password]);

  return state;
}
