//! Низькорівневі хуки клавіатури й миші (`WH_KEYBOARD_LL`, `WH_MOUSE_LL`).
//!
//! Два потоки:
//! - потік хука: лише встановлює хуки й крутить цикл повідомлень. Callback кладе
//!   подію в канал і одразу повертає керування — ввід користувача не гальмує;
//! - потік-обробник: розбирає події (`tracker.rs`) — тапи й останнє слово.
//!
//! Без впровадження DLL: low-level хуки викликаються в нашому процесі.
//! Набране не записується на диск і не покидає процес.

use crate::hotkey::Binding;
use crate::i18n::tr;
use crate::input::INJECTED_MARK;
use crate::keymap::Stroke;
use crate::layout;
use crate::tracker::{self, KeyEvent, Target, Tracker, Word};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CAPITAL};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, ES_PASSWORD, GWL_STYLE, GetMessageW, GetWindowLongPtrW, HC_ACTION, HHOOK,
    KBDLLHOOKSTRUCT, LLKHF_EXTENDED, LLKHF_INJECTED, LLKHF_UP, MSG, PM_NOREMOVE, PeekMessageW,
    PostMessageW, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL,
    WH_MOUSE_LL, WM_APP, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_MOUSEHWHEEL, WM_MOUSEWHEEL,
    WM_RBUTTONDOWN, WM_XBUTTONDOWN,
};

/// Потоку хука: перевстановити хуки.
const WM_REINSTALL: u32 = WM_APP + 1;
/// «Фальшивий» лівий Ctrl, який Windows додає до AltGr, має такий скан-код.
const ALTGR_FAKE_CTRL_SCAN: u32 = 0x21D;
const VK_LCONTROL: u32 = 0xA2;
/// Скільки чекати відповіді потоку-обробника.
const REPLY_TIMEOUT: Duration = Duration::from_millis(200);

enum Event {
    Key(KeyEvent),
    Mouse {
        click: bool,
    },
    /// Синтетичний ввід іншої програми: натискань не видно, слово вже невідоме.
    Foreign {
        #[cfg_attr(not(debug_assertions), allow(dead_code))]
        vk: u16,
        #[cfg_attr(not(debug_assertions), allow(dead_code))]
        down: bool,
    },
    Reset,
    SetBinding(Option<Binding>),
    TakeWord(Sender<Option<Word>>),
    SetWord {
        strokes: Vec<Stroke>,
        focus: isize,
        hkl: isize,
    },
    Converted {
        generation: u64,
        hkl: isize,
    },
}

/// Канал, у який пишуть callback-и хуків (вони не мають контексту).
static EVENTS: OnceLock<Sender<Event>> = OnceLock::new();
/// Лише для debug-збірки (`REVOLVE_ACCEPT_INJECTED=1`): вважати чужий синтетичний
/// ввід справжніми натисканнями — щоб перевіряти тапи й буфер слова автоматизацією.
static ACCEPT_INJECTED: AtomicBool = AtomicBool::new(false);

/// Керування хуком з інших потоків.
#[derive(Clone)]
pub struct Hook {
    events: Sender<Event>,
    thread: u32,
}

impl Hook {
    /// Запускає потоки хука. Коли спрацює гаряча клавіша-тап, вікну `main`
    /// надсилається `tap_message`.
    pub fn start(main: HWND, tap_message: u32) -> Result<Hook, String> {
        if cfg!(debug_assertions) && std::env::var_os("REVOLVE_ACCEPT_INJECTED").is_some() {
            ACCEPT_INJECTED.store(true, Ordering::Relaxed);
        }
        let (events, rx) = mpsc::channel();
        EVENTS
            .set(events.clone())
            .map_err(|_| tr("хук уже запущено", "the hook is already running").to_owned())?;

        let main_raw = main.0 as isize;
        std::thread::Builder::new()
            .name("hook-events".into())
            .spawn(move || process(rx, HWND(main_raw as *mut _), tap_message))
            .map_err(|e| e.to_string())?;

        let (ready_tx, ready) = mpsc::channel();
        std::thread::Builder::new()
            .name("hook".into())
            .spawn(move || hook_thread(ready_tx))
            .map_err(|e| e.to_string())?;
        let thread = ready
            .recv()
            .map_err(|_| tr("потік хука завершився", "the hook thread has exited").to_owned())??;
        Ok(Hook { events, thread })
    }

