//! Ключ ИИ на Linux хранится в связке ключей (Secret Service: KWallet,
//! GNOME Keyring). В файле остаётся только отметка.

use std::collections::HashMap;

use secret_service::blocking::SecretService;
use secret_service::EncryptionType;

const MARK: &[u8] = b"secret-service:v1:";

fn attributes(id: &str) -> HashMap<&str, &str> {
    HashMap::from([("application", "dev.corpais.island"), ("id", id)])
}

fn failed(error: secret_service::Error) -> String {
    crate::trf!("Связка ключей недоступна (KWallet или GNOME Keyring): {error}", "Keyring unavailable (KWallet or GNOME Keyring): {error}")
}

/// Отдельный поток: блокирующий клиент нельзя вызывать изнутри асинхронного кода.
fn apart<T: Send>(action: impl FnOnce() -> Result<T, String> + Send) -> Result<T, String> {
    std::thread::scope(|scope| {
        scope
            .spawn(action)
            .join()
            .map_err(|_| crate::i18n::tr("Связка ключей не ответила", "The keyring did not respond").to_string())?
    })
}

fn store(id: &str, data: &[u8]) -> Result<Vec<u8>, String> {
    apart(|| {
        let service = SecretService::connect(EncryptionType::Dh).map_err(failed)?;
        let collection = service.get_default_collection().map_err(failed)?;
        collection.ensure_unlocked().map_err(failed)?;
        collection
            .create_item(if id.ends_with(":qbittorrent") { "CorpaIs: qBittorrent" } else { "CorpaIs: ключ ИИ" }, attributes(id), data, true, "text/plain")
            .map_err(failed)?;
        Ok([MARK, id.as_bytes()].concat())
    })
}

/// `action` получает найденную запись.
fn find<T: Send>(
    id: &str,
    action: impl Fn(&secret_service::blocking::Item) -> Result<T, secret_service::Error> + Send,
) -> Result<T, String> {
    apart(move || {
        let service = SecretService::connect(EncryptionType::Dh).map_err(failed)?;
        let found = service.search_items(attributes(id)).map_err(failed)?;
        let item = match found.unlocked.first() {
            Some(item) => item,
            None => {
                let item = found.locked.first().ok_or(crate::i18n::tr("Ключ не найден в связке", "Key not found in the keyring"))?;
                item.unlock().map_err(failed)?;
                item
            }
        };
        action(item).map_err(failed)
    })
}

/// Папка данных своя у переносного запуска: и запись в связке тогда своя.
fn id(service: &str) -> String {
    let base = std::env::var("CORPAIS_DATA_DIR").unwrap_or_else(|_| "ai-key".into());
    // У острова запись называется как до появления остальных ИИ.
    if service == crate::ai::ISLAND { base } else { format!("{base}:{service}") }
}

pub fn protect(service: &str, data: &[u8]) -> Result<Vec<u8>, String> {
    store(&id(service), data)
}

pub fn unprotect_for(service: &str, sealed: &[u8]) -> Result<Vec<u8>, String> {
    let own = id(service);
    if sealed.strip_prefix(MARK) != Some(own.as_bytes()) {
        return Err(crate::i18n::tr("Неверная запись в связке ключей", "Invalid keyring entry").into());
    }
    find(&own, |item| item.get_secret())
}

pub fn forget_checked(service: &str) -> Result<(), String> {
    find(&id(service), |item| item.delete())
}

pub fn unprotect(sealed: &[u8]) -> Result<Vec<u8>, String> {
    let id = sealed.strip_prefix(MARK).ok_or(crate::i18n::tr("Ключ сохранён на другой системе", "The key was saved on a different system"))?;
    let id = std::str::from_utf8(id).map_err(|e| e.to_string())?;
    find(id, |item| item.get_secret())
}

pub fn forget(service: &str) {
    let _ = find(&id(service), |item| item.delete());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "нужна настоящая связка ключей: cargo test secret -- --ignored"]
    fn secret_is_stored_and_returned() {
        // Своя запись: настоящий ключ пользователя тест не трогает.
        let id = format!("test-{}", std::process::id());
        let sealed = store(&id, b"secret").unwrap();
        let read = unprotect(&sealed);
        let removed = find(&id, |item| item.delete());
        assert_eq!(read.unwrap(), b"secret");
        removed.unwrap();
    }
}
