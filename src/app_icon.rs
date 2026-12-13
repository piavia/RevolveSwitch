//! Значок програми, намальований кодом: темна заокруглена плитка з двома
//! стрілками по колу (синя вгорі, жовта внизу) — «перемикання розкладки».
//!
//! Чистий Rust без залежностей: модуль підключає `build.rs`, який під час збірки
//! записує `.ico` і вбудовує його в exe. Файлу значка в репозиторії немає.

/// Розміри зображень в `.ico`: малі — для трею, заголовків і списків,
/// великі — для Провідника (більші Windows масштабує з 128).
pub const SIZES: [u32; 7] = [16, 20, 24, 32, 48, 64, 128];

/// Підвибірок на піксель по кожній осі (згладжування).
const SUPERSAMPLE: u32 = 8;

const TILE_TOP: u32 = 0x2B3A52;
const TILE_BOTTOM: u32 = 0x1A2333;
const RIM: u32 = 0x40567A;
const BLUE: u32 = 0x4C9BFF;
const YELLOW: u32 = 0xFFD43B;

/// Плитка: відступ від краю, радіус заокруглення й ширина світлої рамки.
const MARGIN: f32 = 0.04;
const CORNER: f32 = 0.21;
const RIM_WIDTH: f32 = 0.035;

/// Кільце стрілок: радіус, товщина, половина ширини й довжина вістря.
const RING: f32 = 0.27;
const STROKE: f32 = 0.125;
const HEAD_HALF: f32 = 0.135;
const HEAD_LENGTH: f32 = 0.15;
/// Верхня дуга (кути за годинниковою стрілкою, вісь y донизу); нижня — повернута на 180°.
const ARC_START: f32 = 200.0;
const ARC_END: f32 = 322.0;

/// Колір точки `(x, y)` у частках сторони (0..1) або `None` поза плиткою.
fn color_at(x: f32, y: f32) -> Option<u32> {
    let edge = rounded_rect(x, y);
    if edge > 0.0 {
        return None;
    }
    let (dx, dy) = (x - 0.5, y - 0.5);
    for (offset, color) in [(0.0, BLUE), (180.0, YELLOW)] {
        if on_arrow(dx, dy, offset) {
            return Some(color);
        }
    }
    if edge > -RIM_WIDTH {
        return Some(RIM);
    }
    Some(mix(TILE_TOP, TILE_BOTTOM, y))
}

/// Відстань зі знаком до межі плитки (від'ємна — всередині).
fn rounded_rect(x: f32, y: f32) -> f32 {
    let half = 0.5 - MARGIN - CORNER;
    let qx = (x - 0.5).abs() - half;
    let qy = (y - 0.5).abs() - half;
    let outside = qx.max(0.0).hypot(qy.max(0.0));
    outside + qx.max(qy).min(0.0) - CORNER
}

/// Чи належить точка (відносно центру) дузі зі стрілкою, повернутій на `offset` градусів.
fn on_arrow(dx: f32, dy: f32, offset: f32) -> bool {
    let start = ARC_START + offset;
    let end = ARC_END + offset;
    let radius = dx.hypot(dy);
    let angle = dy.atan2(dx).to_degrees();
    if (radius - RING).abs() <= STROKE / 2.0 && angle_between(angle, start, end) {
        return true;
    }
    // Вістря: трикутник від кінця дуги вздовж дотичної.
    let (sin, cos) = end.to_radians().sin_cos();
    let base = (RING * cos, RING * sin);
    let outer = (base.0 + HEAD_HALF * cos, base.1 + HEAD_HALF * sin);
    let inner = (base.0 - HEAD_HALF * cos, base.1 - HEAD_HALF * sin);
    let tip = (base.0 - HEAD_LENGTH * sin, base.1 + HEAD_LENGTH * cos);
    in_triangle((dx, dy), outer, tip, inner)
}

/// Чи лежить кут між `start` і `end` (у градусах, за зростанням, з переходом через 360°).
fn angle_between(angle: f32, start: f32, end: f32) -> bool {
    let span = (end - start).rem_euclid(360.0);
    (angle - start).rem_euclid(360.0) <= span
}

