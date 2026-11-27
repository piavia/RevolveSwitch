//! Вікно налаштувань: гаряча клавіша, автозапуск, мова інтерфейсу й тема, значок
//! мови (прапор, підписи), програми-виключення.
//!
//! Працює в головному потоці поряд із прихованим вікном програми. Поки поле гарячої
//! клавіші у фокусі, головне вікно знімає свою гарячу клавішу, щоб її можна було
//! натиснути й записати. Поле записує і поєднання (`Ctrl+Shift+X`), і тап Ctrl чи
//! Shift (`Right Ctrl`, а двічі поспіль — `Double Right Ctrl`).
//!
//! Темна тема: темні візуальні стилі елементів (`DarkMode_Explorer`, `DarkMode_CFD`),
//! кольори через `WM_CTLCOLOR*`, а прапорці й рамки груп малюються самостійно —
//! стандартні ігнорують колір тексту.

use crate::autostart;
use crate::config::{self, Config, Language, Theme};
use crate::hotkey::{self, Binding, Hotkey, Tap, TapKey};
use crate::i18n::{tr, trf};
use crate::layout;
use crate::theme;
use crate::tracker;
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, COLOR_BTNFACE, ClientToScreen, CreateFontIndirectW, CreatePen, CreateSolidBrush,
    DT_CALCRECT, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER,
    DeleteObject, DrawFocusRect, DrawTextW, EndPaint, FillRect, FrameRect, GetMonitorInfoW,
    GetSysColor, GetSysColorBrush, GetTextExtentPoint32W, GetWindowDC, HBRUSH, HDC, HFONT,
    InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, PAINTSTRUCT, PS_SOLID,
    RDW_ALLCHILDREN, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE, RedrawWindow, ReleaseDC, RoundRect,
    SelectObject, SetBkColor, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST,
    OPENFILENAMEW,
};
use windows::Win32::UI::Controls::{
    BP_CHECKBOX, BST_CHECKED, BST_HOT, BST_UNCHECKED, CloseThemeData, DrawThemeBackground,
    EM_LIMITTEXT, EM_SETCUEBANNER, GetThemePartSize, OpenThemeData, TS_DRAW, WM_MOUSELEAVE,
};
use windows::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, GetDpiForWindow, SystemParametersInfoForDpi,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetFocus, GetKeyState, HOT_KEY_MODIFIERS, IsWindowEnabled, MOD_NOREPEAT,
    RegisterHotKey, SetFocus, UnregisterHotKey, VIRTUAL_KEY, VK_CONTROL, VK_ESCAPE, VK_LWIN,
    VK_MENU, VK_RETURN, VK_RWIN, VK_SHIFT, VK_TAB,
};
use windows::Win32::UI::Shell::{
    DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BM_GETCHECK, BM_GETSTATE, BM_SETCHECK, BM_SETSTATE, BS_AUTOCHECKBOX, BS_DEFPUSHBUTTON,
    BS_GROUPBOX, BS_PUSHBUTTON, BST_PUSHED, CB_ADDSTRING, CB_ERR, CB_GETCURSEL, CB_SETCURSEL,
    CBN_SELCHANGE, CBS_DROPDOWNLIST, CreateWindowExW, DLGC_WANTALLKEYS, DLGC_WANTCHARS,
    DefWindowProcW, DestroyWindow, ES_AUTOHSCROLL, ES_CENTER, GWL_STYLE, GetClientRect,
    GetCursorPos, GetDlgCtrlID, GetWindowLongW, GetWindowRect, GetWindowTextLengthW,
    GetWindowTextW, HMENU, IDC_ARROW, IDCANCEL, IDOK, IDYES, IsDialogMessageW, LB_ADDSTRING,
    LB_DELETESTRING, LB_ERR, LB_GETCOUNT, LB_GETCURSEL, LB_GETTEXT, LB_GETTEXTLEN, LB_SETCURSEL,
    LBN_SELCHANGE, LBS_NOINTEGRALHEIGHT, LBS_NOTIFY, LBS_SORT, LoadCursorW, LoadIconW,
    MB_ICONERROR, MB_ICONWARNING, MB_OK, MB_YESNO, MSG, MessageBoxW, NONCLIENTMETRICSW,
    RegisterClassExW, SPI_GETNONCLIENTMETRICS, SW_RESTORE, SW_SHOW, SW_SHOWNORMAL, SWP_NOACTIVATE,
    SWP_NOZORDER, SendMessageW, SetForegroundWindow, SetWindowPos, SetWindowTextW, ShowWindow,
    UISF_HIDEFOCUS, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CHAR, WM_CLEAR, WM_CLOSE, WM_COMMAND,
    WM_CONTEXTMENU, WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC, WM_CUT, WM_DEADCHAR,
    WM_DPICHANGED, WM_ENABLE, WM_ERASEBKGND, WM_GETDLGCODE, WM_GETFONT, WM_KEYDOWN, WM_KEYUP,
    WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCDESTROY, WM_NCPAINT, WM_PAINT,
    WM_PASTE, WM_PRINTCLIENT, WM_QUERYUISTATE, WM_SETFOCUS, WM_SETFONT, WM_SETTEXT,
    WM_SETTINGCHANGE, WM_SYSCHAR, WM_SYSDEADCHAR, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_UNDO,
    WM_UPDATEUISTATE, WNDCLASSEXW, WS_CAPTION, WS_CHILD, WS_EX_CLIENTEDGE, WS_EX_CONTROLPARENT,
    WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

/// Головному вікну: зняти (`wparam` = 1) або повернути (0) гарячу клавішу на час запису нової.
pub const WM_SUSPEND_HOTKEY: u32 = WM_APP + 10;
/// Головному вікну: налаштування щойно збережено — перечитати.
pub const WM_CONFIG_SAVED: u32 = WM_APP + 11;

const ID_SAVE: i32 = IDOK.0;
const ID_CANCEL: i32 = IDCANCEL.0;
const ID_HOTKEY: i32 = 100;
const ID_EXCLUDE_LIST: i32 = 101;
const ID_EXCLUDE_EDIT: i32 = 102;
const ID_ADD: i32 = 103;
const ID_BROWSE: i32 = 104;
const ID_REMOVE: i32 = 105;
const ID_OPEN_FILE: i32 = 106;
const ID_HINT: i32 = 107;
const ID_LANGUAGE: i32 = 108;
const ID_THEME: i32 = 109;
/// Тимчасовий ідентифікатор для перевірки, чи вільне нове поєднання клавіш.
const ID_TEST_HOTKEY: i32 = 0x7F00;

const STYLE: WINDOW_STYLE =
    WINDOW_STYLE(WS_OVERLAPPED.0 | WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0);
const EX_STYLE: WINDOW_EX_STYLE = WS_EX_CONTROLPARENT;
const SS_NOPREFIX: u32 = 0x80;
const SS_ENDELLIPSIS: u32 = 0x4000;

/// Ширина вмісту вікна в логічних пікселях (96 DPI).
const WIDTH: i32 = 440;

fn hint_idle() -> &'static str {
    tr(
        "Клацніть у полі й натисніть поєднання клавіш або торкніться Ctrl чи Shift. \
         Конвертує виділене, а без виділення — останнє слово.",
        "Click the field and press a key combination or tap Ctrl or Shift. \
         Converts the selection, or the last word if nothing is selected.",
    )
}

fn hint_listening() -> &'static str {
    tr(
        "Натисніть поєднання (Ctrl+Shift+X, Pause) або торкніться Ctrl чи Shift — \
         один раз чи двічі поспіль.",
        "Press a combination (Ctrl+Shift+X, Pause) or tap Ctrl or Shift — \
         once or twice in a row.",
    )
}

fn hint_done() -> &'static str {
    tr(
        "Готово. Натисніть «Зберегти», щоб застосувати, або інше поєднання.",
        "Done. Click Save to apply, or press another combination.",
    )
}

