//! Таблиці «клавіша ↔ символ» для розкладок і конвертація тексту між ними.
//!
//! Таблиці будуються з самої Windows через `ToUnicodeEx`, тому працюють для
//! будь-якої встановленої розкладки (EN, UK, PL, DE …) без захардкоджених кодів.
//! Логіка конвертації — чиста й покрита тестами.

use std::collections::HashMap;

/// Модифікатори, які впливають на символ клавіші.
pub type Mods = u8;
pub const NO_MODS: Mods = 0;
pub const SHIFT: Mods = 1;
pub const ALTGR: Mods = 2;

/// Фізична клавіша: віртуальний код + модифікатори.
pub type Key = (u16, Mods);

/// Клавіші, що дають друковані символи: пробіл, цифри, літери, OEM-клавіші.
/// Цифровий блок свідомо не включено — він однаковий у всіх розкладках.
const PRINTABLE_VKS: &[std::ops::RangeInclusive<u16>] = &[
    0x20..=0x20,
    0x30..=0x39,
    0x41..=0x5A,
    0xBA..=0xC0,
    0xDB..=0xDF,
    0xE2..=0xE2,
];

pub fn is_printable(vk: u16) -> bool {
    PRINTABLE_VKS.iter().any(|range| range.contains(&vk))
}

/// Натискання, запам'ятане хуком: клавіша з модифікаторами та стан Caps Lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stroke {
    pub key: Key,
    pub caps: bool,
}

#[derive(Debug, Default, Clone)]
pub struct KeyMap {
    to_char: HashMap<Key, char>,
    from_char: HashMap<char, Key>,
}

impl KeyMap {
    /// Будує таблицю із записів `(vk, mods, символ)`. Якщо символ генерують
    /// кілька клавіш, перемагає перша (тому записи без модифікаторів — першими).
    pub fn from_entries(entries: impl IntoIterator<Item = (u16, Mods, char)>) -> Self {
        let mut map = KeyMap::default();
        for (vk, mods, ch) in entries {
            map.to_char.entry((vk, mods)).or_insert(ch);
            map.from_char.entry(ch).or_insert((vk, mods));
        }
        map
    }

    pub fn char_for(&self, key: Key) -> Option<char> {
        self.to_char.get(&key).copied()
    }

    pub fn key_for(&self, ch: char) -> Option<Key> {
        self.from_char.get(&ch).copied()
    }

    pub fn produces(&self, ch: char) -> bool {
        self.from_char.contains_key(&ch)
    }
}

/// Конвертує текст, набраний у розкладці `from`, так, ніби ті самі клавіші
/// натиснули в розкладці `to`. Символи, яких немає в `from`, лишаються як є.
pub fn convert(text: &str, from: &KeyMap, to: &KeyMap) -> String {
    text.chars()
        .map(|ch| {
            from.key_for(ch)
                .and_then(|key| to.char_for(key))
                .unwrap_or(ch)
        })
        .collect()
}

/// Символ, який дає натискання в розкладці. Caps Lock змінює регістр літер
/// (і з Shift дає малу літеру, як у Windows).
fn stroke_char(map: &KeyMap, stroke: Stroke) -> Option<char> {
    let ch = map.char_for(stroke.key)?;
    if !stroke.caps {
        return Some(ch);
    }
    let mut swapped = if ch.is_lowercase() {
        ch.to_uppercase().collect::<Vec<_>>()
    } else {
        ch.to_lowercase().collect::<Vec<_>>()
    };
    // «ß» → «SS» тощо: Caps Lock таких літер не змінює.
    Some(if swapped.len() == 1 {
        swapped.remove(0)
    } else {
        ch
    })
}

/// Текст, який набрали ці натискання в розкладці `from`, і текст, який вони дали б
/// у розкладці `to`. `None` — якесь натискання не дає символу в `from` (напр. «мертва»
/// клавіша): тоді невідомо, що насправді надруковано.
pub fn retype(strokes: &[Stroke], from: &KeyMap, to: &KeyMap) -> Option<(String, String)> {
    let mut typed = String::new();
    let mut converted = String::new();
    for &stroke in strokes {
        let ch = stroke_char(from, stroke)?;
        typed.push(ch);
        converted.push(stroke_char(to, stroke).unwrap_or(ch));
    }
    Some((typed, converted))
}

/// Натискання, якими цей текст набирається в розкладці. `None` — якогось символу
/// в розкладці немає (тоді й повторно конвертувати його не вийде).
pub fn strokes_for(text: &str, map: &KeyMap) -> Option<Vec<Stroke>> {
    text.chars()
        .map(|ch| map.key_for(ch).map(|key| Stroke { key, caps: false }))
        .collect()
}

/// Скільки літер тексту можна набрати в цій розкладці.
fn score(text: &str, map: &KeyMap) -> usize {
    text.chars()
        .filter(|ch| ch.is_alphabetic() && map.produces(*ch))
        .count()
}

