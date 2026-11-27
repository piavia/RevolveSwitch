//! Гарячі клавіші: розбір із налаштувань (`"Pause"`, `"Ctrl+Shift+X"`, `"Right Ctrl"`,
//! `"Double Shift"`) і зворотне перетворення в текст для вікна налаштувань.
//!
//! Поєднання реєструються через `RegisterHotKey`, а тапи модифікаторів (натиснути й
//! відпустити Ctrl чи Shift без інших клавіш) розпізнає хук клавіатури (`tracker.rs`).

use crate::i18n::{tr, trf};
use std::fmt;

pub const MOD_ALT: u32 = 0x1;
pub const MOD_CONTROL: u32 = 0x2;
pub const MOD_SHIFT: u32 = 0x4;
pub const MOD_WIN: u32 = 0x8;

const VK_CANCEL: u16 = 0x03;
const VK_PAUSE: u16 = 0x13;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    /// Прапорці `MOD_*` для `RegisterHotKey`.
    pub mods: u32,
    /// Віртуальний код клавіші.
    pub vk: u16,
}

/// Модифікатор, який можна «торкнути» як гарячу клавішу. Alt і Win не підтримуються:
/// їхній одиночний тап Windows сама використовує (меню програми, меню «Пуск»).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TapKey {
    Ctrl,
    LeftCtrl,
    RightCtrl,
    Shift,
    LeftShift,
    RightShift,
}

pub const VK_LSHIFT: u16 = 0xA0;
pub const VK_RSHIFT: u16 = 0xA1;
pub const VK_LCONTROL: u16 = 0xA2;
pub const VK_RCONTROL: u16 = 0xA3;

impl TapKey {
    /// Чи це та сама клавіша. `vk` — код з боком (`VK_LSHIFT`, `VK_RCONTROL`…).
    pub fn matches(self, vk: u16) -> bool {
        match self {
            TapKey::Ctrl => vk == VK_LCONTROL || vk == VK_RCONTROL,
            TapKey::LeftCtrl => vk == VK_LCONTROL,
            TapKey::RightCtrl => vk == VK_RCONTROL,
            TapKey::Shift => vk == VK_LSHIFT || vk == VK_RSHIFT,
            TapKey::LeftShift => vk == VK_LSHIFT,
            TapKey::RightShift => vk == VK_RSHIFT,
        }
    }

    /// Клавіша з боком за кодом `VK_LSHIFT`…`VK_RCONTROL`.
    pub fn from_vk(vk: u16) -> Option<TapKey> {
        Some(match vk {
            VK_LSHIFT => TapKey::LeftShift,
            VK_RSHIFT => TapKey::RightShift,
            VK_LCONTROL => TapKey::LeftCtrl,
            VK_RCONTROL => TapKey::RightCtrl,
            _ => return None,
        })
    }

    /// Та сама клавіша без уточнення боку.
    pub fn any_side(self) -> TapKey {
        match self {
            TapKey::Ctrl | TapKey::LeftCtrl | TapKey::RightCtrl => TapKey::Ctrl,
            _ => TapKey::Shift,
        }
    }

    fn name(self) -> &'static str {
        match self {
            TapKey::Ctrl => "Ctrl",
            TapKey::LeftCtrl => "Left Ctrl",
            TapKey::RightCtrl => "Right Ctrl",
            TapKey::Shift => "Shift",
            TapKey::LeftShift => "Left Shift",
            TapKey::RightShift => "Right Shift",
        }
    }

    fn parse(name: &str) -> Option<TapKey> {
        Some(match name {
            "ctrl" | "control" => TapKey::Ctrl,
            "lctrl" | "leftctrl" | "leftcontrol" | "lcontrol" => TapKey::LeftCtrl,
            "rctrl" | "rightctrl" | "rightcontrol" | "rcontrol" => TapKey::RightCtrl,
            "shift" => TapKey::Shift,
            "lshift" | "leftshift" => TapKey::LeftShift,
            "rshift" | "rightshift" => TapKey::RightShift,
            _ => return None,
        })
    }
}

