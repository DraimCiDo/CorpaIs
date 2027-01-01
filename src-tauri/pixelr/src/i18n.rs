//! CorpaIs localization for display strings; independent of protocol values.
use std::sync::atomic::{AtomicBool, Ordering};
static ENGLISH: AtomicBool = AtomicBool::new(false);
pub fn set_english(on: bool) { ENGLISH.store(on, Ordering::Relaxed); }
pub fn english() -> bool { ENGLISH.load(Ordering::Relaxed) }
pub fn tr<'a>(ru: &'a str, en: &'a str) -> &'a str { if english() { en } else { ru } }

#[macro_export]
macro_rules! trf {
    ($ru:literal, $en:literal $(, $($args:tt)+)?) => {{
        if $crate::i18n::english() {
            format!($en $(, $($args)+)?)
        } else {
            format!($ru $(, $($args)+)?)
        }
    }};
}
