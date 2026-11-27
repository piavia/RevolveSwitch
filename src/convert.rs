//! Конвертація виділеного тексту (або останнього слова) в іншу розкладку.
//!
//! Працює в окремому потоці, щоб головний потік (трей, гарячі клавіші,
//! буфер обміну) ніколи не блокувався очікуваннями.
//!
//! Якщо хук клавіатури пам'ятає щойно набране слово — воно переписується без
//! копіювання (Backspace × N і друк). Інакше — через буфер обміну: копіюємо
//! виділене, а без виділення — слово перед курсором.

use crate::clipboard::{self, Snapshot};
use crate::config::Config;
use crate::hook::Hook;
use crate::i18n::tr;
use crate::input;
use crate::keymap::{self, KeyMap};
use crate::layout::{self, Foreground, Layout};
use crate::tracker::Word;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_INSERT, VK_LEFT, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// Скільки чекати, поки програма скопіює виділене.
const COPY_TIMEOUT: Duration = Duration::from_millis(300);
/// Довший або багаторядковий текст вставляємо через буфер, а не «друкуємо»
/// (Enter у чатах відправив би повідомлення).
/// Друк іде по символу (~12 мс на символ, див. `input::type_text`), тож довше — вставкою.
const TYPE_LIMIT: usize = 80;
const MAX_TEXT: usize = 100_000;

/// Подія для головного потоку.
pub enum UiEvent {
    Notify {
        title: String,
        text: String,
        warning: bool,
    },
    Refresh,
}

fn warning(title: &str, text: &str) -> UiEvent {
    UiEvent::Notify {
        title: title.into(),
        text: text.into(),
        warning: true,
    }
}

pub struct Worker {
    jobs: Sender<()>,
    busy: Arc<AtomicBool>,
}

impl Worker {
    /// `owner` — головне вікно: власник буфера обміну й отримувач `wake_message`.
    pub fn spawn(
        owner: HWND,
        wake_message: u32,
        config: Arc<Mutex<Config>>,
        events: Sender<UiEvent>,
        hook: Option<Hook>,
    ) -> Worker {
        let (jobs, rx) = mpsc::channel::<()>();
        let busy = Arc::new(AtomicBool::new(false));
        let busy_flag = busy.clone();
        let owner_raw = owner.0 as isize;
        std::thread::spawn(move || {
            let owner = HWND(owner_raw as *mut _);
            for () in rx {
                if let Some(event) = convert(owner, &config, hook.as_ref()) {
                    let _ = events.send(event);
                }
                let _ = events.send(UiEvent::Refresh);
                // SAFETY: асинхронне повідомлення нашому ж вікну.
                let _ = unsafe { PostMessageW(Some(owner), wake_message, WPARAM(0), LPARAM(0)) };
                busy_flag.store(false, Ordering::Release);
            }
        });
        Worker { jobs, busy }
    }

    /// Запускає конвертацію; повторні натискання під час роботи ігноруються.
    pub fn trigger(&self) {
        if !self.busy.swap(true, Ordering::AcqRel) && self.jobs.send(()).is_err() {
            self.busy.store(false, Ordering::Release);
        }
    }
}

/// Копіює виділене через Ctrl+Insert (на відміну від Ctrl+C, у терміналі
/// без виділення не перериває програму).
fn copy_selection(owner: HWND) -> String {
    let before = clipboard::sequence();
    input::press_combo(&[VK_CONTROL], VK_INSERT);
    if !clipboard::wait_change(before, COPY_TIMEOUT) {
        return String::new();
    }
    clipboard::read_text(owner).unwrap_or_default()
}

/// VS Code, JetBrains та ін. без виділення копіюють увесь рядок разом з
/// переносом — це не виділення користувача.
fn looks_like_line_copy(text: &str) -> bool {
    text.ends_with('\n') && text.matches('\n').count() == 1
}

fn paste(owner: HWND, text: &str, saved: Option<&Snapshot>) {
    if !clipboard::write_text(owner, text) {
        return;
    }
    input::press_combo(&[VK_SHIFT], VK_INSERT);
    // Програма читає буфер асинхронно — даємо їй час, потім повертаємо вміст користувача.
    sleep(Duration::from_millis(300));
    if let Some(saved) = saved {
        clipboard::restore(owner, saved);
    }
}

