//! Read a launch identity as search metadata only. Never invoke or resolve a link.
use std::{fs, io::Read, path::Path};

pub(super) fn game_url(url: &str) -> Option<String> {
    super::steam_catalog::launch_id(url)
        .map(super::steam_catalog::uri)
        .or_else(|| {
            url.starts_with("com.epicgames.launcher://apps/")
                .then(|| url.to_owned())
        })
}

pub(super) fn shortcut(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_str()?;
    if !(ext.eq_ignore_ascii_case("url") || cfg!(windows) && ext.eq_ignore_ascii_case("lnk")) {
        return None;
    }
    if !crate::deep_index::safe_index_dir(path.parent()?) {
        return None;
    }
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || !crate::deep_index::safe_attributes(&meta) {
        return None;
    }
    if ext.eq_ignore_ascii_case("lnk") {
        #[cfg(windows)]
        if meta.len() <= 64 * 1024 {
            return win::link(path);
        }
        return None;
    }
    if meta.len() > 16_384 {
        return None;
    }
    let mut bytes = vec![];
    fs::File::open(path)
        .ok()?
        .take(16_385)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > 16_384 {
        return None;
    }
    let text = if let Some(raw) = bytes.strip_prefix(&[0xff, 0xfe]) {
        if raw.len() % 2 != 0 {
            return None;
        }
        String::from_utf16(
            &raw.chunks_exact(2)
                .map(|p| u16::from_le_bytes([p[0], p[1]]))
                .collect::<Vec<_>>(),
        )
        .ok()?
    } else {
        String::from_utf8_lossy(&bytes).into_owned()
    };
    from_ini(&text)
}

fn from_ini(text: &str) -> Option<String> {
    let mut shortcut = false;
    let mut url = None;
    for line in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
        if line.starts_with('[') {
            shortcut = line.eq_ignore_ascii_case("[InternetShortcut]");
        }
        if shortcut {
            if let Some((key, value)) = line.split_once('=') {
                if key.trim().eq_ignore_ascii_case("URL") && url.replace(value.trim()).is_some() {
                    return None;
                }
            }
        }
    }
    game_url(url?)
}

// A nonempty explicit URL and the actual backing shortcut/arguments are evidence
// about the launch. Never let a bare target path erase special launch behavior.
#[cfg(any(windows, test))]
fn shell_identity(
    url: Option<&str>,
    backing: impl FnOnce() -> Option<Option<String>>,
    path: impl FnOnce() -> Option<String>,
) -> Option<String> {
    let explicit = match url.filter(|s| !s.is_empty()) {
        Some(s) => Some(game_url(s)?),
        None => None,
    };
    if let Some(candidate) = backing() {
        let checked = candidate?;
        return explicit
            .as_ref()
            .map_or(true, |s| s == &checked)
            .then_some(checked);
    }
    explicit.or_else(path)
}

