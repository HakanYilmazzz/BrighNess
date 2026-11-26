#![cfg_attr(not(test), windows_subsystem = "windows")]

mod app;
mod icon;
mod log;
mod monitors;
mod settings;
mod solar;
mod ui;
mod util;

use std::io::{BufRead, Write};
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};

/// Python ile sayısal karşılaştırma için: stdin'den "yıl ay gün saat dakika saniye lat lon tz min"
/// satırları okur, "yükseklik parlaklık" yazar.
fn solar_batch() {
    let stdin = std::io::stdin();
    let mut out = String::new();
    for line in stdin.lock().lines().map_while(Result::ok) {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() != 10 {
            continue;
        }
        let n = |i: usize| f[i].parse::<f64>().unwrap_or(0.0);
        let t = solar::LocalTime {
            year: n(0) as i32,
            month: n(1) as u32,
            day: n(2) as u32,
            hour: n(3) as u32,
            minute: n(4) as u32,
            second: n(5) as u32,
        };
        let p = solar::Place { lat: n(6), lon: n(7), tz: n(8) };
        let alt = solar::solar_altitude(&t, &p);
        let b = solar::altitude_to_brightness(alt, n(9) as i32);
        out.push_str(&format!("{alt:.12} {b}\n"));
    }
    print!("{out}");
}

/// Netpbm PAM (RGBA, düz alfa) olarak yazar. Pillow doğrudan açabilir.
fn write_pam(path: &str, w: i32, h: i32, bgra_premul: &[u8]) -> std::io::Result<()> {
    let mut f = std::fs::File::create(path)?;
    write!(f, "P7\nWIDTH {w}\nHEIGHT {h}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n")?;
    let mut rgba = Vec::with_capacity(bgra_premul.len());
    for p in bgra_premul.chunks_exact(4) {
        let a = p[3] as u32;
        let un = |c: u8| -> u8 {
            if a == 0 {
                0
            } else {
                ((c as u32 * 255 + a / 2) / a).min(255) as u8
            }
        };
        rgba.extend_from_slice(&[un(p[2]), un(p[1]), un(p[0]), p[3]]);
    }
    f.write_all(&rgba)
}

/// Saf hesaplama mikro-ölçümleri (Python tarafıyla aynı işler). Çıktı: "ad ns_per_op".
fn bench_compute() {
    use std::hint::black_box;
    use std::time::Instant;
    let p = solar::Place { lat: 39.6484, lon: 27.8826, tz: 3.0 };
    let t = solar::LocalTime { year: 2026, month: 10, day: 26, hour: 13, minute: 20, second: 5 };
    let mut out = String::new();
    let mut run = |name: &str, iters: u32, f: &mut dyn FnMut()| {
        // ısınma
        for _ in 0..(iters / 10).max(1) {
            f();
        }
        let t0 = Instant::now();
        for _ in 0..iters {
            f();
        }
        let ns = t0.elapsed().as_nanos() as f64 / iters as f64;
        out.push_str(&format!("{name} {ns:.0}\n"));
    };
    run("auto_brightness", 200_000, &mut || {
        black_box(solar::auto_brightness(black_box(&t), black_box(&p), 10));
    });
    run("sun_times (1440 dakika taramasi)", 2_000, &mut || {
        black_box(solar::sun_times(2026, 10, 26, black_box(&p)));
    });
    run("gun_egrisi (145 nokta)", 5_000, &mut || {
        for m in (0..=1440).step_by(10) {
            let tt = solar::LocalTime { year: 2026, month: 10, day: 26 + (m / 1440) as u32 * 0, hour: (m / 60).min(23) as u32, minute: (m % 60) as u32, second: 0 };
            black_box(solar::auto_brightness(&tt, &p, 10));
        }
    });
    run("tepsi_ikonu_cizimi (32x32)", 500, &mut || {
        black_box(icon::render_bgra(32, black_box(78.0), false));
    });
    print!("{out}");
}

fn arg_value(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

/// Pencereyi göstermeden bellekte çizip PAM olarak kaydeder (görsel test).
fn demo_shot(args: &[String]) {
    let path = arg_value(args, "--demo-shot").unwrap_or_else(|| "shot.pam".into());
    let dpi: u32 = arg_value(args, "--dpi").and_then(|v| v.parse().ok()).unwrap_or(96);
    let mode = ui::Mode::parse(&arg_value(args, "--mode").unwrap_or_else(|| "auto".into()));
    let monitors: usize = arg_value(args, "--monitors").and_then(|v| v.parse().ok()).unwrap_or(2);

    let rows: Vec<ui::MonRow> = ["Monitör 1", "Dell S2721HS", "Üçüncü Monitör", "Dördüncü"]
        .iter()
        .zip([78, 78, 40, 90])
        .take(monitors)
        .enumerate()
        .map(|(i, (n, p))| ui::MonRow { key: format!("k{i}"), name: n.to_string(), percent: p })
        .collect();
    let model = ui::Model {
        mode,
        rows,
        sun_line1: "Güneş 23° yükseklikte · otomatik hedef %78".into(),
        sun_line2: "↑ Gün doğumu 07:34      ↓ Gün batımı 18:11".into(),
        empty_msg: "Monitör Bulunamadı".into(),
    };
    let mut popup = match ui::Popup::new(windows::Win32::Foundation::HWND::default(), Some(default_proc), dpi) {
        Ok(p) => p,
        Err(e) => {
            log::error(&format!("demo: popup kurulamadı: {e}"));
            return;
        }
    };
    popup.set_model(model);
    if let Some((w, h, data)) = popup.draw_only() {
        let _ = write_pam(&path, w, h, &data);
    }
}

unsafe extern "system" fn default_proc(
    hwnd: windows::Win32::Foundation::HWND,
    msg: u32,
    wp: windows::Win32::Foundation::WPARAM,
    lp: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    windows::Win32::UI::WindowsAndMessaging::DefWindowProcW(hwnd, msg, wp, lp)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();

    if let Some(dir) = arg_value(&args, "--config-dir") {
        settings::set_config_dir(dir.into());
    }
    if args.iter().any(|a| a == "--solar-batch") {
        solar_batch();
        return;
    }
    if args.iter().any(|a| a == "--bench-compute") {
        bench_compute();
        return;
    }
    if args.iter().any(|a| a == "--quit") {
        app::send_to_running(true);
        return;
    }
    if args.iter().any(|a| a == "--show") {
        app::send_to_running(false);
        return;
    }
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    if args.iter().any(|a| a == "--demo-shot") {
        demo_shot(&args);
        return;
    }
    if let Some(path) = arg_value(&args, "--dump-icon") {
        let size: u32 = arg_value(&args, "--size").and_then(|v| v.parse().ok()).unwrap_or(32);
        let b: f64 = arg_value(&args, "--brightness").and_then(|v| v.parse().ok()).unwrap_or(75.0);
        let night = args.iter().any(|a| a == "--night");
        let px = icon::render_bgra(size, b, night);
        let _ = write_pam(&path, size as i32, size as i32, &px);
        return;
    }

    let opts = app::Options {
        dry_run: args.iter().any(|a| a == "--no-hw-write"),
        demo: args.iter().any(|a| a == "--demo"),
    };
    if let Err(e) = app::run(opts) {
        log::error(&format!("başlatılamadı: {e}"));
    }
}