/// Визначає, в якій розкладці набрано текст (індекс у `maps`).
/// За рівного рахунку перевага — поточній розкладці `current`.
pub fn detect_source(text: &str, maps: &[&KeyMap], current: usize) -> usize {
    let mut best = current.min(maps.len().saturating_sub(1));
    let mut best_score = maps.get(best).map_or(0, |m| score(text, m));
    for (i, map) in maps.iter().enumerate() {
        let s = score(text, map);
        if s > best_score {
            best = i;
            best_score = s;
        }
    }
    best
}

#[cfg(windows)]
mod system {
    use super::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        HKL, MAPVK_VK_TO_VSC, MapVirtualKeyExW, ToUnicodeEx, VK_CONTROL, VK_LCONTROL, VK_LSHIFT,
        VK_MENU, VK_RMENU, VK_SHIFT,
    };

    /// `ToUnicodeEx`: не змінювати стан клавіатури (Windows 10 1607+),
    /// щоб не зіпсувати «мертві» клавіші користувача.
    const DONT_CHANGE_KEYBOARD_STATE: u32 = 0x4;

    /// Будує таблицю для розкладки `hkl`, опитуючи Windows.
    pub fn build(hkl: HKL) -> KeyMap {
        let mut entries = Vec::new();
        for mods in [NO_MODS, SHIFT, ALTGR, SHIFT | ALTGR] {
            let mut state = [0u8; 256];
            if mods & SHIFT != 0 {
                state[VK_SHIFT.0 as usize] = 0x80;
                state[VK_LSHIFT.0 as usize] = 0x80;
            }
            if mods & ALTGR != 0 {
                for vk in [VK_CONTROL, VK_LCONTROL, VK_MENU, VK_RMENU] {
                    state[vk.0 as usize] = 0x80;
                }
            }
            for vk in PRINTABLE_VKS.iter().cloned().flatten() {
                // SAFETY: прості виклики user32 з валідними буферами.
                unsafe {
                    let scan = MapVirtualKeyExW(vk as u32, MAPVK_VK_TO_VSC, Some(hkl));
                    if scan == 0 {
                        continue;
                    }
                    let mut buf = [0u16; 8];
                    let n = ToUnicodeEx(
                        vk as u32,
                        scan,
                        &state,
                        &mut buf,
                        DONT_CHANGE_KEYBOARD_STATE,
                        Some(hkl),
                    );
                    if n == 1
                        && let Some(ch) = char::from_u32(buf[0] as u32)
                        && !ch.is_control()
                    {
                        entries.push((vk, mods, ch));
                    }
                }
            }
        }
        KeyMap::from_entries(entries)
    }
}

#[cfg(windows)]
pub use system::build;

#[cfg(test)]
mod tests {
    use super::*;

    /// Фрагмент EN-US і української розкладки (достатній для тестів).
    fn en() -> KeyMap {
        KeyMap::from_entries([
            (0x47, NO_MODS, 'g'),
            (0x48, NO_MODS, 'h'),
            (0x42, NO_MODS, 'b'),
            (0x44, NO_MODS, 'd'),
            (0x53, NO_MODS, 's'),
            (0x4E, NO_MODS, 'n'),
            (0x47, SHIFT, 'G'),
            (0xDB, NO_MODS, '['),
            (0xBA, NO_MODS, ';'),
            (0xDE, NO_MODS, '\''),
            (0xBF, NO_MODS, '/'),
            (0x20, NO_MODS, ' '),
            (0x31, NO_MODS, '1'),
            (0x31, SHIFT, '!'),
            (0x32, SHIFT, '@'),
        ])
    }

    fn uk() -> KeyMap {
        KeyMap::from_entries([
            (0x47, NO_MODS, 'п'),
            (0x48, NO_MODS, 'р'),
            (0x42, NO_MODS, 'и'),
            (0x44, NO_MODS, 'в'),
            (0x53, NO_MODS, 'і'),
            (0x4E, NO_MODS, 'т'),
            (0x47, SHIFT, 'П'),
            (0xDB, NO_MODS, 'х'),
            (0xBA, NO_MODS, 'ж'),
            (0xDE, NO_MODS, 'є'),
            (0xBF, NO_MODS, '.'),
            (0x20, NO_MODS, ' '),
            (0x31, NO_MODS, '1'),
            (0x31, SHIFT, '!'),
            (0x32, SHIFT, '"'),
        ])
    }

    #[test]
    fn converts_en_to_uk() {
        assert_eq!(convert("ghbdsn", &en(), &uk()), "привіт");
    }

    #[test]
    fn converts_uk_to_en() {
        assert_eq!(convert("привіт", &uk(), &en()), "ghbdsn");
    }

