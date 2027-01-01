//! Запись основного экрана в MP4 (H.264) со звуком компьютера.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use tauri::{AppHandle, Manager, State};
use windows_capture::capture::{CaptureControl, Context, GraphicsCaptureApiHandler};
use windows_capture::encoder::{
    AudioSettingsBuilder, ContainerSettingsBuilder, VideoEncoder, VideoSettingsBuilder,
    VideoSettingsSubType,
};
use windows_capture::frame::Frame;
use windows_capture::graphics_capture_api::InternalCaptureControl;
use windows_capture::monitor::Monitor;
use windows_capture::settings::{
    ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
    MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
};

use crate::data::DataDir;
use crate::settings::Current;
use crate::sound::{remix, to_i16, Resampler};

const RATE: u32 = 48_000;

type Fail = Box<dyn std::error::Error + Send + Sync>;
/// Звук, ждущий отправки в кодировщик.
type Pending = Arc<Mutex<Vec<u8>>>;

struct Options {
    path: PathBuf,
    width: u32,
    height: u32,
    audio: Option<Pending>,
    fps: u32,
    high: bool,
}

struct Writer {
    encoder: Option<VideoEncoder>,
    audio: Option<Pending>,
}

impl Writer {
    fn send_audio(&mut self) -> Result<(), Fail> {
        let (Some(encoder), Some(audio)) = (self.encoder.as_mut(), &self.audio) else {
            return Ok(());
        };
        let data = audio.lock().map(|mut a| std::mem::take(&mut *a)).unwrap_or_default();
        if !data.is_empty() {
            encoder.send_audio_buffer(&data, 0)?;
        }
        Ok(())
    }
}

impl GraphicsCaptureApiHandler for Writer {
    type Flags = Options;
    type Error = Fail;

    fn new(context: Context<Options>) -> Result<Self, Fail> {
        let options = context.flags;
        let pixels = options.width * options.height;
        let encoder = VideoEncoder::new(
            VideoSettingsBuilder::new(options.width, options.height)
                .sub_type(VideoSettingsSubType::H264)
                .frame_rate(options.fps)
                .bitrate(if options.high {
                    (pixels * 8).clamp(8_000_000, 40_000_000)
                } else {
                    (pixels * 4).clamp(4_000_000, 20_000_000)
                }),
            AudioSettingsBuilder::new()
                .sample_rate(RATE)
                .channel_count(2)
                .disabled(options.audio.is_none()),
            ContainerSettingsBuilder::new(),
            &options.path,
        )?;
        Ok(Self {
            encoder: Some(encoder),
            audio: options.audio,
        })
    }

    fn on_frame_arrived(&mut self, frame: &mut Frame, _: InternalCaptureControl) -> Result<(), Fail> {
        if let Some(encoder) = self.encoder.as_mut() {
            encoder.send_frame(frame)?;
        }
        self.send_audio()
    }
}

/// Звук компьютера: петля с устройства вывода.
struct Loopback {
    stop: std::sync::mpsc::Sender<()>,
    thread: std::thread::JoinHandle<()>,
}

fn loopback(pending: Pending) -> Option<Loopback> {
    let (stop, stopped) = std::sync::mpsc::channel::<()>();
    let (ready, started) = std::sync::mpsc::channel::<bool>();
    let thread = std::thread::spawn(move || {
        let open = || -> Option<(cpal::Stream, cpal::Stream)> {
            let device = cpal::default_host().default_output_device()?;
            let config = device.default_output_config().ok()?;
            // Пока ничего не играет, петля молчит и звук отстаёт от видео.
            // Поток тишины заставляет её отдавать данные непрерывно.
            let silence = device
                .build_output_stream_raw(
                    config.clone().into(),
                    config.sample_format(),
                    |data: &mut cpal::Data, _| data.bytes_mut().fill(0),
                    |_| {},
                    None,
                )
                .ok()?;
            let channels = usize::from(config.channels());
            let mut resampler = Resampler::new(config.sample_rate(), RATE, 2);
            let capture = crate::voice::input_stream(&device, config, move |data| {
                let samples = resampler.push(&remix(data, channels, 2));
                if let Ok(mut pending) = pending.lock() {
                    pending.extend(samples.iter().flat_map(|&s| to_i16(s).to_le_bytes()));
                }
            })
            .ok()?;
            silence.play().ok()?;
            capture.play().ok()?;
            Some((silence, capture))
        };
        let streams = open();
        let _ = ready.send(streams.is_some());
        if streams.is_some() {
            let _ = stopped.recv();
        }
    });
    started.recv().ok()?.then_some(Loopback { stop, thread })
}

