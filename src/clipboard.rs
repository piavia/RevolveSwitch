//! Буфер обміну: знімок і відновлення вмісту користувача, читання/запис тексту.
//!
//! Власником буфера завжди є головне вікно програми, бо його потік обробляє
//! повідомлення. Інакше програми, що очищають буфер, чекали б на нас.

use std::thread::sleep;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
    GetClipboardSequenceNumber, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::core::w;

/// Не зберігаємо в знімку більше (великі зображення тощо).
const MAX_SNAPSHOT_BYTES: usize = 64 * 1024 * 1024;

/// Формати, що містять не блок пам'яті (HGLOBAL), а GDI-об'єкти чи приватні
/// дескриптори — їх не можна скопіювати побайтово. Зображення все одно
/// зберігаються через CF_DIB/CF_DIBV5.
fn is_copyable(format: u32) -> bool {
    !matches!(
        format,
        2 | 3 | 9 | 14 | 0x80 | 0x82 | 0x83 | 0x8E | 0x200..=0x3FF
    )
}

/// Відкритий буфер обміну; закривається при виході з області видимості.
struct Open;

impl Open {
    fn new(owner: HWND) -> Option<Open> {
        // Інша програма може тримати буфер кілька мілісекунд — пробуємо кілька разів.
        for _ in 0..25 {
            // SAFETY: закриваємо в Drop.
            if unsafe { OpenClipboard(Some(owner)) }.is_ok() {
                return Some(Open);
            }
            sleep(Duration::from_millis(10));
        }
        None
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: буфер відкрито цим потоком.
        let _ = unsafe { CloseClipboard() };
    }
}

/// Копія вмісту буфера обміну.
#[derive(Default)]
pub struct Snapshot(Vec<(u32, Vec<u8>)>);

/// SAFETY: `handle` — HGLOBAL з буфера обміну, який зараз відкритий.
unsafe fn read_global(handle: HANDLE) -> Option<Vec<u8>> {
    let global = HGLOBAL(handle.0);
    unsafe {
        let size = GlobalSize(global);
        let ptr = GlobalLock(global);
        if ptr.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(ptr as *const u8, size).to_vec();
        let _ = GlobalUnlock(global);
        Some(bytes)
    }
}

/// SAFETY: буфер обміну має бути відкритий і очищений цим потоком.
unsafe fn write_global(format: u32, bytes: &[u8]) -> bool {
    unsafe {
        let Ok(global) = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) else {
            return false;
        };
        let ptr = GlobalLock(global);
        if ptr.is_null() {
            let _ = GlobalFree(Some(global));
            return false;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr as *mut u8, bytes.len());
        let _ = GlobalUnlock(global);
        if SetClipboardData(format, Some(HANDLE(global.0))).is_err() {
            let _ = GlobalFree(Some(global));
            return false;
        }
        true
    }
}

/// Позначає наш вміст, щоб він не потрапляв в історію буфера (Win+V).
/// SAFETY: буфер обміну має бути відкритий і очищений цим потоком.
unsafe fn exclude_from_history() {
    unsafe {
        let format = RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
        if format != 0 {
            write_global(format, &[0; 4]);
        }
    }
}

/// `None` — буфер не вдалося відкрити (тоді його й не відновлюємо, щоб не стерти).
pub fn snapshot(owner: HWND) -> Option<Snapshot> {
    let _open = Open::new(owner)?;
    let mut items = Vec::new();
    let mut total = 0;
    let mut format = 0;
    loop {
        // SAFETY: буфер відкритий.
        format = unsafe { EnumClipboardFormats(format) };
        if format == 0 {
            break;
        }
        if !is_copyable(format) {
            continue;
        }
        // SAFETY: буфер відкритий, формат є в буфері.
        let Some(bytes) = (unsafe { GetClipboardData(format) })
            .ok()
            .and_then(|h| unsafe { read_global(h) })
        else {
            continue;
        };
        total += bytes.len();
        if total > MAX_SNAPSHOT_BYTES {
            break;
        }
        items.push((format, bytes));
    }
    Some(Snapshot(items))
}

pub fn restore(owner: HWND, snapshot: &Snapshot) {
    let Some(_open) = Open::new(owner) else {
        return;
    };
    // SAFETY: буфер відкритий цим потоком.
    unsafe {
        let _ = EmptyClipboard();
        for (format, bytes) in &snapshot.0 {
            write_global(*format, bytes);
        }
        exclude_from_history();
    }
}

pub fn sequence() -> u32 {
    // SAFETY: простий запит.
    unsafe { GetClipboardSequenceNumber() }
}

/// Чекає, поки вміст буфера зміниться після номера `since`.
pub fn wait_change(since: u32, timeout: Duration) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if sequence() != since {
            return true;
        }
        sleep(Duration::from_millis(5));
    }
    false
}

pub fn read_text(owner: HWND) -> Option<String> {
    let _open = Open::new(owner)?;
    // SAFETY: буфер відкритий.
    let bytes = unsafe { read_global(GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?)? };
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| u16::from_le_bytes(pair))
        .take_while(|&u| u != 0)
        .collect();
    Some(String::from_utf16_lossy(&units))
}

pub fn write_text(owner: HWND, text: &str) -> bool {
    let Some(_open) = Open::new(owner) else {
        return false;
    };
    let bytes: Vec<u8> = text
        .encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect();
    // SAFETY: буфер відкритий цим потоком.
    unsafe {
        let _ = EmptyClipboard();
        let ok = write_global(CF_UNICODETEXT.0 as u32, &bytes);
        exclude_from_history();
        ok
    }
}
