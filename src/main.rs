//! RevolveSwitch — швидке перемикання та виправлення розкладки клавіатури
//! для Windows 11.

// У release-збірці — без вікна консолі.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
// Значок програми малює build.rs; у самій програмі модуль потрібен лише для тестів.
#[cfg(test)]
mod app_icon;
mod autostart;
mod clipboard;
mod config;
mod convert;
mod flags;
mod hook;
mod hotkey;
mod input;
mod keymap;
mod layout;
mod settings;
mod tracker;
mod tray;

use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MessageBoxW,
};
use windows::core::{HSTRING, w};

/// Не даємо запустити другу копію. `None` — програма вже працює.
fn single_instance() -> Option<HANDLE> {
    // SAFETY: іменований м'ютекс живе до завершення процесу.
    unsafe {
        let mutex = CreateMutexW(None, true, w!("Local\\RevolveSwitch.SingleInstance")).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(mutex);
            return None;
        }
        Some(mutex)
    }
}

fn main() {
    let Some(_instance) = single_instance() else {
        // SAFETY: просте повідомлення.
        unsafe {
            MessageBoxW(
                None,
                w!("RevolveSwitch вже працює — його іконка в області сповіщень."),
                w!("RevolveSwitch"),
                MB_OK | MB_ICONINFORMATION,
            );
        }
        return;
    };
    if let Err(error) = app::run() {
        let text = HSTRING::from(format!("Не вдалося запустити RevolveSwitch:\n{error}"));
        // SAFETY: просте повідомлення.
        unsafe {
            MessageBoxW(None, &text, w!("RevolveSwitch"), MB_OK | MB_ICONERROR);
        }
    }
}
