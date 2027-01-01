//! Папки на серверах SFTP и FTP в окне «Файлы». Для окна это обычные адреса
//! вида `sftp://имя@сервер/папка`; пароля в них не бывает, его хранит Windows.

use std::path::PathBuf;

use pixelr::files::server::{self, Fail, Spot, Task};
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use super::act::{for_good, on_thread};
use super::look::{far_rows, Row};

/// Чего сервер ждёт от человека, прежде чем ответить.
#[derive(Serialize, Debug, PartialEq)]
#[serde(tag = "what", rename_all = "camelCase")]
pub enum Need {
    /// Имя и пароль; `wrong` — прежние не подошли.
    SignIn { user: String, wrong: bool },
    /// Сервер незнаком: человек должен признать его ключ.
    Key { print: String },
}

#[derive(Serialize, Default, Debug)]
pub struct Answer {
    rows: Vec<Row>,
    /// Что появилось на этом компьютере.
    made: Vec<PathBuf>,
    /// Сначала нужно согласие. Ничего ещё не сделано.
    ask: Option<String>,
    need: Option<Need>,
}

fn spot(address: &str) -> Result<Spot, String> {
    // Пароль из адреса сюда не доходит: его раньше забирает `fx_server_enter`.
    Spot::read(address).map(|s| s.0).ok_or_else(|| crate::i18n::tr("Не похоже на адрес сервера. Например: sftp://имя@example.com", "Invalid server address. Example: sftp://username@example.com").into())
}

fn answered(at: &Spot, done: Result<Answer, Fail>) -> Result<Answer, String> {
    let need = match done {
        Ok(answer) => return Ok(answer),
        Err(Fail::SignIn { wrong }) => Need::SignIn { user: at.server.user.clone(), wrong },
        Err(Fail::NewKey(print)) => Need::Key { print },
        Err(other) => return Err(other.words()),
    };
    Ok(Answer { need: Some(need), ..Default::default() })
}

#[tauri::command]
pub async fn fx_far_list(folder: String) -> Result<Answer, String> {
    let at = spot(&folder)?;
    // У соединения свой планировщик, а внутри чужого он не запускается.
    let read = move || answered(&at, server::list(&at).map(|list| Answer { rows: far_rows(&list), ..Default::default() }));
    tauri::async_runtime::spawn_blocking(read).await.map_err(|e| e.to_string())?
}

#[derive(Deserialize, Debug)]
#[serde(tag = "what", rename_all = "camelCase")]
pub enum Far {
    /// Имена и «это папка». `look`: только посмотреть, во временную папку.
    Fetch { from: String, names: Vec<(String, bool)>, to: PathBuf, look: bool },
    Put { files: Vec<PathBuf>, to: String },
    /// Всегда насовсем: корзины на сервере нет.
    Erase { at: String, names: Vec<(String, bool)> },
    Folder { at: String, name: String },
    Rename { at: String, from: String, to: String },
}

/// Имя, а не путь: иначе удалилось бы или переименовалось не то.
fn plain(name: &str) -> Result<(), String> {
    if ["", ".", ".."].contains(&name) || name.contains(['/', '\0', '\r', '\n']) {
        return Err(crate::i18n::tr("Такое имя на сервере не подходит", "That name is not allowed on the server").into());
    }
    Ok(())
}

fn task(far: Far, sure: bool) -> Result<Result<Task, String>, String> {
    let all = |names: &[(String, bool)]| names.iter().try_for_each(|(name, _)| plain(name));
    Ok(Ok(match far {
        Far::Fetch { from, names, to, look } => {
            all(&names)?;
            Task::Fetch { from: spot(&from)?, names, to: if look { server::look_dir() } else { to }, open: look }
        }
        Far::Put { files, to } => Task::Put { files, to: spot(&to)? },
        Far::Erase { at, names } => {
            all(&names)?;
            if !sure {
                let paths: Vec<PathBuf> = names.iter().map(|(name, _)| name.into()).collect();
                return Ok(Err(crate::trf!("{} Корзины на сервере нет: вернуть будет нельзя.", "{} The server has no recycle bin: deletion cannot be undone.", for_good(&paths))));
            }
            Task::Delete { at: spot(&at)?, names }
        }
        Far::Folder { at, name } => {
            plain(&name)?;
            Task::Folder { at: spot(&at)?, name }
        }
        Far::Rename { at, from, to } => {
            plain(&from)?;
            plain(&to)?;
            Task::Rename { at: spot(&at)?, from, to }
        }
    }))
}

