//! Значки программ, окон и области уведомлений как картинки для интерфейса.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use windows::core::{GUID, HSTRING};
use windows::Win32::Foundation::{HWND, LPARAM, PROPERTYKEY, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetObjectW, SelectObject, BITMAP, BITMAPINFO,
    BITMAPINFOHEADER, DIB_RGB_COLORS,
};
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{IShellItem2, SHCreateItemFromParsingName};
use windows::Win32::UI::WindowsAndMessaging::{
    DrawIconEx, GetClassLongPtrW, GetIconInfo, SendMessageTimeoutW, DI_MASK, DI_NORMAL, GCLP_HICON, HICON, ICONINFO,
    ICON_BIG, SMTO_ABORTIFHUNG, WM_GETICON,
};

use crate::{image, launcher};

const PKEY_APP_ID: PROPERTYKEY =
    PROPERTYKEY { fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), pid: 5 };
const PKEY_LINK_TARGET: PROPERTYKEY =
    PROPERTYKEY { fmtid: GUID::from_u128(0xb9b4b3fc_2b51_4a42_b5d8_324146afcf25), pid: 2 };

/// Рисует значок на пустом листе; `mask` — его форму вместо цвета.
unsafe fn draw(icon: HICON, width: i32, height: i32, mask: bool) -> Option<Vec<u8>> {
    let header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let canvas = CreateCompatibleDC(None);
    let mut bits = std::ptr::null_mut();
    let made = CreateDIBSection(Some(canvas), &header, DIB_RGB_COLORS, &mut bits, None, 0);
    let pixels = made.ok().and_then(|sheet| {
        let before = SelectObject(canvas, sheet.into());
        let drawn = DrawIconEx(canvas, 0, 0, icon, width, height, 0, None, if mask { DI_MASK } else { DI_NORMAL });
        let copy = drawn
            .is_ok()
            .then(|| std::slice::from_raw_parts(bits as *const u8, (width * height * 4) as usize).to_vec());
        SelectObject(canvas, before);
        let _ = DeleteObject(sheet.into());
        copy
    });
    let _ = DeleteDC(canvas);
    pixels
}

/// BGRA с умноженной прозрачностью — в обычный RGBA. У старых значков
/// прозрачности нет, её заменяет маска: чёрное видно.
fn to_rgba(mut pixels: Vec<u8>, mask: impl FnOnce() -> Option<Vec<u8>>) -> Vec<u8> {
    if pixels.chunks_exact(4).all(|p| p[3] == 0) {
        let mask = mask().unwrap_or_default();
        for (i, pixel) in pixels.chunks_exact_mut(4).enumerate() {
            pixel[3] = if mask.get(i * 4).is_none_or(|v| *v == 0) { 255 } else { 0 };
        }
    }
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
        let alpha = u32::from(pixel[3]);
        if alpha > 0 && alpha < 255 {
            for channel in &mut pixel[..3] {
                *channel = (u32::from(*channel) * 255 / alpha).min(255) as u8;
            }
        }
    }
    pixels
}

pub fn icon_url(icon: HICON) -> Option<String> {
    unsafe {
        let mut info = ICONINFO::default();
        GetIconInfo(icon, &mut info).ok()?;
        let mut size = BITMAP::default();
        let colored = !info.hbmColor.is_invalid();
        let source = if colored { info.hbmColor } else { info.hbmMask };
        GetObjectW(source.into(), size_of::<BITMAP>() as i32, Some((&mut size as *mut BITMAP).cast()));
        let _ = DeleteObject(info.hbmMask.into());
        let _ = DeleteObject(info.hbmColor.into());
        // У одноцветного значка маска вдвое выше: форма и цвет друг под другом.
        let (width, height) = (size.bmWidth, if colored { size.bmHeight } else { size.bmHeight / 2 });
        if !(1..=256).contains(&width) || !(1..=256).contains(&height) {
            return None;
        }
        let pixels = to_rgba(draw(icon, width, height, false)?, || draw(icon, width, height, true));
        let png = image::encode_png(width as u32, height as u32, &pixels)?;
        Some(image::data_url("image/png", &png))
    }
}

