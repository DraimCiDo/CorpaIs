// Диктовка и запись экрана: что сейчас идёт и как это остановить.
import { useCallback, useEffect, useRef, useState } from "react";
import { call, subscribe } from "./bridge";
import { cancelSpeechDownload, prepareSpeech } from "./speech";

export type Voice = { phase: "loading" | "listening" | "recognizing"; since: number; levels: number[] };

type Options = { onCommandText: (text: string) => void; onText: (text: string) => void; onVideo: (path: string) => void; onSpeechReady: () => void; onError: (message: string) => void };

export function useRecorders(options: Options) {
  const [voice, setVoice] = useState<Voice | null>(null);
  const [recording, setRecording] = useState<number | null>(null);
  const latest = useRef({ options, voice, recording });
  latest.current = { options, voice, recording };
  const starting = useRef(false);
  const asCommand = useRef(false);

  const run = useCallback(async (task: () => Promise<void>) => {
    if (starting.current) return;
    starting.current = true;
    try {
      await task();
    } catch (error) {
      setVoice(null);
      latest.current.options.onError(String(error));
    } finally {
      starting.current = false;
    }
  }, []);

  const toggleVoice = useCallback(
    () =>
      run(async () => {
        const current = latest.current.voice;
        if (!current) {
          const status = await call("speech_status");
          if (!status.ready) {
            setVoice({ phase: "loading", since: Date.now(), levels: [] });
            // Загрузка долгая: клавиши и запись экрана её не ждут.
            void prepareSpeech().then(
              () => {
                setVoice(null);
                latest.current.options.onSpeechReady();
              },
              (error) => {
                setVoice(null);
                if (!String(error).includes("отменена")) latest.current.options.onError(String(error));
              },
            );
            return;
          }
          await call("voice_start");
          setVoice({ phase: "listening", since: Date.now(), levels: [] });
        } else if (current.phase === "listening") {
          setVoice({ ...current, phase: "recognizing" });
          // Распознавание может длиться долго: новые нажатия не должны ждать его.
          void call("voice_stop").then(
            (text) => {
              setVoice(null);
              if (asCommand.current) latest.current.options.onCommandText(text);
              else latest.current.options.onText(text);
            },
            (error) => {
              setVoice(null);
              latest.current.options.onError(String(error));
            },
          );
        }
      }),
    [run],
  );

  const toggleVoiceCommand = useCallback(() => {
    if (!latest.current.voice) asCommand.current = true;
    return toggleVoice();
  }, [toggleVoice]);
  const toggleDictation = useCallback(() => {
    if (!latest.current.voice) asCommand.current = false;
    return toggleVoice();
  }, [toggleVoice]);

  const cancelVoice = useCallback(() => {
    if (latest.current.voice?.phase === "loading") cancelSpeechDownload();
    else void call("voice_cancel");
    setVoice(null);
  }, []);

  const toggleRecording = useCallback(
    () =>
      run(async () => {
        if (latest.current.recording === null) {
          await call("record_start");
          setRecording(Date.now());
        } else {
          setRecording(null);
          latest.current.options.onVideo(await call("record_stop"));
        }
      }),
    [run],
  );

  useEffect(
    () =>
      subscribe<number>("voice-level", (level) =>
        setVoice((v) => v && { ...v, levels: [...v.levels.slice(-15), level] }),
      ),
    [],
  );

  return { voice, recording, toggleVoice, toggleDictation, toggleVoiceCommand, cancelVoice, toggleRecording };
}
