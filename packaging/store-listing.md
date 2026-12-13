# Microsoft Store submission texts

Тексти для форм Partner Center. Texts for the Partner Center forms.

- **Category:** Utilities & tools
- **Price:** Free
- **Privacy policy URL:** https://github.com/piavia/RevolveSwitch/blob/main/PRIVACY.md

## Description (English)

RevolveSwitch fixes text typed in the wrong keyboard layout: press a hotkey and `ghbdsn` becomes `привіт`, and the layout switches for you.

- Converts the selected text or the last typed word
- Works with any installed layouts
- Shows the current language in the tray with a country flag
- Custom hotkey, including a single or double tap of Ctrl or Shift
- English and Ukrainian interface, light and dark theme
- No network, no telemetry; typed text is never written to disk

The program lives in the notification area. It cannot change text in windows running as administrator.

## Опис (українською)

RevolveSwitch виправляє текст, набраний не в тій розкладці: натисніть гарячу клавішу — і `ghbdsn` стане `привіт`, а розкладка перемкнеться сама.

- Конвертує виділений текст або останнє набране слово
- Працює з будь-якими встановленими розкладками
- Показує поточну мову в треї з прапором країни
- Своя гаряча клавіша, зокрема одиночний чи подвійний тап Ctrl або Shift
- Інтерфейс українською й англійською, світла й темна тема
- Без мережі й телеметрії; набране не записується на диск

Програма живе в області сповіщень. Вона не може змінювати текст у вікнах, запущених від імені адміністратора.

## Restricted capability: runFullTrust

RevolveSwitch is a classic Win32 desktop application (written in Rust) packaged as MSIX. It needs runFullTrust to run as a medium integrity desktop process: it uses a global hotkey and low-level keyboard and mouse hooks to detect the user's hotkey and the last typed word, SendInput to retype that word in another keyboard layout, the clipboard to convert selected text, and a notification area icon.

## Notes for certification

The app has no main window: after launch it shows a language icon in the notification area (possibly among the hidden icons). Right-click it for the menu.

To test: add at least two keyboard layouts (for example English and Ukrainian), type `ghbdsn` in Notepad with the English layout and press Pause. The word turns into `привіт` and the layout switches to Ukrainian. If the keyboard has no Pause key, open Settings from the icon menu and record another hotkey.

The keyboard hook keeps only the last typed word, in memory. The app has no network code and never writes keystrokes to disk. Autostart is off until the user turns it on from the icon menu.
