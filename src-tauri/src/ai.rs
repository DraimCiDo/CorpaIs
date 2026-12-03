//! ИИ через любой OpenAI-совместимый API. Ключ не попадает в интерфейс:
//! он шифруется Windows (DPAPI) и уходит только на тот сервер, для которого сохранён.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use futures_util::StreamExt;
use reqwest::{multipart, Client, Url};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::ipc::Channel;
use tauri::State;
#[cfg(windows)]
use windows::Win32::Foundation::{LocalFree, HLOCAL};
#[cfg(windows)]
use windows::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB,
};

use crate::data::DataDir;
#[cfg(target_os = "linux")]
use crate::linux::ai::{protect, unprotect};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    pub base_url: String,
    pub model: String,
    pub speech_model: String,
    /// «socks5://…» или «http://…», только для запросов ИИ.
    pub proxy: String,
    /// «ru», «en» или пусто — пусть определит сам.
    pub speech_language: String,
    pub auto_insert: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigView {
    #[serde(flatten)]
    config: Config,
    has_key: bool,
}

/// Номер текущего ответа: смена номера прерывает чтение потока.
#[derive(Default)]
pub struct Generation(AtomicU64);

fn config_file(dir: &DataDir) -> PathBuf {
    dir.0.join("ai.json")
}

fn key_file(dir: &DataDir) -> PathBuf {
    dir.0.join("ai.key")
}

pub fn read_config(dir: &DataDir) -> Config {
    fs::read(config_file(dir))
        .ok()
        .and_then(|data| serde_json::from_slice(&data).ok())
        .unwrap_or_default()
}

#[cfg(windows)]
fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr() as *mut u8,
    }
}

#[cfg(windows)]
unsafe fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    let data = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
    LocalFree(Some(HLOCAL(out.pbData.cast())));
    data
}

#[cfg(windows)]
fn protect(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptProtectData(&blob(data), None, None, None, None, 0, &mut out)
            .map_err(|e| e.message())?;
        Ok(take(out))
    }
}

#[cfg(windows)]
fn unprotect(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptUnprotectData(&blob(data), None, None, None, None, 0, &mut out)
            .map_err(|e| e.message())?;
        Ok(take(out))
    }
}

fn read_key(dir: &DataDir) -> Option<String> {
    let data = fs::read(key_file(dir)).ok()?;
    String::from_utf8(unprotect(&data).ok()?).ok()
}

fn is_local(url: &Url) -> bool {
    matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
}

/// Без шифрования ключ можно отправить только на этот же компьютер.
fn base(address: &str) -> Result<Url, String> {
    let url = Url::parse(address.trim()).map_err(|_| "Неверный адрес API".to_string())?;
    if url.scheme() == "https" || (url.scheme() == "http" && is_local(&url)) {
        Ok(url)
    } else {
        Err("Адрес API должен начинаться с https://".into())
    }
}

fn same_server(a: &str, b: &str) -> bool {
    match (base(a), base(b)) {
        (Ok(a), Ok(b)) => a.origin() == b.origin(),
        _ => false,
    }
}

struct Service {
    client: Client,
    base: String,
    key: Option<String>,
    config: Config,
}

impl Service {
    fn open(dir: &DataDir) -> Result<Self, String> {
        let config = read_config(dir);
        if config.base_url.is_empty() {
            return Err("Сначала настройте ИИ на вкладке «Чат»".into());
        }
        let url = base(&config.base_url)?;
        let key = read_key(dir);
        if key.is_none() && !is_local(&url) {
            return Err("Не задан ключ API".into());
        }
        let mut builder = Client::builder().connect_timeout(Duration::from_secs(15));
        if !config.proxy.trim().is_empty() {
            let proxy = reqwest::Proxy::all(config.proxy.trim())
                .map_err(|_| "Неверный адрес прокси".to_string())?;
            builder = builder.proxy(proxy);
        }
        Ok(Self {
            client: builder.build().map_err(|e| e.to_string())?,
            base: config.base_url.trim().trim_end_matches('/').to_string(),
            key,
            config,
        })
    }

    fn request(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        let request = self.client.request(method, format!("{}{path}", self.base));
        match &self.key {
            Some(key) => request.bearer_auth(key),
            None => request,
        }
    }
}

fn network(error: reqwest::Error) -> String {
    if error.is_timeout() {
        "Сервис не отвечает".into()
    } else if error.is_connect() {
        "Нет связи с сервисом. Проверьте интернет, VPN или прокси".into()
    } else {
        error.without_url().to_string()
    }
}

async fn checked(response: reqwest::Response) -> Result<reqwest::Response, String> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    let body = response.text().await.unwrap_or_default();
    let detail = serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|v| {
            // Gemini заворачивает ошибку в массив.
            let v = v.get(0).cloned().unwrap_or(v);
            v["error"]["message"].as_str().map(str::to_string)
        })
        .unwrap_or_else(|| body.chars().take(200).collect());
    Err(format!("Ошибка {}: {detail}", status.as_u16()))
}

async fn json_body(response: reqwest::Response) -> Result<Value, String> {
    let bytes = response.bytes().await.map_err(network)?;
    serde_json::from_slice(&bytes).map_err(|_| "Сервис ответил непонятно".to_string())
}

#[tauri::command]
pub fn ai_config(dir: State<'_, DataDir>) -> ConfigView {
    ConfigView {
        config: read_config(&dir),
        has_key: key_file(&dir).exists(),
    }
}

