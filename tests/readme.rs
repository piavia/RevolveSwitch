//! README є двома мовами: `README.md` (англійською, його показує GitHub) і
//! `README.uk.md` (українською). Тест не дає їм розійтися: у перекладах має бути
//! однакова структура (заголовки, пункти списків, позначки `[x]`/`[ ]`, блоки коду),
//! ті самі посилання, ті самі фрагменти `коду` в тексті й той самий код у блоках
//! (без коментарів — їх перекладають).

use std::path::Path;

#[derive(Debug, Default, PartialEq)]
struct Skeleton {
    /// Будова документа: рядок на кожен структурний елемент.
    structure: Vec<String>,
    /// Цілі посилань (крім перемикача мов).
    links: Vec<String>,
    /// Фрагменти `коду` поза блоками коду.
    inline_code: Vec<String>,
    /// Рядки блоків коду без коментарів.
    code: Vec<String>,
}

fn read(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(name);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .replace("\r\n", "\n")
}

/// Код без коментаря (`# …` у TOML і PowerShell).
fn strip_comment(line: &str) -> &str {
    let code = match line.find(" #") {
        Some(i) => &line[..i],
        None if line.trim_start().starts_with('#') => "",
        None => line,
    };
    code.trim_end()
}

fn skeleton(text: &str) -> Skeleton {
    let mut result = Skeleton::default();
    let mut in_code = false;
    for line in text.lines() {
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        if trimmed.starts_with("```") {
            result.structure.push(format!("{indent} {trimmed}"));
            in_code = !in_code;
            continue;
        }
        if in_code {
            result.code.push(strip_comment(line).to_owned());
            continue;
        }
        let kind = if trimmed.starts_with('#') {
            Some(trimmed.split(' ').next().unwrap_or("").to_owned())
        } else if let Some(rest) = trimmed.strip_prefix("- ") {
            Some(if rest.starts_with("[x]") {
                "- [x]".to_owned()
            } else if rest.starts_with("[ ]") {
                "- [ ]".to_owned()
            } else {
                "-".to_owned()
            })
        } else if trimmed.starts_with('>') {
            Some(">".to_owned())
        } else {
            trimmed
                .split_once(". ")
                .filter(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
                .map(|(n, _)| format!("{n}."))
        };
        if let Some(kind) = kind {
            result.structure.push(format!("{indent} {kind}"));
        }

        for (i, part) in line.split('`').enumerate() {
            if i % 2 == 1 {
                result.inline_code.push(part.to_owned());
            }
        }
        for part in line.split("](").skip(1) {
            let target = part.split(')').next().unwrap_or("");
            if !target.starts_with("README") {
                result.links.push(target.to_owned());
            }
        }
    }
    result
}

#[test]
fn readme_translations_match() {
    let en = skeleton(&read("README.md"));
    let uk = skeleton(&read("README.uk.md"));
    assert!(!en.structure.is_empty());
    assert_eq!(
        en.structure, uk.structure,
        "README.md і README.uk.md мають різну будову"
    );
    assert_eq!(en.links, uk.links, "різні посилання");
    assert_eq!(en.inline_code, uk.inline_code, "різні фрагменти `коду`");
    assert_eq!(en.code, uk.code, "різний код у блоках");
}

#[test]
fn readmes_link_to_each_other() {
    assert!(read("README.md").contains("](README.uk.md)"));
    assert!(read("README.uk.md").contains("](README.md)"));
}
