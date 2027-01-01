//! Преобразование файлов: средствами самой Windows, а в Linux — через ffmpeg.
//! Результат ложится рядом с исходным файлом, сам он не меняется.

use crate::patience::aside;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Emitter};
use tauri_plugin_dialog::DialogExt;

/// Идёт одно преобразование за раз: эта метка его останавливает.
static STOP: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);

const FORMATS: [&str; 10] = ["mp3", "wav", "m4a", "flac", "mp4", "png", "jpg", "bmp", "tiff", "gif"];

/// Преобразует файл и возвращает путь к новому. Ход сообщает событием `convert-progress`.
#[tauri::command(async)]
pub fn convert(path: String, to: String, app: AppHandle) -> Result<String, String> {
    aside(|| {
        if !FORMATS.contains(&to.as_str()) {
            return Err(format!("Неизвестный формат: {to}"));
        }
        if !Path::new(&path).is_file() {
            return Err("Файл не найден".into());
        }
        if BUSY.swap(true, Ordering::SeqCst) {
            return Err("Дождитесь конца прошлого преобразования".into());
        }
        STOP.store(false, Ordering::SeqCst);
        // Свой поток: в общем другая команда могла включить режим COM, в котором
        // ответа от кодеков не дождаться.
        let done = std::thread::spawn(move || {
            system::convert(&path, &to, move |percent| {
                let _ = app.emit("convert-progress", percent);
            })
        })
        .join()
        .unwrap_or_else(|_| Err("Преобразование прервалось".into()));
        BUSY.store(false, Ordering::SeqCst);
        done
    })
}

/// Окно выбора файлов. Пустой список — человек передумал.
#[tauri::command(async)]
pub fn convert_pick(app: AppHandle) -> Vec<String> {
    aside(|| {
        app.dialog()
            .file()
            .set_title("Что преобразовать")
            .blocking_pick_files()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|file| file.into_path().ok())
            .map(|path| path.to_string_lossy().into_owned())
            .collect()
    })
}

#[tauri::command]
pub fn convert_stop() {
    STOP.store(true, Ordering::SeqCst);
}

#[cfg(windows)]
mod system {
    use std::path::Path;
    use std::sync::atomic::Ordering;
    use std::thread;
    use std::time::Duration;

