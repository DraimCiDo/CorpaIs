//! Текст с картинки средствами Windows: русский и английский распознаватели
//! читают одно и то же, и для каждой строки берётся более правдоподобный.

use crate::patience::aside;
use tauri::ipc::{InvokeBody, Request};
use windows::core::HSTRING;
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapDecoder, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};

#[derive(Debug, Clone)]
struct Line {
    top: f32,
    height: f32,
    text: String,
}

fn bitmap(png: &[u8]) -> windows::core::Result<SoftwareBitmap> {
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(png)?;
    writer.StoreAsync()?.join()?;
    writer.DetachStream()?;
    stream.Seek(0)?;
    let decoder = BitmapDecoder::CreateAsync(&stream)?.join()?;
    decoder.GetSoftwareBitmapAsync()?.join()
}

fn read(image: &SoftwareBitmap, language: &str) -> windows::core::Result<Vec<Line>> {
    let language = Language::CreateLanguage(&HSTRING::from(language))?;
    let engine = OcrEngine::TryCreateFromLanguage(&language)?;
    let result = engine.RecognizeAsync(image)?.join()?;
    let mut lines = Vec::new();
    for line in result.Lines()? {
        let (mut top, mut bottom) = (f32::MAX, 0f32);
        for word in line.Words()? {
            let area = word.BoundingRect()?;
            top = top.min(area.Y);
            bottom = bottom.max(area.Y + area.Height);
        }
        lines.push(Line {
            top,
            height: bottom - top,
            text: line.Text()?.to_string(),
        });
    }
    Ok(lines)
}

fn cyrillic(c: char) -> bool {
    matches!(c, 'а'..='я' | 'А'..='Я' | 'ё' | 'Ё')
}

/// Насколько строка похожа на настоящий текст: слова из букв одного алфавита
/// с гласными. Распознаватель чужого языка выдаёт смесь и набор согласных.
fn score(text: &str, russian: bool) -> i32 {
    const VOWELS: &str = "аеёиоуыэюяАЕЁИОУЫЭЮЯaeiouyAEIOUY";
    text.split(|c: char| !c.is_alphabetic())
        .filter(|word| !word.is_empty())
        .map(|word| {
            let own = word.chars().all(|c| if russian { cyrillic(c) } else { c.is_ascii_alphabetic() });
            let length = word.chars().count() as i32;
            let readable = length < 3 || word.chars().any(|c| VOWELS.contains(c));
            // Заглавные посреди слова — обычный признак чтения чужих букв.
            let odd_case = word.chars().skip(1).any(char::is_uppercase)
                && word.chars().any(char::is_lowercase);
            if own && readable && !odd_case {
                length
            } else {
                -length
            }
        })
        .sum()
}

fn merge(russian: Vec<Line>, english: Vec<Line>) -> String {
    let mut lines = russian;
    for other in english {
        let middle = other.top + other.height / 2.0;
        match lines
            .iter_mut()
            .find(|l| middle >= l.top && middle <= l.top + l.height)
        {
            Some(line) => {
                if score(&other.text, false) > score(&line.text, true) {
                    line.text = other.text;
                }
            }
            None => lines.push(other),
        }
    }
    lines.sort_by(|a, b| a.top.total_cmp(&b.top));
    lines.into_iter().map(|l| l.text).collect::<Vec<_>>().join("\n")
}

fn recognize(png: &[u8]) -> Result<String, String> {
    let image = bitmap(png).map_err(|e| e.message())?;
    let russian = read(&image, "ru");
    let english = read(&image, "en-US");
    if russian.is_err() && english.is_err() {
        return Err(crate::i18n::tr("В Windows нет распознавателя текста. Добавьте язык в параметрах", "Windows has no text recognizer. Add a language in Settings").into());
    }
    Ok(merge(russian.unwrap_or_default(), english.unwrap_or_default()))
}

/// Тело запроса — PNG выделенной области.
#[tauri::command(async)]
pub fn ocr(request: Request<'_>) -> Result<String, String> {
    aside(|| {
        let InvokeBody::Raw(png) = request.body() else {
            return Err(crate::i18n::tr("Ожидалась картинка", "An image was expected").into());
        };
        recognize(png)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(top: f32, text: &str) -> Line {
        Line { top, height: 20.0, text: text.into() }
    }

    #[test]
    fn each_line_comes_from_the_right_recognizer() {
        let russian = vec![line(0.0, "Привет, мир"), line(30.0, "Неllо wоrld")];
        let english = vec![line(1.0, "npklBeT, MklP"), line(31.0, "Hello world"), line(60.0, "tail")];
        assert_eq!(merge(russian, english), "Привет, мир\nHello world\ntail");
    }
}
