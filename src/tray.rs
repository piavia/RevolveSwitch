//! Іконка в області сповіщень: значок поточної мови, підказка, сповіщення.

use crate::flags::Flag;
use windows::Win32::Foundation::{COLORREF, HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CLIP_DEFAULT_PRECIS, CreateBitmap,
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CENTER,
    DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject, DrawTextW, FF_SWISS, FW_BOLD,
    GdiFlush, OUT_DEFAULT_PRECIS, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_INFO, NIIF_WARNING, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NOTIFYICON_VERSION_4, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, DestroyIcon, HICON, ICONINFO, SM_CXSMICON,
};
use windows::core::w;

const ICON_ID: u32 = 1;

fn copy_wide(dst: &mut [u16], text: &str) {
    let mut len = 0;
    for unit in text.encode_utf16().take(dst.len() - 1) {
        dst[len] = unit;
        len += 1;
    }
    dst[len] = 0;
}

pub struct Tray {
    hwnd: HWND,
    callback_message: u32,
}

impl Tray {
    pub fn new(hwnd: HWND, callback_message: u32) -> Self {
        Tray {
            hwnd,
            callback_message,
        }
    }

    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: ICON_ID,
            ..Default::default()
        }
    }

    /// Додає іконку (також після перезапуску Провідника).
    pub fn add(&self, icon: HICON, tip: &str) {
        let mut data = self.data();
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        data.uCallbackMessage = self.callback_message;
        data.hIcon = icon;
        copy_wide(&mut data.szTip, tip);
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        // SAFETY: валідна структура NOTIFYICONDATAW.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_ADD, &data);
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
        }
    }

    pub fn update(&self, icon: HICON, tip: &str) {
        let mut data = self.data();
        data.uFlags = NIF_ICON | NIF_TIP | NIF_SHOWTIP;
        data.hIcon = icon;
        copy_wide(&mut data.szTip, tip);
        // SAFETY: валідна структура NOTIFYICONDATAW.
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
    }

    pub fn notify(&self, title: &str, text: &str, warning: bool) {
        let mut data = self.data();
        data.uFlags = NIF_INFO;
        copy_wide(&mut data.szInfoTitle, title);
        copy_wide(&mut data.szInfo, text);
        data.dwInfoFlags = if warning { NIIF_WARNING } else { NIIF_INFO };
        // SAFETY: валідна структура NOTIFYICONDATAW.
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
    }

    pub fn remove(&self) {
        let data = self.data();
        // SAFETY: валідна структура NOTIFYICONDATAW.
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &data) };
    }
}

/// Кольори значка (фон, текст) у форматі 0xRRGGBB.
pub fn colors_for(lang: u16) -> (u32, u32) {
    const PALETTE: [u32; 5] = [0x15803D, 0x7C3AED, 0xC2410C, 0x0E7490, 0xBE123C];
    match lang & 0x3FF {
        0x22 => (0x0057B7, 0xFFD700), // українська
        0x09 => (0x334155, 0xFFFFFF), // англійська
        primary => (PALETTE[primary as usize % PALETTE.len()], 0xFFFFFF),
    }
}

/// Частка пікселя (x, y), що потрапляє в заокруглений квадрат — для згладжених кутів.
fn coverage(x: i32, y: i32, size: i32, radius: f32) -> f32 {
    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
    let max = size as f32 - radius;
    let (cx, cy) = (px.clamp(radius, max), py.clamp(radius, max));
    let distance = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
    (radius + 0.5 - distance).clamp(0.0, 1.0)
}

fn colorref(rgb: u32) -> COLORREF {
    COLORREF(((rgb & 0xFF) << 16) | (rgb & 0xFF00) | ((rgb >> 16) & 0xFF))
}

/// Тло значка мови.
#[derive(Debug, Clone, Copy)]
pub enum Background {
    /// Суцільний колір і колір тексту (0xRRGGBB).
    Solid(u32, u32),
    /// Прапор країни; текст білий з темним контуром.
    Flag(Flag),
}

/// Підвибірки на піксель по кожній осі — для згладжених меж смуг і кіл прапора.
const SUPERSAMPLE: u32 = 4;

/// Середній колір прапора в пікселі (x, y) значка розміром `size`.
fn flag_pixel(flag: Flag, x: i32, y: i32, size: i32) -> u32 {
    let mut sum = [0u32; 3];
    for sy in 0..SUPERSAMPLE {
        for sx in 0..SUPERSAMPLE {
            let u = (x as f32 + (sx as f32 + 0.5) / SUPERSAMPLE as f32) / size as f32;
            let v = (y as f32 + (sy as f32 + 0.5) / SUPERSAMPLE as f32) / size as f32;
            let color = flag.color_at(u, v);
            sum[0] += color >> 16 & 0xFF;
            sum[1] += color >> 8 & 0xFF;
            sum[2] += color & 0xFF;
        }
    }
    let n = SUPERSAMPLE * SUPERSAMPLE;
    ((sum[0] / n) << 16) | ((sum[1] / n) << 8) | (sum[2] / n)
}