/// Підпис варіанта мови в списку (назви мов — кожна своєю мовою).
fn language_name(language: Language) -> &'static str {
    match language {
        Language::Auto => tr("Як у Windows", "Same as Windows"),
        Language::Uk => "Українська",
        Language::En => "English",
    }
}

fn theme_name(theme: Theme) -> &'static str {
    match theme {
        Theme::Auto => tr("Як у Windows", "Same as Windows"),
        Theme::Light => tr("Світла", "Light"),
        Theme::Dark => tr("Темна", "Dark"),
    }
}

/// Вид елемента: від нього залежать клас вікна й темний візуальний стиль.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Static,
    Group,
    Check,
    Button,
    Edit,
    List,
    Combo,
}

impl Kind {
    fn class(self) -> PCWSTR {
        match self {
            Kind::Static => w!("STATIC"),
            Kind::Group | Kind::Check | Kind::Button => w!("BUTTON"),
            Kind::Edit => w!("EDIT"),
            Kind::List => w!("LISTBOX"),
            Kind::Combo => w!("COMBOBOX"),
        }
    }

    /// Темний візуальний стиль Windows для цього виду елемента.
    fn dark_theme(self) -> Option<PCWSTR> {
        match self {
            Kind::Static => None,
            Kind::Edit | Kind::Combo | Kind::List => Some(w!("DarkMode_CFD")),
            Kind::Group | Kind::Check | Kind::Button => Some(w!("DarkMode_Explorer")),
        }
    }
}

struct Control {
    hwnd: HWND,
    kind: Kind,
    /// Межі в логічних пікселях — для зміни масштабу.
    rect: [i32; 4],
}

/// Пензлі темної теми: тло вікна, тло полів, рамка груп. Створюються один раз
/// і живуть до кінця процесу.
#[derive(Clone, Copy)]
struct Brushes {
    background: HBRUSH,
    field: HBRUSH,
    border: HBRUSH,
}

fn brushes() -> Brushes {
    thread_local! {
        static BRUSHES: Cell<Option<Brushes>> = const { Cell::new(None) };
    }
    BRUSHES.with(|cell| {
        cell.get().unwrap_or_else(|| {
            // SAFETY: прості GDI-пензлі; не звільняються, бо потрібні до кінця процесу.
            let brushes = unsafe {
                Brushes {
                    background: CreateSolidBrush(theme::DARK_BACKGROUND),
                    field: CreateSolidBrush(theme::DARK_FIELD),
                    border: CreateSolidBrush(theme::DARK_BORDER),
                }
            };
            cell.set(Some(brushes));
            brushes
        })
    })
}

/// Найдовше утримання, яке ще вважається тапом (як у `tracker.rs`).
const TAP_MAX_HOLD: Duration = Duration::from_millis(500);
/// Найбільший проміжок між відпусканнями двох тапів подвійного.
const DOUBLE_TAP_WINDOW: Duration = Duration::from_millis(700);

thread_local! {
    static SETTINGS: RefCell<Option<Settings>> = const { RefCell::new(None) };
    /// Вікно налаштувань (окремо від стану — для `translate`, який викликається завжди).
    static WINDOW: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    /// Підказка під полем гарячої клавіші показує помилку (червоним). Окремо від стану,
    /// бо елемент перемальовується просто під час `SetWindowText`, поки стан зайнятий.
    static HINT_ERROR: Cell<bool> = const { Cell::new(false) };
    /// Вікно зараз у темній темі (читають обробники малювання).
    static DARK: Cell<bool> = const { Cell::new(false) };
}

/// Доступ до стану з обробників. Повторний вхід (поки стан зайнятий) пропускається,
/// тому все, що крутить власний цикл повідомлень (MessageBox, діалог вибору файлу,
/// DestroyWindow, SetFocus), викликається поза `with_settings`.
fn with_settings<R>(f: impl FnOnce(&mut Settings) -> R) -> Option<R> {
    SETTINGS.with(|cell| cell.try_borrow_mut().ok()?.as_mut().map(f))
}

struct Settings {
    hwnd: HWND,
    /// Головне вікно програми — йому надсилаються `WM_SUSPEND_HOTKEY` і `WM_CONFIG_SAVED`.
    main: HWND,
    dpi: u32,
    font: HFONT,
    controls: Vec<Control>,
    /// Висота вмісту в логічних пікселях.
    height: i32,
    original: Config,
    /// Текст гарячої клавіші, який буде збережено.
    hotkey_text: String,
    hotkey_edit: HWND,
    /// Модифікатор натиснуто без інших клавіш: (код з боком, коли).
    tap_candidate: Option<(u16, Instant)>,
    /// Попередній записаний тап — для подвійного: (код з боком, коли відпущено).
    last_tap: Option<(u16, Instant)>,
    hint: HWND,
    autostart: HWND,
    language: HWND,
    theme: HWND,
    flag_icons: HWND,
    labels: Vec<(u16, HWND)>,
    exclude_list: HWND,
    exclude_edit: HWND,
    remove: HWND,
    save: HWND,
}

enum SaveResult {
    Saved {
        written: bool,
        autostart_failed: bool,
    },
    HotkeyBusy,
    Failed(String),
}

/// Відкриває вікно налаштувань або виводить на передній план уже відкрите.
pub fn open(main: HWND) {
    let existing = WINDOW.get();
    if !existing.is_invalid() {
        // SAFETY: вікно належить цьому потоку й ще існує (WINDOW скидається в WM_NCDESTROY).
        unsafe {
            let _ = ShowWindow(existing, SW_RESTORE);
            let _ = SetForegroundWindow(existing);
        }
        return;
    }

    let (config, error) = config::load();
    if let Some(error) = error {
        let text = HSTRING::from(trf!(
            "Файл налаштувань містить помилку:\n{error}\n\n\
             Відкрити його в Блокноті, щоб виправити?\n\
             «Ні» — показати стандартні налаштування (після збереження вони замінять файл).",
            "The settings file contains an error:\n{error}\n\n\
             Open it in Notepad to fix it?\n\
             “No” shows the default settings (saving them will replace the file)."
        ));
        // SAFETY: модальне повідомлення поза `with_settings`.
        let answer =
            unsafe { MessageBoxW(None, &text, w!("RevolveSwitch"), MB_YESNO | MB_ICONWARNING) };
        if answer == IDYES {
            open_file();
            return;
        }
    }

    if let Err(error) = create(main, config) {
        let text = HSTRING::from(trf!(
            "Не вдалося відкрити налаштування:\n{error}",
            "Could not open the settings:\n{error}"
        ));
        // SAFETY: модальне повідомлення поза `with_settings`.
        unsafe { MessageBoxW(None, &text, w!("RevolveSwitch"), MB_OK | MB_ICONERROR) };
    }
}

/// Клавіатурна навігація у вікні налаштувань (Tab, Enter, Esc).
/// `true` — повідомлення вже оброблено, передавати його далі не треба.
pub fn translate(message: &MSG) -> bool {
    let hwnd = WINDOW.get();
    // SAFETY: `message` — повідомлення з черги цього потоку.
    !hwnd.is_invalid() && unsafe { IsDialogMessageW(hwnd, message) }.as_bool()
}