/// `key: None` оставляет сохранённый ключ, пока сервер тот же.
#[tauri::command(async)]
pub fn ai_save(config: Config, key: Option<String>, dir: State<'_, DataDir>) -> Result<(), String> {
    base(&config.base_url)?;
    let before = read_config(&dir);
    if !same_server(&before.base_url, &config.base_url) {
        #[cfg(target_os = "linux")]
        if key_file(&dir).exists() {
            crate::linux::ai::forget();
        }
        let _ = fs::remove_file(key_file(&dir));
    }
    let data = serde_json::to_vec_pretty(&config).map_err(|e| e.to_string())?;
    fs::write(config_file(&dir), data).map_err(|e| e.to_string())?;
    if let Some(key) = key.map(|k| k.trim().to_string()).filter(|k| !k.is_empty()) {
        fs::write(key_file(&dir), protect(key.as_bytes())?).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command(async)]
pub fn ai_remove_key(dir: State<'_, DataDir>) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    crate::linux::ai::forget();
    match fs::remove_file(key_file(&dir)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

/// Список моделей заодно проверяет адрес и ключ.
#[tauri::command]
pub async fn ai_models(dir: State<'_, DataDir>) -> Result<Vec<String>, String> {
    let service = Service::open(&dir)?;
    let response = service
        .request(reqwest::Method::GET, "/models")
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .map_err(network)?;
    let body = json_body(checked(response).await?).await?;
    let mut models: Vec<String> = body["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| m["id"].as_str())
        .map(|id| id.trim_start_matches("models/").to_string())
        .collect();
    models.sort();
    Ok(models)
}

/// Разбирает очередной кусок потока SSE. Неполная строка остаётся в `buffer`.
fn read_events(buffer: &mut Vec<u8>, chunk: &[u8]) -> Vec<String> {
    buffer.extend_from_slice(chunk);
    let mut pieces = Vec::new();
    while let Some(end) = buffer.iter().position(|&b| b == b'\n') {
        let line: Vec<u8> = buffer.drain(..=end).collect();
        let line = String::from_utf8_lossy(&line);
        let Some(data) = line.trim().strip_prefix("data:") else {
            continue;
        };
        let Ok(event) = serde_json::from_str::<Value>(data.trim()) else {
            continue;
        };
        if let Some(text) = event["choices"][0]["delta"]["content"].as_str() {
            pieces.push(text.to_string());
        }
    }
    pieces
}

#[tauri::command]
pub async fn ai_chat(
    messages: Value,
    on_text: Channel<String>,
    dir: State<'_, DataDir>,
    generation: State<'_, Generation>,
) -> Result<(), String> {
    let service = Service::open(&dir)?;
    if service.config.model.is_empty() {
        return Err("Выберите модель в настройках ИИ".into());
    }
    let mine = generation.0.fetch_add(1, Ordering::SeqCst) + 1;
    let body = json!({ "model": service.config.model, "messages": messages, "stream": true });
    let response = service
        .request(reqwest::Method::POST, "/chat/completions")
        .header("Content-Type", "application/json")
        .body(serde_json::to_vec(&body).map_err(|e| e.to_string())?)
        .send()
        .await
        .map_err(network)?;
    let mut stream = checked(response).await?.bytes_stream();
    let mut buffer = Vec::new();
    while let Some(chunk) = stream.next().await {
        if generation.0.load(Ordering::SeqCst) != mine {
            break;
        }
        for piece in read_events(&mut buffer, &chunk.map_err(network)?) {
            on_text.send(piece).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[tauri::command]
pub fn ai_stop(generation: State<'_, Generation>) {
    generation.0.fetch_add(1, Ordering::SeqCst);
}

pub async fn transcribe(dir: &DataDir, wav: Vec<u8>) -> Result<String, String> {
    let service = Service::open(dir)?;
    if service.config.speech_model.is_empty() {
        return Err("У этого сервиса не задана модель распознавания речи".into());
    }
    let file = multipart::Part::bytes(wav)
        .file_name("speech.wav")
        .mime_str("audio/wav")
        .map_err(|e| e.to_string())?;
    let mut form = multipart::Form::new()
        .part("file", file)
        .text("model", service.config.speech_model.clone());
    if !service.config.speech_language.is_empty() {
        form = form.text("language", service.config.speech_language.clone());
    }
    let response = service
        .request(reqwest::Method::POST, "/audio/transcriptions")
        .multipart(form)
        .timeout(Duration::from_secs(120))
        .send()
        .await
        .map_err(network)?;
    let body = json_body(checked(response).await?).await?;
    Ok(body["text"].as_str().unwrap_or_default().trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_events_split_between_chunks() {
        let mut buffer = Vec::new();
        let first = "data: {\"choices\":[{\"delta\":{\"content\":\"При\"}}]}\n\ndata: {\"choi";
        assert_eq!(read_events(&mut buffer, first.as_bytes()), ["При"]);
        let rest = "ces\":[{\"delta\":{\"content\":\"вет\"}}]}\r\ndata: [DONE]\n";
        assert_eq!(read_events(&mut buffer, rest.as_bytes()), ["вет"]);
    }

    #[test]
    fn plain_http_only_to_this_computer() {
        assert!(base("https://api.example.com/v1").is_ok());
        assert!(base("http://localhost:8080/v1").is_ok());
        assert!(base("http://example.com/v1").is_err());
        assert!(base("file:///c:/x").is_err());
    }

    #[test]
    fn key_stays_only_for_the_same_server() {
        assert!(same_server("https://a.com/v1", "https://a.com/openai/v1"));
        assert!(!same_server("https://a.com/v1", "https://b.com/v1"));
    }

    #[test]
    // В Linux нужна настоящая связка ключей: `cargo test secret -- --ignored`.
    #[cfg_attr(target_os = "linux", ignore)]
    fn secret_is_protected_and_returned() {
        let sealed = protect(b"secret").unwrap();
        assert_ne!(sealed, b"secret");
        assert_eq!(unprotect(&sealed).unwrap(), b"secret");
    }
}
