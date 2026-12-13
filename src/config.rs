//! Налаштування: `%APPDATA%\RevolveSwitch\config.toml`, у пакеті зі Store —
//! `%LOCALAPPDATA%\Packages\<сімейство>\LocalState\config.toml`.

use crate::i18n::tr;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::SystemTime;

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    pub convert_hotkey: String,
    pub exclude: Vec<String>,
    pub labels: BTreeMap<String, String>,
    /// Прапор країни як тло значка мови в треї (інакше — кольоровий квадрат).
    pub flag_icons: bool,
    /// Мова інтерфейсу.
    pub language: Language,
    /// Тема вікна налаштувань і меню трею.
    pub theme: Theme,
}

/// Мова інтерфейсу: як у Windows (українська, якщо Windows українською, інакше
/// англійська) або задана явно.
#[derive(Debug, Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Auto,
    Uk,
    En,
}

impl Language {
    pub const ALL: [Language; 3] = [Language::Auto, Language::Uk, Language::En];

    pub fn key(self) -> &'static str {
        match self {
            Language::Auto => "auto",
            Language::Uk => "uk",
            Language::En => "en",
        }
    }
}

/// Тема: як у Windows (параметр «Режим програм»), світла або темна.
#[derive(Debug, Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Auto,
    Light,
    Dark,
}

impl Theme {
    pub const ALL: [Theme; 3] = [Theme::Auto, Theme::Light, Theme::Dark];

    pub fn key(self) -> &'static str {
        match self {
            Theme::Auto => "auto",
            Theme::Light => "light",
            Theme::Dark => "dark",
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Config {
            convert_hotkey: "Pause".into(),
            exclude: Vec::new(),
            labels: BTreeMap::new(),
            flag_icons: true,
            language: Language::Auto,
            theme: Theme::Auto,
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|e| e.to_string())
    }

    /// Підпис для мови `lang` з налаштувань, якщо заданий.
    pub fn label_for(&self, lang: u16) -> Option<&str> {
        self.labels
            .iter()
            .find(|(k, _)| u16::from_str_radix(k.trim_start_matches("0x"), 16).ok() == Some(lang))
            .map(|(_, v)| v.as_str())
    }

    /// Задає підпис для мови `lang` (`None` — повернути стандартний).
    pub fn set_label(&mut self, lang: u16, label: Option<&str>) {
        self.labels
            .retain(|k, _| u16::from_str_radix(k.trim_start_matches("0x"), 16).ok() != Some(lang));
        if let Some(label) = label {
            self.labels.insert(format!("{lang:04X}"), label.to_owned());
        }
    }

    pub fn is_excluded(&self, exe_name: &str) -> bool {
        self.exclude
            .iter()
            .any(|e| e.eq_ignore_ascii_case(exe_name))
    }
}

