//! Чи запущено програму з пакета MSIX (версія з Microsoft Store). Від цього
//! залежать автозапуск і місце файлу налаштувань.

use std::sync::OnceLock;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFamilyName;
use windows::core::PWSTR;

/// Ім'я сімейства пакета; `None` — звичайний exe.
pub fn family_name() -> Option<&'static str> {
    static FAMILY: OnceLock<Option<String>> = OnceLock::new();
    FAMILY.get_or_init(query).as_deref()
}

fn query() -> Option<String> {
    // Ім'я сімейства — щонайбільше 64 символи.
    let mut buffer = [0u16; 128];
    let mut length = buffer.len() as u32;
    // SAFETY: буфер і його довжина узгоджені.
    let status =
        unsafe { GetCurrentPackageFamilyName(&mut length, Some(PWSTR(buffer.as_mut_ptr()))) };
    if status != ERROR_SUCCESS {
        return None;
    }
    // Довжина враховує кінцевий нуль.
    Some(String::from_utf16_lossy(
        &buffer[..(length as usize).saturating_sub(1)],
    ))
}
