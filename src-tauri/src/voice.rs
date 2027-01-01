//! Голос в текст: запись с микрофона и распознавание — на месте или выбранным сервисом.

use std::io::Cursor;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Sample, SampleFormat, SizedSample, FromSample};
use tauri::{AppHandle, Emitter, State, WebviewWindow};

use crate::ai;
use crate::data::DataDir;
use crate::input::{self, Typing};
use crate::speech;
use crate::sound::{remix, to_i16, Resampler};

/// Частоты, которой хватает распознаванию речи.
const RATE: u32 = 16_000;
/// Дольше этого запись обрывается сама.
const LIMIT: usize = RATE as usize * 600;

struct Active {
    stop: Sender<()>,
    done: Receiver<Vec<i16>>,
}

#[derive(Default)]
pub struct Voice(Mutex<Option<Active>>);

/// Строит входной поток для любого формата устройства и отдаёт числа с плавающей точкой.
pub fn input_stream(
    device: &cpal::Device,
    config: cpal::SupportedStreamConfig,
    mut take: impl FnMut(&[f32]) + Send + 'static,
) -> Result<cpal::Stream, String> {
    fn build<T>(
        device: &cpal::Device,
        config: cpal::StreamConfig,
        mut take: impl FnMut(&[f32]) + Send + 'static,
    ) -> Result<cpal::Stream, cpal::Error>
    where
        T: SizedSample,
        f32: FromSample<T>,
    {
        let mut buffer = Vec::new();
        device.build_input_stream(
            config,
            move |data: &[T], _: &cpal::InputCallbackInfo| {
                buffer.clear();
                buffer.extend(data.iter().map(|&s| f32::from_sample(s)));
                take(&buffer);
            },
            |error| eprintln!("звук: {error}"),
            None,
        )
    }
    let format = config.sample_format();
    let config = config.into();
    match format {
        SampleFormat::F32 => build::<f32>(device, config, move |d| take(d)),
        SampleFormat::I16 => build::<i16>(device, config, move |d| take(d)),
        SampleFormat::I32 => build::<i32>(device, config, move |d| take(d)),
        SampleFormat::U16 => build::<u16>(device, config, move |d| take(d)),
        other => return Err(crate::trf!("Неподдерживаемый формат звука: {other}", "Unsupported audio format: {other}")),
    }
    .map_err(|e| e.to_string())
}

/// Запись идёт в своём потоке: поток звука нельзя передавать между потоками.
fn record(
    app: AppHandle,
    started: Sender<Result<(), String>>,
    stop: Receiver<()>,
    done: Sender<Vec<i16>>,
) {
    let samples = Arc::new(Mutex::new(Vec::<i16>::new()));
    let level = Arc::new(Mutex::new(0f32));
    let open = || -> Result<cpal::Stream, String> {
        let device = cpal::default_host()
            .default_input_device()
            .ok_or(crate::i18n::tr("Микрофон не найден", "Microphone not found"))?;
        let config = device.default_input_config().map_err(|e| e.to_string())?;
        let channels = usize::from(config.channels());
        let mut resampler = Resampler::new(config.sample_rate(), RATE, 1);
        let (sink, meter) = (samples.clone(), level.clone());
        let stream = input_stream(&device, config, move |data| {
            let mono = resampler.push(&remix(data, channels, 1));
            if let Ok(mut peak) = meter.lock() {
                *peak = mono.iter().fold(*peak, |max, s| max.max(s.abs()));
            }
            if let Ok(mut sink) = sink.lock() {
                if sink.len() < LIMIT {
                    sink.extend(mono.iter().map(|&s| to_i16(s)));
                }
            }
        })?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(stream)
    };
    let stream = match open() {
        Ok(stream) => stream,
        Err(error) => {
            let _ = started.send(Err(error));
            return;
        }
    };
    let _ = started.send(Ok(()));
    while stop.recv_timeout(Duration::from_millis(100)).is_err_and(|e| {
        e == std::sync::mpsc::RecvTimeoutError::Timeout
    }) {
        let peak = level.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default();
        let _ = app.emit("voice-level", peak);
    }
    drop(stream);
    let recorded = samples.lock().map(|mut s| std::mem::take(&mut *s)).unwrap_or_default();
    let _ = done.send(recorded);
}

fn wav(samples: &[i16]) -> Result<Vec<u8>, String> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut out = Cursor::new(Vec::new());
    let mut writer = hound::WavWriter::new(&mut out, spec).map_err(|e| e.to_string())?;
    for &sample in samples {
        writer.write_sample(sample).map_err(|e| e.to_string())?;
    }
    writer.finalize().map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

#[tauri::command(async)]
pub fn voice_start(app: AppHandle, voice: State<'_, Voice>) -> Result<(), String> {
    let mut active = voice.0.lock().map_err(|e| e.to_string())?;
    if active.is_some() {
        return Ok(());
    }
    let (started_tx, started_rx) = channel();
    let (stop_tx, stop_rx) = channel();
    let (done_tx, done_rx) = channel();
    thread::spawn(move || record(app, started_tx, stop_rx, done_tx));
    started_rx.recv().map_err(|e| e.to_string())??;
    *active = Some(Active { stop: stop_tx, done: done_rx });
    Ok(())
}

fn finish(voice: &Voice) -> Result<Vec<i16>, String> {
    let active = voice.0.lock().map_err(|e| e.to_string())?.take();
    let active = active.ok_or(crate::i18n::tr("Запись не идёт", "No recording in progress"))?;
    let _ = active.stop.send(());
    active.done.recv().map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn voice_cancel(voice: State<'_, Voice>) {
    let _ = finish(&voice);
}

/// Останавливает запись, распознаёт и кладёт текст в буфер.
#[tauri::command]
pub async fn voice_stop(
    window: WebviewWindow,
    voice: State<'_, Voice>,
    dir: State<'_, DataDir>,
    typing: State<'_, Typing>,
) -> Result<String, String> {
    let auto_insert = ai::read_config(&dir, ai::ISLAND)?.auto_insert;
    let samples = finish(&voice)?;
    if samples.len() < RATE as usize / 2 {
        return Err(crate::i18n::tr("Слишком короткая запись", "Recording is too short").into());
    }
    let config = ai::read_config(&dir, ai::ISLAND)?;
    let text = if ai::speaks_locally(&dir) {
        let folder = DataDir(dir.0.clone());
        tauri::async_runtime::spawn_blocking(move || speech::transcribe(&folder, &samples, &config.speech_language))
            .await
            .map_err(|e| e.to_string())??
    } else {
        ai::transcribe(&dir, wav(&samples)?).await?
    };
    if text.is_empty() {
        return Err(crate::i18n::tr("Речь не распознана", "Speech was not recognized").into());
    }
    crate::clipboard::with_clipboard(|c| c.set_text(text.clone()))?;
    if auto_insert {
        input::paste(&window, &typing)?;
    }
    Ok(text)
}