    use windows::core::{Error, Result, HSTRING};
    use windows::Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapEncoder, BitmapPixelFormat, BitmapTransform, ColorManagementMode,
        ExifOrientationMode,
    };
    use windows::Media::MediaProperties::{AudioEncodingQuality, MediaEncodingProfile, VideoEncodingQuality};
    use windows::Media::Transcoding::{MediaTranscoder, TranscodeFailureReason};
    use windows::Storage::{CreationCollisionOption, FileAccessMode, StorageFile, StorageFolder};
    use windows_future::{AsyncActionProgressHandler, AsyncStatus};

    use super::STOP;

    fn russian(error: &Error) -> String {
        match error.code().0 as u32 {
            0x8007_0005 => "Нет доступа к файлу или папке".into(),
            0x8007_0070 => "На диске не хватает места".into(),
            // Картинка неизвестного вида, видео без кодека и просто «не вышло».
            0x8000_4005 | 0x8898_2F50 | 0x8898_2F8B | 0xC00D_36C4 | 0xC00D_5212 => "Windows не умеет читать этот файл".into(),
            _ => error.message().to_string(),
        }
    }

    pub fn convert(path: &str, to: &str, progress: impl Fn(f64) + Send + 'static) -> std::result::Result<String, String> {
        let source = StorageFile::GetFileFromPathAsync(&HSTRING::from(path))
            .and_then(|o| o.join())
            .map_err(|e| russian(&e))?;
        let place = Path::new(path);
        let folder = place.parent().unwrap_or(place).to_string_lossy().into_owned();
        let name = place.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let made = StorageFolder::GetFolderFromPathAsync(&HSTRING::from(folder))
            .and_then(|o| o.join())
            // Рядом уже может лежать такой файл: новый получит номер в скобках.
            .and_then(|f| f.CreateFileAsync(&HSTRING::from(format!("{name}.{to}")), CreationCollisionOption::GenerateUniqueName))
            .and_then(|o| o.join())
            .map_err(|e| russian(&e))?;
        let done = match to {
            "png" | "jpg" | "bmp" | "tiff" | "gif" => picture(&source, &made, to).map_err(|e| russian(&e)),
            _ => media(&source, &made, to, progress),
        };
        let result = made.Path().map(|p| p.to_string()).map_err(|e| russian(&e))?;
        if let Err(error) = done {
            // Недописанный файл не нужен.
            let _ = std::fs::remove_file(&result);
            return Err(error);
        }
        Ok(result)
    }

    fn picture(source: &StorageFile, made: &StorageFile, to: &str) -> Result<()> {
        let decoder = BitmapDecoder::CreateAsync(&source.OpenAsync(FileAccessMode::Read)?.join()?)?.join()?;
        // В JPEG и BMP прозрачности нет: под картинку ложится белый.
        let flat = matches!(to, "jpg" | "bmp");
        let pixels = decoder
            .GetPixelDataTransformedAsync(
                BitmapPixelFormat::Bgra8,
                BitmapAlphaMode::Straight,
                &BitmapTransform::new()?,
                ExifOrientationMode::RespectExifOrientation,
                ColorManagementMode::ColorManageToSRgb,
            )?
            .join()?;
        let mut bytes = pixels.DetachPixelData()?.to_vec();
        if flat {
            super::on_white(&mut bytes);
        }
        let id = match to {
            "png" => BitmapEncoder::PngEncoderId()?,
            "jpg" => BitmapEncoder::JpegEncoderId()?,
            "bmp" => BitmapEncoder::BmpEncoderId()?,
            "gif" => BitmapEncoder::GifEncoderId()?,
            _ => BitmapEncoder::TiffEncoderId()?,
        };
        let stream = made.OpenAsync(FileAccessMode::ReadWrite)?.join()?;
        let encoder = BitmapEncoder::CreateAsync(id, &stream)?.join()?;
        encoder.SetPixelData(
            BitmapPixelFormat::Bgra8,
            if flat { BitmapAlphaMode::Ignore } else { BitmapAlphaMode::Straight },
            decoder.OrientedPixelWidth()?,
            decoder.OrientedPixelHeight()?,
            decoder.DpiX()?,
            decoder.DpiY()?,
            &bytes,
        )?;
        encoder.FlushAsync()?.join()?;
        stream.Close()
    }

    fn profile(source: &StorageFile, to: &str) -> Result<MediaEncodingProfile> {
        let quality = AudioEncodingQuality::High;
        match to {
            "mp3" => MediaEncodingProfile::CreateMp3(quality),
            "wav" => MediaEncodingProfile::CreateWav(quality),
            "m4a" => MediaEncodingProfile::CreateM4a(quality),
            "flac" => MediaEncodingProfile::CreateFlac(quality),
            _ => {
                let made = MediaEncodingProfile::CreateMp4(VideoEncodingQuality::HD1080p)?;
                // Размер и частота — как у исходного видео, а не 1080p для всех.
                if let Ok(video) = MediaEncodingProfile::CreateFromFileAsync(source)?.join()?.Video() {
                    let (width, height) = (video.Width()? & !1, video.Height()? & !1);
                    let frames = video.FrameRate()?;
                    let (top, bottom) = (frames.Numerator()?.max(1), frames.Denominator()?.max(1));
                    if width > 0 && height > 0 {
                        let target = made.Video()?;
                        target.SetWidth(width)?;
                        target.SetHeight(height)?;
                        target.FrameRate()?.SetNumerator(top)?;
                        target.FrameRate()?.SetDenominator(bottom)?;
                        target.SetBitrate(super::bitrate(width, height, f64::from(top) / f64::from(bottom)))?;
                    }
                }
                Ok(made)
            }
        }
    }

    fn media(source: &StorageFile, made: &StorageFile, to: &str, progress: impl Fn(f64) + Send + 'static) -> std::result::Result<(), String> {
        let plain = |e: Error| russian(&e);
        let transcoder = MediaTranscoder::new().map_err(plain)?;
        let profile = profile(source, to).map_err(plain)?;
        let ready = transcoder
            .PrepareFileTranscodeAsync(source, made, &profile)
            .and_then(|o| o.join())
            .map_err(plain)?;
        if !ready.CanTranscode().map_err(plain)? {
            return Err(match ready.FailureReason().map_err(plain)? {
                TranscodeFailureReason::CodecNotFound => "В Windows нет кодека для этого файла".into(),
                TranscodeFailureReason::InvalidProfile => "В этот формат файл не преобразовать: возможно, в нём нет звука или видео".into(),
                _ => "Windows не смогла преобразовать файл: возможно, в нём нет звука".to_string(),
            });
        }
        let work = ready.TranscodeAsync().map_err(plain)?;
        work.SetProgress(&AsyncActionProgressHandler::new(move |_, percent| {
            progress(*percent);
            Ok(())
        }))
        .map_err(plain)?;
        loop {
            match work.Status().map_err(plain)? {
                AsyncStatus::Started => {
                    if STOP.load(Ordering::SeqCst) {
                        let _ = work.Cancel();
                    }
                    thread::sleep(Duration::from_millis(60));
                }
                AsyncStatus::Canceled => return Err("Отменено".into()),
                AsyncStatus::Completed => return Ok(()),
                _ => return Err(work.ErrorCode().map_or_else(|e| russian(&e), |code| russian(&code.into()))),
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod system {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::Ordering;
    use std::thread;
    use std::time::Duration;

    use super::STOP;
    use crate::linux;

    /// Рядом с исходным; занятое имя получает номер в скобках.
    fn free(path: &Path, to: &str) -> PathBuf {
        let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let mut place = path.with_extension(to);
        let mut number = 2;
        while place.exists() {
            place = path.with_file_name(format!("{name} ({number}).{to}"));
            number += 1;
        }
        place
    }

    pub fn convert(path: &str, to: &str, _: impl Fn(f64)) -> Result<String, String> {
        if !linux::has("ffmpeg") {
            return Err("Для преобразования установите ffmpeg".into());
        }
        let made = free(Path::new(path), to);
        let mut command = linux::command("ffmpeg");
        command.args(["-v", "error", "-n", "-i"]).arg(path);
        if ["mp3", "wav", "m4a", "flac"].contains(&to) {
            command.arg("-vn");
        }
        if ["png", "jpg", "bmp", "tiff"].contains(&to) {
            command.args(["-frames:v", "1"]);
        }
        let mut child = command
            .arg(&made)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        let done = loop {
            if STOP.load(Ordering::SeqCst) {
                let _ = child.kill();
                let _ = child.wait();
                break Err("Отменено".to_string());
            }
            match child.try_wait().map_err(|e| e.to_string())? {
                Some(status) if status.success() => break Ok(()),
                Some(_) => break Err("ffmpeg не смог преобразовать файл".into()),
                None => thread::sleep(Duration::from_millis(80)),
            }
        };
        if let Err(error) = done {
            let _ = std::fs::remove_file(&made);
            return Err(error);
        }
        Ok(made.to_string_lossy().into_owned())
    }
}

/// Кладёт прозрачное на белый лист.
#[cfg_attr(not(windows), allow(dead_code))]
fn on_white(bgra: &mut [u8]) {
    for pixel in bgra.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        for channel in &mut pixel[..3] {
            *channel = ((u32::from(*channel) * alpha + 255 * (255 - alpha)) / 255) as u8;
        }
        pixel[3] = 255;
    }
}

/// Поток видео, бит в секунду: по площади кадра и частоте.
#[cfg_attr(not(windows), allow(dead_code))]
fn bitrate(width: u32, height: u32, frames: f64) -> u32 {
    (f64::from(width) * f64::from(height) * frames.clamp(1.0, 120.0) * 0.12).clamp(800_000.0, 60_000_000.0) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transparent_becomes_white() {
        let mut pixels = [0, 0, 0, 0, 10, 20, 30, 255];
        on_white(&mut pixels);
        assert_eq!(pixels, [255, 255, 255, 255, 10, 20, 30, 255]);
    }

    /// Своя картинка туда и обратно средствами Windows.
    #[cfg(windows)]
    #[test]
    fn pictures_change_format() {
        let dir = std::env::temp_dir().join(format!("corpais-convert-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("красный.png");
        std::fs::write(&source, crate::image::encode_png(2, 1, &[255, 0, 0, 255, 0, 0, 0, 0]).unwrap()).unwrap();
        for (format, start) in [("jpg", &[0xFF, 0xD8][..]), ("bmp", b"BM"), ("gif", b"GIF8"), ("tiff", b"II")] {
            let made = system::convert(&source.to_string_lossy(), format, |_| {}).unwrap();
            assert!(std::fs::read(&made).unwrap().starts_with(start), "{format}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn bitrate_follows_the_picture() {
        assert!(bitrate(1920, 1080, 60.0) > bitrate(1920, 1080, 30.0));
        assert_eq!(bitrate(160, 90, 24.0), 800_000);
    }
}