    pub fn set_binding(&self, binding: Option<Binding>) {
        let _ = self.events.send(Event::SetBinding(binding));
    }

    /// Останнє набране слово. Запит іде через ту саму чергу, що й натискання, тому
    /// відповідь враховує всі клавіші, натиснуті до гарячої клавіші.
    pub fn take_word(&self) -> Option<Word> {
        let (reply, answer) = mpsc::channel();
        self.events.send(Event::TakeWord(reply)).ok()?;
        answer.recv_timeout(REPLY_TIMEOUT).ok().flatten()
    }

    /// Конвертація надрукувала текст — запам'ятати його (див. `Tracker::set_word`).
    pub fn set_word(&self, strokes: Vec<Stroke>, focus: isize, hkl: isize) {
        let _ = self.events.send(Event::SetWord {
            strokes,
            focus,
            hkl,
        });
    }

    /// Слово переписано в розкладці `hkl` (див. `Tracker::converted`).
    pub fn converted(&self, generation: u64, hkl: isize) {
        let _ = self.events.send(Event::Converted { generation, hkl });
    }

    /// Після сну чи розблокування: Windows могла зняти хуки, а відпускання клавіш загубитися.
    pub fn reinstall(&self) {
        // SAFETY: повідомлення потоку, який має чергу (створена в `hook_thread`).
        let _ = unsafe { PostThreadMessageW(self.thread, WM_REINSTALL, WPARAM(0), LPARAM(0)) };
    }
}

fn send(event: Event) {
    if let Some(events) = EVENTS.get() {
        let _ = events.send(event);
    }
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: для HC_ACTION lParam — вказівник на KBDLLHOOKSTRUCT.
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let injected = info.flags.contains(LLKHF_INJECTED);
        if injected && info.dwExtraInfo == INJECTED_MARK {
            // Наш власний ввід (друк, Ctrl+Insert) пропускаємо повністю.
        } else if injected && !ACCEPT_INJECTED.load(Ordering::Relaxed) {
            send(Event::Foreign {
                vk: info.vkCode as u16,
                down: !info.flags.contains(LLKHF_UP),
            });
        } else if !(info.vkCode == VK_LCONTROL && info.scanCode == ALTGR_FAKE_CTRL_SCAN) {
            send(Event::Key(KeyEvent {
                vk: tracker::sided_vk(
                    info.vkCode as u16,
                    info.scanCode,
                    info.flags.contains(LLKHF_EXTENDED),
                ),
                down: !info.flags.contains(LLKHF_UP),
                time: info.time,
            }));
        }
    }
    // SAFETY: передаємо подію далі по ланцюжку без змін.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        match wparam.0 as u32 {
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN => {
                send(Event::Mouse { click: true })
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => send(Event::Mouse { click: false }),
            _ => {} // рух миші — найчастіша подія, нічого не робимо
        }
    }
    // SAFETY: передаємо подію далі по ланцюжку без змін.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

struct Hooks {
    keyboard: HHOOK,
    mouse: HHOOK,
}

impl Hooks {
    fn install() -> windows::core::Result<Hooks> {
        // SAFETY: callback-и — функції цього модуля; хуки знімаються в `Drop`.
        unsafe {
            let module = GetModuleHandleW(None)?;
            let keyboard =
                SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), Some(module.into()), 0)?;
            let mouse =
                match SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), Some(module.into()), 0) {
                    Ok(mouse) => mouse,
                    Err(error) => {
                        let _ = UnhookWindowsHookEx(keyboard);
                        return Err(error);
                    }
                };
            Ok(Hooks { keyboard, mouse })
        }
    }
}

impl Drop for Hooks {
    fn drop(&mut self) {
        // SAFETY: знімаємо власні хуки.
        unsafe {
            let _ = UnhookWindowsHookEx(self.keyboard);
            let _ = UnhookWindowsHookEx(self.mouse);
        }
    }
}

