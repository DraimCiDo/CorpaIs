//! Только чтение WebAPI. Ни адрес, ни путь запроса нельзя передать из WebView.
use futures_util::StreamExt;
use reqwest::{redirect::Policy, Client, StatusCode};
use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, LazyLock,
};
use std::time::Duration;

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct Connection {
    pub port: u16,
    pub token: String,
    #[serde(skip)]
    denied: Arc<AtomicBool>,
}

#[derive(Debug, Deserialize)]
struct Torrent {
    name: String,
    state: String,
    progress: f64,
    size: u64,
    dlspeed: u64,
    upspeed: u64,
    eta: i64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Download {
    name: String,
    size: u64,
    speed: u64,
    percent: f64,
    upload_speed: u64,
    eta: Option<u64>,
}

fn select(torrents: Vec<Torrent>) -> Option<Download> {
    let t = torrents
        .into_iter()
        .filter(|t| {
            matches!(t.state.as_str(), "downloading" | "forcedDL")
                && (0.0..1.0).contains(&t.progress)
                && t.dlspeed > 0
        })
        .max_by(|a, b| a.dlspeed.cmp(&b.dlspeed).then_with(|| b.name.cmp(&a.name)))?;
    Some(Download {
        name: t.name,
        size: t.size,
        speed: t.dlspeed,
        upload_speed: t.upspeed,
        // Незаконченная загрузка не должна округлиться до 100 %.
        percent: ((t.progress * 1000.0).round() / 10.0).min(99.9),
        eta: (0..8_640_000).contains(&t.eta).then_some(t.eta as u64),
    })
}

static CLIENT: LazyLock<Result<Client, String>> = LazyLock::new(|| {
    Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(3))
        .build()
        .map_err(|_| crate::i18n::tr("Не удалось создать клиент qBittorrent", "Could not create the qBittorrent client").into())
});

const MAX_BODY: usize = 1024 * 1024;
const PATH: &str = "/api/v2/torrents/info?filter=downloading&sort=dlspeed&reverse=true&limit=64";
fn denied() -> &'static str { crate::i18n::tr("qBittorrent отклонил API-ключ. Проверьте его в настройках Web UI.", "qBittorrent rejected the API key. Check it in the Web UI settings.") }
fn offline() -> &'static str { crate::i18n::tr("Нет ответа от qBittorrent. Проверьте Web UI, адрес 127.0.0.1 и порт.", "No response from qBittorrent. Check the Web UI, 127.0.0.1 address, and port.") }
fn invalid() -> &'static str { crate::i18n::tr("Неверный ответ Web UI. Нужен qBittorrent 5.2 или новее.", "Invalid Web UI response. qBittorrent 5.2 or newer is required.") }

impl Connection {
    pub fn new(port: u16, key: &str) -> Result<Self, String> {
        if port == 0 {
            return Err(crate::i18n::tr("Порт должен быть от 1 до 65535", "Port must be between 1 and 65535").into());
        }
        let key = key.trim();
        if key
            .strip_prefix("qbt_")
            .is_none_or(|s| s.len() != 28 || !s.bytes().all(|b| b.is_ascii_alphanumeric()))
        {
            return Err(crate::i18n::tr("Нужен API-ключ qBittorrent: qbt_ и ещё 28 букв или цифр", "A qBittorrent API key is required: qbt_ followed by 28 letters or digits").into());
        }
        Ok(Self {
            port,
            token: key.into(),
            denied: Arc::default(),
        })
    }