/// Затемнює колір на частку `amount` (0..1).
fn darken(color: u32, amount: f32) -> u32 {
    let channel = |shift: u32| {
        let c = (color >> shift & 0xFF) as f32;
        ((c * (1.0 - amount)).round() as u32) << shift
    };
    channel(16) | channel(8) | channel(0)
}

fn bitmap_info(size: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size, // рядки зверху вниз
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Малює значок мови (напр. «UA» на синьому тлі чи на прапорі) потрібного для трею розміру.
pub fn render_badge(label: &str, background: Background) -> Option<HICON> {
    // SAFETY: простий запит метрик.
    let size = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()) }.max(16);
    let argb = render_pixels(label, background, size)?;
    // SAFETY: усі GDI-об'єкти, крім повернутої іконки, звільняються до виходу з функції.
    unsafe {
        let mut bits = std::ptr::null_mut();
        let color =
            CreateDIBSection(None, &bitmap_info(size), DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        std::slice::from_raw_parts_mut(bits as *mut u32, argb.len()).copy_from_slice(&argb);
        // При 32-бітному кольорі з альфою маска не використовується.
        let mask = CreateBitmap(size, size, 1, 1, None);
        let icon = CreateIconIndirect(&ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        })
        .ok();
        let _ = DeleteObject(mask.into());
        let _ = DeleteObject(color.into());
        icon
    }
}

/// Пікселі значка (ARGB, рядки зверху вниз) розміром `size`×`size`.
fn render_pixels(label: &str, background: Background, size: i32) -> Option<Vec<u32>> {
    // SAFETY: усі GDI-об'єкти звільняються до виходу з функції.
    unsafe {
        let dc = CreateCompatibleDC(None);
        let info = bitmap_info(size);
        let mut bits = std::ptr::null_mut();
        let Ok(color) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
        else {
            let _ = DeleteDC(dc);
            return None;
        };
        let old_bitmap = SelectObject(dc, color.into());
        let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (size * size) as usize);

        // 1. Тло: заокруглений квадрат.
        let radius = size as f32 * 0.2;
        let alpha_at = |i: usize| {
            let (x, y) = (i as i32 % size, i as i32 / size);
            (coverage(x, y, size, radius) * 255.0).round() as u32
        };
        let foreground = match background {
            Background::Solid(color, foreground) => {
                for (i, px) in pixels.iter_mut().enumerate() {
                    *px = if alpha_at(i) > 0 {
                        0xFF00_0000 | color
                    } else {
                        0
                    };
                }
                foreground
            }
            Background::Flag(flag) => {
                for (i, px) in pixels.iter_mut().enumerate() {
                    if alpha_at(i) == 0 {
                        *px = 0;
                        continue;
                    }
                    let (x, y) = (i as i32 % size, i as i32 / size);
                    // Тонка темна рамка: білі частини прапора не зливаються зі світлою
                    // панеллю задач.
                    let inner = coverage(x - 1, y - 1, size - 2, (radius - 1.0).max(0.0));
                    let color = darken(flag_pixel(flag, x, y, size), (1.0 - inner) * 0.35);
                    *px = 0xFF00_0000 | color;
                }
                0xFFFFFF
            }
        };

        // 2. Текст.
        // На прапорі — менший підпис, щоб прапор лишався видно.
        let flag = matches!(background, Background::Flag(_));
        let height = match (flag, label.chars().count() <= 2) {
            (false, true) => 0.66,
            (true, true) => 0.54,
            (_, false) => 0.46,
        };
        let font = CreateFontW(
            -((size as f32 * height).round() as i32),
            0,
            0,
            0,
            FW_BOLD.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            FF_SWISS.0 as u32,
            w!("Segoe UI"),
        );
        let old_font = SelectObject(dc, font.into());
        SetBkMode(dc, TRANSPARENT);
        let mut text: Vec<u16> = label.encode_utf16().collect();
        let mut draw_at = |dx: i32, dy: i32| {
            let mut rect = RECT {
                left: dx,
                top: dy,
                right: size + dx,
                bottom: size + dy,
            };
            DrawTextW(
                dc,
                &mut text,
                &mut rect,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        };
        if flag {
            // Темний контур: підпис читається на будь-якому прапорі. На малих розмірах —
            // лише по горизонталі й вертикалі, інакше контур з'їдає літери.
            let outline = ((size + 12) / 24).max(1);
            SetTextColor(dc, colorref(0x101010));
            for dy in -outline..=outline {
                for dx in -outline..=outline {
                    let diagonal = dx != 0 && dy != 0;
                    if (dx, dy) != (0, 0) && !(diagonal && size < 24) {
                        draw_at(dx, dy);
                    }
                }
            }
        }
        SetTextColor(dc, colorref(foreground));
        draw_at(0, 0);
        let _ = GdiFlush();

        // 3. GDI обнуляє альфа-канал там, де малював текст, — відновлюємо прозорість тла.
        for (i, px) in pixels.iter_mut().enumerate() {
            *px = (*px & 0x00FF_FFFF) | (alpha_at(i) << 24);
        }

        let result = pixels.to_vec();
        SelectObject(dc, old_font);
        SelectObject(dc, old_bitmap);
        let _ = DeleteObject(font.into());
        let _ = DeleteObject(color.into());
        let _ = DeleteDC(dc);
        Some(result)
    }
}

