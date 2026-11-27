//! Світла й темна тема: заголовок вікна (DWM), контекстні меню (uxtheme) і кольори
//! вікна налаштувань.
//!
//! Темні контекстні меню Windows вмикає лише через неописані функції `uxtheme.dll`
//! (за порядковими номерами 135 і 136) — їх так само використовують Провідник,
//! Notepad++ та інші програми. Якщо функцій немає, меню просто лишається світлим.

use crate::config::Theme;
use std::sync::OnceLock;
use windows::Win32::Foundation::{COLORREF, HWND};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::Controls::SetWindowTheme;
use windows::core::{BOOL, PCSTR, PCWSTR, w};

/// Тло вікна в темній темі.
pub const DARK_BACKGROUND: COLORREF = rgb(0x20, 0x20, 0x20);
/// Тло полів введення й списків у темній темі.
pub const DARK_FIELD: COLORREF = rgb(0x2D, 0x2D, 0x2D);
/// Основний текст у темній темі.
pub const DARK_TEXT: COLORREF = rgb(0xF0, 0xF0, 0xF0);
/// Неактивний текст у темній темі.
pub const DARK_DISABLED_TEXT: COLORREF = rgb(0x80, 0x80, 0x80);
/// Рамка груп у темній темі.
pub const DARK_BORDER: COLORREF = rgb(0x50, 0x50, 0x50);
/// Текст помилки: у світлій темі — #C42B1C, у темній — #FF99A4 (кольори Windows 11).
pub const ERROR_LIGHT: COLORREF = rgb(0xC4, 0x2B, 0x1C);
pub const ERROR_DARK: COLORREF = rgb(0xFF, 0x99, 0xA4);

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF(r as u32 | (g as u32) << 8 | (b as u32) << 16)
}

/// Чи темна тема з урахуванням налаштування «як у Windows».
pub fn is_dark(theme: Theme) -> bool {
    match theme {
        Theme::Light => false,
        Theme::Dark => true,
        Theme::Auto => system_is_dark(),
    }
}

/// Режим програм у Параметрах Windows (Персоналізація → Кольори).
fn system_is_dark() -> bool {
    let mut value = 1u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: буфер на одне DWORD, розмір передається в байтах.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut value as *mut u32).cast()),
            Some(&mut size),
        )
    };
    result.is_ok() && value == 0
}

/// `SetPreferredAppMode` (uxtheme #135) і `FlushMenuThemes` (#136).
struct MenuApi {
    set_preferred_app_mode: unsafe extern "system" fn(i32) -> i32,
    flush_menu_themes: unsafe extern "system" fn(),
}

fn menu_api() -> Option<&'static MenuApi> {
    static API: OnceLock<Option<MenuApi>> = OnceLock::new();
    API.get_or_init(|| {
        // SAFETY: uxtheme.dll — системна бібліотека, лишається завантаженою до кінця
        // процесу. Порядкові номери 135/136 мають ці сигнатури з Windows 10 1903.
        unsafe {
            let module = LoadLibraryW(w!("uxtheme.dll")).ok()?;
            let mode = GetProcAddress(module, PCSTR(135 as *const u8))?;
            let flush = GetProcAddress(module, PCSTR(136 as *const u8))?;
            Some(MenuApi {
                set_preferred_app_mode: std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    unsafe extern "system" fn(i32) -> i32,
                >(mode),
                flush_menu_themes: std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    unsafe extern "system" fn(),
                >(flush),
            })
        }
    })
    .as_ref()
}

/// Тема контекстних меню програми (меню трею).
pub fn set_menu_theme(dark: bool) {
    const FORCE_DARK: i32 = 2;
    const FORCE_LIGHT: i32 = 3;
    if let Some(api) = menu_api() {
        // SAFETY: функції з uxtheme.dll з перевіреними сигнатурами (див. `menu_api`).
        unsafe {
            (api.set_preferred_app_mode)(if dark { FORCE_DARK } else { FORCE_LIGHT });
            (api.flush_menu_themes)();
        }
    }
}

/// Темний або світлий заголовок вікна (Windows 10 20H1+ / Windows 11).
pub fn set_title_bar(hwnd: HWND, dark: bool) {
    let value = BOOL::from(dark);
    // SAFETY: атрибут — BOOL, розмір передається в байтах.
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&value as *const BOOL).cast(),
            size_of::<BOOL>() as u32,
        )
    };
}

/// Візуальний стиль елемента: темний (`DarkMode_Explorer`, `DarkMode_CFD`) або
/// стандартний (`None`).
pub fn set_control_theme(hwnd: HWND, dark_class: Option<PCWSTR>) {
    // SAFETY: елемент цього потоку; рядки статичні.
    let _ = unsafe {
        match dark_class {
            Some(class) => SetWindowTheme(hwnd, class, PCWSTR::null()),
            None => SetWindowTheme(hwnd, PCWSTR::null(), PCWSTR::null()),
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_are_bgr() {
        assert_eq!(ERROR_LIGHT.0, 0x001C_2BC4);
        assert_eq!(rgb(1, 2, 3).0, 0x0003_0201);
    }
}
