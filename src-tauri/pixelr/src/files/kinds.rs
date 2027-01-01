// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Изменено в CorpaIs: см. README.md рядом.

//! What kind of thing a file is, by its ending (pure): for the search, for
//! groups in a folder, and for the colours of the map.

use std::collections::HashMap;
use std::sync::LazyLock;

use super::folder::ending;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub enum Genre {
    Folder,
    Picture,
    Video,
    Music,
    Document,
    Archive,
    Program,
    Code,
    Data,
    Other,
}

const PICTURES: &[&str] = &["jpg", "jpeg", "jfif", "png", "bmp", "gif", "tif", "tiff", "webp", "heic", "heif", "avif", "ico", "jxr", "svg", "psd", "raw", "dng", "cr2", "cr3", "nef", "arw", "orf", "rw2", "ai", "xcf"];
const VIDEOS: &[&str] = &["mp4", "mkv", "mov", "avi", "wmv", "webm", "m4v", "mpg", "mpeg", "m2ts", "mts", "3gp", "flv", "vob", "ogv"];
const MUSIC: &[&str] = &["mp3", "wav", "flac", "m4a", "aac", "ogg", "opus", "wma", "mid", "midi", "aiff", "ape", "amr"];
const DOCUMENTS: &[&str] = &["pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "md", "rtf", "odt", "ods", "odp", "csv", "epub", "mobi", "xps", "tex", "one", "pages", "html", "htm"];
const ARCHIVES: &[&str] = &["zip", "7z", "rar", "tar", "gz", "tgz", "bz2", "tbz2", "xz", "txz", "zst", "tzst", "lz4", "cab", "iso", "img", "vhd", "vhdx", "vmdk", "vdi", "qcow2", "dmg", "wim", "esd", "deb", "rpm", "nupkg", "crx", "arj", "lzh", "001"];
const PROGRAMS: &[&str] = &["exe", "msi", "msix", "appx", "appxbundle", "msixbundle", "bat", "cmd", "ps1", "com", "scr", "dll", "sys", "lnk", "jar", "apk", "ocx", "cpl", "drv", "mui", "efi", "msp", "msu", "mst", "winmd", "so", "dylib", "node", "pyd", "whl", "vsix", "aab", "dex", "class", "pyc", "lib", "a", "o", "obj", "pdb", "rlib", "rmeta", "ilk", "pch"];
const CODE: &[&str] = &["rs", "js", "mjs", "cjs", "ts", "tsx", "jsx", "py", "pyi", "ipynb", "c", "h", "cpp", "cc", "cxx", "hpp", "cs", "java", "kt", "kts", "go", "rb", "php", "swift", "dart", "lua", "sql", "sh", "vue", "svelte", "css", "scss", "less", "json", "jsonc", "yaml", "yml", "toml", "xml", "gradle", "cmake", "proto", "wasm", "map"];
/// What programs and games keep for themselves.
const DATA: &[&str] = &[
    "dat", "data", "bin", "db", "db3", "sqlite", "sqlite3", "ldb", "edb", "mdb", "accdb", "pak", "pck", "pack", "pkg", "bundle", "assets", "asset", "ress", "resource", "unity3d", "upk", "uasset", "ucas", "utoc", "vpk", "wad", "bsa", "ba2", "rpf", "cache", "idx", "index", "log", "etl", "evtx", "tmp", "temp", "bak",
    "old", "dmp", "hdmp", "ttf", "otf", "ttc", "woff", "woff2", "onnx", "gguf", "safetensors", "pt", "pth", "ckpt", "npy", "npz", "parquet", "manifest", "mum", "cat",
];
/// Windows' own, called like drivers: what doesn't fit in memory lies in them.
const MEMORY: [&str; 3] = ["pagefile.sys", "hiberfil.sys", "swapfile.sys"];

const KINDS: [(Genre, &[&str]); 8] = [
    (Genre::Picture, PICTURES),
    (Genre::Video, VIDEOS),
    (Genre::Music, MUSIC),
    (Genre::Document, DOCUMENTS),
    (Genre::Archive, ARCHIVES),
    (Genre::Program, PROGRAMS),
    (Genre::Code, CODE),
    (Genre::Data, DATA),
];

impl Genre {
    pub const ALL: [Genre; 10] = [Genre::Folder, Genre::Picture, Genre::Video, Genre::Music, Genre::Document, Genre::Archive, Genre::Program, Genre::Code, Genre::Data, Genre::Other];

    pub fn of(name: &str, is_dir: bool) -> Genre {
        match is_dir {
            true => Genre::Folder,
            false if MEMORY.iter().any(|m| m.eq_ignore_ascii_case(name)) => Genre::Data,
            false => Genre::of_ending(ending(name).to_ascii_lowercase().as_bytes()),
        }
    }

    /// `end`: in small letters, without its dot.
    pub fn of_ending(end: &[u8]) -> Genre {
        // Asked for millions of files, so it isn't looked through all lists each time.
        static KNOWN: LazyLock<HashMap<&[u8], Genre>> = LazyLock::new(|| KINDS.iter().flat_map(|(g, all)| all.iter().map(|e| (e.as_bytes(), *g))).collect());
        KNOWN.get(end).copied().unwrap_or(Genre::Other)
    }

    /// As people call several of them.
    pub fn words(self) -> &'static str {
        match self {
            Genre::Folder => crate::i18n::tr("Папки", "Folders"),
            Genre::Picture => crate::i18n::tr("Картинки", "Pictures"),
            Genre::Video => crate::i18n::tr("Видео", "Videos"),
            Genre::Music => crate::i18n::tr("Музыка", "Music"),
            Genre::Document => crate::i18n::tr("Документы", "Documents"),
            Genre::Archive => crate::i18n::tr("Архивы", "Archives"),
            Genre::Program => crate::i18n::tr("Программы", "Programs"),
            Genre::Code => crate::i18n::tr("Код", "Code"),
            Genre::Data => crate::i18n::tr("Данные", "Data"),
            Genre::Other => crate::i18n::tr("Прочее", "Other"),
        }
    }

    /// By what people may type for it.
    pub fn named(word: &str) -> Option<Genre> {
        Some(match word {
            "folder" | "folders" | "dir" | "папка" | "папки" => Genre::Folder,
            "picture" | "pictures" | "image" | "images" | "картинка" | "картинки" | "фото" | "photo" | "photos" => Genre::Picture,
            "video" | "videos" | "видео" | "фильм" | "фильмы" | "film" | "films" | "movie" | "movies" => Genre::Video,
            "music" | "музыка" | "звук" | "sound" | "sounds" | "audio" | "song" | "songs" => Genre::Music,
            "document" | "documents" | "документ" | "документы" | "doc" | "docs" => Genre::Document,
            "archive" | "archives" | "архив" | "архивы" => Genre::Archive,
            "program" | "programs" | "программа" | "программы" | "app" | "apps" => Genre::Program,
            "code" | "source" | "код" => Genre::Code,
            "data" | "данные" => Genre::Data,
            "other" | "прочее" => Genre::Other,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_known_by_its_ending() {
        let of = |n: &str| Genre::of(n, false);
        assert_eq!((of("a.JPG"), of("b.mkv"), of("c.flac"), of("d.pdf")), (Genre::Picture, Genre::Video, Genre::Music, Genre::Document));
        assert_eq!((of("e.tar.gz"), of("f.exe"), of("g"), of(".zip")), (Genre::Archive, Genre::Program, Genre::Other, Genre::Other));
        assert_eq!((of("h.rs"), of("i.pak"), of("j.sys"), of("PageFile.sys")), (Genre::Code, Genre::Data, Genre::Program, Genre::Data));
        assert_eq!(Genre::of("photos.zip", true), Genre::Folder);
    }

    #[test]
    fn no_ending_is_of_two_kinds() {
        let all: Vec<&str> = KINDS.iter().flat_map(|k| k.1).copied().collect();
        assert_eq!(all.iter().collect::<std::collections::HashSet<_>>().len(), all.len());
        assert!(Genre::ALL.iter().all(|g| *g == Genre::Folder || Genre::named(&g.words().to_lowercase()) == Some(*g)));
    }
}