struct Active {
    control: CaptureControl<Writer, Fail>,
    sound: Option<Loopback>,
    path: PathBuf,
}

#[derive(Default)]
pub struct Recorder(Mutex<Option<Active>>);

impl Recorder {
    /// Идёт ли запись прямо сейчас.
    pub fn active(&self) -> bool {
        self.0.lock().is_ok_and(|a| a.is_some())
    }
}

/// Выбранные в настройках параметры записи.
fn wishes(app: &AppHandle) -> (u32, bool, bool, String) {
    app.state::<Current>()
        .0
        .lock()
        .map(|s| (s.record_fps, s.record_high, s.record_sound, s.record_folder.clone()))
        .unwrap_or((30, false, true, String::new()))
}

fn folder(app: &AppHandle) -> Result<PathBuf, String> {
    let chosen = wishes(app).3;
    if !chosen.is_empty() {
        return Ok(chosen.into());
    }
    if std::env::var_os("CORPAIS_DATA_DIR").is_some() {
        return Ok(app.state::<DataDir>().0.join("videos"));
    }
    let videos = app.path().video_dir().map_err(|e| e.to_string())?;
    Ok(videos.join("CorpaIs"))
}

fn file_name() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!(
        "Запись {:04}-{:02}-{:02} {:02}-{:02}-{:02}.mp4",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

fn start(
    path: PathBuf,
    monitor: Monitor,
    sound: &Option<Loopback>,
    pending: &Pending,
    border: DrawBorderSettings,
    quality: (u32, bool),
) -> Result<CaptureControl<Writer, Fail>, String> {
    // Кодировщику нужны чётные стороны.
    let options = Options {
        path,
        width: monitor.width().map_err(|e| e.to_string())? & !1,
        height: monitor.height().map_err(|e| e.to_string())? & !1,
        audio: sound.is_some().then(|| pending.clone()),
        fps: quality.0,
        high: quality.1,
    };
    let settings = Settings::new(
        monitor,
        CursorCaptureSettings::Default,
        border,
        SecondaryWindowSettings::Default,
        MinimumUpdateIntervalSettings::Default,
        DirtyRegionSettings::Default,
        ColorFormat::Bgra8,
        options,
    );
    Writer::start_free_threaded(settings).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn record_start(app: AppHandle, recorder: State<'_, Recorder>) -> Result<(), String> {
    let mut active = recorder.0.lock().map_err(|e| e.to_string())?;
    if active.is_some() {
        return Ok(());
    }
    let folder = folder(&app)?;
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let path = folder.join(file_name());
    let monitor = Monitor::primary().map_err(|e| e.to_string())?;

    let pending = Pending::default();
    let (fps, high, with_sound, _) = wishes(&app);
    let sound = if with_sound { loopback(pending.clone()) } else { None };
    // Старые версии Windows не умеют убирать жёлтую рамку захвата.
    let control = start(path.clone(), monitor, &sound, &pending, DrawBorderSettings::WithoutBorder, (fps, high))
        .or_else(|_| {
            start(path.clone(), monitor, &sound, &pending, DrawBorderSettings::Default, (fps, high))
        })?;
    *active = Some(Active { control, sound, path });
    Ok(())
}

/// Возвращает путь к готовому файлу.
#[tauri::command(async)]
pub fn record_stop(recorder: State<'_, Recorder>) -> Result<String, String> {
    let active = recorder.0.lock().map_err(|e| e.to_string())?.take();
    let active = active.ok_or(crate::i18n::tr("Запись не идёт", "No recording in progress"))?;
    if let Some(sound) = active.sound {
        let _ = sound.stop.send(());
        let _ = sound.thread.join();
    }
    let writer = active.control.callback();
    active.control.stop().map_err(|e| e.to_string())?;
    let mut writer = writer.lock();
    writer.send_audio().map_err(|e| e.to_string())?;
    let encoder = writer.encoder.take().ok_or(crate::i18n::tr("Кодировщик уже закрыт", "The encoder has already closed"))?;
    encoder.finish().map_err(|e| e.to_string())?;
    Ok(active.path.to_string_lossy().into_owned())
}
