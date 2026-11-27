//! Розкладки клавіатури: список встановлених, визначення розкладки активного
//! вікна та її перемикання.

use crate::i18n;
use crate::input;
use crate::keymap::{self, KeyMap};
use std::thread::sleep;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::Globalization::{
    GetLocaleInfoEx, LCIDToLocaleName, LOCALE_SENGLISHDISPLAYNAME, LOCALE_SISO639LANGNAME,
    LOCALE_SISO3166CTRYNAME, LOCALE_SLOCALIZEDDISPLAYNAME,
};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, GetKeyboardLayoutList, HKL, VIRTUAL_KEY, VK_CONTROL, VK_LMENU, VK_LWIN,
    VK_OEM_3, VK_SHIFT, VK_SPACE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GUITHREADINFO, GetClassNameW, GetForegroundWindow, GetGUIThreadInfo,
    GetWindowThreadProcessId, PostMessageW, WM_INPUTLANGCHANGEREQUEST,
};
use windows::core::{PCWSTR, PWSTR, w};

/// Встановлена розкладка разом з її таблицею символів.
pub struct Layout {
    pub hkl: HKL,
    pub map: KeyMap,
}

/// Усі розкладки, встановлені в системі, у порядку перемикача мов Windows.
pub fn installed() -> Vec<HKL> {
    // SAFETY: буфер достатнього розміру, кількість береться з першого виклику.
    unsafe {
        let count = GetKeyboardLayoutList(None);
        let mut list = vec![HKL::default(); count.max(0) as usize];
        let written = GetKeyboardLayoutList(Some(list.as_mut_slice()));
        list.truncate(written.max(0) as usize);
        list
    }
}

/// Розкладки з побудованими таблицями символів.
pub fn load_all() -> Vec<Layout> {
    installed()
        .into_iter()
        .map(|hkl| Layout {
            hkl,
            map: keymap::build(hkl),
        })
        .collect()
}

/// Мовний ідентифікатор (LANGID) — молодше слово HKL, напр. 0x0409 (EN-US), 0x0422 (UK).
pub fn lang_id(hkl: HKL) -> u16 {
    (hkl.0 as usize & 0xFFFF) as u16
}

fn locale_name(lang: u16) -> Option<Vec<u16>> {
    let mut buf = [0u16; 85];
    // SAFETY: буфер на LOCALE_NAME_MAX_LENGTH символів.
    let n = unsafe { LCIDToLocaleName(lang as u32, Some(&mut buf), 0) };
    (n > 0).then(|| buf[..n as usize].to_vec())
}

fn locale_info(lang: u16, kind: u32) -> Option<String> {
    let name = locale_name(lang)?;
    let mut buf = [0u16; 128];
    // SAFETY: `name` закінчується нулем (n включає NUL), буфер достатній.
    let n = unsafe { GetLocaleInfoEx(PCWSTR(name.as_ptr()), kind, Some(&mut buf)) };
    (n > 1).then(|| String::from_utf16_lossy(&buf[..n as usize - 1]))
}

/// Короткий підпис для іконки: «EN», «UA», «PL»…
pub fn short_label(lang: u16) -> String {
    let code = locale_info(lang, LOCALE_SISO639LANGNAME)
        .unwrap_or_else(|| format!("{lang:04X}"))
        .to_uppercase();
    // «UK» (українська за ISO 639) легко сплутати з United Kingdom.
    if code == "UK" { "UA".into() } else { code }
}

/// Код країни мови (ISO 3166): `uk-UA` → «UA», `en-US` → «US», `en-GB` → «GB».
pub fn region(lang: u16) -> Option<String> {
    locale_info(lang, LOCALE_SISO3166CTRYNAME)
}

/// Назва мови для підказки: «Українська (Україна)» мовою Windows, а для
/// англійського інтерфейсу — «Ukrainian (Ukraine)».
pub fn display_name(lang: u16) -> String {
    let kind = match i18n::current() {
        i18n::Lang::Uk => LOCALE_SLOCALIZEDDISPLAYNAME,
        i18n::Lang::En => LOCALE_SENGLISHDISPLAYNAME,
    };
    locale_info(lang, kind).unwrap_or_else(|| format!("{lang:04X}"))
}

/// Активне вікно і потік, якому належить фокус вводу.
#[derive(Clone, Copy, Debug)]
pub struct Foreground {
    pub window: HWND,
    pub focus: HWND,
    pub thread: u32,
    pub pid: u32,
}

pub fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: валідний буфер.
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

