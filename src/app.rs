//! Головне (приховане) вікно: трей, меню, гаряча клавіша, індикатор розкладки,
//! перечитування налаштувань, перевстановлення хука клавіатури після сну й блокування.

use crate::autostart;
use crate::config::{self, Config};
use crate::convert::{UiEvent, Worker};
use crate::flags;
use crate::hook::Hook;
use crate::hotkey::{self, Binding};
use crate::i18n::{self, tr, trf};
use crate::layout;
use crate::settings;
use crate::theme;
use crate::tray::{self, Tray};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, EVENT_SYSTEM_FOREGROUND, GetCursorPos, GetMessageW, HICON,
    MB_ICONINFORMATION, MB_OK, MF_CHECKED, MF_GRAYED, MF_SEPARATOR, MF_STRING, MSG, MessageBoxW,
    PBT_APMRESUMEAUTOMATIC, PostMessageW, PostQuitMessage, RegisterClassExW,
    RegisterWindowMessageW, SetForegroundWindow, SetTimer, TPM_NONOTIFY, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, WINDOW_EX_STYLE, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS, WM_APP, WM_CONTEXTMENU, WM_DESTROY, WM_HOTKEY, WM_LBUTTONDBLCLK,
    WM_NULL, WM_POWERBROADCAST, WM_TIMER, WM_WTSSESSION_CHANGE, WNDCLASSEXW, WS_OVERLAPPED,
    WTS_SESSION_UNLOCK,
};
use windows::core::{HSTRING, PCWSTR, w};

const WM_TRAY: u32 = WM_APP + 1;
const WM_WORKER: u32 = WM_APP + 2;
/// Хук клавіатури розпізнав гарячу клавішу-тап.
const WM_HOOK_TAP: u32 = WM_APP + 3;
const TIMER_LAYOUT: usize = 1;
const TIMER_CONFIG: usize = 2;
const HOTKEY_CONVERT: i32 = 1;

const CMD_SETTINGS: usize = 100;
const CMD_AUTOSTART: usize = 101;
const CMD_ABOUT: usize = 102;
const CMD_EXIT: usize = 103;

/// Повідомлення «панель задач створена» (перезапуск Провідника).
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Доступ до стану програми з обробника вікна. Повторний вхід (під час модальних
/// циклів) просто пропускається — тому меню й діалоги показуються поза `with_app`.
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|cell| cell.try_borrow_mut().ok()?.as_mut().map(f))
}

struct App {
    hwnd: HWND,
    tray: Tray,
    icons: HashMap<isize, HICON>,
    shown: Option<isize>,
    config: Arc<Mutex<Config>>,
    config_modified: Option<SystemTime>,
    hotkey_registered: bool,
    /// Гарячу клавішу знято, поки в налаштуваннях записують нову.
    hotkey_suspended: bool,
    worker: Worker,
    events: Receiver<UiEvent>,
    foreground_hook: HWINEVENTHOOK,
    /// Хук клавіатури: тапи й останнє слово. `None` — не вдалося встановити.
    keyboard: Option<Hook>,
}

impl App {
    fn hotkey_text(&self) -> String {
        self.config
            .lock()
            .map(|c| c.convert_hotkey.clone())
            .unwrap_or_default()
    }

    fn icon_for(&mut self, hkl: isize, lang: u16) -> HICON {
        if let Some(&icon) = self.icons.get(&hkl) {
            return icon;
        }
        let (label, flags) = self
            .config
            .lock()
            .map(|c| (c.label_for(lang).map(str::to_owned), c.flag_icons))
            .unwrap_or((None, true));
        let label = label.unwrap_or_else(|| layout::short_label(lang));
        let flag = flags
            .then(|| layout::region(lang))
            .flatten()
            .and_then(|region| flags::for_region(&region));
        let background = match flag {
            Some(flag) => tray::Background::Flag(flag),
            None => {
                let (bg, fg) = tray::colors_for(lang);
                tray::Background::Solid(bg, fg)
            }
        };
        let icon = tray::render_badge(&label, background).unwrap_or_default();
        self.icons.insert(hkl, icon);
        icon
    }

    fn clear_icons(&mut self) {
        for (_, icon) in self.icons.drain() {
            tray::destroy_icon(icon);
        }
        self.shown = None;
    }

    fn tooltip(&self, lang: u16) -> String {
        let name = layout::display_name(lang);
        let hotkey = self.hotkey_text();
        trf!(
            "RevolveSwitch — {name}\nКонвертація: {hotkey}",
            "RevolveSwitch — {name}\nConvert: {hotkey}"
        )
    }