/// Тап модифікатора: одиночний або подвійний.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tap {
    pub key: TapKey,
    pub double: bool,
}

/// Гаряча клавіша з налаштувань.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Binding {
    Combo(Hotkey),
    Tap(Tap),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyError {
    Empty,
    NoKey,
    UnknownKey(String),
    /// Alt або Win окремо.
    ModifierOnly,
    /// «Double …» з клавішею, яка не є Ctrl чи Shift.
    NotTappable(String),
    /// Клавіша, яка без Ctrl/Alt/Win заважала б друкувати (літера, пробіл, Enter…).
    NeedsModifier(String),
}

impl fmt::Display for HotkeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HotkeyError::Empty => f.write_str(tr("гаряча клавіша не задана", "no hotkey set")),
            HotkeyError::NoKey => f.write_str(tr(
                "після модифікаторів має бути клавіша",
                "a key must follow the modifiers",
            )),
            HotkeyError::UnknownKey(k) => {
                f.write_str(&trf!("невідома клавіша «{k}»", "unknown key “{k}”"))
            }
            HotkeyError::ModifierOnly => f.write_str(tr(
                "Alt і Win окремо призначити не можна (Windows відкриває ними меню) — оберіть Ctrl, Shift або поєднання, напр. Alt+F12",
                "Alt and Win alone cannot be used (Windows opens menus with them) — choose Ctrl, Shift or a combination, e.g. Alt+F12",
            )),
            HotkeyError::NotTappable(k) => f.write_str(&trf!(
                "двічі натискати можна лише Ctrl або Shift, а не «{k}»",
                "only Ctrl or Shift can be double-tapped, not “{k}”"
            )),
            HotkeyError::NeedsModifier(k) => f.write_str(&trf!(
                "«{k}» без Ctrl, Alt або Win заважатиме друкувати — додайте модифікатор",
                "“{k}” without Ctrl, Alt or Win would get in the way of typing — add a modifier"
            )),
        }
    }
}

/// Іменовані клавіші: перша назва — основна (її показує `format`), решта — синоніми.
const NAMED_KEYS: &[(u16, &[&str])] = &[
    (VK_PAUSE, &["Pause", "Break"]),
    (0x91, &["ScrollLock", "Scroll"]),
    (0x14, &["CapsLock", "Caps"]),
    (0x2D, &["Insert", "Ins"]),
    (0x2E, &["Delete", "Del"]),
    (0x24, &["Home"]),
    (0x23, &["End"]),
    (0x21, &["PageUp", "PgUp"]),
    (0x22, &["PageDown", "PgDn"]),
    (0x25, &["Left"]),
    (0x26, &["Up"]),
    (0x27, &["Right"]),
    (0x28, &["Down"]),
    (0x20, &["Space"]),
    (0x09, &["Tab"]),
    (0x0D, &["Enter", "Return"]),
    (0x1B, &["Esc", "Escape"]),
    (0x08, &["Backspace"]),
    (0x2C, &["PrintScreen", "PrtSc"]),
    (0x5D, &["Apps", "Menu", "ContextMenu"]),
    (0x6A, &["NumpadMultiply"]),
    (0x6B, &["NumpadAdd"]),
    (0x6D, &["NumpadSubtract"]),
    (0x6E, &["NumpadDecimal"]),
    (0x6F, &["NumpadDivide"]),
    (0xC0, &["`", "Grave", "Tilde"]),
    (0xBD, &["Minus"]),
    (0xBB, &["=", "Equals", "Plus"]),
    (0xDB, &["["]),
    (0xDD, &["]"]),
    (0xBA, &[";"]),
    (0xDE, &["'"]),
    (0xBC, &[","]),
    (0xBE, &["."]),
    (0xBF, &["/"]),
    (0xDC, &["\\"]),
];