fn hook_thread(ready: Sender<Result<u32, String>>) {
    // SAFETY: створення черги повідомлень і цикл у власному потоці.
    unsafe {
        let mut message = MSG::default();
        // Створюємо чергу повідомлень до того, як хтось надішле нам WM_REINSTALL.
        let _ = PeekMessageW(&mut message, None, WM_APP, WM_APP, PM_NOREMOVE);
        // Callback має відповідати швидко, інакше Windows мовчки знімає хук.
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let mut hooks = match Hooks::install() {
            Ok(hooks) => Some(hooks),
            Err(error) => {
                let _ = ready.send(Err(error.message()));
                return;
            }
        };
        let _ = ready.send(Ok(GetCurrentThreadId()));

        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            if message.hwnd.is_invalid() && message.message == WM_REINSTALL {
                drop(hooks.take());
                hooks = Hooks::install().ok();
                send(Event::Reset);
            }
        }
    }
}

/// Стан Caps Lock. Точний лише приблизно (стан клавіатури потоку), далі
/// обробник сам відстежує натискання Caps Lock.
fn caps_lock() -> bool {
    // SAFETY: простий запит стану клавіші.
    unsafe { GetKeyState(VK_CAPITAL.0 as i32) & 1 != 0 }
}

/// Поле пароля у звичайних Win32-програмах (стиль ES_PASSWORD у полі Edit).
/// Браузери й UWP так не розпізнати — там слово просто живе до Enter/кліку.
fn is_password_field(focus: HWND) -> bool {
    if !layout::class_name(focus)
        .to_ascii_lowercase()
        .contains("edit")
    {
        return false;
    }
    // SAFETY: читання стилю вікна (працює й для вікон інших процесів).
    let style = unsafe { GetWindowLongPtrW(focus, GWL_STYLE) };
    style & ES_PASSWORD as isize != 0
}

fn current_target() -> Option<Target> {
    let fg = layout::foreground()?;
    if fg.pid == std::process::id() {
        return None; // наше вікно налаштувань
    }
    Some(Target {
        focus: fg.focus.0 as isize,
        hkl: layout::current(&fg).0 as isize,
        password: is_password_field(fg.focus),
    })
}

fn process(events: Receiver<Event>, main: HWND, tap_message: u32) {
    let mut tracker = Tracker::new(caps_lock());
    for event in events {
        match event {
            Event::Key(key) => {
                #[cfg(debug_assertions)]
                if !crate::keymap::is_printable(key.vk) {
                    eprintln!(
                        "[hook] клавіша {:#04x} down={} t={}",
                        key.vk, key.down, key.time
                    );
                }
                if tracker.key(key, current_target) {
                    #[cfg(debug_assertions)]
                    eprintln!("[hook] спрацював тап");
                    // SAFETY: асинхронне повідомлення головному вікну.
                    let _ = unsafe { PostMessageW(Some(main), tap_message, WPARAM(0), LPARAM(0)) };
                }
            }
            Event::Mouse { click } => tracker.mouse(click),
            Event::Foreign { vk, down } => {
                // Лише службові клавіші — без вмісту набраного тексту.
                #[cfg(debug_assertions)]
                if !crate::keymap::is_printable(vk) {
                    eprintln!("[hook] чужий синтетичний ввід: {vk:#04x} down={down}");
                }
                let _ = (vk, down);
                tracker.interrupt();
            }
            Event::Reset => tracker.reset(caps_lock()),
            Event::SetBinding(binding) => tracker.set_binding(binding),
            Event::TakeWord(reply) => {
                let word = tracker.word();
                #[cfg(debug_assertions)]
                eprintln!(
                    "[hook] слово: {:?} натискань",
                    word.as_ref().map(|w| w.strokes.len())
                );
                let _ = reply.send(word);
            }
            Event::SetWord {
                strokes,
                focus,
                hkl,
            } => tracker.set_word(strokes, focus, hkl),
            Event::Converted { generation, hkl } => tracker.converted(generation, hkl),
        }
    }
}