    /// Оновлює значок трею, якщо розкладка активного вікна змінилася.
    fn refresh_indicator(&mut self) {
        let Some(fg) = layout::foreground() else {
            return;
        };
        if fg.pid == std::process::id() {
            return;
        }
        let hkl = layout::current(&fg);
        if hkl.is_invalid() || self.shown == Some(hkl.0 as isize) {
            return;
        }
        let lang = layout::lang_id(hkl);
        let icon = self.icon_for(hkl.0 as isize, lang);
        self.tray.update(icon, &self.tooltip(lang));
        self.shown = Some(hkl.0 as isize);
    }

    fn add_tray(&mut self) {
        let lang = layout::foreground()
            .map(|fg| layout::lang_id(layout::current(&fg)))
            .unwrap_or(0x0409);
        let hkl = layout::foreground().map_or(0, |fg| layout::current(&fg).0 as isize);
        let icon = self.icon_for(hkl, lang);
        self.tray.add(icon, &self.tooltip(lang));
        self.shown = Some(hkl);
    }

    /// Передає хуку, яку гарячу клавішу він має розпізнавати (тап) або не плутати
    /// з набором тексту (поєднання).
    fn set_hook_binding(&self, binding: Option<Binding>) {
        if let Some(keyboard) = &self.keyboard {
            keyboard.set_binding(binding);
        }
    }

    /// Перереєстровує гарячу клавішу з налаштувань. Повертає заголовок і текст
    /// сповіщення, якщо це не вдалося.
    fn register_hotkey(&mut self) -> Result<(), (String, String)> {
        if self.hotkey_registered {
            // SAFETY: знімаємо власну гарячу клавішу.
            let _ = unsafe { UnregisterHotKey(Some(self.hwnd), HOTKEY_CONVERT) };
            self.hotkey_registered = false;
        }
        self.set_hook_binding(None);
        if self.hotkey_suspended {
            return Ok(());
        }
        let text = self.hotkey_text();
        let binding = hotkey::parse(&text).map_err(|e| {
            (
                tr("Неправильна гаряча клавіша", "Invalid hotkey").to_owned(),
                trf!("«{text}»: {e}", "“{text}”: {e}"),
            )
        })?;
        self.set_hook_binding(Some(binding));
        let hk = match binding {
            Binding::Combo(hk) => hk,
            Binding::Tap(_) if self.keyboard.is_some() => return Ok(()),
            Binding::Tap(_) => {
                return Err((
                    trf!(
                        "Гаряча клавіша «{text}» недоступна",
                        "Hotkey “{text}” is unavailable"
                    ),
                    tr(
                        "Не вдалося встановити хук клавіатури, тому одиночні Ctrl і Shift \
                         не працюють. Оберіть поєднання клавіш у налаштуваннях.",
                        "The keyboard hook could not be installed, so single Ctrl and Shift \
                         taps do not work. Choose a key combination in Settings.",
                    )
                    .to_owned(),
                ));
            }
        };
        // SAFETY: вікно належить цьому потоку.
        let result = unsafe {
            RegisterHotKey(
                Some(self.hwnd),
                HOTKEY_CONVERT,
                HOT_KEY_MODIFIERS(hk.mods) | MOD_NOREPEAT,
                hk.vk as u32,
            )
        };
        if result.is_err() {
            return Err((
                trf!(
                    "Гаряча клавіша «{text}» зайнята",
                    "Hotkey “{text}” is taken"
                ),
                tr(
                    "Її вже використовує інша програма. Оберіть іншу в налаштуваннях.",
                    "Another program already uses it. Choose a different one in Settings.",
                )
                .to_owned(),
            ));
        }
        self.hotkey_registered = true;
        Ok(())
    }

    fn apply_hotkey(&mut self) {
        if let Err((title, text)) = self.register_hotkey() {
            self.tray.notify(&title, &text, true);
        }
    }

    /// Знімає гарячу клавішу на час запису нової у вікні налаштувань і повертає її.
    fn suspend_hotkey(&mut self, suspend: bool) {
        if self.hotkey_suspended == suspend {
            return;
        }
        self.hotkey_suspended = suspend;
        // Про помилки вже сповіщали при завантаженні налаштувань — тут мовчки.
        let _ = self.register_hotkey();
    }