/// Значок самого окна: у программ, которых Windows не знает в лицо.
fn window_icon(window: HWND) -> Option<String> {
    let mut icon = 0;
    unsafe {
        SendMessageTimeoutW(
            window, WM_GETICON, WPARAM(ICON_BIG as usize), LPARAM(0), SMTO_ABORTIFHUNG, 300, Some(&mut icon),
        );
        if icon == 0 {
            icon = GetClassLongPtrW(window, GCLP_HICON);
        }
    }
    (icon != 0).then(|| icon_url(HICON(icon as *mut _))).flatten()
}

pub fn apps_folder(app: &str) -> String {
    format!(r"shell:AppsFolder\{app}")
}

/// Для ярлыков игр Windows бывает отвечает пустым листом, пока сама не прочла
/// значок: такой ответ узнаётся по файлу без расширения и спрашивается снова.
fn shell_icon(target: &str) -> Option<String> {
    static BLANK: OnceLock<Option<String>> = OnceLock::new();
    let windows = std::env::var("WINDIR").unwrap_or_default();
    let blank = BLANK.get_or_init(|| launcher::icon(&format!(r"{windows}\System32\drivers\etc\hosts")));
    let mut found = launcher::icon(target);
    for _ in 0..4 {
        if found.is_some() && found != *blank {
            return found;
        }
        thread::sleep(Duration::from_millis(150));
        found = launcher::icon(target);
    }
    found.filter(|icon| Some(icon) != blank.as_ref())
}

static CACHE: Mutex<Option<HashMap<String, Option<String>>>> = Mutex::new(None);

/// Значок программы по идентификатору, пути или, на худой конец, окну.
pub fn app_icon(app: &str, exe: &str, window: isize) -> Option<String> {
    // A launcher URI is an identity, not a path for the Shell to resolve.
    // The catalog is the only authority for game-specific resources. Keep
    // this before the permanent path cache so moved/reinstalled games refresh.
    if exe.starts_with("steam://") || exe.starts_with("com.epicgames.launcher://") {
        return crate::files::game_icons::image(exe).or_else(|| {
            (!app.is_empty()).then(|| app_icon(app, "", window)).flatten()
        });
    }
    let key = format!("{app}|{exe}");
    if let Some(known) = CACHE.lock().ok().and_then(|c| c.as_ref()?.get(&key).cloned()) {
        return known;
    }
    let found = (!app.is_empty())
        .then(|| shell_icon(&apps_folder(app)))
        .flatten()
        .or_else(|| (!exe.is_empty() && !exe.contains("://")).then(|| launcher::icon(exe)).flatten())
        .or_else(|| (window != 0).then(|| window_icon(HWND(window as *mut _))).flatten());
    // Неудача не запоминается: в следующий раз Windows может ответить.
    if let (Some(_), Ok(mut cache)) = (&found, CACHE.lock()) {
        cache.get_or_insert_default().insert(key, found.clone());
    }
    found
}

unsafe fn property(item: &IShellItem2, key: &PROPERTYKEY) -> String {
    let Ok(raw) = item.GetString(key) else { return String::new() };
    let text = raw.to_string().unwrap_or_default();
    CoTaskMemFree(Some(raw.0 as *const _));
    text
}

/// Что за программа стоит за ярлыком: её идентификатор и путь.
pub fn identify(target: &str) -> (String, String) {
    if target.to_lowercase().ends_with(".exe") && !target.to_lowercase().starts_with("shell:") {
        return (String::new(), target.to_string());
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem2>(&HSTRING::from(target), None) else {
            return Default::default();
        };
        let mut app = property(&item, &PKEY_APP_ID);
        if app.is_empty() {
            // Путь вместо имени: окна такой программы идентификатора не называют.
            app = target
                .strip_prefix(r"shell:AppsFolder\")
                .filter(|id| !id.contains('\\'))
                .unwrap_or_default()
                .to_string();
        }
        // У Проводника вместо пути стоит его название.
        (app, Some(property(&item, &PKEY_LINK_TARGET)).filter(|path| path.contains('\\')).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::to_rgba;

    #[test]
    fn old_icons_take_their_shape_from_the_mask() {
        let pixels = vec![1, 2, 3, 0, 4, 5, 6, 0];
        let mask = || Some(vec![0, 0, 0, 0, 255, 255, 255, 0]);
        assert_eq!(to_rgba(pixels, mask), [3, 2, 1, 255, 6, 5, 4, 0]);
        // Обычный значок маску не спрашивает.
        assert_eq!(to_rgba(vec![0, 0, 128, 128], || panic!()), [255, 0, 0, 128]);
    }
}