/// Відкриває файл налаштувань у Блокноті (для тих, кому зручніше текстом).
pub fn open_file() {
    let _ = config::load(); // створить файл, якщо його ще немає
    let path = HSTRING::from(format!("\"{}\"", config::path().display()));
    // SAFETY: відкриваємо файл у Блокноті.
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            w!("notepad.exe"),
            &path,
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

fn create(main: HWND, config: Config) -> windows::core::Result<()> {
    // SAFETY: вікно та елементи створюються й використовуються лише в цьому потоці.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class_name = w!("RevolveSwitch.Settings");
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            // Іконка з ресурсів exe (ідентифікатор 1, див. build.rs).
            hIcon: LoadIconW(Some(instance.into()), PCWSTR(1 as _)).unwrap_or_default(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hbrBackground: GetSysColorBrush(COLOR_BTNFACE),
            lpszClassName: class_name,
            ..Default::default()
        };
        // Повторна реєстрація (вікно відкривають удруге) просто повертає помилку.
        RegisterClassExW(&class);

        // Відкриваємо на моніторі, де курсор (там, де клацнули по значку в треї).
        let mut cursor = POINT::default();
        let _ = GetCursorPos(&mut cursor);
        let monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let work = info.rcWork;
        let center = POINT {
            x: (work.left + work.right) / 2,
            y: (work.top + work.bottom) / 2,
        };

        // Спершу крихітне приховане вікно в центрі монітора — щоб дізнатися його DPI.
        let hwnd = CreateWindowExW(
            EX_STYLE,
            class_name,
            &HSTRING::from(tr("Налаштування RevolveSwitch", "RevolveSwitch Settings")),
            STYLE,
            center.x,
            center.y,
            1,
            1,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        let dpi = GetDpiForWindow(hwnd).max(96);

        let mut settings = Settings {
            hwnd,
            main,
            dpi,
            font: create_font(dpi),
            controls: Vec::new(),
            height: 0,
            hotkey_text: config.convert_hotkey.clone(),
            original: config,
            hotkey_edit: HWND::default(),
            tap_candidate: None,
            last_tap: None,
            hint: HWND::default(),
            autostart: HWND::default(),
            language: HWND::default(),
            theme: HWND::default(),
            flag_icons: HWND::default(),
            labels: Vec::new(),
            exclude_list: HWND::default(),
            exclude_edit: HWND::default(),
            remove: HWND::default(),
            save: HWND::default(),
        };
        settings.build();
        settings.apply_theme(theme::is_dark(settings.original.theme));
        let (width, height) = settings.window_size();
        let _ = SetWindowPos(
            hwnd,
            None,
            center.x - width / 2,
            center.y - height / 2,
            width,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        let save = settings.save;
        SETTINGS.with(|cell| *cell.borrow_mut() = Some(settings));
        WINDOW.set(hwnd);

        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(save));
    }
    Ok(())
}

/// Шрифт діалогів Windows (Segoe UI 9) для потрібного DPI.
fn create_font(dpi: u32) -> HFONT {
    let mut metrics = NONCLIENTMETRICSW {
        cbSize: size_of::<NONCLIENTMETRICSW>() as u32,
        ..Default::default()
    };
    // SAFETY: структура потрібного розміру; шрифт звільняється в `Drop`/`set_dpi`.
    unsafe {
        let _ = SystemParametersInfoForDpi(
            SPI_GETNONCLIENTMETRICS.0,
            metrics.cbSize,
            Some((&mut metrics as *mut NONCLIENTMETRICSW).cast()),
            0,
            dpi,
        );
        CreateFontIndirectW(&metrics.lfMessageFont)
    }
}

fn window_text(hwnd: HWND) -> String {
    // SAFETY: буфер на довжину тексту + NUL.
    unsafe {
        let len = GetWindowTextLengthW(hwnd).max(0) as usize;
        let mut buffer = vec![0u16; len + 1];
        let copied = GetWindowTextW(hwnd, &mut buffer).max(0) as usize;
        String::from_utf16_lossy(&buffer[..copied])
    }
}

fn set_text(hwnd: HWND, text: &str) {
    // SAFETY: елемент цього потоку.
    let _ = unsafe { SetWindowTextW(hwnd, &HSTRING::from(text)) };
}

fn send(hwnd: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: повідомлення елементам цього потоку з коректними параметрами.
    unsafe { SendMessageW(hwnd, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))) }.0
}

fn list_items(list: HWND) -> Vec<String> {
    let count = send(list, LB_GETCOUNT, 0, 0).max(0) as usize;
    (0..count)
        .map(|i| {
            let len = send(list, LB_GETTEXTLEN, i, 0).max(0) as usize;
            let mut buffer = vec![0u16; len + 1];
            let copied = send(list, LB_GETTEXT, i, buffer.as_mut_ptr() as isize).max(0) as usize;
            String::from_utf16_lossy(&buffer[..copied.min(len)])
        })
        .collect()
}

/// Модифікатори, натиснуті зараз (з погляду поточного повідомлення).
fn current_mods() -> u32 {
    // SAFETY: читання стану клавіатури потоку.
    let down = |vk: VIRTUAL_KEY| unsafe { GetKeyState(vk.0 as i32) } < 0;
    let mut mods = 0;
    if down(VK_CONTROL) {
        mods |= hotkey::MOD_CONTROL;
    }
    if down(VK_MENU) {
        mods |= hotkey::MOD_ALT;
    }
    if down(VK_SHIFT) {
        mods |= hotkey::MOD_SHIFT;
    }
    if down(VK_LWIN) || down(VK_RWIN) {
        mods |= hotkey::MOD_WIN;
    }
    mods
}

/// Код модифікатора з боком: у WM_KEYDOWN приходить загальний `VK_SHIFT`/`VK_CONTROL`.
fn sided_vk(vk: u16, lparam: LPARAM) -> u16 {
    let scan = ((lparam.0 >> 16) & 0xFF) as u32;
    let extended = (lparam.0 >> 24) & 1 != 0;
    tracker::sided_vk(vk, scan, extended)
}

/// Прапорець `MOD_*` клавіші тапу.
fn tap_mod(key: TapKey) -> u32 {
    if key.any_side() == TapKey::Ctrl {
        hotkey::MOD_CONTROL
    } else {
        hotkey::MOD_SHIFT
    }
}

/// Ім'я exe-файлу з того, що ввів користувач: шлях, лапки й відсутнє `.exe` допускаються.
fn exe_name(input: &str) -> Option<String> {
    let input = input.trim().trim_matches('"').trim();
    let name = input.rsplit(['\\', '/']).next()?.trim();
    if name.is_empty() || name.contains(['<', '>', ':', '"', '|', '?', '*']) {
        return None;
    }
    Some(if name.contains('.') {
        name.to_owned()
    } else {
        format!("{name}.exe")
    })
}

/// Чи вільне поєднання клавіш (не зайняте іншою програмою).
fn can_register(hwnd: HWND, hotkey: Hotkey) -> bool {
    // SAFETY: тимчасова реєстрація на власне вікно, одразу знімається.
    unsafe {
        let ok = RegisterHotKey(
            Some(hwnd),
            ID_TEST_HOTKEY,
            HOT_KEY_MODIFIERS(hotkey.mods) | MOD_NOREPEAT,
            hotkey.vk as u32,
        )
        .is_ok();
        if ok {
            let _ = UnregisterHotKey(Some(hwnd), ID_TEST_HOTKEY);
        }
        ok
    }
}

