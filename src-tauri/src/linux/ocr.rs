//! Текст с картинки на Linux: программа Tesseract с русским и английским.

use std::io::Write;
use std::process::Stdio;
use std::thread;

use tauri::ipc::{InvokeBody, Request};

use crate::linux::{self, output};

/// Языки из вывода `tesseract --list-langs`, которые нам нужны.
fn languages(list: &str) -> String {
    ["rus", "eng"]
        .into_iter()
        .filter(|wanted| list.lines().any(|l| l.trim() == *wanted))
        .collect::<Vec<_>>()
        .join("+")
}

fn recognize(png: &[u8]) -> Result<String, String> {
    const MISSING: &str = "Установите tesseract и языки: tesseract-data-rus и tesseract-data-eng";
    let list = output("tesseract", &["--list-langs"]).ok_or(MISSING)?;
    let languages = languages(&list);
    if languages.is_empty() {
        return Err(MISSING.into());
    }
    let mut child = linux::command("tesseract")
        .args(["stdin", "stdout", "-l", &languages])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut input = child.stdin.take().ok_or(crate::i18n::tr("Не удалось передать картинку", "Could not pass the image"))?;
    let data = png.to_vec();
    // Пишет отдельный поток: иначе полные буферы остановят обе программы.
    let writer = thread::spawn(move || input.write_all(&data));
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let _ = writer.join();
    if !out.status.success() {
        return Err(crate::i18n::tr("Tesseract не смог прочитать картинку", "Tesseract could not read the image").into());
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n"))
}

/// Тело запроса — PNG выделенной области.
#[tauri::command(async)]
pub fn ocr(request: Request<'_>) -> Result<String, String> {
    let InvokeBody::Raw(png) = request.body() else {
        return Err(crate::i18n::tr("Ожидалась картинка", "An image was expected").into());
    };
    recognize(png)
}

#[cfg(test)]
mod tests {
    #[test]
    fn picks_installed_languages() {
        let list = "List of available languages (3):\neng\nosd\nrus\n";
        assert_eq!(super::languages(list), "rus+eng");
        assert_eq!(super::languages("eng\nosd"), "eng");
        assert_eq!(super::languages("osd"), "");
    }
}
