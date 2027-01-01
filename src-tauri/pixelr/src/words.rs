// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Изменено в CorpaIs: слова по-русски, осталось только нужное сведениям о железе.

//! Numbers as people read them.

const KIB: f64 = 1024.0;
const MIB: f64 = KIB * 1024.0;
const GIB: f64 = MIB * 1024.0;
const TIB: f64 = GIB * 1024.0;

/// «84 МБ», «1,2 ГБ».
pub fn size(bytes: u64) -> String {
    let b = bytes as f64;
    decimal(match (b / MIB).round() {
        _ if bytes == 0 => crate::i18n::tr("0 МБ", "0 MB").into(),
        m if m < 1.0 => crate::trf!("{:.1} МБ", "{:.1} MB", (b / MIB).max(0.1)),
        m if m < 1024.0 => crate::trf!("{m:.0} МБ", "{m:.0} MB"),
        _ if b / GIB < 1000.0 => crate::trf!("{:.1} ГБ", "{:.1} GB", b / GIB),
        _ => crate::trf!("{:.1} ТБ", "{:.1} TB", b / TIB),
    })
}

const MONTHS_RU: [&str; 12] = ["января", "февраля", "марта", "апреля", "мая", "июня", "июля", "августа", "сентября", "октября", "ноября", "декабря"];

const MONTHS_EN: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

pub fn month(index: usize) -> Option<&'static str> {
    (if crate::i18n::english() { &MONTHS_EN } else { &MONTHS_RU }).get(index).copied()
}

fn decimal(text: String) -> String {
    if crate::i18n::english() { text } else { text.replace('.', ",") }
}

pub fn count_local(n: u64, one: &str, few: &str, many: &str, en_one: &str, en_many: &str) -> String {
    if crate::i18n::english() {
        format!("{n} {}", if n == 1 { en_one } else { en_many })
    } else {
        count(n, one, few, many)
    }
}

/// A processor's speed: «3,42 ГГц».
pub fn ghz(mhz: f32) -> String {
    decimal(crate::trf!("{:.2} ГГц", "{:.2} GHz", mhz / 1000.0))
}

/// A small, exact amount: «672 КБ», «7 МБ», «12,5 МБ».
pub fn cache(bytes: u64) -> String {
    let kb = bytes as f64 / KIB;
    if kb < 1024.0 { crate::trf!("{kb:.0} КБ", "{kb:.0} KB") } else { decimal(crate::trf!("{:.1} МБ", "{:.1} MB", kb / 1024.0).replace(".0 ", " ")) }
}

/// A network's speed, as it is sold: «390 Мбит/с», «2,5 Гбит/с».
pub fn bits(a_second: u64) -> String {
    match a_second {
        u64::MAX | 0 => crate::i18n::tr("Неизвестно", "Unknown").into(),
        0..1_000_000 => crate::trf!("{} Кбит/с", "{} Kbps", a_second / 1000),
        1_000_000..1_000_000_000 => crate::trf!("{} Мбит/с", "{} Mbps", a_second / 1_000_000),
        _ => decimal(crate::trf!("{:.1} Гбит/с", "{:.1} Gbps", a_second as f64 / 1e9).replace(".0 ", " ")),
    }
}

/// «1 ошибка», «3 ошибки», «25 ошибок».
pub fn count(n: u64, one: &str, few: &str, many: &str) -> String {
    let word = match (n % 100, n % 10) {
        (11..=14, _) => many,
        (_, 1) => one,
        (_, 2..=4) => few,
        _ => many,
    };
    format!("{n} {word}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hardware_is_measured_as_it_is_sold() {
        assert_eq!((ghz(3424.0), cache(688_128), cache(7 << 20), cache(12_582_912 + (1 << 19))), ("3,42 ГГц".into(), "672 КБ".into(), "7 МБ".into(), "12,5 МБ".into()));
        assert_eq!((bits(390_000_000), bits(1_000_000_000), bits(2_500_000_000), bits(54_000), bits(0)), ("390 Мбит/с".into(), "1 Гбит/с".into(), "2,5 Гбит/с".into(), "54 Кбит/с".into(), "Неизвестно".into()));
    }

    #[test]
    fn sizes_read_like_task_managers() {
        assert_eq!([84 << 20, 300 << 10, 0, 1_288_490_189, (1023 << 20) + (900 << 10), 1536 << 30].map(size), ["84 МБ", "0,3 МБ", "0 МБ", "1,2 ГБ", "1,0 ГБ", "1,5 ТБ"]);
    }

    #[test]
    fn one_is_not_many() {
        assert_eq!([1, 3, 11, 25, 101].map(|n| count(n, "ошибка", "ошибки", "ошибок")), ["1 ошибка", "3 ошибки", "11 ошибок", "25 ошибок", "101 ошибка"]);
    }
}