/// Перша літера помилки — велика (повідомлення `HotkeyError` пишуться з малої).
fn sentence(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

impl Settings {
    fn scale(&self, value: i32) -> i32 {
        (value * self.dpi as i32 + 48) / 96
    }

    /// Створює елемент; `rect` — x, y, ширина, висота в логічних пікселях.
    fn add(
        &mut self,
        kind: Kind,
        text: &str,
        style: u32,
        ex_style: WINDOW_EX_STYLE,
        id: i32,
        rect: [i32; 4],
    ) -> HWND {
        let [x, y, width, height] = rect;
        // SAFETY: дочірнє вікно цього потоку; ідентифікатор передається через HMENU.
        let hwnd = unsafe {
            CreateWindowExW(
                ex_style,
                kind.class(),
                &HSTRING::from(text),
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style),
                self.scale(x),
                self.scale(y),
                self.scale(width),
                self.scale(height),
                Some(self.hwnd),
                Some(HMENU(id as isize as *mut _)),
                None,
                None,
            )
        }
        .unwrap_or_default();
        send(hwnd, WM_SETFONT, self.font.0 as usize, 1);
        // SAFETY: підкласи на власний елемент; знімаються в WM_NCDESTROY.
        unsafe {
            match kind {
                Kind::Group | Kind::Check | Kind::Button => {
                    let _ = SetWindowSubclass(hwnd, Some(dark_button_proc), 2, 0);
                }
                Kind::List => {
                    let _ = SetWindowSubclass(hwnd, Some(dark_frame_proc), 3, 0);
                }
                _ => {}
            }
        }
        self.controls.push(Control { hwnd, kind, rect });
        hwnd
    }

    fn group(&mut self, text: &str, y: i32, height: i32) {
        self.add(
            Kind::Group,
            text,
            BS_GROUPBOX as u32,
            WINDOW_EX_STYLE(0),
            -1,
            [12, y, WIDTH - 24, height],
        );
    }

    fn label(&mut self, text: &str, rect: [i32; 4]) -> HWND {
        self.add(
            Kind::Static,
            text,
            SS_NOPREFIX | SS_ENDELLIPSIS,
            WINDOW_EX_STYLE(0),
            -1,
            rect,
        )
    }

    fn edit(&mut self, text: &str, style: u32, id: i32, rect: [i32; 4]) -> HWND {
        self.add(
            Kind::Edit,
            text,
            WS_TABSTOP.0 | ES_AUTOHSCROLL as u32 | style,
            WS_EX_CLIENTEDGE,
            id,
            rect,
        )
    }

    fn button(&mut self, text: &str, id: i32, default: bool, rect: [i32; 4]) -> HWND {
        let kind = if default {
            BS_DEFPUSHBUTTON
        } else {
            BS_PUSHBUTTON
        };
        self.add(
            Kind::Button,
            text,
            WS_TABSTOP.0 | kind as u32,
            WINDOW_EX_STYLE(0),
            id,
            rect,
        )
    }

    fn checkbox(&mut self, text: &str, checked: bool, rect: [i32; 4]) -> HWND {
        let hwnd = self.add(
            Kind::Check,
            text,
            WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32,
            WINDOW_EX_STYLE(0),
            -1,
            rect,
        );
        let state = if checked { BST_CHECKED } else { BST_UNCHECKED };
        send(hwnd, BM_SETCHECK, state.0 as usize, 0);
        hwnd
    }

    /// Випадний список; `rect` — висота разом із розгорнутим списком.
    fn combo(&mut self, items: &[&str], selected: usize, id: i32, rect: [i32; 4]) -> HWND {
        let hwnd = self.add(
            Kind::Combo,
            "",
            WS_TABSTOP.0 | WS_VSCROLL.0 | CBS_DROPDOWNLIST as u32,
            WINDOW_EX_STYLE(0),
            id,
            rect,
        );
        for item in items {
            let text = HSTRING::from(*item);
            send(hwnd, CB_ADDSTRING, 0, text.as_ptr() as isize);
        }
        send(hwnd, CB_SETCURSEL, selected, 0);
        hwnd
    }

    /// Обраний варіант випадного списку (індекс у `all`).
    fn selected<T: Copy>(combo: HWND, all: &[T], fallback: T) -> T {
        let index = send(combo, CB_GETCURSEL, 0, 0);
        if index == CB_ERR as isize {
            return fallback;
        }
        all.get(index as usize).copied().unwrap_or(fallback)
    }

    fn selected_theme(&self) -> Theme {
        Self::selected(self.theme, &Theme::ALL, self.original.theme)
    }

    /// Створює всі елементи. Порядок створення = порядок переходу за Tab.
    fn build(&mut self) {
        // Гаряча клавіша.
        self.group(tr("Конвертація розкладки", "Layout conversion"), 10, 96);
        self.label(tr("Гаряча клавіша:", "Hotkey:"), [24, 39, 120, 18]);
        let display = self.hotkey_display();
        self.hotkey_edit = self.edit(&display, ES_CENTER as u32, ID_HOTKEY, [150, 35, 180, 24]);
        // SAFETY: підклас на власний елемент; знімається в WM_NCDESTROY.
        unsafe {
            let _ = SetWindowSubclass(self.hotkey_edit, Some(hotkey_proc), 1, 0);
        }
        // Без SS_ENDELLIPSIS: підказка переноситься на другий рядок.
        self.hint = self.add(
            Kind::Static,
            "",
            SS_NOPREFIX,
            WINDOW_EX_STYLE(0),
            ID_HINT,
            [24, 66, WIDTH - 48, 34],
        );
        match hotkey::parse(&self.hotkey_text) {
            Ok(_) => self.set_hint(hint_idle(), false),
            Err(e) => self.set_hint(&sentence(&e.to_string()), true),
        }

        // Загальні: автозапуск, мова інтерфейсу, тема.
        let top = 116;
        self.group(tr("Загальні", "General"), top, 120);
        self.autostart = self.checkbox(
            tr("Запускати разом з Windows", "Start with Windows"),
            autostart::is_enabled(),
            [24, top + 24, 392, 20],
        );
        self.label(tr("Мова інтерфейсу:", "Language:"), [24, top + 56, 150, 18]);
        let languages = Language::ALL.map(language_name);
        let current = Language::ALL
            .iter()
            .position(|&l| l == self.original.language)
            .unwrap_or(0);
        self.language = self.combo(&languages, current, ID_LANGUAGE, [180, top + 52, 236, 200]);
        self.label(tr("Тема:", "Theme:"), [24, top + 88, 150, 18]);
        let themes = Theme::ALL.map(theme_name);
        let current = Theme::ALL
            .iter()
            .position(|&t| t == self.original.theme)
            .unwrap_or(0);
        self.theme = self.combo(&themes, current, ID_THEME, [180, top + 84, 236, 200]);

        // Підписи мов: по одному рядку на кожну встановлену мову.
        let mut langs: Vec<u16> = Vec::new();
        for hkl in layout::installed() {
            let lang = layout::lang_id(hkl);
            if !langs.contains(&lang) {
                langs.push(lang);
            }
        }
        let top = top + 120 + 10;
        let rows = langs.len() as i32;
        // Прапорець «прапор як тло» + рядок на кожну мову.
        const FLAG_ROW: i32 = 28;
        self.group(
            tr("Значок мови в треї", "Tray language icon"),
            top,
            30 + FLAG_ROW + rows * 30,
        );
        self.flag_icons = self.checkbox(
            tr(
                "Прапор країни як тло (інакше — кольоровий квадрат)",
                "Country flag as background (otherwise a colored square)",
            ),
            self.original.flag_icons,
            [24, top + 24, 392, 20],
        );
        for (i, &lang) in langs.iter().enumerate() {
            let y = top + 24 + FLAG_ROW + i as i32 * 30;
            self.label(&layout::display_name(lang), [24, y + 4, 290, 18]);
            let current = self.original.label_for(lang).unwrap_or("").to_owned();
            let edit = self.edit(&current, ES_CENTER as u32, -1, [326, y, 90, 24]);
            send(edit, EM_LIMITTEXT, 3, 0);
            let cue = HSTRING::from(layout::short_label(lang));
            send(edit, EM_SETCUEBANNER, 0, cue.as_ptr() as isize);
            self.labels.push((lang, edit));
        }

        // Програми-виключення.
        let top = top + 30 + FLAG_ROW + rows * 30 + 10;
        self.group(
            tr("Не працювати в програмах", "Do not work in these programs"),
            top,
            168,
        );
        self.exclude_list = self.add(
            Kind::List,
            "",
            WS_TABSTOP.0 | WS_VSCROLL.0 | (LBS_NOTIFY | LBS_SORT | LBS_NOINTEGRALHEIGHT) as u32,
            WS_EX_CLIENTEDGE,
            ID_EXCLUDE_LIST,
            [24, top + 24, 290, 96],
        );
        for name in self.original.exclude.clone() {
            let text = HSTRING::from(name);
            send(self.exclude_list, LB_ADDSTRING, 0, text.as_ptr() as isize);
        }
        self.button(
            tr("Огляд…", "Browse…"),
            ID_BROWSE,
            false,
            [326, top + 24, 90, 26],
        );
        self.remove = self.button(
            tr("Видалити", "Remove"),
            ID_REMOVE,
            false,
            [326, top + 56, 90, 26],
        );
        // SAFETY: елемент цього потоку.
        unsafe {
            let _ = EnableWindow(self.remove, false);
        }
        self.exclude_edit = self.edit("", 0, ID_EXCLUDE_EDIT, [24, top + 130, 290, 24]);
        let cue = HSTRING::from(tr(
            "назва програми, напр. game.exe",
            "program name, e.g. game.exe",
        ));
        send(self.exclude_edit, EM_SETCUEBANNER, 0, cue.as_ptr() as isize);
        self.button(tr("Додати", "Add"), ID_ADD, false, [326, top + 129, 90, 26]);

        // Кнопки внизу.
        let top = top + 168 + 12;
        self.button(
            tr("Відкрити як текст", "Open as text"),
            ID_OPEN_FILE,
            false,
            [12, top, 130, 28],
        );
        self.save = self.button(
            tr("Зберегти", "Save"),
            ID_SAVE,
            true,
            [WIDTH - 204, top, 92, 28],
        );
        self.button(
            tr("Скасувати", "Cancel"),
            ID_CANCEL,
            false,
            [WIDTH - 104, top, 92, 28],
        );
        self.height = top + 28 + 12;
    }

    /// Застосовує світлу чи темну тему до вікна й усіх елементів.
    fn apply_theme(&self, dark: bool) {
        DARK.set(dark);
        theme::set_title_bar(self.hwnd, dark);
        for control in &self.controls {
            if let Some(class) = control.kind.dark_theme() {
                theme::set_control_theme(control.hwnd, dark.then_some(class));
            }
        }
        // SAFETY: власне вікно; перемалювати рамку, тло й усі елементи.
        let _ = unsafe {
            RedrawWindow(
                Some(self.hwnd),
                None,
                None,
                RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_FRAME,
            )
        };
    }

    /// Розмір вікна (з рамкою й заголовком) у фізичних пікселях.
    fn window_size(&self) -> (i32, i32) {
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: self.scale(WIDTH),
            bottom: self.scale(self.height),
        };
        // SAFETY: просте обчислення розміру.
        let _ = unsafe { AdjustWindowRectExForDpi(&mut rect, STYLE, false, EX_STYLE, self.dpi) };
        (rect.right - rect.left, rect.bottom - rect.top)
    }

    /// Вікно перенесли на монітор з іншим масштабом.
    fn set_dpi(&mut self, dpi: u32, suggested: RECT) {
        self.dpi = dpi.max(96);
        let old_font = self.font;
        self.font = create_font(self.dpi);
        for &Control {
            hwnd,
            rect: [x, y, width, height],
            ..
        } in &self.controls
        {
            // SAFETY: елементи цього вікна.
            let _ = unsafe {
                SetWindowPos(
                    hwnd,
                    None,
                    self.scale(x),
                    self.scale(y),
                    self.scale(width),
                    self.scale(height),
                    SWP_NOZORDER | SWP_NOACTIVATE,
                )
            };
            send(hwnd, WM_SETFONT, self.font.0 as usize, 1);
        }
        // SAFETY: старий шрифт уже не використовується жодним елементом.
        let _ = unsafe { DeleteObject(old_font.into()) };
        let (width, height) = self.window_size();
        // SAFETY: власне вікно.
        let _ = unsafe {
            SetWindowPos(
                self.hwnd,
                None,
                suggested.left,
                suggested.top,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
    }

    fn hotkey_display(&self) -> String {
        hotkey::parse(&self.hotkey_text)
            .ok()
            .and_then(hotkey::format)
            .unwrap_or_else(|| self.hotkey_text.clone())
    }

    fn set_hint(&self, text: &str, error: bool) {
        HINT_ERROR.set(error);
        set_text(self.hint, text);
    }

    /// Поле гарячої клавіші отримало або втратило фокус.
    fn on_hotkey_focus(&mut self, focused: bool) {
        self.tap_candidate = None;
        self.last_tap = None;
        send(self.main, WM_SUSPEND_HOTKEY, focused as usize, 0);
        // Помилку неправильного значення з файлу лишаємо, доки його не замінять;
        // помилку невдалої спроби запису прибираємо.
        let valid = hotkey::parse(&self.hotkey_text).is_ok();
        if !focused {
            set_text(self.hotkey_edit, &self.hotkey_display());
        }
        if valid {
            self.set_hint(
                if focused {
                    hint_listening()
                } else {
                    hint_idle()
                },
                false,
            );
        }
    }

    /// Записано нову гарячу клавішу.
    fn accept(&mut self, text: String) {
        self.hotkey_text = text;
        self.set_hint(hint_done(), false);
        set_text(self.hotkey_edit, &self.hotkey_display());
    }

    /// Натиснуто клавішу в полі гарячої клавіші.
    fn on_hotkey_key(&mut self, vk: u16, lparam: LPARAM) {
        let mods = current_mods();
        if hotkey::is_modifier_key(vk) {
            let repeat = lparam.0 & (1 << 30) != 0;
            if !repeat {
                // Тап можливий, лише якщо цей модифікатор натиснуто сам по собі.
                let sided = sided_vk(vk, lparam);
                self.tap_candidate = TapKey::from_vk(sided)
                    .filter(|&key| mods == tap_mod(key))
                    .map(|_| (sided, Instant::now()));
                if self.tap_candidate.is_none() {
                    self.last_tap = None;
                }
            }
            set_text(self.hotkey_edit, &hotkey::format_partial(mods));
            return;
        }
        self.tap_candidate = None;
        self.last_tap = None;
        let result = hotkey::format_combo(Hotkey { mods, vk })
            .ok_or_else(|| {
                tr(
                    "Цю клавішу не можна призначити — спробуйте іншу.",
                    "This key cannot be assigned — try another one.",
                )
                .to_owned()
            })
            .and_then(|text| {
                hotkey::parse(&text)
                    .map(|_| text)
                    .map_err(|e| sentence(&e.to_string()))
            });
        match result {
            Ok(text) => self.accept(text),
            Err(error) => {
                self.set_hint(&error, true);
                set_text(self.hotkey_edit, &self.hotkey_display());
            }
        }
    }

    /// Відпущено клавішу. Модифікатор, відпущений одразу без інших клавіш, — це тап
    /// (а два поспіль — подвійний). Інакше, коли всі модифікатори відпущені без
    /// основної клавіші, повертаємо попереднє значення замість «Ctrl+…».
    fn on_hotkey_key_up(&mut self, vk: u16, lparam: LPARAM) {
        let sided = sided_vk(vk, lparam);
        if let Some((pressed, at)) = self.tap_candidate.take()
            && pressed == sided
            && at.elapsed() <= TAP_MAX_HOLD
            && let Some(key) = TapKey::from_vk(sided)
        {
            let now = Instant::now();
            let tap = match self.last_tap.take() {
                Some((previous, up))
                    if now.duration_since(up) <= DOUBLE_TAP_WINDOW
                        && TapKey::from_vk(previous).map(TapKey::any_side)
                            == Some(key.any_side()) =>
                {
                    // Той самий бік — запам'ятовуємо його, різні — будь-який.
                    let key = if previous == sided {
                        key
                    } else {
                        key.any_side()
                    };
                    Tap { key, double: true }
                }
                _ => {
                    self.last_tap = Some((sided, now));
                    Tap { key, double: false }
                }
            };
            if let Some(text) = hotkey::format(Binding::Tap(tap)) {
                self.accept(text);
            }
            return;
        }
        if current_mods() == 0 {
            set_text(self.hotkey_edit, &self.hotkey_display());
        }
    }

    fn update_remove_button(&self) {
        let selected = send(self.exclude_list, LB_GETCURSEL, 0, 0) != LB_ERR as isize;
        // SAFETY: елемент цього потоку.
        unsafe {
            let _ = EnableWindow(self.remove, selected);
        }
    }

    fn add_exclusion(&mut self, input: &str) -> bool {
        let Some(name) = exe_name(input) else {
            return false;
        };
        let items = list_items(self.exclude_list);
        let index = match items.iter().position(|e| e.eq_ignore_ascii_case(&name)) {
            Some(index) => index as isize,
            None => {
                let text = HSTRING::from(name);
                send(self.exclude_list, LB_ADDSTRING, 0, text.as_ptr() as isize)
            }
        };
        send(self.exclude_list, LB_SETCURSEL, index as usize, 0);
        self.update_remove_button();
        true
    }

    /// Додає програму з поля введення. `false` — поле порожнє або ім'я некоректне.
    fn add_from_edit(&mut self) -> bool {
        let text = window_text(self.exclude_edit);
        if text.trim().is_empty() {
            return false;
        }
        if self.add_exclusion(&text) {
            set_text(self.exclude_edit, "");
        } else {
            // SAFETY: просте попередження користувачу (стан при цьому не змінюється).
            let _ = unsafe { MessageBeep(MB_ICONWARNING) };
        }
        true
    }

    fn remove_selected(&mut self) {
        let index = send(self.exclude_list, LB_GETCURSEL, 0, 0);
        if index == LB_ERR as isize {
            return;
        }
        send(self.exclude_list, LB_DELETESTRING, index as usize, 0);
        let count = send(self.exclude_list, LB_GETCOUNT, 0, 0);
        if count > 0 {
            send(
                self.exclude_list,
                LB_SETCURSEL,
                index.min(count - 1) as usize,
                0,
            );
        }
        self.update_remove_button();
    }

    fn save(&mut self) -> SaveResult {
        let mut config = self.original.clone();

        if self.hotkey_text != config.convert_hotkey {
            if let Ok(Binding::Combo(new)) = hotkey::parse(&self.hotkey_text) {
                let old = hotkey::parse(&config.convert_hotkey).ok();
                if old != Some(Binding::Combo(new)) && !can_register(self.hwnd, new) {
                    let display = self.hotkey_display();
                    let text = trf!(
                        "«{display}» уже використовує інша програма — оберіть інше поєднання.",
                        "“{display}” is already used by another program — choose a different one."
                    );
                    self.set_hint(&text, true);
                    return SaveResult::HotkeyBusy;
                }
            }
            config.convert_hotkey = self.hotkey_text.clone();
        }

        for &(lang, edit) in &self.labels {
            let text = window_text(edit).trim().to_owned();
            let label = (!text.is_empty()).then_some(text.as_str());
            if config.label_for(lang) != label {
                config.set_label(lang, label);
            }
        }

        config.exclude = list_items(self.exclude_list);
        config.flag_icons = send(self.flag_icons, BM_GETCHECK, 0, 0) == BST_CHECKED.0 as isize;
        config.language = Self::selected(self.language, &Language::ALL, config.language);
        config.theme = self.selected_theme();

        let written = config != self.original;
        if written {
            // Коментарі у файлі — новою мовою інтерфейсу.
            crate::i18n::set(config.language);
            if let Err(error) = config::save(&config) {
                crate::i18n::set(self.original.language);
                let path = config::path();
                let path = path.display();
                return SaveResult::Failed(trf!(
                    "Не вдалося зберегти налаштування:\n{path}\n\n{error}",
                    "Could not save the settings:\n{path}\n\n{error}"
                ));
            }
        }

        let wanted = send(self.autostart, BM_GETCHECK, 0, 0) == BST_CHECKED.0 as isize;
        let autostart_failed = wanted != autostart::is_enabled() && !autostart::set(wanted);
        SaveResult::Saved {
            written,
            autostart_failed,
        }
    }
}

/// Кольори елементів (`WM_CTLCOLOR*`): темна тема й червона підказка-помилка.
/// `None` — стандартні кольори.
fn control_color(message: u32, dc: HDC, control: HWND) -> Option<LRESULT> {
    let dark = DARK.get();
    // SAFETY: `control` — елемент, що надіслав WM_CTLCOLOR*; `dc` — його контекст малювання.
    unsafe {
        let error =
            message == WM_CTLCOLORSTATIC && GetDlgCtrlID(control) == ID_HINT && HINT_ERROR.get();
        if !dark {
            if !error {
                return None;
            }
            SetTextColor(dc, theme::ERROR_LIGHT);
            SetBkColor(dc, COLORREF(GetSysColor(COLOR_BTNFACE)));
            return Some(LRESULT(GetSysColorBrush(COLOR_BTNFACE).0 as isize));
        }
        let brushes = brushes();
        let (background, brush) = if message == WM_CTLCOLORSTATIC {
            (theme::DARK_BACKGROUND, brushes.background)
        } else {
            (theme::DARK_FIELD, brushes.field)
        };
        SetTextColor(
            dc,
            if error {
                theme::ERROR_DARK
            } else {
                theme::DARK_TEXT
            },
        );
        SetBkColor(dc, background);
        Some(LRESULT(brush.0 as isize))
    }
}

/// Тип кнопки (`BS_GROUPBOX`, `BS_AUTOCHECKBOX`, `BS_PUSHBUTTON`…).
fn button_type(hwnd: HWND) -> i32 {
    const BS_TYPEMASK: i32 = 0xF;
    // SAFETY: читання стилю власного елемента.
    unsafe { GetWindowLongW(hwnd, GWL_STYLE) & BS_TYPEMASK }
}

fn is_push_button(hwnd: HWND) -> bool {
    matches!(button_type(hwnd), BS_PUSHBUTTON | BS_DEFPUSHBUTTON)
}

/// Малює прапорець або рамку групи в темній темі (стандартні ігнорують колір тексту).
fn paint_dark_button(hwnd: HWND, dc: HDC) {
    let brushes = brushes();
    let mut text: Vec<u16> = window_text(hwnd).encode_utf16().collect();
    // SAFETY: малювання власного елемента в переданий контекст; шрифт повертається на місце.
    unsafe {
        let mut rect = RECT::default();
        let _ = GetClientRect(hwnd, &mut rect);
        let font = send(hwnd, WM_GETFONT, 0, 0);
        let old_font = SelectObject(dc, HFONT(font as *mut _).into());
        SetBkMode(dc, TRANSPARENT);
        let enabled = IsWindowEnabled(hwnd).as_bool();
        SetTextColor(
            dc,
            if enabled {
                theme::DARK_TEXT
            } else {
                theme::DARK_DISABLED_TEXT
            },
        );

        if is_push_button(hwnd) {
            // Неактивна кнопка (активні малює темний стиль Windows, а неактивні в ньому
            // не відрізняються від активних): скруглена рамка й сірий текст.
            FillRect(dc, &rect, brushes.background);
            let pen = CreatePen(PS_SOLID, 1, theme::DARK_BORDER);
            let old_pen = SelectObject(dc, pen.into());
            let old_brush = SelectObject(dc, brushes.field.into());
            let corner = (GetDpiForWindow(hwnd).max(96) * 8 / 96) as i32;
            let _ = RoundRect(
                dc,
                rect.left + 1,
                rect.top + 1,
                rect.right - 1,
                rect.bottom - 1,
                corner,
                corner,
            );
            SelectObject(dc, old_brush);
            SelectObject(dc, old_pen);
            let _ = DeleteObject(pen.into());
            DrawTextW(
                dc,
                &mut text,
                &mut rect,
                DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
            );
        } else if button_type(hwnd) == BS_GROUPBOX {
            // Рамка з підписом у розриві верхньої лінії; середину не чіпаємо.
            let mut size = SIZE::default();
            let _ = GetTextExtentPoint32W(dc, &text, &mut size);
            let frame = RECT {
                top: rect.top + size.cy / 2,
                ..rect
            };
            FrameRect(dc, &frame, brushes.border);
            let pad = size.cy / 2;
            let mut label = RECT {
                left: rect.left + pad,
                top: rect.top,
                right: (rect.left + pad * 2 + size.cx).min(rect.right),
                bottom: rect.top + size.cy,
            };
            FillRect(dc, &label, brushes.background);
            label.left += pad / 2;
            DrawTextW(
                dc,
                &mut text,
                &mut label,
                DT_LEFT | DT_SINGLELINE | DT_NOPREFIX,
            );
        } else {
            FillRect(dc, &rect, brushes.background);
            let checked = send(hwnd, BM_GETCHECK, 0, 0) == BST_CHECKED.0 as isize;
            let state = send(hwnd, BM_GETSTATE, 0, 0) as u32;
            // CBS_UNCHECKED{NORMAL,HOT,PRESSED,DISABLED} = 1..4, CBS_CHECKED… = 5..8.
            let base = if !enabled {
                4
            } else if state & BST_PUSHED != 0 {
                3
            } else if state & BST_HOT != 0 {
                2
            } else {
                1
            };
            let part_state = base + if checked { 4 } else { 0 };
            let theme_data = OpenThemeData(Some(hwnd), w!("Button"));
            let glyph_size = GetThemePartSize(
                theme_data,
                Some(dc),
                BP_CHECKBOX.0,
                part_state,
                None,
                TS_DRAW,
            )
            .unwrap_or(SIZE { cx: 13, cy: 13 });
            let glyph = RECT {
                left: rect.left,
                top: (rect.top + rect.bottom - glyph_size.cy) / 2,
                right: rect.left + glyph_size.cx,
                bottom: (rect.top + rect.bottom - glyph_size.cy) / 2 + glyph_size.cy,
            };
            let _ = DrawThemeBackground(theme_data, dc, BP_CHECKBOX.0, part_state, &glyph, None);
            let _ = CloseThemeData(theme_data);

            let mut label = RECT {
                left: glyph.right + glyph_size.cx / 3,
                ..rect
            };
            let format = DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS;
            DrawTextW(dc, &mut text, &mut label, format);
            const UISF_HIDEFOCUS_BIT: isize = UISF_HIDEFOCUS as isize;
            if GetFocus() == hwnd && send(hwnd, WM_QUERYUISTATE, 0, 0) & UISF_HIDEFOCUS_BIT == 0 {
                let mut focus = label;
                DrawTextW(dc, &mut text, &mut focus, format | DT_CALCRECT);
                let height = focus.bottom - focus.top;
                focus.top = (rect.top + rect.bottom - height) / 2 - 1;
                focus.bottom = focus.top + height + 2;
                focus.left -= 1;
                focus.right = (focus.right + 1).min(rect.right);
                let _ = DrawFocusRect(dc, &focus);
            }
        }
        SelectObject(dc, old_font);
    }
}

impl Drop for Settings {
    fn drop(&mut self) {
        // SAFETY: шрифт створено нами; елементи, що його використовували, уже знищені.
        let _ = unsafe { DeleteObject(self.font.into()) };
    }
}

fn close(hwnd: HWND) {
    // SAFETY: власне вікно; викликається поза `with_settings`.
    let _ = unsafe { DestroyWindow(hwnd) };
}

fn browse(owner: HWND) -> Option<String> {
    let filter: Vec<u16> = tr(
        "Програми (*.exe)\0*.exe\0Усі файли (*.*)\0*.*\0\0",
        "Programs (*.exe)\0*.exe\0All files (*.*)\0*.*\0\0",
    )
    .encode_utf16()
    .collect();
    let title = HSTRING::from(tr("Оберіть програму", "Choose a program"));
    let mut file = [0u16; 1024];
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(file.as_mut_ptr()),
        nMaxFile: file.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    // SAFETY: буфери живуть до кінця виклику; модальний діалог — поза `with_settings`.
    if !unsafe { GetOpenFileNameW(&mut dialog) }.as_bool() {
        return None;
    }
    let len = file.iter().position(|&c| c == 0).unwrap_or(file.len());
    Some(String::from_utf16_lossy(&file[..len]))
}

fn on_command(hwnd: HWND, id: i32, code: u32) {
    match id {
        ID_SAVE => {
            // Enter у полі назви програми додає її до списку, а не зберігає.
            let added = with_settings(|s| {
                // SAFETY: читання фокуса потоку.
                let focus = unsafe { GetFocus() };
                focus == s.exclude_edit && s.add_from_edit()
            });
            if added == Some(true) {
                return;
            }
            let Some(result) = with_settings(Settings::save) else {
                return;
            };
            match result {
                SaveResult::Saved {
                    written,
                    autostart_failed,
                } => {
                    let main = with_settings(|s| s.main).unwrap_or_default();
                    if written {
                        send(main, WM_CONFIG_SAVED, 0, 0);
                    }
                    if autostart_failed {
                        // SAFETY: модальне повідомлення поза `with_settings`.
                        unsafe {
                            MessageBoxW(
                                Some(hwnd),
                                &HSTRING::from(tr(
                                    "Не вдалося змінити автозапуск: немає доступу до реєстру.",
                                    "Could not change autostart: no access to the registry.",
                                )),
                                w!("RevolveSwitch"),
                                MB_OK | MB_ICONWARNING,
                            );
                        }
                    }
                    close(hwnd);
                }
                SaveResult::HotkeyBusy => {}
                SaveResult::Failed(error) => {
                    // SAFETY: модальне повідомлення поза `with_settings`.
                    unsafe {
                        MessageBoxW(
                            Some(hwnd),
                            &HSTRING::from(error),
                            w!("RevolveSwitch"),
                            MB_OK | MB_ICONERROR,
                        );
                    }
                }
            }
        }
        ID_CANCEL => close(hwnd),
        ID_ADD => {
            with_settings(Settings::add_from_edit);
        }
        ID_BROWSE => {
            if let Some(path) = browse(hwnd) {
                with_settings(|s| s.add_exclusion(&path));
            }
        }
        ID_REMOVE => {
            with_settings(Settings::remove_selected);
        }
        ID_EXCLUDE_LIST if code == LBN_SELCHANGE => {
            with_settings(|s| s.update_remove_button());
        }
        ID_OPEN_FILE => open_file(),
        // Тема змінюється одразу, щоб її можна було оцінити до збереження.
        ID_THEME if code == CBN_SELCHANGE => {
            with_settings(|s| s.apply_theme(theme::is_dark(s.selected_theme())));
        }
        _ => {}
    }
}

/// Чи `WM_SETTINGCHANGE` про зміну теми Windows («ImmersiveColorSet»).
fn is_color_set_change(lparam: LPARAM) -> bool {
    if lparam.0 == 0 {
        return false;
    }
    // SAFETY: для WM_SETTINGCHANGE ненульовий lParam — рядок, що закінчується нулем.
    let name = unsafe { PCWSTR(lparam.0 as *const u16).to_string() };
    name.is_ok_and(|name| name == "ImmersiveColorSet")
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as u16 as i16 as i32;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            on_command(hwnd, id, code);
            return LRESULT(0);
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            let dc = HDC(wparam.0 as *mut _);
            let control = HWND(lparam.0 as *mut _);
            if let Some(result) = control_color(message, dc, control) {
                return result;
            }
        }
        WM_ERASEBKGND if DARK.get() => {
            let mut rect = RECT::default();
            // SAFETY: для WM_ERASEBKGND wParam — контекст малювання цього вікна.
            unsafe {
                let _ = GetClientRect(hwnd, &mut rect);
                FillRect(HDC(wparam.0 as *mut _), &rect, brushes().background);
            }
            return LRESULT(1);
        }
        WM_SETTINGCHANGE if is_color_set_change(lparam) => {
            with_settings(|s| s.apply_theme(theme::is_dark(s.selected_theme())));
        }
        WM_DPICHANGED => {
            let dpi = (wparam.0 & 0xFFFF) as u32;
            // SAFETY: для WM_DPICHANGED lParam — вказівник на запропонований RECT.
            let suggested = unsafe { *(lparam.0 as *const RECT) };
            with_settings(|s| s.set_dpi(dpi, suggested));
            return LRESULT(0);
        }
        WM_CLOSE => {
            close(hwnd);
            return LRESULT(0);
        }
        WM_NCDESTROY => {
            // Елементи вже знищені — можна звільнити шрифт і стан.
            WINDOW.set(HWND::default());
            let state = SETTINGS.with(|cell| cell.try_borrow_mut().ok().and_then(|mut s| s.take()));
            if let Some(state) = state {
                // Якщо вікно закрили, поки поле гарячої клавіші було у фокусі.
                send(state.main, WM_SUSPEND_HOTKEY, 0, 0);
            }
        }
        _ => {}
    }
    // SAFETY: стандартна обробка.
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