    #[test]
    fn keeps_case_and_punctuation_keys() {
        assert_eq!(convert("Ghbdsn/", &en(), &uk()), "Привіт.");
        assert_eq!(convert("[;'", &en(), &uk()), "хжє");
        assert_eq!(convert("@!", &en(), &uk()), "\"!");
    }

    #[test]
    fn unknown_chars_pass_through() {
        assert_eq!(convert("g 1 ☺", &en(), &uk()), "п 1 ☺");
    }

    #[test]
    fn detects_source_layout() {
        let (en, uk) = (en(), uk());
        let maps = [&en, &uk];
        assert_eq!(detect_source("ghbdsn", &maps, 1), 0);
        assert_eq!(detect_source("привіт", &maps, 0), 1);
        // Без літер — лишаємо поточну розкладку.
        assert_eq!(detect_source("1 !", &maps, 1), 1);
    }

    /// Перевірка на справжніх розкладках Windows (пропускається, якщо EN-US
    /// або української розкладки немає в системі).
    #[cfg(windows)]
    #[test]
    fn real_windows_layouts_en_uk() {
        use crate::layout::{installed, lang_id};
        let layouts = installed();
        let find = |lang| layouts.iter().copied().find(|&hkl| lang_id(hkl) == lang);
        let (Some(en), Some(uk)) = (find(0x0409), find(0x0422)) else {
            eprintln!("немає EN-US або української розкладки — тест пропущено");
            return;
        };
        let (en, uk) = (build(en), build(uk));
        assert_eq!(convert("ghbdsn", &en, &uk), "привіт");
        assert_eq!(convert("[];',.", &en, &uk), "хїжєбю");
        assert_eq!(convert("Привіт, світе!", &uk, &en), "Ghbdsn? cdsnt!");
        let maps = [&en, &uk];
        assert_eq!(detect_source("ghbdsn", &maps, 1), 0);
        assert_eq!(detect_source("руддщ", &maps, 0), 1);

        // Натискання «ghbdsn ][qaz/?» (слово з розділовими знаками) туди й назад.
        let strokes: Vec<Stroke> = [
            (0xDD, NO_MODS),
            (0xDB, NO_MODS),
            (0x51, NO_MODS),
            (0x41, NO_MODS),
            (0x5A, NO_MODS),
            (0xBF, NO_MODS),
            (0xBF, SHIFT),
        ]
        .into_iter()
        .map(|key| Stroke { key, caps: false })
        .collect();
        let (typed, converted) = retype(&strokes, &en, &uk).unwrap();
        assert_eq!(typed, "][qaz/?");
        assert_eq!(converted, "їхйфя.,");
        assert_eq!(
            retype(&strokes, &uk, &en).unwrap(),
            ("їхйфя.,".into(), "][qaz/?".into())
        );
    }

    fn strokes(keys: &[(u16, Mods)], caps: bool) -> Vec<Stroke> {
        keys.iter().map(|&key| Stroke { key, caps }).collect()
    }

    #[test]
    fn retypes_strokes() {
        let keys = [(0x47, SHIFT), (0x48, NO_MODS), (0x20, NO_MODS)];
        assert_eq!(
            retype(&strokes(&keys, false), &en(), &uk()),
            Some(("Gh ".into(), "Пр ".into()))
        );
        // Caps Lock: регістр навпаки, з Shift — мала літера.
        assert_eq!(
            retype(&strokes(&keys, true), &en(), &uk()),
            Some(("gH ".into(), "пР ".into()))
        );
        // Клавіша без символу в `to` лишається як була.
        assert_eq!(
            retype(
                &strokes(&[(0x32, SHIFT), (0x31, SHIFT)], false),
                &uk(),
                &en()
            ),
            Some(("\"!".into(), "@!".into()))
        );
        // Текст → натискання → той самий текст.
        let typed = strokes_for("Привіт.", &uk()).unwrap();
        assert_eq!(
            retype(&typed, &uk(), &en()),
            Some(("Привіт.".into(), "Ghbdsn/".into()))
        );
        assert_eq!(strokes_for("☺", &uk()), None);
        // Невідома клавіша в `from` — не знаємо, що надруковано.
        assert_eq!(
            retype(&strokes(&[(0x50, NO_MODS)], false), &en(), &uk()),
            None
        );
    }

    #[test]
    fn printable_keys() {
        assert!(is_printable(0x20) && is_printable(0x41) && is_printable(0xBA));
        assert!(!is_printable(0x0D) && !is_printable(0x60) && !is_printable(0xA0));
    }

    #[test]
    fn first_entry_wins_for_duplicates() {
        let map = KeyMap::from_entries([(0x10, NO_MODS, 'x'), (0x20, SHIFT, 'x')]);
        assert_eq!(map.key_for('x'), Some((0x10, NO_MODS)));
    }
}