    pub async fn download(&self) -> Result<Option<Download>, String> {
        // После отказа не повторяем попытки входа до явной проверки ключа.
        if self.denied.load(Ordering::Relaxed) {
            return Err(denied().into());
        }
        let response = CLIENT
            .as_ref()
            .map_err(Clone::clone)?
            .get(format!("http://127.0.0.1:{}{PATH}", self.port))
            .bearer_auth(&self.token)
            .send()
            .await
            .map_err(|_| offline().to_string())?;
        match response.status() {
            StatusCode::OK => (),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                self.denied.store(true, Ordering::Relaxed);
                return Err(denied().into());
            }
            _ => return Err(invalid().into()),
        }
        let mut bytes = Vec::new();
        let mut stream = response.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|_| offline().to_string())?;
            if chunk.len() > MAX_BODY - bytes.len() {
                return Err(invalid().into());
            }
            bytes.extend_from_slice(&chunk);
        }
        let rows = serde_json::from_slice(&bytes).map_err(|_| invalid().to_string())?;
        Ok(select(rows))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
    };

    const KEY: &str = "qbt_0123456789abcdefghijklmnopqr";

    fn row(name: &str, state: &str, speed: u64, progress: f64, eta: i64) -> Torrent {
        Torrent {
            name: name.into(),
            state: state.into(),
            progress,
            size: 2_000,
            dlspeed: speed,
            upspeed: 33,
            eta,
        }
    }

    #[test]
    fn fastest_active_transfer_only() {
        let t = select(vec![
            row("B", "downloading", 6, 0.1, 100),
            row("A", "forcedDL", 6, 0.148, 3420),
            row("queue", "queuedDL", 100, 0.2, 0),
            row("seed", "uploading", 100, 1.0, 0),
        ])
        .unwrap();
        assert_eq!(
            (
                t.name.as_str(),
                t.percent,
                t.size,
                t.speed,
                t.upload_speed,
                t.eta
            ),
            ("A", 14.8, 2000, 6, 33, Some(3420))
        );
        for state in [
            "stoppedDL",
            "pausedDL",
            "queuedDL",
            "stalledDL",
            "metaDL",
            "checkingDL",
            "error",
            "forcedUP",
        ] {
            assert!(select(vec![row("X", state, 10, 0.1, 0)]).is_none());
        }
        assert!(select(vec![row("idle", "downloading", 0, 0.3, 10)]).is_none());
        assert!(select(vec![row("done", "downloading", 3, 1.0, 5)]).is_none());
        for eta in [-1, 8_640_000, 10_000_000] {
            let d = select(vec![row("X", "downloading", 1, 0.99999, eta)]).unwrap();
            assert_eq!(d.eta, None);
            assert_eq!(d.percent, 99.9);
        }
    }

    #[test]
    fn validates_endpoint_and_key() {
        assert!(Connection::new(0, KEY).is_err());
        assert!(Connection::new(8080, "qbt_\r\nAuthorization: x").is_err());
        assert!(Connection::new(8080, KEY).is_ok());
    }

    // Весь HTTP-путь, без qBittorrent, трекера, реального ключа или загрузки.
    fn serve(status: &str, extra: &str, body: &str) -> Connection {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        let data = format!(
            "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {}\r\n{extra}\r\n{body}",
            body.len()
        );
        std::thread::spawn(move || {
            let (mut socket, _) = server.accept().unwrap();
            let headers = BufReader::new(&socket)
                .lines()
                .map(Result::unwrap)
                .take_while(|line| !line.is_empty())
                .collect::<Vec<_>>();
            assert_eq!(headers[0], format!("GET {PATH} HTTP/1.1"));
            assert!(headers
                .iter()
                .any(|h| h.eq_ignore_ascii_case(&format!("Authorization: Bearer {KEY}"))));
            let _ = socket.write_all(data.as_bytes());
        });
        Connection::new(port, KEY).unwrap()
    }

    #[test]
    fn local_api_success_idle_denied_bad_response_no_redirect() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let active = r#"[{"name":"Sample ISO","state":"downloading","size":80000,"progress":0.41,"dlspeed":123,"upspeed":12,"eta":610}]"#;
            let d = serve("200 OK", "", active).download().await.unwrap().unwrap();
            assert_eq!((d.name.as_str(), d.percent, d.speed), ("Sample ISO", 41.0, 123));
            assert!(serve("200 OK", "", "[]").download().await.unwrap().is_none());
            assert!(serve("403 Forbidden", "", "").download().await.is_err());
            assert!(serve("200 OK", "", "not WebAPI JSON").download().await.is_err());
            let target = TcpListener::bind("127.0.0.1:0").unwrap();
            let location = format!("Location: http://{}/other\r\n", target.local_addr().unwrap());
            assert!(serve("302 Found", &location, "").download().await.is_err());
            target.set_nonblocking(true).unwrap();
            assert_eq!(target.accept().unwrap_err().kind(), std::io::ErrorKind::WouldBlock);
            assert!(serve("200 OK", "", &" ".repeat(MAX_BODY + 1)).download().await.is_err());
        });
    }
}