/// Підклас поля гарячої клавіші: замість друку записує натиснуте поєднання.
unsafe extern "system" fn hotkey_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    match message {
        WM_GETDLGCODE => {
            // Tab, Enter і Esc без Ctrl/Alt/Win залишаємо вікну: перехід, «Зберегти», «Скасувати».
            let pending = lparam.0 as *const MSG;
            // SAFETY: для WM_GETDLGCODE lParam — нуль або вказівник на MSG.
            if let Some(pending) = unsafe { pending.as_ref() }
                && pending.message == WM_KEYDOWN
                && [VK_TAB.0, VK_RETURN.0, VK_ESCAPE.0].contains(&(pending.wParam.0 as u16))
                && current_mods() & !hotkey::MOD_SHIFT == 0
            {
                // SAFETY: стандартна обробка.
                return unsafe { DefSubclassProc(hwnd, message, wparam, lparam) };
            }
            return LRESULT((DLGC_WANTALLKEYS | DLGC_WANTCHARS) as isize);
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            with_settings(|s| s.on_hotkey_key(wparam.0 as u16, lparam));
            return LRESULT(0);
        }
        WM_KEYUP | WM_SYSKEYUP => {
            with_settings(|s| s.on_hotkey_key_up(wparam.0 as u16, lparam));
            return LRESULT(0);
        }
        // Нічого не друкуємо й не вставляємо: поле лише показує поєднання.
        WM_CHAR | WM_SYSCHAR | WM_DEADCHAR | WM_SYSDEADCHAR | WM_PASTE | WM_CUT | WM_CLEAR
        | WM_UNDO | WM_CONTEXTMENU => return LRESULT(0),
        WM_SETFOCUS => {
            with_settings(|s| s.on_hotkey_focus(true));
        }
        WM_KILLFOCUS => {
            with_settings(|s| s.on_hotkey_focus(false));
        }
        WM_NCDESTROY => {
            // SAFETY: знімаємо власний підклас.
            unsafe {
                let _ = RemoveWindowSubclass(hwnd, Some(hotkey_proc), 1);
            }
        }
        _ => {}
    }
    // SAFETY: стандартна обробка.
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

