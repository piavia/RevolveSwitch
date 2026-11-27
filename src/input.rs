//! Емуляція вводу через `SendInput`.

use std::thread::sleep;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC, MapVirtualKeyW,
    SendInput, VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_HOME, VK_INSERT,
    VK_LEFT, VK_LWIN, VK_MENU, VK_NEXT, VK_PRIOR, VK_RCONTROL, VK_RIGHT, VK_RMENU, VK_RWIN,
    VK_SHIFT, VK_UP,
};

/// Мітка в `dwExtraInfo` для наших власних подій (щоб відрізняти їх від реальних).
pub const INJECTED_MARK: usize = 0x5256_5357; // "RVSW"

fn is_extended(vk: VIRTUAL_KEY) -> bool {
    matches!(
        vk,
        VK_INSERT
            | VK_DELETE
            | VK_HOME
            | VK_END
            | VK_PRIOR
            | VK_NEXT
            | VK_LEFT
            | VK_RIGHT
            | VK_UP
            | VK_DOWN
            | VK_RCONTROL
            | VK_RMENU
            | VK_LWIN
            | VK_RWIN
    )
}

fn key_event(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: INJECTED_MARK,
            },
        },
    }
}

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if is_extended(vk) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    // Справжній скан-код: деякі програми дивляться саме на нього.
    // SAFETY: простий запит до таблиці поточної розкладки.
    let scan = unsafe { MapVirtualKeyW(vk.0 as u32, MAPVK_VK_TO_VSC) } as u16;
    key_event(vk, scan, flags)
}

fn send(inputs: &[INPUT]) -> bool {
    if inputs.is_empty() {
        return true;
    }
    // SAFETY: масив валідних структур INPUT.
    let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
    sent as usize == inputs.len()
}

/// Натискає поєднання: модифікатори вниз → клавіша → модифікатори вгору.
pub fn press_combo(modifiers: &[VIRTUAL_KEY], vk: VIRTUAL_KEY) -> bool {
    let mut inputs: Vec<INPUT> = modifiers.iter().map(|&m| key(m, false)).collect();
    inputs.push(key(vk, false));
    inputs.push(key(vk, true));
    inputs.extend(modifiers.iter().rev().map(|&m| key(m, true)));
    send(&inputs)
}

fn unicode(text: &str) -> impl Iterator<Item = INPUT> + '_ {
    text.encode_utf16().flat_map(|unit| {
        [
            key_event(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE),
            key_event(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
        ]
    })
}

/// Скільки тримати й чекати між символами під час друку (як `SendKeyDelay` у старій
/// AutoIt-версії).
const TYPE_HOLD: Duration = Duration::from_millis(2);
const TYPE_STEP: Duration = Duration::from_millis(10);

/// Друкує текст як Unicode-символи — незалежно від поточної розкладки.
///
/// По одному символу з паузою: якщо програма на мить загальмує (Блокнот Windows 11
/// перевіряє орфографію на межі слова), події VK_PACKET накопичуються в черзі, і
/// відкладені з них отримують символ останньої — `][qaz/?` перетворюється на `???????`.
pub fn type_text(text: &str) -> bool {
    let inputs: Vec<INPUT> = unicode(text).collect();
    for pair in inputs.chunks(2) {
        if !send(&pair[..1]) {
            return false;
        }
        sleep(TYPE_HOLD);
        if !send(&pair[1..]) {
            return false;
        }
        sleep(TYPE_STEP);
    }
    true
}

/// Пауза між Backspace і між стиранням і друком (див. `replace_typed`).
const ERASE_STEP: Duration = Duration::from_millis(12);
const ERASE_SETTLE: Duration = Duration::from_millis(50);

/// Стирає `erase` символів перед курсором і друкує `text`.
///
/// Не одним пакетом: Backspace програма обробляє як звичайну клавішу, а Unicode-символи
/// (VK_PACKET) у програмах з TSF (Блокнот Windows 11, Word…) можуть обігнати його —
/// і тоді Backspace стирає щойно надрукований текст. Тому спершу стираємо, даємо
/// програмі час, потім друкуємо.
pub fn replace_typed(erase: usize, text: &str) -> bool {
    sleep(ERASE_SETTLE);
    for _ in 0..erase {
        if !send(&[key(VK_BACK, false), key(VK_BACK, true)]) {
            return false;
        }
        sleep(ERASE_STEP);
    }
    sleep(ERASE_SETTLE);
    type_text(text)
}

fn is_down(vk: VIRTUAL_KEY) -> bool {
    // SAFETY: простий запит стану клавіші.
    unsafe { GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000 != 0 }
}

/// Чекає, поки користувач відпустить модифікатори гарячої клавіші,
/// інакше наш Ctrl+Insert перетвориться, напр., на Ctrl+Shift+Insert.
/// Якщо не дочекалися — примусово «відпускає» їх.
pub fn wait_modifiers_released(timeout: Duration) -> bool {
    const MODIFIERS: [VIRTUAL_KEY; 5] = [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN];
    let start = Instant::now();
    while start.elapsed() < timeout {
        if !MODIFIERS.iter().any(|&vk| is_down(vk)) {
            return true;
        }
        sleep(Duration::from_millis(10));
    }
    let release: Vec<INPUT> = MODIFIERS
        .iter()
        .filter(|&&vk| is_down(vk))
        .map(|&vk| key(vk, true))
        .collect();
    send(&release);
    false
}
