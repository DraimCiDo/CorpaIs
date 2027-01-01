//! Распознавание речи на этом компьютере: модель Whisper, без ключей и сервисов.
//! Модель скачивается один раз, при первой диктовке. Звук никуда не отправляется.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use futures_util::StreamExt;
use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, State};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

use crate::ai;
use crate::data::DataDir;

const NAME: &str = "ggml-small-q5_1.bin";
const ADDRESS: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small-q5_1.bin";
const SIZE: u64 = 190_085_487;
const SHA256: &str = "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb";
/// Тише этого — выключенный микрофон или тишина: модель на них выдумывает слова.
const SILENCE: f32 = 0.008;

/// Идущая загрузка: `None` — не идёт, `Some(n)` — её номер.
#[derive(Default)]
pub struct Loading {
    now: Mutex<Option<u64>>,
    last: AtomicU64,
}

impl Loading {
    fn is(&self, number: u64) -> bool {
        self.now.lock().is_ok_and(|now| *now == Some(number))
    }
}

#[derive(Serialize)]
pub struct Status {
    /// Можно говорить: модель на месте или выбран сервис.
    ready: bool,
    /// Распознаёт этот компьютер, а не сервис.
    local: bool,
    downloaded: bool,
    size: u64,
}

fn model(dir: &DataDir) -> PathBuf {
    dir.0.join("speech").join(NAME)
}

fn downloaded(dir: &DataDir) -> bool {
    fs::metadata(model(dir)).is_ok_and(|file| file.len() == SIZE)
}

#[tauri::command(async)]
pub fn speech_status(dir: State<'_, DataDir>) -> Status {
    let local = ai::speaks_locally(&dir);
    let downloaded = downloaded(&dir);
    Status { ready: !local || downloaded, local, downloaded, size: SIZE }
}

/// Скачивает модель; ход сообщается событием `speech-progress` в процентах.
#[tauri::command]
pub async fn speech_download(
    app: AppHandle,
    dir: State<'_, DataDir>,
    loading: State<'_, Loading>,
) -> Result<(), String> {
    if downloaded(&dir) {
        return Ok(());
    }
    let mine = loading.last.fetch_add(1, Ordering::SeqCst) + 1;
    {
        let mut now = loading.now.lock().map_err(|e| e.to_string())?;
        if now.is_some() {
            return Err(crate::i18n::tr("Модель уже скачивается", "The model is already downloading").into());
        }
        *now = Some(mine);
    }
    let result = fetch(&app, &dir, || loading.is(mine)).await;
    if let Ok(mut now) = loading.now.lock() {
        if *now == Some(mine) {
            *now = None;
        }
    }
    result
}

#[tauri::command]
pub fn speech_cancel(loading: State<'_, Loading>) {
    if let Ok(mut now) = loading.now.lock() {
        *now = None;
    }
}

