//! Розбір подій хука клавіатури й миші: тапи модифікаторів як гарячі клавіші
//! та буфер останнього набраного слова (для конвертації без копіювання).
//!
//! Чиста логіка без Win32 — покрита тестами. Події сюди потрапляють уже
//! відфільтровані (`hook.rs`): без нашого власного вводу та «фальшивого» Ctrl від AltGr.
//! Набране зберігається лише в пам'яті й лише останнє слово.

use crate::hotkey::{Binding, VK_LCONTROL, VK_LSHIFT, VK_RCONTROL, VK_RSHIFT};
use crate::keymap::{self, ALTGR, Mods, NO_MODS, SHIFT, Stroke};

/// Найдовше утримання клавіші, яке ще вважається тапом, мс.
const TAP_MAX_HOLD: u32 = 500;
/// Найбільша пауза між відпусканням першого тапу й натисканням другого, мс.
const DOUBLE_TAP_GAP: u32 = 400;
/// Утримувана клавіша повторює натискання (автоповтор) щонайменше раз на секунду.
/// Якщо подій від неї довше — вважаємо відпущеною (відпускання могло загубитися,
/// напр. на екрані блокування).
const STALE_DOWN: u32 = 1500;
/// Довше «слово» не запам'ятовуємо: це вже не слово (посилання, код…).
const MAX_WORD: usize = 100;

const VK_BACK: u16 = 0x08;
const VK_SPACE: u16 = 0x20;
const VK_CAPITAL: u16 = 0x14;
const VK_LMENU: u16 = 0xA4;
const VK_RMENU: u16 = 0xA5;
const VK_LWIN: u16 = 0x5B;
const VK_RWIN: u16 = 0x5C;

#[derive(Debug, Clone, Copy)]
pub struct KeyEvent {
    /// Віртуальний код з боком (`VK_LSHIFT`, а не `VK_SHIFT`), як його дає хук.
    pub vk: u16,
    pub down: bool,
    /// Час події в мілісекундах (`KBDLLHOOKSTRUCT::time`).
    pub time: u32,
}

/// Куди зараз іде ввід: поле з фокусом і його розкладка.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    pub focus: isize,
    pub hkl: isize,
    /// Поле пароля — нічого не запам'ятовуємо.
    pub password: bool,
}

/// Останнє набране слово (разом із пробілами після нього).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    pub strokes: Vec<Stroke>,
    pub focus: isize,
    pub hkl: isize,
    /// Змінюється з кожною зміною буфера — щоб `converted` не застосувався до іншого слова.
    pub generation: u64,
}

pub struct Tracker {
    binding: Option<Binding>,
    /// Час останньої події «натиснуто» для кожної утримуваної клавіші.
    down: [Option<u32>; 256],
    caps: bool,
    /// Натиснуто клавішу тапу без інших клавіш: (код, час натискання).
    pending_tap: Option<(u16, u32)>,
    /// Час відпускання першого тапу з подвійного.
    first_tap: Option<u32>,
    word: Vec<Stroke>,
    word_focus: isize,
    word_hkl: isize,
    /// Межа слова невідома (стерли більше, ніж набрали, або слово задовге) —
    /// не запам'ятовуємо до наступного пробілу чи скидання.
    word_unknown: bool,
    /// У буфері — текст, який щойно надрукувала конвертація (`set_word`), а не набрав
    /// користувач. Нове натискання символу починає нове слово, а не дописує його.
    word_replaced: bool,
    generation: u64,
}

/// Код модифікатора з боком. Справжня клавіатура в хуку вже дає `VK_LSHIFT`…,
/// а програми, що емулюють ввід, і повідомлення вікну — загальний `VK_SHIFT`;
/// бік тоді видно зі скан-коду (правий Shift — 0x36) чи прапорця розширеної клавіші.
pub fn sided_vk(vk: u16, scan: u32, extended: bool) -> u16 {
    match vk {
        0x10 if scan & 0xFF == 0x36 => VK_RSHIFT,
        0x10 => VK_LSHIFT,
        0x11 if extended => VK_RCONTROL,
        0x11 => VK_LCONTROL,
        0x12 if extended => VK_RMENU,
        0x12 => VK_LMENU,
        _ => vk,
    }
}

fn is_modifier(vk: u16) -> bool {
    matches!(vk, 0x10..=0x12 | 0xA0..=0xA5 | VK_LWIN | VK_RWIN)
}