/// Однаковий вигляд назв: без регістру, пробілів, `_` і `-`.
fn normalize(name: &str) -> String {
    name.trim()
        .to_ascii_lowercase()
        .replace([' ', '_', '-'], "")
}

pub fn parse(text: &str) -> Result<Binding, HotkeyError> {
    let parts: Vec<String> = text
        .split('+')
        .map(normalize)
        .filter(|p| !p.is_empty())
        .collect();
    let Some((key, modifiers)) = parts.split_last() else {
        return Err(HotkeyError::Empty);
    };
    if modifiers.is_empty() {
        let (double, name) = match key.strip_prefix("double") {
            Some(rest) if !rest.is_empty() => (true, rest),
            _ => (false, key.as_str()),
        };
        if let Some(key) = TapKey::parse(name) {
            return Ok(Binding::Tap(Tap { key, double }));
        }
        if double {
            return Err(HotkeyError::NotTappable(
                key_code(name)
                    .and_then(key_name)
                    .unwrap_or_else(|| name.to_owned()),
            ));
        }
    }
    parse_combo(key, modifiers).map(Binding::Combo)
}

fn parse_combo(key: &str, modifiers: &[String]) -> Result<Hotkey, HotkeyError> {
    let mut mods = 0;
    for m in modifiers {
        mods |= modifier(m).ok_or_else(|| HotkeyError::UnknownKey(m.clone()))?;
    }
    if modifier(key).is_some() {
        return Err(if modifiers.is_empty() {
            HotkeyError::ModifierOnly
        } else {
            HotkeyError::NoKey
        });
    }
    let mut vk = key_code(key).ok_or_else(|| HotkeyError::UnknownKey(key.to_owned()))?;
    // Клавіатура надсилає Ctrl+Pause як окрему клавішу Break (VK_CANCEL).
    if vk == VK_PAUSE && mods & MOD_CONTROL != 0 {
        vk = VK_CANCEL;
    }
    if mods & (MOD_CONTROL | MOD_ALT | MOD_WIN) == 0 && !works_alone(vk) {
        return Err(HotkeyError::NeedsModifier(
            key_name(vk).unwrap_or_else(|| key.to_owned()),
        ));
    }
    Ok(Hotkey { mods, vk })
}

/// Текст для налаштувань: `Ctrl+Shift+X`, `Double Right Ctrl`. `None` — клавіша не має назви.
pub fn format(binding: Binding) -> Option<String> {
    match binding {
        Binding::Combo(hotkey) => format_combo(hotkey),
        Binding::Tap(Tap { key, double }) => Some(if double {
            format!("Double {}", key.name())
        } else {
            key.name().to_owned()
        }),
    }
}

pub fn format_combo(hotkey: Hotkey) -> Option<String> {
    let mut parts = modifier_names(hotkey.mods);
    parts.push(key_name(hotkey.vk)?);
    Some(parts.join("+"))
}

/// Натиснуті модифікатори під час запису поєднання: `Ctrl+Shift+…`.
pub fn format_partial(mods: u32) -> String {
    let mut parts = modifier_names(mods);
    parts.push("…".into());
    parts.join("+")
}

fn modifier_names(mods: u32) -> Vec<String> {
    [
        (MOD_CONTROL, "Ctrl"),
        (MOD_ALT, "Alt"),
        (MOD_SHIFT, "Shift"),
        (MOD_WIN, "Win"),
    ]
    .iter()
    .filter(|(flag, _)| mods & flag != 0)
    .map(|(_, name)| (*name).to_owned())
    .collect()
}

/// Клавіші-модифікатори (VK_SHIFT, VK_LCONTROL, VK_LWIN…).
pub fn is_modifier_key(vk: u16) -> bool {
    matches!(vk, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5)
}