fn folder(variable: &str) -> PathBuf {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Файл звичайної (не з пакета) версії.
fn roaming_path() -> PathBuf {
    folder("APPDATA").join("RevolveSwitch").join("config.toml")
}

pub fn path() -> PathBuf {
    // Нові файли, які пакет пише в `%APPDATA%`, Windows ховає в приватну папку:
    // Блокнот («Відкрити як текст») їх там не знайшов би. `LocalState` видно всім.
    match crate::package::family_name() {
        Some(family) => folder("LOCALAPPDATA")
            .join("Packages")
            .join(family)
            .join("LocalState")
            .join("config.toml"),
        None => roaming_path(),
    }
}

pub fn modified() -> Option<SystemTime> {
    std::fs::metadata(path()).and_then(|m| m.modified()).ok()
}

/// Рядок TOML у лапках з екрануванням.
fn quote(text: &str) -> String {
    toml::Value::String(text.to_owned()).to_string()
}

/// Текст файлу налаштувань з поясненнями (мовою інтерфейсу).
pub fn render(cfg: &Config) -> String {
    let mut lines: Vec<String> = vec![
        tr("# Налаштування RevolveSwitch.", "# RevolveSwitch settings.").into(),
        tr(
            "# Зручніше змінювати їх у вікні «Налаштування» (меню значка в треї).",
            "# It is easier to change them in the Settings window (tray icon menu).",
        )
        .into(),
        tr(
            "# Після збереження файлу зміни застосовуються автоматично.",
            "# Changes are applied automatically once the file is saved.",
        )
        .into(),
        String::new(),
        tr(
            "# Гаряча клавіша: конвертує виділений текст в іншу розкладку,",
            "# Hotkey: converts the selected text to another layout,",
        )
        .into(),
        tr(
            "# а якщо нічого не виділено — останнє слово перед курсором.",
            "# or the last word before the cursor if nothing is selected.",
        )
        .into(),
        tr(
            r#"# Приклади: "Pause", "Ctrl+Shift+X", "Alt+F12", "Win+Shift+Z""#,
            r#"# Examples: "Pause", "Ctrl+Shift+X", "Alt+F12", "Win+Shift+Z""#,
        )
        .into(),
        tr(
            "# Тап модифікатора (натиснути й відпустити без інших клавіш):",
            "# Modifier tap (press and release with no other keys):",
        )
        .into(),
        tr(
            r#"# "Right Ctrl", "Left Shift", "Ctrl", а двічі поспіль — "Double Shift""#,
            r#"# "Right Ctrl", "Left Shift", "Ctrl", or twice in a row — "Double Shift""#,
        )
        .into(),
        format!("convert_hotkey = {}", quote(&cfg.convert_hotkey)),
        String::new(),
        tr(
            "# Мова інтерфейсу: \"auto\" (як у Windows), \"uk\" або \"en\"",
            "# Interface language: \"auto\" (same as Windows), \"uk\" or \"en\"",
        )
        .into(),
        format!("language = {}", quote(cfg.language.key())),
        String::new(),
        tr(
            "# Тема: \"auto\" (як у Windows), \"light\" або \"dark\"",
            "# Theme: \"auto\" (same as Windows), \"light\" or \"dark\"",
        )
        .into(),
        format!("theme = {}", quote(cfg.theme.key())),
        String::new(),
        tr(
            "# Програми, у яких RevolveSwitch нічого не робить (ім'я exe-файлу)",
            "# Programs where RevolveSwitch does nothing (exe file name)",
        )
        .into(),
    ];
    if cfg.exclude.is_empty() {
        lines.push(r#"# exclude = ["mstsc.exe", "game.exe"]"#.into());
    }
    let exclude: Vec<String> = cfg.exclude.iter().map(|e| quote(e)).collect();
    lines.push(format!("exclude = [{}]", exclude.join(", ")));
    lines.push(String::new());
    lines.push(
        tr(
            "# Прапор країни як тло значка мови в треї (false — кольоровий квадрат)",
            "# Country flag as the tray language icon background (false — colored square)",
        )
        .into(),
    );
    lines.push(format!("flag_icons = {}", cfg.flag_icons));
    lines.push(String::new());
    lines.push(
        tr(
            "# Підписи розкладок в іконці трею: код мови (LANGID, hex) = текст",
            "# Layout labels in the tray icon: language code (LANGID, hex) = text",
        )
        .into(),
    );
    lines.push("[labels]".into());
    if cfg.labels.is_empty() {
        lines.push(r#"# "0409" = "EN""#.into());
        lines.push(r#"# "0422" = "UA""#.into());
    }
    for (lang, label) in &cfg.labels {
        lines.push(format!("{} = {}", quote(lang), quote(label)));
    }
    lines.push(String::new());
    lines.join("\n")
}

pub fn save(cfg: &Config) -> std::io::Result<()> {
    let path = path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, render(cfg))
}

/// Читає налаштування; якщо файлу немає — створює його зі стандартними значеннями
/// (пакет зі Store спершу переносить файл звичайної версії, якщо він є).
/// Повертає налаштування та текст помилки, якщо файл не вдалося розібрати.
pub fn load() -> (Config, Option<String>) {
    let path = path();
    match std::fs::read_to_string(&path) {
        Ok(text) => match Config::parse(&text) {
            Ok(cfg) => (cfg, None),
            Err(e) => (Config::default(), Some(e)),
        },
        Err(_) => {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let old = crate::package::family_name()
                .and_then(|_| std::fs::read_to_string(roaming_path()).ok());
            if let Some(text) = old {
                let _ = std::fs::write(&path, &text);
                return match Config::parse(&text) {
                    Ok(cfg) => (cfg, None),
                    Err(e) => (Config::default(), Some(e)),
                };
            }
            let _ = std::fs::write(&path, render(&Config::default()));
            (Config::default(), None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_parses_to_defaults() {
        assert_eq!(
            Config::parse(&render(&Config::default())).unwrap(),
            Config::default()
        );
    }

    #[test]
    fn render_round_trips() {
        let mut cfg = Config {
            convert_hotkey: "Ctrl+\\".into(),
            exclude: vec!["game.exe".into(), "dir \"x\".exe".into()],
            ..Config::default()
        };
        cfg.set_label(0x0422, Some("УКР"));
        cfg.set_label(0x0409, Some("EN'"));
        assert_eq!(Config::parse(&render(&cfg)).unwrap(), cfg);
        cfg.flag_icons = false;
        cfg.language = Language::En;
        cfg.theme = Theme::Dark;
        assert_eq!(Config::parse(&render(&cfg)).unwrap(), cfg);
    }

    #[test]
    fn language_and_theme() {
        let cfg = Config::parse(
            r#"language = "uk"
theme = "light""#,
        )
        .unwrap();
        assert_eq!(cfg.language, Language::Uk);
        assert_eq!(cfg.theme, Theme::Light);
        assert!(Config::parse(r#"theme = "blue""#).is_err());
        assert_eq!(Config::default().language, Language::Auto);
    }

    #[test]
    fn set_label_replaces_any_key_spelling() {
        let mut cfg = Config::parse(
            r#"
            [labels]
            "0x0422" = "UA"
            "0409" = "EN"
            "#,
        )
        .unwrap();
        cfg.set_label(0x0422, Some("УК"));
        assert_eq!(cfg.label_for(0x0422), Some("УК"));
        assert_eq!(cfg.labels.len(), 2);
        cfg.set_label(0x0422, None);
        assert_eq!(cfg.label_for(0x0422), None);
        assert_eq!(cfg.label_for(0x0409), Some("EN"));
    }

    #[test]
    fn labels_and_exclusions() {
        let cfg = Config::parse(
            r#"
            exclude = ["MSTSC.exe"]
            [labels]
            "0422" = "UA"
            "#,
        )
        .unwrap();
        assert_eq!(cfg.convert_hotkey, "Pause");
        assert_eq!(cfg.label_for(0x0422), Some("UA"));
        assert_eq!(cfg.label_for(0x0409), None);
        assert!(cfg.is_excluded("mstsc.exe"));
    }
}