/// Підклас прапорців, рамок груп і кнопок: у темній темі малюємо їх самі
/// (кнопки — лише неактивні).
unsafe extern "system" fn dark_button_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    let dark = DARK.get();
    if dark && message == WM_ENABLE {
        // SAFETY: стандартна обробка, потім перемальовування власного елемента.
        unsafe {
            let result = DefSubclassProc(hwnd, message, wparam, lparam);
            let _ = InvalidateRect(Some(hwnd), None, true);
            return result;
        }
    }
    // SAFETY: перевірка стану власного елемента.
    let custom = dark && !(is_push_button(hwnd) && unsafe { IsWindowEnabled(hwnd) }.as_bool());
    if custom {
        match message {
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                // SAFETY: стандартна пара BeginPaint/EndPaint для власного елемента.
                unsafe {
                    let dc = BeginPaint(hwnd, &mut paint);
                    paint_dark_button(hwnd, dc);
                    let _ = EndPaint(hwnd, &paint);
                }
                return LRESULT(0);
            }
            WM_PRINTCLIENT => {
                paint_dark_button(hwnd, HDC(wparam.0 as *mut _));
                return LRESULT(0);
            }
            WM_ERASEBKGND => return LRESULT(1),
            // Стан змінюється — стандартна обробка, потім перемальовуємо по-своєму
            // (кнопка може малювати себе й поза WM_PAINT).
            WM_SETTEXT | BM_SETCHECK | BM_SETSTATE | WM_SETFOCUS | WM_KILLFOCUS
            | WM_UPDATEUISTATE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_KEYDOWN | WM_KEYUP
            | WM_MOUSEMOVE | WM_MOUSELEAVE => {
                // SAFETY: стандартна обробка, потім перемальовування власного елемента.
                unsafe {
                    let result = DefSubclassProc(hwnd, message, wparam, lparam);
                    let _ = InvalidateRect(Some(hwnd), None, false);
                    return result;
                }
            }
            _ => {}
        }
    }
    if message == WM_NCDESTROY {
        // SAFETY: знімаємо власний підклас.
        unsafe {
            let _ = RemoveWindowSubclass(hwnd, Some(dark_button_proc), 2);
        }
    }
    // SAFETY: стандартна обробка.
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