    /// Перечитує налаштування, якщо файл змінився.
    fn check_config(&mut self) {
        let modified = config::modified();
        if modified == self.config_modified {
            return;
        }
        self.config_modified = modified;
        let (new_config, error) = config::load();
        if let Some(error) = error {
            self.tray.notify(
                tr("Помилка в налаштуваннях", "Error in settings"),
                &error,
                true,
            );
            return;
        }
        i18n::set(new_config.language);
        if let Ok(mut current) = self.config.lock() {
            *current = new_config;
        }
        self.clear_icons();
        self.apply_hotkey();
        self.refresh_indicator();
    }

    fn drain_events(&mut self) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                UiEvent::Notify {
                    title,
                    text,
                    warning,
                } => self.tray.notify(&title, &text, warning),
                UiEvent::Refresh => {
                    self.shown = None;
                    self.refresh_indicator();
                }
            }
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.tray.remove();
        self.clear_icons();
        // SAFETY: звільняємо власні ресурси.
        unsafe {
            let _ = UnhookWinEvent(self.foreground_hook);
            let _ = WTSUnRegisterSessionNotification(self.hwnd);
            if self.hotkey_registered {
                let _ = UnregisterHotKey(Some(self.hwnd), HOTKEY_CONVERT);
            }
        }
    }
}

fn show_about(hwnd: HWND, hotkey: &str) {
    let version = env!("CARGO_PKG_VERSION");
    let path = config::path();
    let path = path.display();
    let text = HSTRING::from(trf!(
        "RevolveSwitch {version}\n\
         Швидке перемикання та виправлення розкладки клавіатури.\n\n\
         Конвертація: {hotkey}\n\
         Налаштування: {path}\n\n\
         © 2016–2026 Piasecki V.B. Ліцензія MIT.",
        "RevolveSwitch {version}\n\
         Fast keyboard layout switching and wrong-layout text fixing.\n\n\
         Convert: {hotkey}\n\
         Settings: {path}\n\n\
         © 2016–2026 Piasecki V.B. MIT License."
    ));
    // SAFETY: модальне вікно поза `with_app`.
    unsafe {
        MessageBoxW(
            Some(hwnd),
            &text,
            w!("RevolveSwitch"),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}

fn show_menu(hwnd: HWND) {
    let autostart_on = autostart::is_enabled();
    let hotkey = with_app(|app| app.hotkey_text()).unwrap_or_default();
    let theme = with_app(|app| app.config.lock().map(|c| c.theme).unwrap_or_default());
    theme::set_menu_theme(theme::is_dark(theme.unwrap_or_default()));
    // SAFETY: меню створюється й знищується тут; TrackPopupMenu — поза `with_app`.
    let command = unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        let info = HSTRING::from(trf!("Конвертація: {hotkey}", "Convert: {hotkey}"));
        let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, &info);
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            CMD_SETTINGS,
            &HSTRING::from(tr("Налаштування…", "Settings…")),
        );
        let autostart_flags = if autostart_on {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING
        };
        let _ = AppendMenuW(
            menu,
            autostart_flags,
            CMD_AUTOSTART,
            &HSTRING::from(tr("Запускати разом з Windows", "Start with Windows")),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            CMD_ABOUT,
            &HSTRING::from(tr("Про програму", "About")),
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            CMD_EXIT,
            &HSTRING::from(tr("Вихід", "Exit")),
        );

        let mut point = POINT::default();
        let _ = GetCursorPos(&mut point);
        // Без цього меню не закривається при кліку поза ним.
        let _ = SetForegroundWindow(hwnd);
        let command = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            None,
            hwnd,
            None,
        );
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        command.0 as usize
    };

    match command {
        CMD_SETTINGS => settings::open(hwnd),
        CMD_AUTOSTART => {
            if !autostart::set(!autostart_on) {
                with_app(|app| {
                    app.tray.notify(
                        tr(
                            "Не вдалося змінити автозапуск",
                            "Could not change autostart",
                        ),
                        tr("Немає доступу до реєстру.", "No access to the registry."),
                        true,
                    )
                });
            }
        }
        CMD_ABOUT => show_about(hwnd, &hotkey),
        CMD_EXIT => {
            // SAFETY: знищуємо власне вікно.
            let _ = unsafe { DestroyWindow(hwnd) };
        }
        _ => {}
    }
}