/// Клавіші, які можна призначати без Ctrl/Alt/Win: вони не потрібні для друку.
fn works_alone(vk: u16) -> bool {
    matches!(
        vk,
        0x70..=0x87 // F1–F24
            | VK_PAUSE
            | VK_CANCEL
            | 0x91 // Scroll Lock
            | 0x14 // Caps Lock
            | 0x2D // Insert
            | 0x2C // Print Screen
            | 0x5D // Apps
    )
}

fn modifier(name: &str) -> Option<u32> {
    Some(match name {
        "ctrl" | "control" | "lctrl" | "rctrl" | "rightctrl" | "leftctrl" => MOD_CONTROL,
        "alt" | "lalt" | "ralt" | "leftalt" | "rightalt" | "altgr" => MOD_ALT,
        "shift" | "lshift" | "rshift" | "leftshift" | "rightshift" => MOD_SHIFT,
        "win" | "windows" | "lwin" | "rwin" | "leftwin" | "rightwin" => MOD_WIN,
        _ => return None,
    })
}

fn key_code(name: &str) -> Option<u16> {
    let bytes = name.as_bytes();
    if bytes.len() == 1 {
        let c = bytes[0].to_ascii_uppercase();
        if c.is_ascii_uppercase() || c.is_ascii_digit() {
            return Some(c as u16);
        }
    }
    if let Some(n) = name.strip_prefix('f').and_then(|n| n.parse::<u16>().ok())
        && (1..=24).contains(&n)
    {
        return Some(0x70 + n - 1);
    }
    if let Some(n) = name
        .strip_prefix("numpad")
        .and_then(|n| n.parse::<u16>().ok())
        && n <= 9
    {
        return Some(0x60 + n);
    }
    NAMED_KEYS
        .iter()
        .find(|(_, names)| names.iter().any(|n| normalize(n) == name))
        .map(|&(vk, _)| vk)
}