#[tauri::command(async)]
pub fn speech_remove(dir: State<'_, DataDir>) -> Result<(), String> {
    match fs::remove_file(model(&dir)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

async fn fetch(app: &AppHandle, dir: &DataDir, wanted: impl Fn() -> bool) -> Result<(), String> {
    let path = model(dir);
    // Имя своё у каждой попытки: отменённая не допишет в файл следующей.
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::create_dir_all(path.parent().ok_or(crate::i18n::tr("Нет папки данных", "Data directory unavailable"))?).map_err(|e| e.to_string())?;
    let run = async {
        let response = ai::client(&ai::read_config(dir, ai::ISLAND)?)?
            .get(ADDRESS)
            .send()
            .await
            .map_err(ai::network)?;
        let mut stream = ai::checked(response).await?.bytes_stream();
        let mut file = fs::File::create(&temporary).map_err(|e| e.to_string())?;
        let (mut done, mut shown, mut hash) = (0u64, 101, Sha256::new());
        loop {
            let next = tokio_timeout(stream.next()).await?;
            let Some(chunk) = next else { break };
            if !wanted() {
                return Err(crate::i18n::tr("Загрузка отменена", "Download cancelled").to_string());
            }
            let chunk = chunk.map_err(ai::network)?;
            file.write_all(&chunk).map_err(|e| e.to_string())?;
            hash.update(&chunk);
            done += chunk.len() as u64;
            let percent = (done * 100 / SIZE).min(100);
            if percent != shown {
                shown = percent;
                let _ = app.emit("speech-progress", percent);
            }
        }
        let sum: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if sum != SHA256 {
            return Err(crate::i18n::tr("Модель скачалась с ошибкой. Попробуйте ещё раз", "The model download failed. Try again").into());
        }
        file.sync_all().map_err(|e| e.to_string())?;
        drop(file);
        fs::rename(&temporary, &path).map_err(|e| e.to_string())
    };
    let result = run.await;
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

/// Сеть может замолчать без ошибки.
async fn tokio_timeout<T>(next: impl std::future::Future<Output = T>) -> Result<T, String> {
    tokio::time::timeout(Duration::from_secs(30), next)
        .await
        .map_err(|_| crate::i18n::tr("Загрузка остановилась. Проверьте интернет и попробуйте ещё раз", "Download stopped. Check your internet connection and try again").into())
}

/// Сборка рассчитана на AVX2: без него программа упала бы.
fn supported() -> bool {
    #[cfg(target_arch = "x86_64")]
    return is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") && is_x86_feature_detected!("f16c");
    #[cfg(not(target_arch = "x86_64"))]
    true
}

/// Модель всегда слушает окно в 30 секунд, а короткую фразу дополняет тишиной.
/// Окно по длине записи отвечает в разы быстрее; запас нужен, чтобы не терять конец.
fn context_for(samples: usize) -> i32 {
    const FULL: usize = 1500;
    // 50 шагов в секунду при 16 000 отсчётов.
    let needed = samples / 320 + 256;
    if needed >= FULL { 0 } else { needed.max(512) as i32 }
}

/// Модель приписывает тишине такие концовки: их было много в субтитрах, на которых она училась.
fn invented(text: &str) -> bool {
    let text = text.trim().to_lowercase();
    text.starts_with("субтитры ")
        || text.starts_with("редактор субтитров")
        || text.starts_with("продолжение следует")
        || (text.starts_with('[') && text.ends_with(']'))
        || (text.starts_with('(') && text.ends_with(')'))
}

/// Долгая работа процессора: вызывается в своём потоке.
pub fn transcribe(dir: &DataDir, samples: &[i16], language: &str) -> Result<String, String> {
    if !supported() {
        return Err(crate::i18n::tr("Процессор слишком старый для распознавания. Выберите сервис в настройках «Голос в текст»", "Your processor is too old for speech recognition. Choose a service in Speech to Text settings").into());
    }
    if !downloaded(dir) {
        return Err(crate::i18n::tr("Модель распознавания ещё не скачана", "The recognition model has not been downloaded yet").into());
    }
    let samples: Vec<f32> = samples.iter().map(|&s| f32::from(s) / 32768.0).collect();
    if samples.iter().fold(0f32, |max, s| max.max(s.abs())) < SILENCE {
        return Err(crate::i18n::tr("Микрофон молчит. Проверьте, что он включён и выбран в Windows", "No microphone input. Check that the microphone is enabled and selected in Windows").into());
    }
    whisper_rs::install_logging_hooks();
    let failed = |e: whisper_rs::WhisperError| crate::trf!("Распознавание не запустилось: {e}", "Speech recognition could not start: {e}");
    let context = WhisperContext::new_with_params(model(dir), WhisperContextParameters::default()).map_err(failed)?;
    let mut state = context.create_state().map_err(failed)?;
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_language(Some(if language.is_empty() { "auto" } else { language }));
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    params.set_n_threads((threads / 2).clamp(2, 8) as i32);
    params.set_audio_ctx(context_for(samples.len()));
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_special(false);
    params.set_print_timestamps(false);
    params.set_suppress_nst(true);
    state.full(params, &samples).map_err(failed)?;
    let text: Vec<String> = state
        .as_iter()
        .filter(|segment| segment.no_speech_probability() < 0.7)
        .filter_map(|segment| segment.to_str_lossy().ok().map(|t| t.trim().to_string()))
        .filter(|t| !t.is_empty() && !invented(t))
        .collect();
    Ok(text.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_phrases_get_a_short_window() {
        assert_eq!(context_for(16_000), 512);
        assert_eq!(context_for(16_000 * 10), 756);
        assert_eq!(context_for(16_000 * 60), 0);
    }

    #[test]
    fn made_up_endings_are_dropped() {
        assert!(invented(" Продолжение следует..."));
        assert!(invented("[музыка]"));
        assert!(!invented("Позвони маме"));
    }

    #[test]
    #[ignore = "нужны модель и запись: CORPAIS_DATA_DIR и CORPAIS_WAV"]
    fn hears_a_recording() {
        let dir = DataDir(std::env::var_os("CORPAIS_DATA_DIR").unwrap().into());
        let samples: Vec<i16> = hound::WavReader::open(std::env::var("CORPAIS_WAV").unwrap())
            .unwrap()
            .samples::<i16>()
            .map(Result::unwrap)
            .collect();
        let started = std::time::Instant::now();
        println!("{:?} за {:?}", transcribe(&dir, &samples, ""), started.elapsed());
        assert!(transcribe(&dir, &vec![0; 32_000], "").is_err());
    }
}