unsafe extern "system" fn on_foreground_changed(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    with_app(App::refresh_indicator);
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_TIMER => {
            match wparam.0 {
                TIMER_LAYOUT => with_app(App::refresh_indicator),
                TIMER_CONFIG => with_app(App::check_config),
                _ => None,
            };
        }
        WM_HOTKEY if wparam.0 as i32 == HOTKEY_CONVERT => {
            #[cfg(debug_assertions)]
            eprintln!("[app] WM_HOTKEY");
            with_app(|app| app.worker.trigger());
        }
        WM_HOOK_TAP => {
            with_app(|app| {
                if !app.hotkey_suspended {
                    app.worker.trigger();
                }
            });
        }
        WM_WTSSESSION_CHANGE if wparam.0 as u32 == WTS_SESSION_UNLOCK => {
            with_app(|app| app.keyboard.as_ref().map(Hook::reinstall));
        }
        WM_POWERBROADCAST => {
            if wparam.0 as u32 == PBT_APMRESUMEAUTOMATIC {
                with_app(|app| app.keyboard.as_ref().map(Hook::reinstall));
            }
            // SAFETY: стандартна обробка.
            return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
        }
        WM_TRAY => match (lparam.0 & 0xFFFF) as u32 {
            WM_CONTEXTMENU => show_menu(hwnd),
            WM_LBUTTONDBLCLK => settings::open(hwnd),
            _ => {}
        },
        WM_WORKER => {
            with_app(App::drain_events);
        }
        settings::WM_SUSPEND_HOTKEY => {
            with_app(|app| app.suspend_hotkey(wparam.0 != 0));
        }
        settings::WM_CONFIG_SAVED => {
            with_app(|app| {
                app.config_modified = None; // перечитати, навіть якщо час зміни той самий
                app.check_config();
            });
        }
        WM_DESTROY => {
            // Прибираємо іконку, поки вікно ще існує.
            APP.with(|cell| drop(cell.borrow_mut().take()));
            // SAFETY: завершення циклу повідомлень.
            unsafe { PostQuitMessage(0) };
        }
        m if m != 0 && m == TASKBAR_CREATED.load(Ordering::Relaxed) => {
            with_app(|app| {
                app.shown = None;
                app.add_tray();
            });
        }
        // SAFETY: стандартна обробка.
        _ => return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
    LRESULT(0)
}

pub fn run() -> windows::core::Result<()> {
    // SAFETY: створення вікна й цикл повідомлень у головному потоці.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class_name = w!("RevolveSwitch.Window");
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            lpszClassName: class_name,
            ..Default::default()
        };
        RegisterClassExW(&class);
        // Звичайне приховане вікно (не message-only): воно отримує TaskbarCreated.
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class_name,
            w!("RevolveSwitch"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        TASKBAR_CREATED.store(
            RegisterWindowMessageW(w!("TaskbarCreated")),
            Ordering::Relaxed,
        );

        let (loaded, config_error) = config::load();
        i18n::set(loaded.language);
        let config = Arc::new(Mutex::new(loaded));
        let (events_tx, events) = mpsc::channel();
        let (keyboard, hook_error) = match Hook::start(hwnd, WM_HOOK_TAP) {
            Ok(hook) => (Some(hook), None),
            Err(error) => (None, Some(error)),
        };
        let worker = Worker::spawn(hwnd, WM_WORKER, config.clone(), events_tx, keyboard.clone());
        // Сповіщення про розблокування — щоб перевстановити хук.
        let _ = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
        // Out-of-context: без впровадження DLL в інші процеси.
        let foreground_hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(on_foreground_changed),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );

        APP.with(|cell| {
            *cell.borrow_mut() = Some(App {
                hwnd,
                tray: Tray::new(hwnd, WM_TRAY),
                icons: HashMap::new(),
                shown: None,
                config,
                config_modified: config::modified(),
                hotkey_registered: false,
                hotkey_suspended: false,
                worker,
                events,
                foreground_hook,
                keyboard,
            })
        });
        with_app(|app| {
            app.add_tray();
            app.apply_hotkey();
            if let Some(error) = config_error {
                app.tray.notify(
                    tr("Помилка в налаштуваннях", "Error in settings"),
                    &error,
                    true,
                );
            }
            if let Some(error) = hook_error {
                app.tray.notify(
                    tr("Хук клавіатури недоступний", "Keyboard hook unavailable"),
                    &trf!(
                        "{error}. Конвертація працюватиме через копіювання тексту.",
                        "{error}. Conversion will work by copying the text."
                    ),
                    true,
                );
            }
        });

        // Debug-лише: одразу відкрити налаштування (для огляду вікна без кліку в треї).
        if cfg!(debug_assertions) && std::env::var_os("REVOLVE_OPEN_SETTINGS").is_some() {
            settings::open(hwnd);
        }

        SetTimer(Some(hwnd), TIMER_LAYOUT, 150, None);
        SetTimer(Some(hwnd), TIMER_CONFIG, 1000, None);

        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            if settings::translate(&message) {
                continue;
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Ok(())
}
