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
    match (b / MIB).round() {
        _ if bytes == 0 => "0 МБ".into(),
        m if m < 1.0 => format!("{:.1} МБ", (b / MIB).max(0.1)),
        m if m < 1024.0 => format!("{m:.0} МБ"),
        _ if b / GIB < 1000.0 => format!("{:.1} ГБ", b / GIB),
        _ => format!("{:.1} ТБ", b / TIB),
    }
    .replace('.', ",")
}

pub const MONTHS: [&str; 12] = ["января", "февраля", "марта", "апреля", "мая", "июня", "июля", "августа", "сентября", "октября", "ноября", "декабря"];

/// A processor's speed: «3,42 ГГц».
pub fn ghz(mhz: f32) -> String {
    format!("{:.2} ГГц", mhz / 1000.0).replace('.', ",")
}

/// A small, exact amount: «672 КБ», «7 МБ», «12,5 МБ».
pub fn cache(bytes: u64) -> String {
    let kb = bytes as f64 / KIB;
    if kb < 1024.0 { format!("{kb:.0} КБ") } else { format!("{:.1} МБ", kb / 1024.0).replace(".0 ", " ").replace('.', ",") }
}

/// A network's speed, as it is sold: «390 Мбит/с», «2,5 Гбит/с».
pub fn bits(a_second: u64) -> String {
    match a_second {
        u64::MAX | 0 => "Неизвестно".into(),
        0..1_000_000 => format!("{} Кбит/с", a_second / 1000),
        1_000_000..1_000_000_000 => format!("{} Мбит/с", a_second / 1_000_000),
        _ => format!("{:.1} Гбит/с", a_second as f64 / 1e9).replace(".0 ", " ").replace('.', ","),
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
