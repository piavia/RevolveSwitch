//! Мова інтерфейсу: українська або англійська.
//!
//! Рядки задаються парами прямо там, де їх показують: `tr("Вихід", "Exit")`,
//! а з підстановками — `trf!("Клавіша «{key}»", "Key “{key}”")`. Мова спільна для
//! всіх потоків; її задають налаштування (`set`), а «як у Windows» визначається за
//! мовою інтерфейсу Windows.

use crate::config::Language;
use std::sync::atomic::{AtomicU8, Ordering};
use windows::Win32::Globalization::GetUserDefaultUILanguage;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Uk,
    En,
}

const UNSET: u8 = 0;
const UK: u8 = 1;
const EN: u8 = 2;

static CURRENT: AtomicU8 = AtomicU8::new(UNSET);

/// Мова інтерфейсу Windows: українська — `Uk`, будь-яка інша — `En`.
pub fn system() -> Lang {
    // SAFETY: проста функція без параметрів.
    let id = unsafe { GetUserDefaultUILanguage() };
    from_langid(id)
}

/// `LANGID` → мова інтерфейсу (основна мова 0x22 — українська).
fn from_langid(id: u16) -> Lang {
    if id & 0x3FF == 0x22 {
        Lang::Uk
    } else {
        Lang::En
    }
}

/// Мова, яку дає налаштування.
pub fn resolve(setting: Language) -> Lang {
    match setting {
        Language::Auto => system(),
        Language::Uk => Lang::Uk,
        Language::En => Lang::En,
    }
}

/// Застосовує налаштування мови.
pub fn set(setting: Language) {
    let value = match resolve(setting) {
        Lang::Uk => UK,
        Lang::En => EN,
    };
    CURRENT.store(value, Ordering::Relaxed);
}

/// Поточна мова інтерфейсу.
pub fn current() -> Lang {
    match CURRENT.load(Ordering::Relaxed) {
        UK => Lang::Uk,
        EN => Lang::En,
        _ => {
            set(Language::Auto);
            current()
        }
    }
}

/// Рядок поточною мовою.
pub fn tr(uk: &'static str, en: &'static str) -> &'static str {
    match current() {
        Lang::Uk => uk,
        Lang::En => en,
    }
}

/// `format!` поточною мовою: `trf!("Клавіша «{key}»", "Key “{key}”")`.
macro_rules! trf {
    ($uk:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        match $crate::i18n::current() {
            $crate::i18n::Lang::Uk => format!($uk $(, $arg)*),
            $crate::i18n::Lang::En => format!($en $(, $arg)*),
        }
    };
}
pub(crate) use trf;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn langid() {
        assert_eq!(from_langid(0x0422), Lang::Uk);
        assert_eq!(from_langid(0x0409), Lang::En);
        assert_eq!(from_langid(0x0419), Lang::En);
        assert_eq!(from_langid(0x0415), Lang::En);
    }

    #[test]
    fn explicit_setting() {
        assert_eq!(resolve(Language::Uk), Lang::Uk);
        assert_eq!(resolve(Language::En), Lang::En);
    }
}
