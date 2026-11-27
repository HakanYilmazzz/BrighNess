//! Tepsi ikonu: Python sürümündeki `create_icon` ile aynı geometri, kendi küçük rasterleştiricisiyle.
//! Dış kitaplık yok: 4x4 süper örnekleme ile kenar yumuşatma.

use std::f64::consts::PI;
use std::ffi::c_void;
use windows::Win32::Foundation::BOOL;
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, GetDC, ReleaseDC, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HGDIOBJ,
};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO};

type Rgb = (f64, f64, f64);

/// Nokta (px,py) ile doğru parçası (a-b) arası uzaklık.
fn dist_to_segment(px: f64, py: f64, ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let (dx, dy) = (bx - ax, by - ay);
    let len2 = dx * dx + dy * dy;
    let t = if len2 == 0.0 { 0.0 } else { (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0) };
    let (cx, cy) = (ax + t * dx, ay + t * dy);
    ((px - cx).powi(2) + (py - cy).powi(2)).sqrt()
}

/// Önceden çarpılmış (premultiplied) "over" birleştirme.
fn over(dst: &mut [f64; 4], src: Rgb, alpha: f64) {
    let inv = 1.0 - alpha;
    dst[0] = src.0 * alpha + dst[0] * inv;
    dst[1] = src.1 * alpha + dst[1] * inv;
    dst[2] = src.2 * alpha + dst[2] * inv;
    dst[3] = alpha + dst[3] * inv;
}

/// Önceden çarpılmış BGRA piksel dizisi (size x size).
pub fn render_bgra(size: u32, brightness: f64, night: bool) -> Vec<u8> {
    const SS: u32 = 4;
    let t = (brightness / 100.0).clamp(0.0, 1.0);
    let sun: Rgb = if night {
        (140.0 / 255.0, 145.0 / 255.0, 155.0 / 255.0)
    } else {
        ((130.0 + 125.0 * t) / 255.0, (130.0 + 49.0 * t) / 255.0, (130.0 - 130.0 * t) / 255.0)
    };
    let black: Rgb = (0.0, 0.0, 0.0);
    let outline_alpha = 130.0 / 255.0;

    let (cx, cy) = (16.0, 16.0);
    let r = 5.5 + 2.5 * t;
    let ray_inner = r + 2.5;
    let ray_outer = ray_inner + 4.0 + 1.5 * t;
    let rays: Vec<(f64, f64, f64, f64)> = (0..6)
        .map(|i| {
            let a = (i as f64 * 60.0).to_radians();
            (
                cx + ray_inner * a.cos(),
                cy + ray_inner * a.sin(),
                cx + ray_outer * a.cos(),
                cy + ray_outer * a.sin(),
            )
        })
        .collect();

    let scale = 32.0 / size as f64;
    let mut out = vec![0u8; (size * size * 4) as usize];

    let half_diag = scale * 0.7072; // piksel yarı köşegeni (32'lik uzayda)

    for py in 0..size {
        for px in 0..size {
            // Piksel merkezine göre hızlı eleme: tamamen boş ya da tamamen gövdenin içinde
            let ccx = (px as f64 + 0.5) * scale - cx;
            let ccy = (py as f64 + 0.5) * scale - cy;
            let dc = (ccx * ccx + ccy * ccy).sqrt();
            let o = ((py * size + px) * 4) as usize;
            if dc - half_diag > ray_outer + 1.4 {
                continue; // saydam (zaten 0)
            }
            // Gövde ve halkanın dışındaysa yalnızca ışınlara değebilir: en yakın ışına dik uzaklık
            if dc - half_diag > r + 0.9 {
                let ang = ccy.atan2(ccx);
                let delta = ang - ((ang / (PI / 3.0)).round()) * (PI / 3.0);
                if dc * delta.sin().abs() - half_diag > 1.3 {
                    continue; // hiçbir ışına değmiyor
                }
            }
            if dc + half_diag <= r {
                out[o] = (sun.2 * 255.0).round() as u8;
                out[o + 1] = (sun.1 * 255.0).round() as u8;
                out[o + 2] = (sun.0 * 255.0).round() as u8;
                out[o + 3] = 255;
                continue;
            }

            let mut acc = [0.0f64; 4];
            for sy in 0..SS {
                for sx in 0..SS {
                    let x = (px as f64 + (sx as f64 + 0.5) / SS as f64) * scale;
                    let y = (py as f64 + (sy as f64 + 0.5) / SS as f64) * scale;
                    let mut s = [0.0f64; 4];
                    let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
                    if d <= r + 0.9 {
                        over(&mut s, black, outline_alpha);
                    }
                    if d <= r {
                        over(&mut s, sun, 1.0);
                    }
                    // Işınlar yalnızca bu halka bandında olabilir; ve her nokta en fazla en yakın ışına yakındır
                    if d >= ray_inner - 1.4 && d <= ray_outer + 1.4 {
                        let ang = (y - cy).atan2(x - cx);
                        let k = ((ang / (PI / 3.0)).round() as i32).rem_euclid(6) as usize;
                        let (ax, ay, bx, by) = rays[k];
                        let dd = dist_to_segment(x, y, ax, ay, bx, by);
                        if dd <= 1.3 {
                            over(&mut s, black, outline_alpha);
                        }
                        if dd <= 0.8 {
                            over(&mut s, sun, 1.0);
                        }
                    }
                    for k in 0..4 {
                        acc[k] += s[k];
                    }
                }
            }
            let n = (SS * SS) as f64;
            out[o] = (acc[2] / n * 255.0).round() as u8; // B
            out[o + 1] = (acc[1] / n * 255.0).round() as u8; // G
            out[o + 2] = (acc[0] / n * 255.0).round() as u8; // R
            out[o + 3] = (acc[3] / n * 255.0).round() as u8; // A
        }
    }
    out
}

/// Önceden çarpılmış BGRA'yı düz (straight) alfaya çevirir (simgeler düz alfa bekler).
fn to_straight(px: &mut [u8]) {
    for p in px.chunks_exact_mut(4) {
        let a = p[3] as u32;
        if a > 0 && a < 255 {
            for c in &mut p[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
}

/// Parlaklığa ve moda göre tepsi simgesi (HICON). Çağıran `DestroyIcon` ile serbest bırakmalı.
pub fn make_hicon(size: u32, brightness: f64, night: bool) -> Option<HICON> {
    let mut px = render_bgra(size, brightness, night);
    to_straight(&mut px);

    unsafe {
        let hdc = GetDC(None);
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size as i32,
                biHeight: -(size as i32), // üstten alta
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let color = CreateDIBSection(hdc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok();
        let icon = match color {
            Some(color) if !bits.is_null() => {
                std::ptr::copy_nonoverlapping(px.as_ptr(), bits as *mut u8, px.len());
                let mask = CreateBitmap(size as i32, size as i32, 1, 1, None);
                let info = ICONINFO {
                    fIcon: BOOL(1),
                    xHotspot: 0,
                    yHotspot: 0,
                    hbmMask: mask,
                    hbmColor: color,
                };
                let icon = CreateIconIndirect(&info).ok();
                let _ = DeleteObject(HGDIOBJ(color.0));
                let _ = DeleteObject(HGDIOBJ(mask.0));
                icon
            }
            _ => None,
        };
        ReleaseDC(None, hdc);
        icon
    }
}