fn in_triangle(p: (f32, f32), a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> bool {
    let cross =
        |u: (f32, f32), v: (f32, f32)| (v.0 - u.0) * (p.1 - u.1) - (v.1 - u.1) * (p.0 - u.0);
    let (d1, d2, d3) = (cross(a, b), cross(b, c), cross(c, a));
    let negative = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let positive = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(negative && positive)
}

/// Лінійне змішування двох кольорів RGB: `t` = 0 → `a`, 1 → `b`.
fn mix(a: u32, b: u32, t: f32) -> u32 {
    let channel = |shift: u32| {
        let (ca, cb) = ((a >> shift & 0xFF) as f32, (b >> shift & 0xFF) as f32);
        ((ca + (cb - ca) * t.clamp(0.0, 1.0)).round() as u32) << shift
    };
    channel(16) | channel(8) | channel(0)
}

/// Пікселі значка `size`×`size`: ARGB без попереднього множення на альфу, рядки зверху вниз.
pub fn render(size: u32) -> Vec<u32> {
    let samples = SUPERSAMPLE * SUPERSAMPLE;
    let mut pixels = Vec::with_capacity((size * size) as usize);
    for py in 0..size {
        for px in 0..size {
            let (mut r, mut g, mut b, mut hits) = (0u32, 0u32, 0u32, 0u32);
            for sy in 0..SUPERSAMPLE {
                for sx in 0..SUPERSAMPLE {
                    let x = (px as f32 + (sx as f32 + 0.5) / SUPERSAMPLE as f32) / size as f32;
                    let y = (py as f32 + (sy as f32 + 0.5) / SUPERSAMPLE as f32) / size as f32;
                    if let Some(color) = color_at(x, y) {
                        r += color >> 16 & 0xFF;
                        g += color >> 8 & 0xFF;
                        b += color & 0xFF;
                        hits += 1;
                    }
                }
            }
            pixels.push(if hits == 0 {
                0
            } else {
                let alpha = (hits * 255 + samples / 2) / samples;
                let avg = |sum: u32| (sum + hits / 2) / hits;
                alpha << 24 | avg(r) << 16 | avg(g) << 8 | avg(b)
            });
        }
    }
    pixels
}

/// Файл `.ico` з 32-бітними зображеннями (BMP з альфою) потрібних розмірів.
pub fn ico(sizes: &[u32]) -> Vec<u8> {
    let images: Vec<Vec<u8>> = sizes.iter().map(|&size| dib(size)).collect();
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes()); // зарезервовано
    out.extend_from_slice(&1u16.to_le_bytes()); // тип: значок
    out.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (&size, image) in sizes.iter().zip(&images) {
        let side = if size >= 256 { 0 } else { size as u8 };
        out.extend_from_slice(&[side, side, 0, 0]); // ширина, висота, палітра, зарезервовано
        out.extend_from_slice(&1u16.to_le_bytes()); // площини
        out.extend_from_slice(&32u16.to_le_bytes()); // біт на піксель
        out.extend_from_slice(&(image.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += image.len() as u32;
    }
    for image in images {
        out.extend_from_slice(&image);
    }
    out
}

/// Зображення для `.ico`: BITMAPINFOHEADER (висота подвоєна — колір і маска),
/// пікселі BGRA знизу вгору, далі 1-бітна маска AND (нулі: прозорість задає альфа).
fn dib(size: u32) -> Vec<u8> {
    let pixels = render(size);
    let mask_row = size.div_ceil(32) * 4;
    let mut out = Vec::new();
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(size as i32).to_le_bytes());
    out.extend_from_slice(&(2 * size as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&(size * size * 4 + mask_row * size).to_le_bytes());
    out.extend_from_slice(&[0; 16]); // роздільність і палітра
    for row in pixels.chunks(size as usize).rev() {
        for px in row {
            out.extend_from_slice(&px.to_le_bytes()); // ARGB у little-endian = B, G, R, A
        }
    }
    out.resize(out.len() + (mask_row * size) as usize, 0);
    out
}

/// PNG (RGBA, блоки deflate без стиснення) — логотипи пакета Store.
#[cfg(test)]
fn png(size: u32) -> Vec<u8> {
    // Кожен рядок починається з байта фільтра (0 — без фільтра).
    let mut raw = Vec::new();
    for row in render(size).chunks(size as usize) {
        raw.push(0);
        for px in row {
            let [a, r, g, b] = px.to_be_bytes();
            raw.extend_from_slice(&[r, g, b, a]);
        }
    }
    let mut zlib = vec![0x78, 0x01];
    let blocks = raw.chunks(0xFFFF);
    let last = blocks.len() - 1;
    for (i, block) in blocks.enumerate() {
        let len = block.len() as u16;
        zlib.push(u8::from(i == last));
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(block);
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut header = Vec::new();
    header.extend_from_slice(&size.to_be_bytes());
    header.extend_from_slice(&size.to_be_bytes());
    header.extend_from_slice(&[8, 6, 0, 0, 0]); // 8 біт, RGBA

    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    for (kind, data) in [(b"IHDR", header), (b"IDAT", zlib), (b"IEND", Vec::new())] {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let start = out.len();
        out.extend_from_slice(kind);
        out.extend_from_slice(&data);
        let crc = crc32(&out[start..]);
        out.extend_from_slice(&crc.to_be_bytes());
    }
    out
}

#[cfg(test)]
fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |crc, &byte| {
        (0..8).fold(crc ^ u32::from(byte), |c, _| {
            (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg())
        })
    })
}

#[cfg(test)]
fn adler32(data: &[u8]) -> u32 {
    let (a, b) = data.iter().fold((1u32, 0u32), |(a, b), &byte| {
        let a = (a + u32::from(byte)) % 65521;
        (a, (b + a) % 65521)
    });
    b << 16 | a
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(px: u32) -> u32 {
        px & 0xFF_FFFF
    }

    #[test]
    fn corners_are_transparent_and_body_opaque() {
        let px = render(32);
        assert_eq!(px.len(), 32 * 32);
        for &(x, y) in &[(0, 0), (31, 0), (0, 31), (31, 31)] {
            assert_eq!(px[y * 32 + x] >> 24, 0, "кут ({x}, {y})");
        }
        // Центр кільця — непрозора плитка.
        assert_eq!(px[16 * 32 + 16] >> 24, 255);
    }

    #[test]
    fn arrows_have_their_colors() {
        let size = 64;
        let px = render(size);
        let at = |x: f32, y: f32| {
            px[(y * size as f32) as usize * size as usize + (x * size as f32) as usize]
        };
        // Верх кільця — синя стрілка, низ — жовта.
        assert_eq!(rgb(at(0.5, 0.5 - RING)), BLUE);
        assert_eq!(rgb(at(0.5, 0.5 + RING)), YELLOW);
    }

    #[test]
    fn angles_wrap_around() {
        assert!(angle_between(350.0, 340.0, 20.0));
        assert!(angle_between(-170.0, 180.0, 200.0));
        assert!(!angle_between(90.0, 340.0, 20.0));
    }

    #[test]
    fn ico_directory_matches_images() {
        let data = ico(&SIZES);
        let count = u16::from_le_bytes([data[4], data[5]]) as usize;
        assert_eq!(count, SIZES.len());
        let mut expected = 6 + 16 * count;
        for (i, &size) in SIZES.iter().enumerate() {
            let entry = &data[6 + 16 * i..6 + 16 * (i + 1)];
            assert_eq!(entry[0] as u32, size);
            let len = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
            let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
            assert_eq!(offset, expected);
            let header = &data[offset..offset + 40];
            assert_eq!(
                i32::from_le_bytes(header[8..12].try_into().unwrap()),
                2 * size as i32
            );
            expected += len;
        }
        assert_eq!(expected, data.len());
    }

    #[test]
    fn png_checksums() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
        let data = png(16);
        assert!(data.starts_with(b"\x89PNG"));
        assert!(data.ends_with(&[0xAE, 0x42, 0x60, 0x82])); // CRC порожнього IEND
    }

    /// Логотипи пакета Store (викликає `packaging/build-msix.ps1`).
    #[test]
    #[ignore]
    fn msix_assets() {
        let Some(dir) = std::env::var_os("REVOLVE_MSIX_ASSETS") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        let write = |name: String, size: u32| std::fs::write(dir.join(name), png(size)).unwrap();
        for (name, size) in [
            ("StoreLogo", 50),
            ("Square44x44Logo", 44),
            ("Square150x150Logo", 150),
        ] {
            write(format!("{name}.scale-100.png"), size);
            write(format!("{name}.scale-200.png"), size * 2);
        }
        // Панель задач і «Пуск»: значок без підкладки.
        for size in [16, 24, 32, 48, 256] {
            write(
                format!("Square44x44Logo.targetsize-{size}_altform-unplated.png"),
                size,
            );
        }
    }

    /// Огляд: `REVOLVE_APP_ICON_PREVIEW=шлях.ico cargo test app_icon -- --ignored`.
    #[test]
    #[ignore]
    fn preview_app_icon() {
        if let Some(path) = std::env::var_os("REVOLVE_APP_ICON_PREVIEW") {
            std::fs::write(path, ico(&SIZES)).unwrap();
        }
    }
}