/// Переписує щойно набране слово в іншій розкладці без буфера обміну.
/// `false` — не вийшло (невідома розкладка, «мертва» клавіша…), треба копіювати.
fn convert_word(fg: &Foreground, layouts: &[Layout], word: &Word, hook: &Hook) -> bool {
    let Some(source) = layouts.iter().position(|l| l.hkl.0 as isize == word.hkl) else {
        return false;
    };
    // Якщо після набору розкладку вже перемкнули — конвертуємо саме в неї.
    let current = layout::current(fg);
    let target = match layouts.iter().position(|l| l.hkl == current) {
        Some(index) if index != source => index,
        _ => (source + 1) % layouts.len(),
    };
    let Some((typed, converted)) =
        keymap::retype(&word.strokes, &layouts[source].map, &layouts[target].map)
    else {
        return false;
    };
    #[cfg(debug_assertions)]
    eprintln!(
        "[convert] буфер: {} натискань, {} → {} (поточна {:?}), стерти {}, надрукувати {}",
        word.strokes.len(),
        source,
        target,
        layouts.iter().position(|l| l.hkl == current),
        typed.chars().count(),
        converted.chars().count()
    );
    if converted != typed {
        input::replace_typed(typed.chars().count(), &converted);
    }
    layout::switch_to(fg, layouts[target].hkl, layouts.len());
    // Повторне натискання поверне слово назад.
    hook.converted(word.generation, layouts[target].hkl.0 as isize);
    true
}

fn convert(owner: HWND, config: &Mutex<Config>, hook: Option<&Hook>) -> Option<UiEvent> {
    let started = std::time::Instant::now();
    let released = input::wait_modifiers_released(Duration::from_millis(1500));
    #[cfg(debug_assertions)]
    eprintln!(
        "[convert] модифікатори відпущено: {released}, чекали {} мс",
        started.elapsed().as_millis()
    );
    let _ = (started, released);

    let fg = layout::foreground()?;
    if fg.pid == std::process::id() {
        return None;
    }
    if let Some(name) = layout::process_name(fg.pid)
        && config.lock().ok()?.is_excluded(&name)
    {
        return None;
    }
    if layout::is_elevated_over_us(fg.pid) {
        return Some(warning(
            tr(
                "Вікно запущене від імені адміністратора",
                "The window runs as administrator",
            ),
            tr(
                "Windows не дозволяє змінювати в ньому текст програмі без прав адміністратора.",
                "Windows does not let a program without administrator rights change text in it.",
            ),
        ));
    }

    let layouts = layout::load_all();
    if layouts.len() < 2 {
        return Some(warning(
            tr(
                "Потрібно щонайменше дві розкладки",
                "At least two keyboard layouts are needed",
            ),
            tr(
                "Додайте мову: Параметри → Час і мова → Мова та регіон.",
                "Add a language: Settings → Time & language → Language & region.",
            ),
        ));
    }

    if let Some(hook) = hook
        && let Some(word) = hook.take_word()
        && word.focus == fg.focus.0 as isize
        && convert_word(&fg, &layouts, &word, hook)
    {
        #[cfg(debug_assertions)]
        eprintln!("[convert] слово з буфера");
        return None;
    }
    #[cfg(debug_assertions)]
    eprintln!("[convert] через копіювання");

    // Знімок буфера користувача — відновимо його після копіювання.
    let saved = clipboard::snapshot(owner);
    let mut text = copy_selection(owner);
    if looks_like_line_copy(&text) {
        text.clear();
    }
    if text.is_empty() {
        // Нічого не виділено — виділяємо слово перед курсором.
        input::press_combo(&[VK_CONTROL, VK_SHIFT], VK_LEFT);
        sleep(Duration::from_millis(30));
        text = copy_selection(owner);
    }
    if let Some(saved) = &saved {
        clipboard::restore(owner, saved);
    }
    if text.trim().is_empty() || text.chars().count() > MAX_TEXT {
        return None;
    }

    let current = layout::current(&fg);
    let current_index = layouts.iter().position(|l| l.hkl == current).unwrap_or(0);
    let maps: Vec<&KeyMap> = layouts.iter().map(|l| &l.map).collect();
    let source = keymap::detect_source(&text, &maps, current_index);
    let target = (source + 1) % layouts.len();
    let converted = keymap::convert(&text, maps[source], maps[target]);
    #[cfg(debug_assertions)]
    eprintln!(
        "[convert] скопійовано {} симв., {} → {} (з {}), вийшло {} симв.",
        text.chars().count(),
        source,
        target,
        layouts.len(),
        converted.chars().count()
    );

    if converted.contains(['\r', '\n']) || converted.chars().count() > TYPE_LIMIT {
        paste(owner, &converted, saved.as_ref());
    } else {
        input::type_text(&converted);
        // Запам'ятовуємо надруковане: повторне натискання поверне весь текст через
        // буфер, а не лише останнє «слово», яке програма виділить по Ctrl+Shift+Left.
        if let Some(hook) = hook
            && let Some(strokes) = keymap::strokes_for(&converted, maps[target])
        {
            hook.set_word(strokes, fg.focus.0 as isize, layouts[target].hkl.0 as isize);
        }
    }
    layout::switch_to(&fg, layouts[target].hkl, layouts.len());
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_copy_detection() {
        assert!(looks_like_line_copy("let x = 1;\n"));
        assert!(!looks_like_line_copy("ghbdsn"));
        assert!(!looks_like_line_copy("one\ntwo\n"));
    }
}