/// Клавіші, які не змінюють текст і не рухають курсор.
fn is_neutral(vk: u16) -> bool {
    matches!(
        vk,
        0x03 // Ctrl+Pause (Break)
            | 0x13 // Pause
            | 0x2C // Print Screen
            | 0x90 // Num Lock
            | 0x91 // Scroll Lock
            | 0xAD..=0xB3 // гучність і мультимедіа
    )
}

impl Tracker {
    pub fn new(caps: bool) -> Self {
        Tracker {
            binding: None,
            down: [None; 256],
            caps,
            pending_tap: None,
            first_tap: None,
            word: Vec::new(),
            word_focus: 0,
            word_hkl: 0,
            word_unknown: false,
            word_replaced: false,
            generation: 0,
        }
    }

    pub fn set_binding(&mut self, binding: Option<Binding>) {
        self.binding = binding;
        self.cancel_tap();
    }

    /// Обробляє подію клавіатури. `target` викликається лише для друкованих клавіш.
    /// Повертає `true`, якщо спрацювала гаряча клавіша-тап.
    pub fn key(&mut self, event: KeyEvent, target: impl FnOnce() -> Option<Target>) -> bool {
        let index = event.vk as usize & 0xFF;
        if !event.down {
            self.down[index] = None;
            return self.tap_released(event);
        }
        let repeat = self.is_down(event.vk, event.time);
        let others = self.any_other_down(event.vk, event.time);
        self.down[index] = Some(event.time);
        self.tap_pressed(event, repeat, others);
        self.typed(event, repeat, target);
        false
    }

    /// Клік або прокручування мишею.
    pub fn mouse(&mut self, click: bool) {
        self.cancel_tap();
        if click {
            self.clear_word();
        }
    }

    /// Ввід, якого ми не бачимо як натискання (чужа програма емулює клавіатуру).
    pub fn interrupt(&mut self) {
        self.cancel_tap();
        self.clear_word();
    }

    /// Повне скидання — після блокування чи сну, коли події могли загубитися.
    pub fn reset(&mut self, caps: bool) {
        self.interrupt();
        self.down = [None; 256];
        self.caps = caps;
    }

    pub fn word(&self) -> Option<Word> {
        (!self.word.is_empty() && !self.word_unknown).then(|| Word {
            strokes: self.word.clone(),
            focus: self.word_focus,
            hkl: self.word_hkl,
            generation: self.generation,
        })
    }

    /// Конвертація надрукувала текст (напр. замість виділеної фрази): запам'ятовуємо його
    /// як натискання в розкладці `hkl`, щоб повторна гаряча клавіша повернула весь текст,
    /// а не лише останнє «слово», яке програма виділить сама.
    pub fn set_word(&mut self, strokes: Vec<Stroke>, focus: isize, hkl: isize) {
        self.clear_word();
        if strokes.is_empty() {
            return;
        }
        self.word = strokes;
        self.word_focus = focus;
        self.word_hkl = hkl;
        self.word_replaced = true;
    }

    /// Слово переписано в іншій розкладці: ті самі клавіші тепер означають текст у `hkl`.
    pub fn converted(&mut self, generation: u64, hkl: isize) {
        if generation == self.generation && !self.word.is_empty() {
            self.word_hkl = hkl;
        }
    }

    fn is_down(&self, vk: u16, now: u32) -> bool {
        self.down[vk as usize & 0xFF].is_some_and(|t| now.wrapping_sub(t) <= STALE_DOWN)
    }

    fn any_other_down(&self, vk: u16, now: u32) -> bool {
        self.down.iter().enumerate().any(|(i, t)| {
            i != vk as usize & 0xFF && t.is_some_and(|t| now.wrapping_sub(t) <= STALE_DOWN)
        })
    }

    fn cancel_tap(&mut self) {
        self.pending_tap = None;
        self.first_tap = None;
    }

    fn tap_pressed(&mut self, event: KeyEvent, repeat: bool, others: bool) {
        let Some(Binding::Tap(tap)) = self.binding else {
            return;
        };
        if !tap.key.matches(event.vk) {
            // Будь-яка інша клавіша (і автоповтор утримуваної) — це вже не тап.
            self.cancel_tap();
            return;
        }
        if repeat {
            return; // клавішу тапу просто утримують — вирішимо при відпусканні
        }
        if others {
            self.cancel_tap(); // напр. Ctrl натиснули, ще тримаючи Shift
            return;
        }
        if self
            .first_tap
            .is_some_and(|up| event.time.wrapping_sub(up) > DOUBLE_TAP_GAP)
        {
            self.first_tap = None;
        }
        self.pending_tap = Some((event.vk, event.time));
    }