#[tauri::command]
pub async fn fx_far(id: u32, far: Far, sure: bool, app: AppHandle) -> Result<Answer, String> {
    let task = match task(far, sure)? {
        Ok(task) => task,
        Err(question) => return Ok(Answer { ask: Some(question), ..Default::default() }),
    };
    let done = on_thread(id, task.title(), app, move |_, progress, _| {
        let at = task.server().clone();
        answered(&at, task.run(progress).map(|made| Answer { made, ..Default::default() }))
    });
    done.await?
}

#[derive(Serialize)]
pub struct Known {
    address: String,
    name: String,
    user: String,
}

#[tauri::command(async)]
pub fn fx_servers() -> Vec<Known> {
    server::all().into_iter().map(|s| Known { address: s.address().into(), name: s.server.host.clone(), user: s.server.user.clone() }).collect()
}

/// Запоминает, кем входить, и отвечает адресом без пароля. `keep`: и в список слева.
#[tauri::command(async)]
pub fn fx_server_enter(address: String, user: Option<String>, password: Option<String>, keep: bool) -> Result<String, String> {
    let (old, inside) = Spot::read(&address).ok_or(crate::i18n::tr("Не похоже на адрес сервера. Например: sftp://имя@example.com", "Invalid server address. Example: sftp://username@example.com"))?;
    let at = user.filter(|u| !u.trim().is_empty()).map_or_else(|| old.clone(), |u| old.with_user(u.trim()));
    if let Some(word) = password.filter(|p| !p.is_empty()).or(inside) {
        if at.server.user.is_empty() {
            return Err(crate::i18n::tr("К паролю нужно имя", "A username is required with the password").into());
        }
        server::keep_password(&at.server, Some(&word)).map_err(|e| e.message())?;
    }
    let all = server::all();
    let is_kept = |s: &Spot| all.iter().any(|k| k.server == s.server);
    if (keep || is_kept(&old)) && !is_kept(&at) {
        server::keep(&at, true).map_err(|e| e.to_string())?;
        // Вошли под другим именем: прежняя строка больше не нужна.
        if !keep && is_kept(&old) {
            server::keep(&old, false).map_err(|e| e.to_string())?;
        }
    }
    Ok(at.address().into())
}

/// Человек сверил ключ и признал сервер своим.
#[tauri::command(async)]
pub fn fx_server_trust(address: String, print: String) -> Result<(), String> {
    server::trust(&spot(&address)?.server, Some(&print)).map_err(|e| e.to_string())
}

/// Убирает из списка вместе с паролем и ключом. На самом сервере ничего не меняется.
#[tauri::command(async)]
pub fn fx_server_forget(address: String) -> Result<(), String> {
    let at = spot(&address)?;
    server::keep(&at, false).map_err(|e| e.to_string())?;
    server::keep_password(&at.server, None).map_err(|e| e.message())
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: &str = "sftp://me@example.com/~/docs";

    #[test]
    fn a_server_loses_nothing_without_consent_and_only_by_name() {
        let erase = |name: &str| Far::Erase { at: AT.into(), names: vec![(name.into(), true)] };
        assert!(task(erase("старое"), false).unwrap().unwrap_err().contains("«старое» насовсем"));
        assert!(matches!(task(erase("старое"), true), Ok(Ok(Task::Delete { .. }))));
        for name in ["", ".", "..", "a/b", "../x", "a\nDELE b"] {
            assert!(task(erase(name), true).is_err(), "{name}");
            assert!(task(Far::Rename { at: AT.into(), from: "a".into(), to: name.into() }, true).is_err(), "{name}");
            assert!(task(Far::Folder { at: AT.into(), name: name.into() }, true).is_err(), "{name}");
        }
        assert!(task(Far::Folder { at: r"C:\Windows".into(), name: "a".into() }, true).is_err());
    }

    #[test]
    fn what_the_server_wants_reaches_the_window() {
        let at = spot(AT).unwrap();
        let need = |fail| answered(&at, Err(fail)).map(|a| a.need);
        assert_eq!(need(Fail::SignIn { wrong: true }), Ok(Some(Need::SignIn { user: "me".into(), wrong: true })));
        assert_eq!(need(Fail::NewKey("SHA256:x".into())), Ok(Some(Need::Key { print: "SHA256:x".into() })));
        assert!(need(Fail::OtherKey).unwrap_err().contains("не тот ключ"));
    }
}
