# RevolveSwitch

**English** · [Українська](README.uk.md)

Fast keyboard layout switcher and wrong-layout text fixer for Windows 11 (`ghbdsn` → `привіт`).

> **Status:** alpha (2.0, rewritten from AutoIt in Rust). The old version 1.0 was written in AutoIt.

## Install

[**Get it from the Microsoft Store**](https://apps.microsoft.com/detail/9N8HWSW21TJ6) — the package is signed by Microsoft, so there are no SmartScreen warnings, and it updates automatically. Or build it yourself (see Building below).

## Features

- [x] Converts the selected text to another layout with a hotkey (**Pause** by default)
- [x] If nothing is selected, the word before the cursor is converted
- [x] Pressing the hotkey again converts the text back — all of it, even a selected phrase
- [x] After conversion the layout is switched to the right one
- [x] Current language icon in the tray (EN / UA / …) on a country flag background, crisp at any scale. Flags (≈ 45 countries) are drawn in code, with no image files; other languages get a colored square
- [x] Any installed layouts (EN / UK / PL / DE …), no hardcoded codes
- [x] Clipboard contents are saved and restored after conversion
- [x] Settings window: record a hotkey by pressing it, autostart, language labels, excluded programs
- [x] Settings are stored in TOML and reloaded automatically
- [x] Interface in English or Ukrainian (same as Windows by default)
- [x] Light and dark theme for the settings window and the tray menu (same as Windows by default)
- [x] Single-key hotkeys: a tap of Ctrl or Shift (e.g. **Right Ctrl**) or a double tap (**Double Shift**)
- [x] A just-typed word is converted without copying and without touching the clipboard
- [x] Signed package in the Microsoft Store
- [ ] Signed exe releases on GitHub

No DLL injection, no network. The keyboard hook remembers only the last typed word, and only in memory: keystrokes are never written to disk, and nothing is remembered in password fields. Exe ≈ 0.8 MB, ≈ 11 MB of memory. Details: [privacy policy](PRIVACY.md).

## Usage

1. Run `revolve-switch.exe` — a language icon appears in the tray. Windows 11 puts new icons into the hidden part of the tray: drag it onto the taskbar or turn it on in *Settings → Personalization → Taskbar → Other system tray icons*.
2. Typed `ghbdsn` instead of `привіт`? Press **Pause**: the last word is fixed and the layout is switched. To fix several words, select them first.
3. Icon menu (right click): settings, autostart, exit. Double click opens the settings.

### Settings

The settings window opens from the icon menu or by double-clicking the icon:

- **Hotkey** — click the field and press the combination you want. Letters, Space, Enter and the like are accepted only with Ctrl, Alt or Win so they do not get in the way of typing; F1–F24, Pause and Scroll Lock work without modifiers too. A combination taken by another program is not saved.
  You can also just tap Ctrl or Shift (press and release with no other keys) — this records, e.g., `Right Ctrl`; two taps in a row give `Double Right Ctrl`. Alt and Win alone cannot be assigned: Windows opens menus with them.
- **General** — autostart, interface language (same as Windows, Українська, English) and theme (same as Windows, light, dark). The theme changes right away, even before saving; "same as Windows" follows *Personalization → Colors → Choose your default app mode*.
- **Tray language icon** — a country flag as the background (or a colored square) and a custom label for each language (up to 3 characters; an empty field means the default label).
- **Do not work in these programs** — an exe file name or "Browse…".

Everything is stored in `%APPDATA%\RevolveSwitch\config.toml` ("Open as text" in the settings window). You can also edit it by hand — changes apply as soon as the file is saved. The Store package keeps the file in its own folder under `%LOCALAPPDATA%\Packages` and copies your existing settings on the first run.

```toml
convert_hotkey = "Pause"          # or "Ctrl+Shift+X", "Alt+F12", "Right Ctrl", "Double Shift"
exclude = ["mstsc.exe"]           # programs where RevolveSwitch does nothing
flag_icons = true                 # country flag as the language icon background
language = "auto"                 # interface language: "auto", "uk" or "en"
theme = "auto"                    # theme: "auto", "light" or "dark"

[labels]                          # custom icon labels: language code (hex) = text
"0409" = "EN"
```

### Limitations

- Windows does not let a program without administrator rights change text in windows running as administrator (Task Manager, an admin terminal) — RevolveSwitch tells you about it.
- A just-typed word is fixed by erasing it (Backspace) and typing it again. The word is forgotten after Enter, Tab, arrow keys, a mouse click, Ctrl/Alt/Win combinations and switching to another window; then, as with selected text, copying via Ctrl+Insert is used, and long (over 80 characters) or multi-line text is pasted via Shift+Insert.
- Text is typed one character at a time with a short pause (≈ 12 ms per character), as in version 1.0: otherwise some programs (Windows 11 Notepad) lose Backspaces or replace characters.
- If a program completes the word by itself (browser address bar autocomplete, autocorrect), erasing may hit an extra character — in that case select the word before converting.
- Password fields are recognized only in regular Win32 programs; in browsers a word from a password field also stays in memory until Enter or a click.

## Building

You need:

1. **Visual Studio 2022+** or **Build Tools for Visual Studio** with the *Desktop development with C++* workload (the MSVC linker and the Windows SDK).
2. **Rust** via rustup:

   ```powershell
   winget install --id Rustlang.Rustup -e
   ```

   Restart the terminal after installing. The required compiler version and components are set in [`rust-toolchain.toml`](rust-toolchain.toml) and are installed automatically.

Build and run:

```powershell
cargo run                # debug, with a console for the log
cargo build --release    # target\release\revolve-switch.exe without a console
```

The program icon is drawn in code too ([`src/app_icon.rs`](src/app_icon.rs)): `build.rs` creates the `.ico` at build time and embeds it in the exe, so the repository has no image files.

### Microsoft Store package

The script builds an unsigned MSIX package in `target\msix` (the Store signs it itself). The identity values come from Partner Center; texts for the submission forms are in [`packaging/store-listing.md`](packaging/store-listing.md).

```powershell
.\packaging\build-msix.ps1             # the package for the Store
.\packaging\build-msix.ps1 -Register   # install the unpacked package (Developer Mode required)
```

### Smart App Control

If **Smart App Control** is on in Windows 11, it may block unsigned locally built exe files (both the program itself and cargo's intermediate build scripts). Options: test in Windows Sandbox / a virtual machine, or use signed releases.

## License

[MIT](LICENSE)