    fn tap_released(&mut self, event: KeyEvent) -> bool {
        let Some(Binding::Tap(tap)) = self.binding else {
            return false;
        };
        let Some((vk, pressed)) = self.pending_tap else {
            return false;
        };
        if vk != event.vk {
            return false;
        }
        self.pending_tap = None;
        if event.time.wrapping_sub(pressed) > TAP_MAX_HOLD {
            self.first_tap = None;
            return false;
        }
        if !tap.double || self.first_tap.take().is_some() {
            return true;
        }
        self.first_tap = Some(event.time);
        false
    }

    /// Модифікатори для таблиці символів. AltGr — правий Alt без справжнього Ctrl
    /// (хук не передає «фальшивий» лівий Ctrl, який Windows додає до AltGr).
    fn char_mods(&self, now: u32) -> Mods {
        let mut mods = NO_MODS;
        if self.is_down(VK_LSHIFT, now) || self.is_down(VK_RSHIFT, now) {
            mods |= SHIFT;
        }
        if self.is_down(VK_RMENU, now) {
            mods |= ALTGR;
        }
        mods
    }

    /// Утримується Ctrl, лівий Alt чи Win — клавіша буде командою, а не символом.
    fn command_held(&self, now: u32) -> bool {
        [VK_LCONTROL, VK_RCONTROL, VK_LMENU, VK_LWIN, VK_RWIN]
            .iter()
            .any(|&vk| self.is_down(vk, now))
    }

    /// Основна клавіша поєднання-гарячої клавіші: її натискання не скидає слово,
    /// інакше конвертувати було б нічого.
    fn is_hotkey_key(&self, vk: u16) -> bool {
        matches!(self.binding, Some(Binding::Combo(hotkey)) if hotkey.vk == vk)
    }

    fn typed(&mut self, event: KeyEvent, repeat: bool, target: impl FnOnce() -> Option<Target>) {
        let (vk, now) = (event.vk, event.time);
        if vk == VK_CAPITAL {
            if !repeat {
                self.caps = !self.caps;
            }
            return;
        }
        if is_modifier(vk) || self.is_hotkey_key(vk) || is_neutral(vk) {
            return;
        }
        if self.command_held(now) {
            self.clear_word(); // Ctrl+Backspace, Ctrl+V, Alt+Tab, Win+Space…
            return;
        }
        if vk == VK_BACK {
            self.backspace();
            return;
        }
        if !keymap::is_printable(vk) {
            self.clear_word(); // Enter, Tab, стрілки, Home, Delete, F1…
            return;
        }
        let Some(target) = target() else {
            self.clear_word();
            return;
        };
        if target.password {
            self.clear_word();
            return;
        }
        let stroke = Stroke {
            key: (vk, self.char_mods(now)),
            caps: self.caps,
        };
        self.push(stroke, target);
    }

    fn push(&mut self, stroke: Stroke, target: Target) {
        if self.word_replaced
            || (!self.word.is_empty()
                && (target.focus != self.word_focus || target.hkl != self.word_hkl))
        {
            self.clear_word();
        }
        let space = stroke.key.0 == VK_SPACE;
        if space {
            if self.word.is_empty() {
                // Пробіл перед словом: межа слова знову відома.
                self.word_unknown = false;
                return;
            }
        } else if self.word.last().is_some_and(|s| s.key.0 == VK_SPACE) {
            self.clear_word(); // після пробілів почалося нове слово
        }
        if self.word_unknown {
            return;
        }
        if self.word.len() >= MAX_WORD {
            self.clear_word();
            self.word_unknown = true;
            return;
        }
        if self.word.is_empty() {
            self.word_focus = target.focus;
            self.word_hkl = target.hkl;
        }
        self.word.push(stroke);
        self.generation += 1;
    }

    fn backspace(&mut self) {
        if self.word.pop().is_none() {
            // Стерли символ перед словом — де тепер починається слово, невідомо.
            self.word_unknown = true;
        }
        self.generation += 1;
    }

