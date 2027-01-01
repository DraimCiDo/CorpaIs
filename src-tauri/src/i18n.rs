//! Язык интерфейса, независимый от языка Windows и содержимого пользователя.
use std::sync::atomic::{AtomicBool, Ordering};
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Locale {
    #[default]
    Ru,
    En,
}

impl Locale {
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "ru" => Some(Self::Ru),
            "en" => Some(Self::En),
            _ => None,
        }
    }

    pub const fn choose<'a>(self, ru: &'a str, en: &'a str) -> &'a str {
        match self { Self::Ru => ru, Self::En => en }
    }
}

// Неизвестный язык в старом/отредактированном файле не сбрасывает остальные настройки.
impl<'de> Deserialize<'de> for Locale {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(d)?;
        Ok(value.as_str().and_then(Self::from_code).unwrap_or_default())
    }
}

static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn set(locale: Locale) {
    ENGLISH.store(locale == Locale::En, Ordering::Relaxed);
    #[cfg(windows)]
    pixelr::i18n::set_english(locale == Locale::En);
}

pub fn current() -> Locale {
    if ENGLISH.load(Ordering::Relaxed) { Locale::En } else { Locale::Ru }
}

pub fn tr<'a>(ru: &'a str, en: &'a str) -> &'a str {
    current().choose(ru, en)
}

#[macro_export]
macro_rules! trf {
    ($ru:literal, $en:literal $(, $($args:tt)+)?) => {{
        if $crate::i18n::current() == $crate::i18n::Locale::En {
            format!($en $(, $($args)+)?)
        } else {
            format!($ru $(, $($args)+)?)
        }
    }};
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn valid_codes_and_default() {
        assert_eq!(Locale::default(), Locale::Ru);
        assert_eq!(serde_json::from_str::<Locale>(r#""en""#).unwrap(), Locale::En);
        assert_eq!(serde_json::to_string(&Locale::En).unwrap(), r#""en""#);
        for unknown in [r#""fr""#, "null", "42", "{}"] {
            assert_eq!(serde_json::from_str::<Locale>(unknown).unwrap(), Locale::Ru);
        }
        assert_eq!(Locale::from_code("fr"), None);
        assert_eq!(Locale::En.choose("Привет", "Hello"), "Hello");
    }
}
