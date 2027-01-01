//! Управление записью ReplayLite через его локальный канал (ReplayLite 0.5.0 и новее).
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::AppHandle;

const COMMANDS: [&str; 4] = ["save", "mark", "start", "stop"];

static LIVE: Mutex<Option<ReplayState>> = Mutex::new(None);

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ReplayState {
    recording: bool,
    waiting: bool,
    busy: bool,
    can_save: bool,
    game: Option<String>,
    marks: u32,
    length: u32,
    status: String,
}

#[tauri::command]
pub fn replay_state() -> Option<ReplayState> {
    LIVE.lock().ok()?.clone()
}

#[tauri::command]
pub fn replay_control(action: String) -> Result<(), String> {
    if !COMMANDS.contains(&action.as_str()) {
        return Err(crate::i18n::tr("Неизвестная команда", "Unknown command").into());
    }
    send(&action)
}

#[cfg(not(windows))]
fn send(_: &str) -> Result<(), String> {
    Err(crate::i18n::tr("ReplayLite работает только в Windows", "ReplayLite is available only on Windows").into())
}

#[cfg(not(windows))]
pub fn watch(_: AppHandle) {}

#[cfg(windows)]
use windows_pipe::send;
#[cfg(windows)]
pub use windows_pipe::watch;

#[cfg(any(windows, test))]
mod lines {
    use super::ReplayState;

    const LIMIT: usize = 65_536;

    #[derive(Debug, PartialEq)]
    pub enum Event {
        State(ReplayState),
        Saved,
    }

    #[derive(Default)]
    pub struct Lines(Vec<u8>);

    impl Lines {
        /// `None` — строка бесконечная, такой собеседник не нужен.
        pub fn feed(&mut self, bytes: &[u8]) -> Option<Vec<Event>> {
            self.0.extend_from_slice(bytes);
            let mut events = Vec::new();
            while let Some(end) = self.0.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = self.0.drain(..=end).collect();
                events.extend(event(&line));
            }
            (self.0.len() <= LIMIT).then_some(events)
        }
    }

    fn event(line: &[u8]) -> Option<Event> {
        let value: serde_json::Value = serde_json::from_slice(line).ok()?;
        match value.get("event")?.as_str()? {
            "state" => serde_json::from_value(value).ok().map(Event::State),
            "saved" => Some(Event::Saved),
            _ => None,
        }
    }
}

#[cfg(windows)]
mod windows_pipe {
    use std::pin::pin;
    use std::time::Duration;