pub fn destroy_icon(icon: HICON) {
    // SAFETY: іконка створена нами через CreateIconIndirect.
    let _ = unsafe { DestroyIcon(icon) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flag_pixels_are_smoothed() {
        let ua = crate::flags::for_region("UA").unwrap();
        // Піксель повністю в синій смузі.
        assert_eq!(flag_pixel(ua, 3, 2, 16), 0x0057B7);
        // Розмір 16: межа смуг рівно між пікселями 7 і 8 — обидва без змішування.
        assert_eq!(flag_pixel(ua, 3, 7, 16), 0x0057B7);
        assert_eq!(flag_pixel(ua, 3, 8, 16), 0xFFD700);
        // Непарний розмір: межа (5.5) ділить піксель 5 навпіл — колір змішаний.
        let mixed = flag_pixel(ua, 3, 5, 11);
        assert!(mixed != 0x0057B7 && mixed != 0xFFD700, "{mixed:06X}");
    }

    /// Огляд значків: `REVOLVE_ICON_PREVIEW=шлях.bmp cargo test preview -- --ignored`.
    /// Зберігає сітку значків 16, 24 і 32 пікселі, збільшених у 4 рази, на білому й темному тлі.
    #[test]
    #[ignore]
    fn preview_icons() {
        let Some(path) = std::env::var_os("REVOLVE_ICON_PREVIEW") else {
            return;
        };
        let mut badges: Vec<(&str, Background)> = [
            "UA", "US", "GB", "PL", "DE", "FR", "IT", "ES", "CZ", "SE", "NO", "FI", "CH", "GR",
            "JP", "TR", "IL", "IN", "CA", "LV",
        ]
        .iter()
        .map(|&region| {
            (
                region,
                Background::Flag(crate::flags::for_region(region).unwrap()),
            )
        })
        .collect();
        badges.push(("UA", Background::Solid(0x0057B7, 0xFFD700)));
        badges.push(("EN", Background::Solid(0x334155, 0xFFFFFF)));

        const ZOOM: usize = 4;
        const GAP: usize = 6;
        let sizes = [16usize, 24, 32];
        let cell = 32 * ZOOM + GAP;
        let width = badges.len() * cell + GAP;
        let height = sizes.len() * 2 * cell + GAP;
        let mut canvas = vec![0u32; width * height];
        for (row, &size) in sizes.iter().enumerate() {
            for (dark, backdrop) in [(0usize, 0xF3F3F3u32), (1, 0x202020)] {
                let top = (row * 2 + dark) * cell + GAP;
                for y in top - GAP..top + cell - GAP {
                    canvas[y * width..(y + 1) * width].fill(backdrop);
                }
                for (i, &(label, background)) in badges.iter().enumerate() {
                    let pixels = render_pixels(label, background, size as i32).unwrap();
                    let left = i * cell + GAP;
                    for y in 0..size * ZOOM {
                        for x in 0..size * ZOOM {
                            let px = pixels[(y / ZOOM) * size + x / ZOOM];
                            let a = (px >> 24) as f32 / 255.0;
                            let mix = |shift: u32| {
                                let fg = (px >> shift & 0xFF) as f32;
                                let bg = (backdrop >> shift & 0xFF) as f32;
                                ((fg * a + bg * (1.0 - a)).round() as u32) << shift
                            };
                            canvas[(top + y) * width + left + x] = mix(16) | mix(8) | mix(0);
                        }
                    }
                }
            }
        }
        // 32-бітний BMP, рядки зверху вниз (від'ємна висота).
        let mut bmp = Vec::new();
        let data = (width * height * 4) as u32;
        bmp.extend_from_slice(b"BM");
        bmp.extend_from_slice(&(54 + data).to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&54u32.to_le_bytes());
        bmp.extend_from_slice(&40u32.to_le_bytes());
        bmp.extend_from_slice(&(width as i32).to_le_bytes());
        bmp.extend_from_slice(&(-(height as i32)).to_le_bytes());
        bmp.extend_from_slice(&1u16.to_le_bytes());
        bmp.extend_from_slice(&32u16.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&data.to_le_bytes());
        bmp.extend_from_slice(&[0; 16]);
        for px in canvas {
            bmp.extend_from_slice(&px.to_le_bytes());
        }
        std::fs::write(path, bmp).unwrap();
    }

    #[test]
    fn darken_scales_channels() {
        assert_eq!(darken(0xFFFFFF, 0.0), 0xFFFFFF);
        assert_eq!(darken(0xFF8000, 0.5), 0x804000);
        assert_eq!(darken(0x123456, 1.0), 0x000000);
    }
}