#[cfg(windows)]
pub(super) mod win {
    use super::*;
    use windows::core::{Interface, GUID, HSTRING};
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IPersistFile,
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, STGM_READ,
    };
    use windows::Win32::UI::Shell::{
        IShellItem, IShellItem2, IShellLinkDataList, IShellLinkW, ShellLink, SIGDN_FILESYSPATH,
        SLGP_RAWPATH,
    };

    // These are Shell properties, not guessed AppUserModelID naming conventions.
    const TARGET_URL: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0x5cbf2787_48cf_4208_b90e_ee5e5d420294),
        pid: 2,
    };
    const TARGET_PATH: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0xb9b4b3fc_2b51_4a42_b5d8_324146afcf25),
        pid: 2,
    };
    const ARGUMENTS: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0x436f2667_14e2_4feb_b30a_146c53b5b674),
        pid: 100,
    };
    const BEST_SHORTCUT: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
        pid: 10,
    };

    unsafe fn property(item: &IShellItem2, key: &PROPERTYKEY) -> Option<String> {
        let p = item.GetString(key).ok()?;
        let text = p.to_string().ok();
        CoTaskMemFree(Some(p.0.cast()));
        text
    }
    pub(in crate::files) unsafe fn app(item: &IShellItem, id: &str) -> Option<String> {
        let physical = |s: &str| shortcut(Path::new(s));
        let item2 = item.cast::<IShellItem2>().ok()?;
        shell_identity(
            property(&item2, &TARGET_URL).as_deref(),
            || {
                for path in [
                    super::super::display_name(item, SIGDN_FILESYSPATH),
                    property(&item2, &BEST_SHORTCUT),
                    Some(id.into()),
                ]
                .into_iter()
                .flatten()
                {
                    if Path::new(&path).extension().is_some_and(|ext| {
                        ext.eq_ignore_ascii_case("url") || ext.eq_ignore_ascii_case("lnk")
                    }) && Path::new(&path).is_absolute()
                    {
                        return Some(physical(&path));
                    }
                }
                property(&item2, &ARGUMENTS)
                    .filter(|s| !s.is_empty())
                    .map(|args| {
                        steam_command(
                            &property(&item2, &TARGET_PATH)?,
                            &args,
                            &crate::steam::root()?.join("steam.exe"),
                        )
                    })
            },
            || {
                let path = property(&item2, &TARGET_PATH)?;
                game_url(&path).or_else(|| physical(&path))
            },
        )
    }
    fn steam_command(target: &str, args: &str, exe: &Path) -> Option<String> {
        if !target
            .replace('/', "\\")
            .eq_ignore_ascii_case(&exe.to_str()?.replace('/', "\\"))
        {
            return None;
        }
        if let Some(id) = super::super::steam_catalog::launch_id(args) {
            return Some(super::super::steam_catalog::uri(id));
        }
        let mut parts = args.split_ascii_whitespace();
        let (Some("-applaunch"), Some(id), None) = (parts.next(), parts.next(), parts.next())
        else {
            return None;
        };
        game_url(&format!("steam://rungameid/{id}"))
    }

    pub(super) fn link(path: &Path) -> Option<String> {
        unsafe {
            // Search worker threads need not already be in a COM apartment.
            let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let read = || -> Option<String> {
                let link: IShellLinkW =
                    CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
                link.cast::<IPersistFile>()
                    .ok()?
                    .Load(&HSTRING::from(path.to_str()?), STGM_READ)
                    .ok()?;
                if link.cast::<IShellLinkDataList>().ok()?.GetFlags().ok()? & 0x2000 != 0 {
                    return None;
                } // RunAsUser
                let mut raw = vec![0u16; 32_768];
                link.GetPath(&mut raw, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)
                    .ok()?;
                let target = String::from_utf16(&raw[..raw.iter().position(|v| *v == 0)?]).ok()?;
                raw.fill(0);
                link.GetArguments(&mut raw).ok()?;
                let args = String::from_utf16(&raw[..raw.iter().position(|v| *v == 0)?]).ok()?;
                if args.is_empty() {
                    return game_url(&target).or_else(|| {
                        let p = Path::new(&target);
                        p.extension()
                            .is_some_and(|s| s.eq_ignore_ascii_case("url"))
                            .then(|| shortcut(p))
                            .flatten()
                    });
                }
                steam_command(&target, &args, &crate::steam::root()?.join("steam.exe"))
            };
            let result = read();
            if initialized {
                CoUninitialize();
            }
            result
        }
    }
    #[cfg(test)]
    #[test]
    fn only_a_registered_steam_exe_with_plain_arguments_is_the_same_launch() {
        let exe = Path::new(r"C:\Program Files (x86)\Steam\steam.exe");
        for args in ["-applaunch 1422450", "steam://run/1422450"] {
            assert_eq!(
                steam_command(exe.to_str().unwrap(), args, exe).as_deref(),
                Some("steam://rungameid/1422450")
            );
        }
        for args in [
            "-applaunch 1422450 -safe",
            "steam://run/1422450/--custom",
            "-applaunch 0",
        ] {
            assert!(steam_command(exe.to_str().unwrap(), args, exe).is_none());
        }
        assert!(steam_command(r"D:\Fake\steam.exe", "-applaunch 1422450", exe).is_none());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shell_url_and_backing_take_precedence_over_a_bare_path() {
        let bare = || game_url("steam://run/123");
        for custom in ["steam://run/123/--custom", "https://example.test/123"] {
            assert_eq!(shell_identity(Some(custom), || Some(bare()), bare), None);
        }
        assert_eq!(shell_identity(None, || Some(None), bare), None);
        assert_eq!(
            shell_identity(Some("steam://run/124"), || Some(bare()), bare),
            None
        );
        assert_eq!(
            shell_identity(Some("steam://run/123"), || Some(bare()), bare),
            bare()
        );
        assert_eq!(shell_identity(None, || None, bare), bare());
    }
    #[test]
    fn internet_shortcut_uses_only_unambiguous_launch_urls() {
        let steam = "steam://rungameid/1422450";
        let epic = "com.epicgames.launcher://apps/Fortnite?action=launch";
        for url in [steam, epic] {
            assert_eq!(
                from_ini(&format!("\u{feff}[InternetShortcut]\r\nURL={url}")),
                Some(url.into())
            );
        }
        for content in [
            format!("[Other]\nURL={steam}"),
            format!("[InternetShortcut]\nURL={steam}\nURL={epic}"),
            "[InternetShortcut]\nURL=https://example.com/Deadlock".into(),
            "[InternetShortcut]\nURL=steam://run/123/--custom".into(),
        ] {
            assert_eq!(from_ini(&content), None);
        }
    }
}