pub fn foreground() -> Option<Foreground> {
    // SAFETY: лише запити стану вікон.
    unsafe {
        let window = GetForegroundWindow();
        if window.is_invalid() {
            return None;
        }
        let mut pid = 0;
        let mut thread = GetWindowThreadProcessId(window, Some(&mut pid));
        let mut focus = window;

        // UWP-програми: верхнє вікно належить ApplicationFrameHost,
        // а ввід обробляє дочірнє CoreWindow процесу програми.
        if class_name(window) == "ApplicationFrameWindow" {
            if let Ok(core) = FindWindowExW(
                Some(window),
                None,
                w!("Windows.UI.Core.CoreWindow"),
                PCWSTR::null(),
            ) {
                focus = core;
                thread = GetWindowThreadProcessId(core, Some(&mut pid));
            }
        } else {
            let mut info = GUITHREADINFO {
                cbSize: size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            if GetGUIThreadInfo(thread, &mut info).is_ok() && !info.hwndFocus.is_invalid() {
                focus = info.hwndFocus;
            }
        }
        Some(Foreground {
            window,
            focus,
            thread,
            pid,
        })
    }
}

/// Поточна розкладка у вікні.
pub fn current(fg: &Foreground) -> HKL {
    // SAFETY: простий запит.
    unsafe { GetKeyboardLayout(fg.thread) }
}

/// Перемикає розкладку активного вікна на `target`. Спершу — повідомленням
/// `WM_INPUTLANGCHANGEREQUEST`, якщо не спрацювало — системним поєднанням клавіш.
pub fn switch_to(fg: &Foreground, target: HKL, layout_count: usize) -> bool {
    if current(fg) == target {
        return true;
    }
    for hwnd in [fg.focus, fg.window] {
        // SAFETY: асинхронне повідомлення, вікно може вже не існувати — це не помилка.
        let _ = unsafe {
            PostMessageW(
                Some(hwnd),
                WM_INPUTLANGCHANGEREQUEST,
                WPARAM(0),
                LPARAM(target.0 as isize),
            )
        };
        if wait_for_layout(fg, target, Duration::from_millis(150)) {
            return true;
        }
    }
    let combo = system_toggle_keys();
    for _ in 0..layout_count {
        input::press_combo(&combo[..combo.len() - 1], combo[combo.len() - 1]);
        if wait_for_layout(fg, target, Duration::from_millis(150)) {
            return true;
        }
    }
    false
}

fn wait_for_layout(fg: &Foreground, target: HKL, timeout: Duration) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if current(fg) == target {
            return true;
        }
        sleep(Duration::from_millis(10));
    }
    false
}

/// Поєднання клавіш перемикання мови з налаштувань Windows
/// (`HKCU\Keyboard Layout\Toggle`); якщо не задано — Win+Space.
fn system_toggle_keys() -> Vec<VIRTUAL_KEY> {
    let mut buf = [0u16; 8];
    let mut size = size_of_val(&buf) as u32;
    // SAFETY: буфер і його розмір у байтах.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Keyboard Layout\\Toggle"),
            w!("Language Hotkey"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    let value = if status.is_ok() { buf[0] } else { 0 };
    match char::from_u32(value as u32) {
        Some('1') => vec![VK_LMENU, VK_SHIFT],
        Some('2') => vec![VK_CONTROL, VK_SHIFT],
        Some('4') => vec![VK_OEM_3],
        _ => vec![VK_LWIN, VK_SPACE],
    }
}

/// Ім'я exe-файлу процесу (напр. `notepad.exe`).
pub fn process_name(pid: u32) -> Option<String> {
    // SAFETY: дескриптор закривається після використання.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let result = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(process);
        result.ok()?;
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit('\\').next().map(str::to_owned)
    }
}

fn token_elevated(process: HANDLE) -> Option<bool> {
    // SAFETY: дескриптор токена закривається після використання.
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
        let mut elevation = TOKEN_ELEVATION::default();
        let mut len = 0;
        let result = GetTokenInformation(
            token,
            TokenElevation,
            Some((&mut elevation as *mut TOKEN_ELEVATION).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        );
        let _ = CloseHandle(token);
        result.ok()?;
        Some(elevation.TokenIsElevated != 0)
    }
}

/// Чи запущено цей процес від імені адміністратора.
pub fn self_elevated() -> bool {
    // SAFETY: псевдодескриптор поточного процесу не потребує закриття.
    token_elevated(unsafe { GetCurrentProcess() }).unwrap_or(false)
}

/// Чи вікно процесу `pid` «вище» за нас (адміністратор): Windows (UIPI)
/// мовчки відкидає наш ввід у такі вікна.
pub fn is_elevated_over_us(pid: u32) -> bool {
    if self_elevated() {
        return false;
    }
    // SAFETY: дескриптор закривається після використання.
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let elevated = token_elevated(process);
        let _ = CloseHandle(process);
        // Немає доступу до токена — це процес з вищими правами.
        elevated.unwrap_or(true)
    }
}