fn key_name(vk: u16) -> Option<String> {
    Some(match vk {
        0x30..=0x39 | 0x41..=0x5A => char::from(vk as u8).to_string(),
        0x70..=0x87 => format!("F{}", vk - 0x70 + 1),
        0x60..=0x69 => format!("Numpad{}", vk - 0x60),
        VK_CANCEL => "Pause".into(),
        _ => NAMED_KEYS
            .iter()
            .find(|&&(code, _)| code == vk)
            .map(|(_, names)| names[0].to_owned())?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Розбір, який очікує саме поєднання клавіш.
    fn combo(text: &str) -> Result<Hotkey, HotkeyError> {
        match parse(text)? {
            Binding::Combo(hotkey) => Ok(hotkey),
            Binding::Tap(tap) => panic!("{text}: очікували поєднання, а не {tap:?}"),
        }
    }

    fn tap(key: TapKey, double: bool) -> Result<Binding, HotkeyError> {
        Ok(Binding::Tap(Tap { key, double }))
    }

    #[test]
    fn single_key() {
        assert_eq!(combo("Pause"), Ok(Hotkey { mods: 0, vk: 0x13 }));
        assert_eq!(combo("F12"), Ok(Hotkey { mods: 0, vk: 0x7B }));
    }

    #[test]
    fn combos_are_case_and_space_insensitive() {
        assert_eq!(
            combo("ctrl + Shift + x"),
            Ok(Hotkey {
                mods: MOD_CONTROL | MOD_SHIFT,
                vk: b'X' as u16
            })
        );
        assert_eq!(
            combo("Win+Scroll Lock"),
            Ok(Hotkey {
                mods: MOD_WIN,
                vk: 0x91
            })
        );
    }

    #[test]
    fn ctrl_pause_is_break() {
        let hk = combo("Ctrl+Pause").unwrap();
        assert_eq!(hk.vk, VK_CANCEL);
        assert_eq!(format_combo(hk).as_deref(), Some("Ctrl+Pause"));
        assert_eq!(combo("Ctrl+Break"), Ok(hk));
    }

    #[test]
    fn errors() {
        assert_eq!(parse(""), Err(HotkeyError::Empty));
        assert_eq!(parse("Alt"), Err(HotkeyError::ModifierOnly));
        assert_eq!(parse("Right Win"), Err(HotkeyError::ModifierOnly));
        assert_eq!(parse("Ctrl+Shift"), Err(HotkeyError::NoKey));
        assert_eq!(
            parse("Ctrl+Foo"),
            Err(HotkeyError::UnknownKey("foo".into()))
        );
    }

    #[test]
    fn typing_keys_need_modifier() {
        for text in ["X", "Shift+X", "Space", "Enter", "Shift+Minus", "Numpad5"] {
            assert!(
                matches!(parse(text), Err(HotkeyError::NeedsModifier(_))),
                "{text}"
            );
        }
        for text in [
            "F1",
            "Shift+F5",
            "Pause",
            "Scroll Lock",
            "Alt+X",
            "Win+Space",
        ] {
            assert!(parse(text).is_ok(), "{text}");
        }
    }

    #[test]
    fn format_round_trips() {
        let mut keys: Vec<u16> = NAMED_KEYS.iter().map(|&(vk, _)| vk).collect();
        keys.extend(
            (0x30..=0x39)
                .chain(0x41..=0x5A)
                .chain(0x60..=0x69)
                .chain(0x70..=0x87),
        );
        let all = MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_WIN;
        for vk in keys {
            for mods in [MOD_CONTROL, MOD_ALT | MOD_SHIFT, all] {
                let hotkey = Hotkey { mods, vk };
                let text = format_combo(hotkey).unwrap();
                let expected = if vk == VK_PAUSE && mods & MOD_CONTROL != 0 {
                    Hotkey {
                        mods,
                        vk: VK_CANCEL,
                    }
                } else {
                    hotkey
                };
                assert_eq!(combo(&text), Ok(expected), "{text}");
            }
        }
        assert_eq!(format_combo(Hotkey { mods: 0, vk: 0xFF }), None);
        assert_eq!(format_partial(MOD_CONTROL | MOD_SHIFT), "Ctrl+Shift+…");
    }

    #[test]
    fn taps() {
        assert_eq!(parse("Right Ctrl"), tap(TapKey::RightCtrl, false));
        assert_eq!(parse("rctrl"), tap(TapKey::RightCtrl, false));
        assert_eq!(parse("Shift"), tap(TapKey::Shift, false));
        assert_eq!(parse("Double Shift"), tap(TapKey::Shift, true));
        assert_eq!(parse("double left_shift"), tap(TapKey::LeftShift, true));
        assert_eq!(
            parse("Double Pause"),
            Err(HotkeyError::NotTappable("Pause".into()))
        );
        assert_eq!(
            parse("Double"),
            Err(HotkeyError::UnknownKey("double".into()))
        );
        assert_eq!(parse("Ctrl+Right Ctrl"), Err(HotkeyError::NoKey));
    }

    #[test]
    fn taps_round_trip() {
        use TapKey::*;
        for key in [Ctrl, LeftCtrl, RightCtrl, Shift, LeftShift, RightShift] {
            for double in [false, true] {
                let binding = Binding::Tap(Tap { key, double });
                let text = format(binding).unwrap();
                assert_eq!(parse(&text), Ok(binding), "{text}");
            }
        }
    }

    #[test]
    fn tap_key_sides() {
        assert!(TapKey::Ctrl.matches(VK_LCONTROL) && TapKey::Ctrl.matches(VK_RCONTROL));
        assert!(!TapKey::RightCtrl.matches(VK_LCONTROL));
        assert!(!TapKey::Shift.matches(VK_RCONTROL));
        assert_eq!(TapKey::from_vk(VK_RSHIFT), Some(TapKey::RightShift));
        assert_eq!(TapKey::from_vk(0xA4), None); // Alt
        assert_eq!(TapKey::LeftCtrl.any_side(), TapKey::Ctrl);
    }
}