    use futures_util::future::{select, Either};
    use tauri::{Emitter, Manager};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient};
    use tokio::sync::mpsc::{channel, Receiver, Sender};
    use tokio::time::{sleep, timeout};

    use super::lines::{Event, Lines};
    use super::*;
    use crate::settings::Current;

    const PIPE: &str = r"\\.\pipe\ReplayLite.Control";
    const PAUSE: Duration = Duration::from_secs(3);

    static OUT: Mutex<Option<Sender<String>>> = Mutex::new(None);

    pub fn send(action: &str) -> Result<(), String> {
        OUT.lock()
            .ok()
            .and_then(|out| out.as_ref().map(|out| out.try_send(format!("{{\"do\":\"{action}\"}}\n"))))
            .and_then(Result::ok)
            .ok_or_else(|| crate::i18n::tr("ReplayLite не запущен", "ReplayLite is not running").into())
    }

    fn wanted(app: &AppHandle) -> bool {
        app.state::<Current>().0.lock().is_ok_and(|s| s.replay_control)
    }

    fn publish(app: &AppHandle, state: Option<ReplayState>) {
        if let Ok(mut live) = LIVE.lock() {
            if *live == state {
                return;
            }
            live.clone_from(&state);
        }
        let _ = app.emit_to("island", "replay-state", state);
    }

    async fn talk(app: &AppHandle, pipe: NamedPipeClient, mut commands: Receiver<String>) {
        let (mut input, mut output) = tokio::io::split(pipe);
        let mut lines = Lines::default();
        let mut chunk = [0u8; 4096];
        while wanted(app) {
            let read = pin!(input.read(&mut chunk));
            let command = pin!(commands.recv());
            match timeout(PAUSE, select(read, command)).await {
                Err(_) => {}
                Ok(Either::Left((Ok(count), _))) if count > 0 => {
                    let Some(events) = lines.feed(&chunk[..count]) else { return };
                    for event in events {
                        match event {
                            Event::State(state) => publish(app, Some(state)),
                            Event::Saved => crate::replay::look_now(),
                        }
                    }
                }
                Ok(Either::Left(_)) => return,
                Ok(Either::Right((Some(command), _))) => {
                    if output.write_all(command.as_bytes()).await.is_err() {
                        return;
                    }
                }
                Ok(Either::Right((None, _))) => return,
            }
        }
    }

    pub fn watch(app: AppHandle) {
        tauri::async_runtime::spawn(async move {
            loop {
                if wanted(&app) {
                    if let Ok(pipe) = ClientOptions::new().open(PIPE) {
                        let (sender, receiver) = channel(8);
                        if let Ok(mut out) = OUT.lock() {
                            *out = Some(sender);
                        }
                        talk(&app, pipe, receiver).await;
                        if let Ok(mut out) = OUT.lock() {
                            *out = None;
                        }
                        publish(&app, None);
                    }
                }
                sleep(PAUSE).await;
            }
        });
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use tokio::net::windows::named_pipe::ServerOptions;

        #[test]
        fn reads_while_writing() {
            tauri::async_runtime::block_on(async {
                let name = format!(r"\\.\pipe\corpais-test-{}", std::process::id());
                let mut server = ServerOptions::new().create(&name).unwrap();
                let client = ClientOptions::new().open(&name).unwrap();
                server.connect().await.unwrap();
                let (mut input, mut output) = tokio::io::split(client);
                let reading = tokio::spawn(async move {
                    let mut chunk = [0u8; 64];
                    let count = input.read(&mut chunk).await.unwrap();
                    Lines::default().feed(&chunk[..count]).unwrap()
                });
                output.write_all(b"{\"do\":\"save\"}\n").await.unwrap();
                let mut asked = [0u8; 14];
                server.read_exact(&mut asked).await.unwrap();
                assert_eq!(&asked, b"{\"do\":\"save\"}\n");
                server.write_all(b"{\"event\":\"saved\"}\n").await.unwrap();
                assert_eq!(reading.await.unwrap(), [Event::Saved]);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::lines::{Event, Lines};
    use super::*;

    #[test]
    fn events_survive_splitting_and_garbage() {
        let mut lines = Lines::default();
        let text = "мусор\n{\"event\":\"state\",\"protocol\":1,\"recording\":true,\"canSave\":true,\"game\":\"Dota 2\",\"marks\":2,\"length\":120,\"status\":\"Идёт запись\",\"buffered\":1.5}\n{\"event\":\"other\"}\n{\"event\":\"saved\",\"path\":\"C:\\\\a.mp4\"}\n".as_bytes();
        let mut events = lines.feed(&text[..40]).unwrap();
        events.extend(lines.feed(&text[40..]).unwrap());
        let state = ReplayState {
            recording: true,
            can_save: true,
            game: Some("Dota 2".into()),
            marks: 2,
            length: 120,
            status: "Идёт запись".into(),
            ..Default::default()
        };
        assert_eq!(events, [Event::State(state), Event::Saved]);
    }

    #[test]
    fn endless_line_is_refused() {
        assert_eq!(Lines::default().feed(&vec![b'x'; 70_000]), None);
    }

    #[test]
    fn unknown_command_is_refused() {
        assert_eq!(replay_control("library".into()), Err("Неизвестная команда".into()));
    }
}