/// Підклас списку: у темній темі перемальовує рамку `WS_EX_CLIENTEDGE`, яку
/// стандартний список малює системними (світлими) кольорами.
unsafe extern "system" fn dark_frame_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    // SAFETY: стандартна обробка власного елемента.
    let result = unsafe { DefSubclassProc(hwnd, message, wparam, lparam) };
    match message {
        WM_NCPAINT if DARK.get() => paint_dark_frame(hwnd),
        WM_NCDESTROY => {
            // SAFETY: знімаємо власний підклас.
            unsafe {
                let _ = RemoveWindowSubclass(hwnd, Some(dark_frame_proc), 3);
            }
        }
        _ => {}
    }
    result
}

/// Малює рамку елемента поверх стандартної: зовнішня лінія — колір рамки, решта
/// товщини — тло поля.
fn paint_dark_frame(hwnd: HWND) {
    let brushes = brushes();
    // SAFETY: контекст усього вікна елемента; звільняється тут же.
    unsafe {
        let mut window = RECT::default();
        let mut client = RECT::default();
        let _ = GetWindowRect(hwnd, &mut window);
        let _ = GetClientRect(hwnd, &mut client);
        let mut origin = POINT::default();
        let _ = ClientToScreen(hwnd, &mut origin);
        // Товщина рамки = відступ клієнтської області від краю вікна.
        let thickness = (origin.x - window.left).clamp(0, 4);
        let dc = GetWindowDC(Some(hwnd));
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: window.right - window.left,
            bottom: window.bottom - window.top,
        };
        for i in 0..thickness {
            let brush = if i == 0 {
                brushes.border
            } else {
                brushes.field
            };
            FrameRect(dc, &rect, brush);
            rect.left += 1;
            rect.top += 1;
            rect.right -= 1;
            rect.bottom -= 1;
        }
        ReleaseDC(Some(hwnd), dc);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exe_names() {
        assert_eq!(exe_name("game.exe").as_deref(), Some("game.exe"));
        assert_eq!(exe_name("  Game ").as_deref(), Some("Game.exe"));
        assert_eq!(
            exe_name(r#""C:\Program Files\App\app.EXE""#).as_deref(),
            Some("app.EXE")
        );
        assert_eq!(exe_name("C:/Tools/mstsc").as_deref(), Some("mstsc.exe"));
        assert_eq!(exe_name("   "), None);
        assert_eq!(exe_name("a*b.exe"), None);
        assert_eq!(exe_name(r"C:\Tools\"), None);
    }

    #[test]
    fn sentences() {
        assert_eq!(sentence("гаряча клавіша"), "Гаряча клавіша");
        assert_eq!(sentence(""), "");
    }
}
