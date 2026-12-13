//! Автозапуск (без прав адміністратора). Звичайний exe — значення в
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`. Пакет зі Store — завдання
//! `StartupTask` з маніфесту: реєстр пакета віртуалізовано, і ключ `Run` Windows
//! не побачила б.

use crate::i18n::tr;
use crate::package;
use windows::ApplicationModel::{StartupTask, StartupTaskState};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::core::{HSTRING, w};

/// Має збігатися з `TaskId` у `packaging/AppxManifest.xml`.
const TASK_ID: &str = "RevolveSwitchStartup";

/// Чому не вдалося змінити автозапуск.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// Windows відхилила запит.
    Rejected,
    /// Користувач вимкнув автозапуск у параметрах Windows: увімкнути може лише він.
    DisabledByUser,
    /// Заборонено груповою політикою.
    DisabledByPolicy,
}

impl Error {
    pub fn message(self) -> &'static str {
        match self {
            Error::Rejected => tr("Windows відхилила запит.", "Windows rejected the request."),
            Error::DisabledByUser => tr(
                "Автозапуск вимкнено у Windows. Увімкніть його в Параметри → Програми → Автозавантаження.",
                "Autostart is turned off in Windows. Turn it on in Settings → Apps → Startup.",
            ),
            Error::DisabledByPolicy => tr(
                "Автозапуск заборонено політикою організації.",
                "Autostart is blocked by your organization's policy.",
            ),
        }
    }
}

pub fn is_enabled() -> bool {
    if package::family_name().is_some() {
        on_thread(|| task()?.State()).is_ok_and(is_on)
    } else {
        run_key_exists()
    }
}

pub fn set(enabled: bool) -> Result<(), Error> {
    if package::family_name().is_none() {
        return if set_run_key(enabled) {
            Ok(())
        } else {
            Err(Error::Rejected)
        };
    }
    if !enabled {
        return on_thread(|| task()?.Disable()).map_err(|_| Error::Rejected);
    }
    match on_thread(|| task()?.RequestEnableAsync()?.join()) {
        Ok(state) if is_on(state) => Ok(()),
        Ok(StartupTaskState::DisabledByUser) => Err(Error::DisabledByUser),
        Ok(StartupTaskState::DisabledByPolicy) => Err(Error::DisabledByPolicy),
        _ => Err(Error::Rejected),
    }
}

fn is_on(state: StartupTaskState) -> bool {
    state == StartupTaskState::Enabled || state == StartupTaskState::EnabledByPolicy
}

fn task() -> windows::core::Result<StartupTask> {
    StartupTask::GetAsync(&HSTRING::from(TASK_ID))?.join()
}

/// WinRT-виклики — в окремому потоці: очікування асинхронної операції в головному
/// потоці (STA) може зависнути.
fn on_thread<T: Send + 'static>(
    call: impl FnOnce() -> windows::core::Result<T> + Send + 'static,
) -> windows::core::Result<T> {
    std::thread::spawn(call)
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

fn run_key_exists() -> bool {
    // SAFETY: лише перевірка наявності значення.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
            w!("RevolveSwitch"),
            RRF_RT_REG_SZ,
            None,
            None,
            None,
        )
        .is_ok()
    }
}

fn set_run_key(enabled: bool) -> bool {
    // SAFETY: рядок закінчується нулем, розмір передається в байтах.
    unsafe {
        if enabled {
            let Ok(exe) = std::env::current_exe() else {
                return false;
            };
            let value: Vec<u16> = format!("\"{}\"", exe.display())
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
                w!("RevolveSwitch"),
                REG_SZ.0,
                Some(value.as_ptr().cast()),
                (value.len() * 2) as u32,
            )
            .is_ok()
        } else {
            RegDeleteKeyValueW(
                HKEY_CURRENT_USER,
                w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
                w!("RevolveSwitch"),
            )
            .is_ok()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_declares_the_startup_task() {
        let manifest = include_str!("../packaging/AppxManifest.xml");
        assert!(manifest.contains(&format!("TaskId=\"{TASK_ID}\"")));
    }
}
