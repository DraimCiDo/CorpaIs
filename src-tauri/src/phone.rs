//! Связь с телефоном по домашней сети: страница по адресу из QR-кода.
//!
//! Сервер работает, только пока связь включена. Всё лежит под случайным путём:
//! не зная его, получить или прислать ничего нельзя. Связь по http не шифруется.

use std::fs;
use std::io::{Read, Write};
use std::net::{IpAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

use serde_json::json;
use tauri::{AppHandle, Emitter, Manager, State};
use tiny_http::{Header, Method, Request, Response, Server};

use crate::data::DataDir;

const PAGE: &str = include_str!("phone.html");
const MAX_FILE: u64 = 2 * 1024 * 1024 * 1024;
const MAX_TEXT: u64 = 100_000;

struct Active {
    server: Arc<Server>,
    url: String,
}

#[derive(Default)]
pub struct Phone {
    active: Mutex<Option<Active>>,
    /// Файлы с полки, которые телефон может скачать.
    shared: Arc<Mutex<Vec<PathBuf>>>,
}

fn token() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Адрес в локальной сети. Пакеты при этом никуда не уходят.
fn local_address() -> Result<IpAddr, String> {
    let socket = UdpSocket::bind("0.0.0.0:0").map_err(|e| e.to_string())?;
    socket
        .connect("192.168.0.1:9")
        .map_err(|_| crate::i18n::tr("Компьютер не подключён к сети", "The computer is not connected to a network").to_string())?;
    Ok(socket.local_addr().map_err(|e| e.to_string())?.ip())
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (bytes[i], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            (byte, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn percent_encode(text: &str) -> String {
    text.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// Имя файла без путей и запрещённых в Windows знаков и имён.
fn safe_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let cleaned: String = base
        .chars()
        .map(|c| if c.is_control() || "<>:\"|?*".contains(c) { '_' } else { c })
        .take(150)
        .collect();
    let cleaned = cleaned.trim_matches([' ', '.']);
    let stem = cleaned.split('.').next().unwrap_or_default().to_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")));
    if cleaned.is_empty() {
        "файл".into()
    } else if reserved {
        format!("_{cleaned}")
    } else {
        cleaned.into()
    }
}

/// Не затирает уже имеющиеся файлы.
fn free_path(folder: &Path, name: &str) -> PathBuf {
    let first = folder.join(name);
    if !first.exists() {
        return first;
    }
    let path = Path::new(name);
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let ext = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    (2..)
        .map(|n| folder.join(format!("{stem} ({n}){ext}")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("постоянный заголовок")
}

fn reply(request: Request, status: u16, kind: &str, body: String) {
    let response = Response::from_string(body)
        .with_status_code(status)
        .with_header(header("Content-Type", kind))
        .with_header(header("Cache-Control", "no-store"))
        .with_header(header("Referrer-Policy", "no-referrer"))
        .with_header(header("X-Content-Type-Options", "nosniff"));
    let _ = request.respond(response);
}

struct Context {
    app: AppHandle,
    prefix: String,
    folder: PathBuf,
    shared: Arc<Mutex<Vec<PathBuf>>>,
}

fn receive(request: &mut Request, folder: &Path, name: &str) -> std::io::Result<PathBuf> {
    fs::create_dir_all(folder)?;
    let path = free_path(folder, &safe_name(name));
    let part = path.with_extension("corpais-part");
    let mut file = fs::File::create(&part)?;
    let copied = std::io::copy(&mut request.as_reader().take(MAX_FILE), &mut file);
    let complete = copied
        .as_ref()
        .is_ok_and(|n| request.body_length().is_none_or(|expected| *n == expected as u64));
    file.flush()?;
    drop(file);
    if !complete {
        let _ = fs::remove_file(&part);
        return Err(std::io::Error::other(crate::i18n::tr("передача оборвалась", "The transfer was interrupted")));
    }
    fs::rename(&part, &path)?;
    Ok(path)
}

fn serve(mut request: Request, context: &Context) {
    let url = request.url().to_string();
    let Some(rest) = url.strip_prefix(&context.prefix) else {
        return reply(request, 404, "text/plain", String::new());
    };
    let (route, query) = rest.split_once('?').unwrap_or((rest, ""));
    let shared = context.shared.lock().map(|s| s.clone()).unwrap_or_default();

    match (request.method().clone(), route) {
        (Method::Get, "" | "/") => reply(request, 200, "text/html; charset=utf-8", if crate::i18n::current() == crate::i18n::Locale::En {
            PAGE.replacen("lang=\"ru\"", "lang=\"en\"", 1)
        } else { PAGE.into() }),
        (Method::Get, "/list") => {
            let files: Vec<_> = shared
                .iter()
                .enumerate()
                .filter_map(|(id, path)| {
                    let meta = fs::metadata(path).ok().filter(|m| m.is_file())?;
                    let name = path.file_name()?.to_string_lossy().into_owned();
                    Some(json!({ "id": id, "name": name, "size": meta.len() }))
                })
                .collect();
            reply(request, 200, "application/json", json!(files).to_string());
        }
        (Method::Get, route) if route.starts_with("/get/") => {
            let file = route[5..]
                .parse::<usize>()
                .ok()
                .and_then(|id| shared.get(id))
                .and_then(|path| {
                    let name = path.file_name()?.to_string_lossy().into_owned();
                    Some((fs::File::open(path).ok()?, name))
                });
            let Some((file, name)) = file else {
                return reply(request, 404, "text/plain", String::new());
            };
            let disposition = format!("attachment; filename*=UTF-8''{}", percent_encode(&name));
            let response = Response::from_file(file)
                .with_header(header("Content-Type", "application/octet-stream"))
                .with_header(header("Content-Disposition", &disposition));
            let _ = request.respond(response);
        }
        (Method::Post, "/file") => {
            let name = percent_decode(query.strip_prefix("name=").unwrap_or_default());
            match receive(&mut request, &context.folder, &name) {
                Ok(path) => {
                    let _ = context.app.emit("phone-file", path.to_string_lossy());
                    reply(request, 200, "text/plain", "ok".into());
                }
                Err(_) => reply(request, 500, "text/plain", "error".into()),
            }
        }
        (Method::Post, "/text") => {
            let mut text = String::new();
            let read = request.as_reader().take(MAX_TEXT).read_to_string(&mut text);
            let copied = read.is_ok()
                && !text.trim().is_empty()
                && crate::clipboard::with_clipboard(|c| c.set_text(text.clone())).is_ok();
            if copied {
                let _ = context.app.emit("phone-text", text);
                reply(request, 200, "text/plain", "ok".into());
            } else {
                reply(request, 400, "text/plain", "error".into());
            }
        }
        _ => reply(request, 404, "text/plain", String::new()),
    }
}

fn received_folder(app: &AppHandle) -> Result<PathBuf, String> {
    if std::env::var_os("CORPAIS_DATA_DIR").is_some() {
        return Ok(app.state::<DataDir>().0.join("received"));
    }
    let downloads = app.path().download_dir().map_err(|e| e.to_string())?;
    Ok(downloads.join("CorpaIs"))
}

/// Возвращает адрес страницы. Повторный вызов отдаёт тот же.
#[tauri::command(async)]
pub fn phone_start(app: AppHandle, phone: State<'_, Phone>) -> Result<String, String> {
    let mut active = phone.active.lock().map_err(|e| e.to_string())?;
    if let Some(active) = active.as_ref() {
        return Ok(active.url.clone());
    }
    // Переменная нужна для проверок: слушать только этот компьютер.
    let host: IpAddr = match std::env::var("CORPAIS_PHONE_HOST") {
        Ok(host) => host.parse().map_err(|_| crate::i18n::tr("Неверный адрес", "Invalid address").to_string())?,
        Err(_) => local_address()?,
    };
    let server = Arc::new(Server::http((host, 0)).map_err(|e| e.to_string())?);
    let port = server.server_addr().to_ip().ok_or(crate::i18n::tr("Нет порта", "Port unavailable"))?.port();
    let prefix = format!("/{}", token()?);
    let url = format!("http://{host}:{port}{prefix}/");
    let context = Arc::new(Context {
        folder: received_folder(&app)?,
        app,
        prefix,
        shared: phone.shared.clone(),
    });
    let listener = server.clone();
    thread::spawn(move || {
        for request in listener.incoming_requests() {
            let context = context.clone();
            thread::spawn(move || serve(request, &context));
        }
    });
    *active = Some(Active {
        server,
        url: url.clone(),
    });
    Ok(url)
}

#[tauri::command(async)]
pub fn phone_stop(phone: State<'_, Phone>) -> Result<(), String> {
    if let Some(active) = phone.active.lock().map_err(|e| e.to_string())?.take() {
        active.server.unblock();
    }
    Ok(())
}

#[tauri::command(async)]
pub fn phone_status(phone: State<'_, Phone>) -> Option<String> {
    phone.active.lock().ok()?.as_ref().map(|a| a.url.clone())
}

#[tauri::command]
pub fn phone_share(paths: Vec<String>, phone: State<'_, Phone>) {
    if let Ok(mut shared) = phone.shared.lock() {
        *shared = paths.into_iter().map(PathBuf::from).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_cannot_leave_the_folder() {
        assert_eq!(safe_name(r"..\..\evil.exe"), "evil.exe");
        assert_eq!(safe_name("../.."), "файл");
        assert_eq!(safe_name("a:b?.txt"), "a_b_.txt");
        assert_eq!(safe_name("con.txt"), "_con.txt");
        assert_eq!(safe_name("фото 1.jpg"), "фото 1.jpg");
    }

    #[test]
    fn percent_coding_round_trip() {
        let name = "Отчёт 100% & co.pdf";
        assert_eq!(percent_decode(&percent_encode(name)), name);
        assert_eq!(percent_decode("100%"), "100%");
    }

    #[test]
    fn tokens_are_long_and_different() {
        let (a, b) = (token().unwrap(), token().unwrap());
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
    }
}