    fn clear_word(&mut self) {
        // Затираємо, а не лише звільняємо: у буфері могли бути чужі дані.
        self.word.fill(Stroke {
            key: (0, NO_MODS),
            caps: false,
        });
        self.word.clear();
        self.word_unknown = false;
        self.word_replaced = false;
        self.generation += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIELD: Target = Target {
        focus: 1,
        hkl: 0x0409,
        password: false,
    };

    /// Тестова клавіатура: події з наростаючим часом.
    struct Keyboard {
        tracker: Tracker,
        time: u32,
        target: Target,
        fired: usize,
    }

    impl Keyboard {
        fn new(binding: Option<&str>) -> Self {
            let mut tracker = Tracker::new(false);
            tracker.set_binding(binding.map(|b| crate::hotkey::parse(b).unwrap()));
            Keyboard {
                tracker,
                time: 1000,
                target: FIELD,
                fired: 0,
            }
        }

        fn event(&mut self, vk: u16, down: bool) {
            let target = self.target;
            if self.tracker.key(
                KeyEvent {
                    vk,
                    down,
                    time: self.time,
                },
                || Some(target),
            ) {
                self.fired += 1;
            }
        }

        fn wait(&mut self, ms: u32) {
            self.time = self.time.wrapping_add(ms);
        }

        fn down(&mut self, vk: u16) {
            self.event(vk, true);
            self.wait(30);
        }

        fn up(&mut self, vk: u16) {
            self.event(vk, false);
            self.wait(30);
        }

        fn tap(&mut self, vk: u16) {
            self.down(vk);
            self.up(vk);
        }

        fn type_keys(&mut self, keys: &str) {
            for ch in keys.chars() {
                let vk = match ch {
                    ' ' => VK_SPACE,
                    '\x08' => VK_BACK,
                    '\n' => 0x0D,
                    c => c.to_ascii_uppercase() as u16,
                };
                self.tap(vk);
            }
        }

        fn word_keys(&self) -> Option<String> {
            self.tracker.word().map(|w| {
                w.strokes
                    .iter()
                    .map(|s| char::from(s.key.0 as u8))
                    .collect()
            })
        }
    }

    #[test]
    fn generic_modifiers_get_a_side() {
        assert_eq!(sided_vk(0x10, 0x2A, false), VK_LSHIFT);
        assert_eq!(sided_vk(0x10, 0x36, false), VK_RSHIFT);
        assert_eq!(sided_vk(0x11, 0x1D, true), VK_RCONTROL);
        assert_eq!(sided_vk(0x11, 0x1D, false), VK_LCONTROL);
        assert_eq!(sided_vk(0x12, 0x38, true), VK_RMENU);
        assert_eq!(sided_vk(VK_RSHIFT, 0x36, false), VK_RSHIFT);
        assert_eq!(sided_vk(b'A' as u16, 0x1E, false), b'A' as u16);
    }

    #[test]
    fn single_tap_fires_on_release() {
        let mut kb = Keyboard::new(Some("Right Ctrl"));
        kb.down(VK_RCONTROL);
        assert_eq!(kb.fired, 0);
        kb.up(VK_RCONTROL);
        assert_eq!(kb.fired, 1);
        // Лівий Ctrl — інша клавіша.
        kb.tap(VK_LCONTROL);
        assert_eq!(kb.fired, 1);
    }

    #[test]
    fn combo_with_modifier_is_not_a_tap() {
        let mut kb = Keyboard::new(Some("Ctrl"));
        kb.down(VK_LCONTROL);
        kb.tap(b'C' as u16);
        kb.up(VK_LCONTROL);
        assert_eq!(kb.fired, 0);
        // Ctrl, натиснутий під час утримання Shift.
        kb.down(VK_LSHIFT);
        kb.tap(VK_RCONTROL);
        kb.up(VK_LSHIFT);
        assert_eq!(kb.fired, 0);
        // Ctrl+клік мишею.
        kb.down(VK_LCONTROL);
        kb.tracker.mouse(true);
        kb.up(VK_LCONTROL);
        assert_eq!(kb.fired, 0);
        // Ctrl+коліщатко (масштаб).
        kb.down(VK_LCONTROL);
        kb.tracker.mouse(false);
        kb.up(VK_LCONTROL);
        assert_eq!(kb.fired, 0);
    }

    #[test]
    fn long_hold_is_not_a_tap() {
        let mut kb = Keyboard::new(Some("Right Ctrl"));
        kb.down(VK_RCONTROL);
        for _ in 0..10 {
            kb.down(VK_RCONTROL); // автоповтор
        }
        kb.wait(300);
        kb.up(VK_RCONTROL);
        assert_eq!(kb.fired, 0);
    }

    #[test]
    fn double_tap() {
        let mut kb = Keyboard::new(Some("Double Shift"));
        kb.tap(VK_LSHIFT);
        assert_eq!(kb.fired, 0);
        kb.tap(VK_RSHIFT); // будь-який Shift
        assert_eq!(kb.fired, 1);
        // Третій тап починає нову пару.
        kb.tap(VK_LSHIFT);
        assert_eq!(kb.fired, 1);
        kb.tap(VK_LSHIFT);
        assert_eq!(kb.fired, 2);
    }

    #[test]
    fn double_tap_needs_short_gap_and_nothing_between() {
        let mut kb = Keyboard::new(Some("Double Shift"));
        kb.tap(VK_LSHIFT);
        kb.wait(DOUBLE_TAP_GAP + 1);
        kb.tap(VK_LSHIFT);
        assert_eq!(kb.fired, 0);
        // …але другий тап став першим для наступного.
        kb.tap(VK_LSHIFT);
        assert_eq!(kb.fired, 1);

        kb.tap(VK_LSHIFT);
        kb.tap(b'A' as u16);
        kb.tap(VK_LSHIFT);
        assert_eq!(kb.fired, 1);

        // Shift+літера (велика літера) і одразу тап — не подвійний.
        kb.wait(1000);
        kb.down(VK_LSHIFT);
        kb.tap(b'A' as u16);
        kb.up(VK_LSHIFT);
        kb.tap(VK_LSHIFT);
        assert_eq!(kb.fired, 1);
    }

    #[test]
    fn stale_held_key_does_not_block_tap() {
        let mut kb = Keyboard::new(Some("Right Ctrl"));
        kb.down(b'L' as u16); // відпускання загубилося (напр. Win+L)
        kb.wait(STALE_DOWN + 1);
        kb.tap(VK_RCONTROL);
        assert_eq!(kb.fired, 1);
    }

    #[test]
    fn no_tap_without_tap_binding() {
        let mut kb = Keyboard::new(Some("Pause"));
        kb.tap(VK_RCONTROL);
        let mut kb2 = Keyboard::new(None);
        kb2.tap(VK_RCONTROL);
        assert_eq!(kb.fired + kb2.fired, 0);
    }

    #[test]
    fn remembers_last_word_with_trailing_spaces() {
        let mut kb = Keyboard::new(Some("Pause"));
        kb.type_keys("one two  ");
        assert_eq!(kb.word_keys().as_deref(), Some("TWO  "));
        kb.type_keys("x");
        assert_eq!(kb.word_keys().as_deref(), Some("X"));
    }

    #[test]
    fn shift_and_caps_are_recorded() {
        let mut kb = Keyboard::new(Some("Pause"));
        kb.down(VK_RSHIFT);
        kb.tap(b'G' as u16);
        kb.up(VK_RSHIFT);
        kb.tap(VK_CAPITAL);
        kb.tap(b'H' as u16);
        let word = kb.tracker.word().unwrap();
        assert_eq!(
            word.strokes,
            vec![
                Stroke {
                    key: (b'G' as u16, SHIFT),
                    caps: false
                },
                Stroke {
                    key: (b'H' as u16, NO_MODS),
                    caps: true
                },
            ]
        );
        // AltGr (правий Alt без Ctrl) — символ, а не команда.
        kb.down(VK_RMENU);
        kb.tap(b'G' as u16);
        kb.up(VK_RMENU);
        assert_eq!(
            kb.tracker.word().unwrap().strokes.last().unwrap().key,
            (b'G' as u16, ALTGR)
        );
    }

    #[test]
    fn backspace_edits_word() {
        let mut kb = Keyboard::new(Some("Pause"));
        kb.type_keys("abc\x08d");
        assert_eq!(kb.word_keys().as_deref(), Some("ABD"));
        // Стерли більше, ніж набрали — слово невідоме до пробілу.
        kb.type_keys("\x08\x08\x08\x08xy");
        assert_eq!(kb.word_keys(), None);
        kb.type_keys(" z");
        assert_eq!(kb.word_keys().as_deref(), Some("Z"));
    }

    #[test]
    fn navigation_and_commands_clear_word() {
        let mut kb = Keyboard::new(Some("Ctrl+Shift+X"));
        kb.type_keys("abc\n");
        assert_eq!(kb.word_keys(), None);

        kb.type_keys("abc");
        kb.tap(0x25); // стрілка вліво
        assert_eq!(kb.word_keys(), None);

        kb.type_keys("abc");
        kb.down(VK_LCONTROL);
        kb.tap(b'V' as u16);
        kb.up(VK_LCONTROL);
        assert_eq!(kb.word_keys(), None);

        kb.type_keys("abc");
        kb.tracker.mouse(true);
        assert_eq!(kb.word_keys(), None);

        kb.type_keys("abc");
        kb.tracker.interrupt();
        assert_eq!(kb.word_keys(), None);
    }

    #[test]
    fn hotkey_and_neutral_keys_keep_word() {
        let mut kb = Keyboard::new(Some("Ctrl+Shift+X"));
        kb.type_keys("abc");
        kb.tracker.mouse(false); // прокручування
        kb.tap(0x91); // Scroll Lock
        kb.down(VK_LCONTROL);
        kb.down(VK_LSHIFT);
        kb.tap(b'X' as u16); // сама гаряча клавіша
        kb.up(VK_LSHIFT);
        kb.up(VK_LCONTROL);
        assert_eq!(kb.word_keys().as_deref(), Some("ABC"));
        let mut kb = Keyboard::new(Some("Pause"));
        kb.type_keys("abc");
        kb.tap(0x13);
        assert_eq!(kb.word_keys().as_deref(), Some("ABC"));
    }

    #[test]
    fn window_or_layout_change_starts_new_word() {
        let mut kb = Keyboard::new(Some("Pause"));
        kb.type_keys("ab");
        kb.target.focus = 2;
        kb.type_keys("cd");
        let word = kb.tracker.word().unwrap();
        assert_eq!(word.focus, 2);
        assert_eq!(word.strokes.len(), 2);
        kb.target.hkl = 0x0422;
        kb.type_keys("e");
        assert_eq!(kb.word_keys().as_deref(), Some("E"));
    }

    #[test]
    fn password_fields_are_not_recorded() {
        let mut kb = Keyboard::new(Some("Pause"));
        kb.type_keys("ab");
        kb.target.password = true;
        kb.type_keys("secret");
        assert_eq!(kb.word_keys(), None);
    }

    #[test]
    fn long_text_is_not_a_word() {
        let mut kb = Keyboard::new(Some("Pause"));
        kb.type_keys(&"a".repeat(MAX_WORD + 5));
        assert_eq!(kb.word_keys(), None);
        kb.type_keys(" ok");
        assert_eq!(kb.word_keys().as_deref(), Some("OK"));
    }

    #[test]
    fn converted_switches_word_layout() {
        let mut kb = Keyboard::new(Some("Pause"));
        kb.type_keys("ab");
        let word = kb.tracker.word().unwrap();
        kb.tracker.converted(word.generation, 0x0422);
        assert_eq!(kb.tracker.word().unwrap().hkl, 0x0422);
        // Далі набираємо в новій розкладці — те саме слово.
        kb.target.hkl = 0x0422;
        kb.type_keys("c");
        assert_eq!(kb.word_keys().as_deref(), Some("ABC"));
        // Застарілий номер — слово вже інше, нічого не змінюємо.
        kb.tracker.converted(word.generation, 0x0415);
        assert_eq!(kb.tracker.word().unwrap().hkl, 0x0422);
    }

    #[test]
    fn set_word_remembers_converted_phrase() {
        let mut kb = Keyboard::new(Some("Pause"));
        kb.type_keys("abc");
        let phrase: Vec<Stroke> = "AB CD"
            .bytes()
            .map(|b| Stroke {
                key: (b as u16, NO_MODS),
                caps: false,
            })
            .collect();
        kb.tracker.set_word(phrase.clone(), 1, 0x0422);
        let word = kb.tracker.word().unwrap();
        assert_eq!((word.strokes, word.hkl), (phrase, 0x0422));
        // Повторна конвертація фрази теж працює.
        kb.tracker.converted(word.generation, 0x0409);
        assert_eq!(kb.tracker.word().unwrap().hkl, 0x0409);
        // Backspace редагує фразу…
        kb.type_keys("\x08");
        assert_eq!(kb.word_keys().as_deref(), Some("AB C"));
        // …а новий символ починає нове слово.
        kb.type_keys("x");
        assert_eq!(kb.word_keys().as_deref(), Some("X"));
        // Порожній текст лише скидає буфер.
        kb.tracker.set_word(Vec::new(), 1, 0x0409);
        assert_eq!(kb.word_keys(), None);
    }

    #[test]
    fn tap_binding_does_not_clear_word() {
        let mut kb = Keyboard::new(Some("Double Right Ctrl"));
        kb.type_keys("abc");
        kb.tap(VK_RCONTROL);
        kb.tap(VK_RCONTROL);
        assert_eq!(kb.fired, 1);
        assert_eq!(kb.word_keys().as_deref(), Some("ABC"));
    }
}
