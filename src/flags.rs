//! Прапори країн для значка мови в треї. Малюються кодом зі смуг, хрестів і кіл —
//! без файлів зображень і шрифтів (у Windows немає кольорових емодзі прапорів).
//!
//! Прапор розтягується на квадратний значок, дрібні деталі (герби, зірки) опущено:
//! на 16–32 пікселях їх однаково не видно. Чиста логіка — покрита тестами.

/// Кольори у форматі 0xRRGGBB.
const WHITE: u32 = 0xFFFFFF;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Flag {
    /// Горизонтальні смуги згори донизу: (відносна товщина, колір).
    Bands(&'static [(u8, u32)]),
    /// Вертикальні смуги зліва направо: (відносна ширина, колір).
    Columns(&'static [(u8, u32)]),
    /// Скандинавський хрест, зсунутий до древка; можливий вужчий внутрішній хрест.
    Nordic {
        field: u32,
        cross: u32,
        inner: Option<u32>,
    },
    /// Прямий хрест у центрі: товщина й половина довжини рамен (0.5 — до країв).
    Cross {
        field: u32,
        cross: u32,
        width: f32,
        arm: f32,
    },
    /// Коло в центрі.
    Disc {
        field: u32,
        disc: u32,
        radius: f32,
    },
    Usa,
    UnitedKingdom,
    Greece,
    Czechia,
    Turkey,
    Israel,
    India,
    Canada,
}

/// Прапор за кодом країни ISO 3166 (`UA`, `US`…). `None` — прапора немає в таблиці.
pub fn for_region(code: &str) -> Option<Flag> {
    let code = code.to_ascii_uppercase();
    FLAGS
        .iter()
        .find(|(region, _)| *region == code)
        .map(|&(_, flag)| flag)
}

const fn equal3(a: u32, b: u32, c: u32) -> [(u8, u32); 3] {
    [(1, a), (1, b), (1, c)]
}

const FLAGS: &[(&str, Flag)] = &[
    ("UA", Flag::Bands(&[(1, 0x0057B7), (1, 0xFFD700)])),
    ("US", Flag::Usa),
    ("GB", Flag::UnitedKingdom),
    ("PL", Flag::Bands(&[(1, WHITE), (1, 0xDC143C)])),
    ("DE", Flag::Bands(&equal3(0x000000, 0xDD0000, 0xFFCE00))),
    ("FR", Flag::Columns(&equal3(0x002395, WHITE, 0xED2939))),
    ("IT", Flag::Columns(&equal3(0x009246, WHITE, 0xCE2B37))),
    (
        "ES",
        Flag::Bands(&[(1, 0xAA151B), (2, 0xF1BF00), (1, 0xAA151B)]),
    ),
    ("PT", Flag::Columns(&[(2, 0x006600), (3, 0xFF0000)])),
    ("NL", Flag::Bands(&equal3(0xAE1C28, WHITE, 0x21468B))),
    ("BE", Flag::Columns(&equal3(0x000000, 0xFDDA24, 0xEF3340))),
    ("LU", Flag::Bands(&equal3(0xEA141D, WHITE, 0x51ADDA))),
    ("AT", Flag::Bands(&equal3(0xC8102E, WHITE, 0xC8102E))),
    (
        "CH",
        Flag::Cross {
            field: 0xDA291C,
            cross: WHITE,
            width: 0.2,
            arm: 0.3,
        },
    ),
    ("CZ", Flag::Czechia),
    ("SK", Flag::Bands(&equal3(WHITE, 0x0B4EA2, 0xEE1C25))),
    ("HU", Flag::Bands(&equal3(0xCE2939, WHITE, 0x477050))),
    ("RO", Flag::Columns(&equal3(0x002B7F, 0xFCD116, 0xCE1126))),
    ("BG", Flag::Bands(&equal3(WHITE, 0x00966E, 0xD62612))),
    ("MD", Flag::Columns(&equal3(0x0046AE, 0xFFD200, 0xCC092F))),
    ("HR", Flag::Bands(&equal3(0xFF0000, WHITE, 0x171796))),
    ("RS", Flag::Bands(&equal3(0xC6363C, 0x0C4076, WHITE))),
    ("SI", Flag::Bands(&equal3(WHITE, 0x005DA4, 0xED1C24))),
    ("GR", Flag::Greece),
    ("LT", Flag::Bands(&equal3(0xFDB913, 0x006A44, 0xC1272D))),
    (
        "LV",
        Flag::Bands(&[(2, 0x9E3039), (1, WHITE), (2, 0x9E3039)]),
    ),
    ("EE", Flag::Bands(&equal3(0x0072CE, 0x000000, WHITE))),
    (
        "FI",
        Flag::Nordic {
            field: WHITE,
            cross: 0x002F6C,
            inner: None,
        },
    ),
    (
        "SE",
        Flag::Nordic {
            field: 0x006AA7,
            cross: 0xFECC02,
            inner: None,
        },
    ),
    (
        "NO",
        Flag::Nordic {
            field: 0xBA0C2F,
            cross: WHITE,
            inner: Some(0x00205B),
        },
    ),
    (
        "DK",
        Flag::Nordic {
            field: 0xC8102E,
            cross: WHITE,
            inner: None,
        },
    ),
    (
        "IS",
        Flag::Nordic {
            field: 0x02529C,
            cross: WHITE,
            inner: Some(0xDC1E35),
        },
    ),
    ("IE", Flag::Columns(&equal3(0x169B62, WHITE, 0xFF883E))),
    ("RU", Flag::Bands(&equal3(WHITE, 0x0039A6, 0xD52B1E))),
    ("BY", Flag::Bands(&[(2, 0xC8313E), (1, 0x4AA657)])),
    (
        "KZ",
        Flag::Disc {
            field: 0x00AFCA,
            disc: 0xFEC50C,
            radius: 0.2,
        },
    ),
    (
        "GE",
        Flag::Cross {
            field: WHITE,
            cross: 0xFF0000,
            width: 0.2,
            arm: 0.5,
        },
    ),
    ("AM", Flag::Bands(&equal3(0xD90012, 0x0033A0, 0xF2A800))),
    ("AZ", Flag::Bands(&equal3(0x0092BC, 0xE4002B, 0x00AF66))),
    ("TR", Flag::Turkey),
    ("IL", Flag::Israel),
    ("IN", Flag::India),
    (
        "JP",
        Flag::Disc {
            field: WHITE,
            disc: 0xBC002D,
            radius: 0.3,
        },
    ),
    ("CA", Flag::Canada),
    ("MX", Flag::Columns(&equal3(0x006847, WHITE, 0xCE1126))),
];

/// Колір смуги, у яку потрапляє координата `t` (0..1), за відносними товщинами.
fn stripe(stripes: &[(u8, u32)], t: f32) -> u32 {
    let total: u32 = stripes.iter().map(|&(w, _)| w as u32).sum();
    let mut edge = 0.0;
    for &(weight, color) in stripes {
        edge += weight as f32 / total as f32;
        if t < edge {
            return color;
        }
    }
    stripes.last().map_or(WHITE, |&(_, color)| color)
}

fn distance(u: f32, v: f32, cx: f32, cy: f32) -> f32 {
    ((u - cx).powi(2) + (v - cy).powi(2)).sqrt()
}

impl Flag {
    /// Колір у точці (u, v): u — зліва направо, v — згори донизу, обидві в 0..1.
    pub fn color_at(self, u: f32, v: f32) -> u32 {
        match self {
            Flag::Bands(bands) => stripe(bands, v),
            Flag::Columns(columns) => stripe(columns, u),
            Flag::Nordic {
                field,
                cross,
                inner,
            } => {
                let in_cross = |half_u: f32, half_v: f32| {
                    (u - 0.36).abs() < half_u || (v - 0.5).abs() < half_v
                };
                match inner {
                    Some(inner) if in_cross(0.04, 0.05) => inner,
                    _ if in_cross(0.08, 0.1) => cross,
                    _ => field,
                }
            }
            Flag::Cross {
                field,
                cross,
                width,
                arm,
            } => {
                let (du, dv) = ((u - 0.5).abs(), (v - 0.5).abs());
                let half = width / 2.0;
                if (du < half && dv < arm) || (dv < half && du < arm) {
                    cross
                } else {
                    field
                }
            }
            Flag::Disc {
                field,
                disc,
                radius,
            } => {
                if distance(u, v, 0.5, 0.5) < radius {
                    disc
                } else {
                    field
                }
            }
            Flag::Usa => {
                if u < 0.45 && v < 7.0 / 13.0 {
                    0x3C3B6E
                } else if ((v * 13.0) as u32).is_multiple_of(2) {
                    0xB22234
                } else {
                    WHITE
                }
            }
            Flag::UnitedKingdom => {
                let (du, dv) = ((u - 0.5).abs(), (v - 0.5).abs());
                let diagonal = (u - v).abs().min((u + v - 1.0).abs());
                if du < 0.09 || dv < 0.09 {
                    0xC8102E
                } else if du < 0.16 || dv < 0.16 {
                    WHITE
                } else if diagonal < 0.05 {
                    0xC8102E
                } else if diagonal < 0.11 {
                    WHITE
                } else {
                    0x012169
                }
            }
            Flag::Greece => {
                const BLUE: u32 = 0x0D5EAF;
                if u < 0.42 && v < 5.0 / 9.0 {
                    if (u - 0.21).abs() < 0.05 || (v - 5.0 / 18.0).abs() < 0.06 {
                        WHITE
                    } else {
                        BLUE
                    }
                } else if ((v * 9.0) as u32).is_multiple_of(2) {
                    BLUE
                } else {
                    WHITE
                }
            }
            Flag::Czechia => {
                if u < 0.5 * (1.0 - (2.0 * v - 1.0).abs()) {
                    0x11457E
                } else if v < 0.5 {
                    WHITE
                } else {
                    0xD7141A
                }
            }
            Flag::Turkey => {
                // Півмісяць: біле коло, частково закрите червоним.
                if distance(u, v, 0.42, 0.5) < 0.25 && distance(u, v, 0.48, 0.5) >= 0.2 {
                    WHITE
                } else {
                    0xE30A17
                }
            }
            Flag::Israel => {
                const BLUE: u32 = 0x0038B8;
                let ring = (distance(u, v, 0.5, 0.5) - 0.15).abs() < 0.03;
                if (0.1..0.22).contains(&v) || (0.78..0.9).contains(&v) || ring {
                    BLUE
                } else {
                    WHITE
                }
            }
            Flag::India => {
                if (distance(u, v, 0.5, 0.5) - 0.11).abs() < 0.025 {
                    0x000080
                } else {
                    stripe(&equal3(0xFF9933, WHITE, 0x138808), v)
                }
            }
            Flag::Canada => {
                const RED: u32 = 0xD80621;
                let leaf = (u - 0.5).abs() + (v - 0.5).abs() < 0.16;
                if !(0.25..0.75).contains(&u) || leaf {
                    RED
                } else {
                    WHITE
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_is_case_insensitive() {
        assert!(for_region("ua").is_some());
        assert_eq!(for_region("UA"), for_region("ua"));
        assert_eq!(for_region("XX"), None);
        assert_eq!(for_region(""), None);
    }

    #[test]
    fn regions_are_unique_and_valid() {
        for (i, (code, _)) in FLAGS.iter().enumerate() {
            assert_eq!(code.len(), 2, "{code}");
            assert!(code.chars().all(|c| c.is_ascii_uppercase()), "{code}");
            assert!(
                FLAGS[..i].iter().all(|(other, _)| other != code),
                "дубль {code}"
            );
        }
    }

    #[test]
    fn stripes() {
        let ua = for_region("UA").unwrap();
        assert_eq!(ua.color_at(0.5, 0.2), 0x0057B7);
        assert_eq!(ua.color_at(0.5, 0.8), 0xFFD700);
        let fr = for_region("FR").unwrap();
        assert_eq!(fr.color_at(0.1, 0.5), 0x002395);
        assert_eq!(fr.color_at(0.5, 0.5), WHITE);
        assert_eq!(fr.color_at(0.9, 0.5), 0xED2939);
        // Нерівні смуги: Іспанія 1:2:1.
        let es = for_region("ES").unwrap();
        assert_eq!(es.color_at(0.5, 0.2), 0xAA151B);
        assert_eq!(es.color_at(0.5, 0.3), 0xF1BF00);
        // Край прапора не виходить за останню смугу.
        assert_eq!(ua.color_at(0.5, 1.0), 0xFFD700);
    }

    #[test]
    fn shapes() {
        let se = for_region("SE").unwrap();
        assert_eq!(se.color_at(0.36, 0.1), 0xFECC02); // вертикальне рамено хреста
        assert_eq!(se.color_at(0.9, 0.5), 0xFECC02); // горизонтальне
        assert_eq!(se.color_at(0.1, 0.1), 0x006AA7);
        let no = for_region("NO").unwrap();
        assert_eq!(no.color_at(0.36, 0.5), 0x00205B);
        assert_eq!(no.color_at(0.43, 0.2), WHITE);

        let us = for_region("US").unwrap();
        assert_eq!(us.color_at(0.1, 0.1), 0x3C3B6E);
        assert_eq!(us.color_at(0.9, 0.01), 0xB22234);
        assert_eq!(us.color_at(0.9, 1.5 / 13.0), WHITE);

        let gb = for_region("GB").unwrap();
        assert_eq!(gb.color_at(0.5, 0.5), 0xC8102E);
        assert_eq!(gb.color_at(0.3, 0.3), 0xC8102E); // діагональ
        assert_eq!(gb.color_at(0.3, 0.05), 0x012169);

        let ch = for_region("CH").unwrap();
        assert_eq!(ch.color_at(0.5, 0.5), WHITE);
        assert_eq!(ch.color_at(0.5, 0.05), 0xDA291C); // рамено не до краю

        let jp = for_region("JP").unwrap();
        assert_eq!(jp.color_at(0.5, 0.5), 0xBC002D);
        assert_eq!(jp.color_at(0.05, 0.05), WHITE);

        let cz = for_region("CZ").unwrap();
        assert_eq!(cz.color_at(0.1, 0.5), 0x11457E);
        assert_eq!(cz.color_at(0.9, 0.2), WHITE);
        assert_eq!(cz.color_at(0.9, 0.8), 0xD7141A);

        let tr = for_region("TR").unwrap();
        assert_eq!(tr.color_at(0.2, 0.5), WHITE); // півмісяць
        assert_eq!(tr.color_at(0.5, 0.5), 0xE30A17); // його «виріз»
    }
}
