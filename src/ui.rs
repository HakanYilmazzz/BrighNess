//! Popup penceresi: yerleşim, Direct2D/DirectWrite çizimi ve fare hedefleme.
//!
//! Pencere "katmanlı" (WS_EX_LAYERED) ve piksel başına alfa ile çizilir; yuvarlak köşeler ve gölge
//! böylece Qt sürümündeki gibi yarı saydam görünür. Çizim önce bir DIB'e (bellekte) yapılır,
//! sonra `UpdateLayeredWindow` ile ekrana verilir.

use std::ffi::c_void;
use windows::core::{w, Interface, Result, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, ID2D1RenderTarget, ID2D1SolidColorBrush, ID2D1StrokeStyle,
    D2D1_CAP_STYLE_ROUND, D2D1_DASH_STYLE_SOLID, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT, D2D1_LINE_JOIN_ROUND,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_RENDER_TARGET_USAGE_NONE,
    D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject, AC_SRC_ALPHA,
    AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, IsWindowVisible, KillTimer, LoadCursorW, RegisterClassW, IDC_ARROW, SetTimer, SetWindowPos, ShowWindow,
    UpdateLayeredWindow, HWND_TOPMOST, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, ULW_ALPHA, WNDCLASSW,
    WNDPROC, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::util::wide;

pub const SHADOW: f32 = 12.0;
pub const TIMER_RELEASE: usize = 101;
const CARD_W: f32 = 340.0;
const PAD: f32 = 15.0;
const BTN_H: f32 = 32.0;
const ROW_H: f32 = 68.0;
const ROW_GAP: f32 = 8.0;
const HANDLE_R: f32 = 9.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    #[default]
    Auto,
    Gece,
    Gunduz,
    Custom,
}

impl Mode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Mode::Auto => "auto",
            Mode::Gece => "gece",
            Mode::Gunduz => "gunduz",
            Mode::Custom => "custom",
        }
    }
    pub fn parse(s: &str) -> Mode {
        match s {
            "gece" => Mode::Gece,
            "gunduz" => Mode::Gunduz,
            "custom" => Mode::Custom,
            _ => Mode::Auto,
        }
    }
}

#[derive(Clone, Debug)]
pub struct MonRow {
    pub key: String,
    pub name: String,
    pub percent: i32,
}

#[derive(Clone, Debug, Default)]
pub struct Model {
    pub mode: Mode,
    pub rows: Vec<MonRow>,
    pub sun_line1: String,
    pub sun_line2: String,
    /// Satır yokken gösterilecek mesaj
    pub empty_msg: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    None,
    Button(usize),
    Slider(usize),
}

#[derive(Clone, Copy, Default, Debug)]
struct R {
    l: f32,
    t: f32,
    r: f32,
    b: f32,
}

impl R {
    fn new(l: f32, t: f32, w: f32, h: f32) -> R {
        R { l, t, r: l + w, b: t + h }
    }
    fn w(&self) -> f32 {
        self.r - self.l
    }
    fn h(&self) -> f32 {
        self.b - self.t
    }
    fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.l && x < self.r && y >= self.t && y < self.b
    }
    fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.l, top: self.t, right: self.r, bottom: self.b }
    }
}

struct RowLayout {
    card: R,
    name: R,
    value: R,
    track: R,
}

struct Layout {
    win_w: f32,
    win_h: f32,
    card: R,
    buttons: [R; 3],
    custom: R,
    sun: Option<R>,
    rows: Vec<RowLayout>,
    msg: R,
}

fn compute_layout(m: &Model) -> Layout {
    let x0 = SHADOW;
    let y0 = SHADOW;
    let inner_l = x0 + PAD;
    let inner_w = CARD_W - 2.0 * PAD;
    let mut y = y0 + PAD;

    let bw = (inner_w - 12.0) / 3.0;
    let buttons = [
        R::new(inner_l, y, bw, BTN_H),
        R::new(inner_l + bw + 6.0, y, bw, BTN_H),
        R::new(inner_l + 2.0 * (bw + 6.0), y, bw, BTN_H),
    ];
    y += BTN_H;
    let custom = R::new(inner_l, y, inner_w, 18.0);
    y += 18.0;

    let sun = if m.sun_line1.is_empty() {
        y += 4.0;
        None
    } else {
        let r = R::new(inner_l, y, inner_w, 46.0);
        y += 46.0 + 10.0;
        Some(r)
    };

    let mut rows = Vec::new();
    let mut msg = R::default();
    if m.rows.is_empty() {
        msg = R::new(inner_l, y, inner_w, 40.0);
        y += 40.0;
    } else {
        for _ in &m.rows {
            let card = R::new(inner_l, y, inner_w, ROW_H);
            let name = R::new(card.l + 12.0, card.t + 10.0, inner_w - 24.0 - 60.0, 20.0);
            let value = R::new(card.r - 12.0 - 60.0, card.t + 10.0, 60.0, 20.0);
            let track = R::new(card.l + 12.0, card.t + 38.0, inner_w - 24.0, 18.0);
            rows.push(RowLayout { card, name, value, track });
            y += ROW_H + ROW_GAP;
        }
        y -= ROW_GAP;
    }

    let card_b = y + PAD;
    Layout {
        win_w: CARD_W + 2.0 * SHADOW,
        win_h: card_b + SHADOW,
        card: R { l: x0, t: y0, r: x0 + CARD_W, b: card_b },
        buttons,
        custom,
        sun,
        rows,
        msg,
    }
}

fn rgb(hex: u32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((hex >> 16) & 0xFF) as f32 / 255.0,
        g: ((hex >> 8) & 0xFF) as f32 / 255.0,
        b: (hex & 0xFF) as f32 / 255.0,
        a,
    }
}

/// Direct2D / DirectWrite kaynakları. Boşta bellek tüketmesin diye popup kapandıktan sonra serbest bırakılır.
struct Gfx {
    #[allow(dead_code)]
    factory: ID2D1Factory,
    #[allow(dead_code)]
    dwrite: IDWriteFactory,
    dc_rt: ID2D1DCRenderTarget,
    rt: ID2D1RenderTarget,
    brush: ID2D1SolidColorBrush,
    round: ID2D1StrokeStyle,
    f_btn: IDWriteTextFormat,
    f_name: IDWriteTextFormat,
    f_value: IDWriteTextFormat,
    f_small: IDWriteTextFormat,
    f_tiny: IDWriteTextFormat,
    f_center: IDWriteTextFormat,
    f_msg: IDWriteTextFormat,
}

pub struct Popup {
    pub hwnd: HWND,
    /// Çizim kaynakları: yalnızca popup kullanılırken bellekte tutulur
    gfx: Option<Gfx>,
    mem_dc: HDC,
    dib: HBITMAP,
    bits: *mut c_void,
    px_w: i32,
    px_h: i32,
    pub dpi: f32,
    pub model: Model,
    layout: Layout,
    pub hover: Hit,
    pub dragging: Option<usize>,
    anchor: Option<RECT>,
    pub pos: POINT,
}


/// Çizim kaynaklarını oluşturur. Yazılım (CPU) çizimi zorlanır: ekran kartı sürücüsü yüklenmez,
/// çok sayıda küçük çizim için zaten yeterince hızlıdır.
fn create_gfx() -> Result<Gfx> {
    unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;

            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 0.0,
                dpiY: 0.0,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            };
            let dc_rt = factory.CreateDCRenderTarget(&props)?;
            // çizim yöntemleri taban arayüzde; BindDC ise yalnızca DC hedefinde
            let rt: ID2D1RenderTarget = dc_rt.cast()?;
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = rt.CreateSolidColorBrush(&rgb(0xFFFFFF, 1.0), None)?;
            let round = factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 10.0,
                    dashStyle: D2D1_DASH_STYLE_SOLID,
                    dashOffset: 0.0,
                },
                None,
            )?;

            let mk = |size: f32, weight: DWRITE_FONT_WEIGHT, align: DWRITE_TEXT_ALIGNMENT| -> Result<IDWriteTextFormat> {
                let f = dwrite.CreateTextFormat(
                    w!("Segoe UI"),
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("tr-TR"),
                )?;
                f.SetTextAlignment(align)?;
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                Ok(f)
            };
            let f_btn = mk(12.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING)?;
            let f_name = mk(12.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING)?;
            let f_value = mk(14.0, DWRITE_FONT_WEIGHT_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING)?;
            let f_small = mk(11.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING)?;
            let f_tiny = mk(10.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING)?;
            let f_center = mk(11.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER)?;
            let f_msg = mk(13.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER)?;

        Ok(Gfx { factory, dwrite, dc_rt, rt, brush, round, f_btn, f_name, f_value, f_small, f_tiny, f_center, f_msg })
    }
}

impl Popup {
    pub fn new(owner: HWND, wndproc: WNDPROC, dpi: u32) -> Result<Popup> {
        unsafe {
            let hinst = windows::Win32::System::LibraryLoader::GetModuleHandleW(None)?;
            let class = w!("BritsRsPopup");
            let wc = WNDCLASSW {
                lpfnWndProc: wndproc,
                hInstance: hinst.into(),
                lpszClassName: class,
                // İmleç tanımlı değilse "çalışıyor" (mavi daire) imleci kalır
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                ..Default::default()
            };
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                class,
                w!("Parlaklık"),
                WS_POPUP,
                0,
                0,
                10,
                10,
                owner,
                None,
                hinst,
                None,
            )?;


            let screen = GetDC(None);
            let mem_dc = CreateCompatibleDC(screen);
            ReleaseDC(None, screen);

            let model = Model::default();
            let layout = compute_layout(&model);
            let mut p = Popup {
                hwnd,
                gfx: None,
                mem_dc,
                dib: HBITMAP::default(),
                bits: std::ptr::null_mut(),
                px_w: 0,
                px_h: 0,
                dpi: dpi as f32,
                model,
                layout,
                hover: Hit::None,
                dragging: None,
                anchor: None,
                pos: POINT { x: 0, y: 0 },
            };
            p.layout = compute_layout(&p.model);
            Ok(p)
        }
    }

    fn g(&self) -> &Gfx {
        self.gfx.as_ref().expect("gfx hazır değil")
    }

    fn ensure_gfx(&mut self) -> Result<()> {
        if self.gfx.is_none() {
            self.gfx = Some(create_gfx()?);
        }
        Ok(())
    }

    /// Çizim kaynaklarını ve bellek DIB'ini serbest bırakır (popup kapalıyken boşta bellek için).
    pub fn release_gfx(&mut self) {
        self.gfx = None;
        unsafe {
            if !self.dib.is_invalid() {
                let _ = DeleteObject(HGDIOBJ(self.dib.0));
            }
        }
        self.dib = HBITMAP::default();
        self.bits = std::ptr::null_mut();
        self.px_w = 0;
        self.px_h = 0;
    }

    pub fn scale(&self) -> f32 {
        self.dpi / 96.0
    }

    pub fn is_visible(&self) -> bool {
        unsafe { IsWindowVisible(self.hwnd).as_bool() }
    }

    pub fn set_model(&mut self, model: Model) {
        self.model = model;
        self.layout = compute_layout(&self.model);
    }

    pub fn hide(&mut self) {
        self.dragging = None;
        self.hover = Hit::None;
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
            // Bir süre açılmazsa çizim kaynaklarını bırak (boşta bellek için)
            SetTimer(self.hwnd, TIMER_RELEASE, 20_000, None);
        }
    }

    /// Süre dolunca: popup hâlâ kapalıysa kaynakları serbest bırakır ve çalışma kümesini küçültür.
    pub fn release_if_hidden(&mut self) {
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_RELEASE);
        }
        if !self.is_visible() {
            self.release_gfx();
            unsafe {
                let _ = windows::Win32::System::ProcessStatus::EmptyWorkingSet(
                    windows::Win32::System::Threading::GetCurrentProcess(),
                );
            }
        }
    }

    /// Popup'ı `work` (çalışma alanı) içinde sağ alta yaslayarak gösterir.
    pub fn show(&mut self, work: RECT, dpi: u32) {
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_RELEASE);
        }
        self.dpi = dpi as f32;
        self.anchor = Some(work);
        self.layout = compute_layout(&self.model);
        self.place();
        self.render();
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                self.pos.x,
                self.pos.y,
                self.px_w,
                self.px_h,
                SWP_SHOWWINDOW | SWP_NOACTIVATE,
            );
        }
    }

    fn place(&mut self) {
        let s = self.scale();
        let w = (self.layout.win_w * s).ceil() as i32;
        let h = (self.layout.win_h * s).ceil() as i32;
        if let Some(a) = self.anchor {
            let gap = (10.0 * s) as i32;
            let shadow = (SHADOW * s) as i32;
            self.pos = POINT { x: a.right - w + shadow - gap, y: a.bottom - h + shadow - gap };
        }
    }

    fn recreate_dib(&mut self, w: i32, h: i32) -> Result<()> {
        unsafe {
            if !self.dib.is_invalid() {
                let _ = DeleteObject(HGDIOBJ(self.dib.0));
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let dib = CreateDIBSection(self.mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)?;
            SelectObject(self.mem_dc, HGDIOBJ(dib.0));
            self.dib = dib;
            self.bits = bits;
            self.px_w = w;
            self.px_h = h;
        }
        Ok(())
    }

    /// Çizer ve (pencere görünür ya da `present` istenirse) ekrana verir.
    pub fn render(&mut self) {
        if let Err(e) = self.render_inner() {
            crate::log::error(&format!("çizim hatası: {e}"));
        }
    }

    /// Çizimi yalnızca bellekteki DIB'e yapar (ekran görüntüsü / test).
    pub fn draw_only(&mut self) -> Option<(i32, i32, Vec<u8>)> {
        self.layout = compute_layout(&self.model);
        if self.draw().is_err() {
            return None;
        }
        let len = (self.px_w * self.px_h * 4) as usize;
        let data = unsafe { std::slice::from_raw_parts(self.bits as *const u8, len) }.to_vec();
        Some((self.px_w, self.px_h, data))
    }

    fn render_inner(&mut self) -> Result<()> {
        self.layout = compute_layout(&self.model);
        let old = (self.px_w, self.px_h);
        self.draw()?;
        if (self.px_w, self.px_h) != old {
            self.place();
        }
        unsafe {
            let screen = GetDC(None);
            let size = SIZE { cx: self.px_w, cy: self.px_h };
            let src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let res = UpdateLayeredWindow(
                self.hwnd,
                screen,
                Some(&self.pos),
                Some(&size),
                self.mem_dc,
                Some(&src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            ReleaseDC(None, screen);
            res?;
        }
        Ok(())
    }

    // ---------------- çizim ----------------

    fn draw(&mut self) -> Result<()> {
        self.ensure_gfx()?;
        let s = self.scale();
        let px_w = (self.layout.win_w * s).ceil() as i32;
        let px_h = (self.layout.win_h * s).ceil() as i32;
        if px_w != self.px_w || px_h != self.px_h || self.dib.is_invalid() {
            self.recreate_dib(px_w, px_h)?;
        }
        unsafe {
            self.g().dc_rt.BindDC(self.mem_dc, &RECT { left: 0, top: 0, right: px_w, bottom: px_h })?;
            self.g().rt.SetDpi(self.dpi, self.dpi);
            self.g().rt.BeginDraw();
            self.g().rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
        }

        self.draw_shadow();
        let card = self.layout.card;
        self.fill_round(card, 14.0, 0x202020, 1.0);
        self.stroke_round(card, 14.0, 0x353535, 1.0);

        self.draw_buttons();
        self.draw_custom_label();
        self.draw_sun();
        self.draw_rows();

        unsafe { self.g().rt.EndDraw(None, None) }
    }

    fn set_color(&self, hex: u32, a: f32) {
        unsafe { self.g().brush.SetColor(&rgb(hex, a)) };
    }

    fn fill_round(&self, r: R, radius: f32, hex: u32, a: f32) {
        self.set_color(hex, a);
        let rr = D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius };
        unsafe { self.g().rt.FillRoundedRectangle(&rr, &self.g().brush) };
    }

    fn stroke_round(&self, r: R, radius: f32, hex: u32, a: f32) {
        self.set_color(hex, a);
        // çizgi kalınlığı kenarın içinde kalsın diye yarım piksel içeri al
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F { left: r.l + 0.5, top: r.t + 0.5, right: r.r - 0.5, bottom: r.b - 0.5 },
            radiusX: radius,
            radiusY: radius,
        };
        unsafe { self.g().rt.DrawRoundedRectangle(&rr, &self.g().brush, 1.0, None) };
    }

    fn circle(&self, cx: f32, cy: f32, r: f32, hex: u32, a: f32) {
        self.set_color(hex, a);
        let e = D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: r, radiusY: r };
        unsafe { self.g().rt.FillEllipse(&e, &self.g().brush) };
    }

    fn line(&self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, hex: u32) {
        self.set_color(hex, 1.0);
        unsafe {
            self.g().rt.DrawLine(
                D2D_POINT_2F { x: x1, y: y1 },
                D2D_POINT_2F { x: x2, y: y2 },
                &self.g().brush,
                width,
                &self.g().round,
            )
        };
    }

    fn text(&self, s: &str, r: R, fmt: &IDWriteTextFormat, hex: u32) {
        if s.is_empty() {
            return;
        }
        self.set_color(hex, 1.0);
        let w: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            self.g().rt.DrawText(
                &w,
                fmt,
                &r.d2d(),
                &self.g().brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
                DWRITE_MEASURING_MODE_NATURAL,
            )
        };
    }

    fn draw_shadow(&self) {
        let c = self.layout.card;
        for i in 1..=12 {
            let k = i as f32;
            let r = R { l: c.l - k, t: c.t - k + 3.0, r: c.r + k, b: c.b + k + 3.0 };
            let falloff = 1.0 - k / 13.0;
            self.fill_round(r, 14.0 + k, 0x000000, 0.030 * falloff * falloff);
        }
    }

    fn draw_buttons(&self) {
        let labels = ["Güneş", "Gece", "Gündüz"];
        let modes = [Mode::Auto, Mode::Gece, Mode::Gunduz];
        for i in 0..3 {
            let r = self.layout.buttons[i];
            let active = self.model.mode == modes[i];
            let hover = self.hover == Hit::Button(i);
            let (bg, border) = if active {
                (0x0078D7, 0x005A9E)
            } else if hover {
                (0x444444, 0x3D3D3D)
            } else {
                (0x333333, 0x3D3D3D)
            };
            self.fill_round(r, 10.0, bg, 1.0);
            self.stroke_round(r, 10.0, border, 1.0);

            let fg = if active { 0xFFFFFF } else { 0xC8C8C8 };
            let icon_cx = r.l + r.w() / 2.0 - 28.0;
            let icon_cy = r.t + r.h() / 2.0;
            self.glyph(i, icon_cx, icon_cy, 8.0, fg, bg);
            let tr = R { l: r.l + r.w() / 2.0 - 12.0, t: r.t, r: r.r, b: r.b };
            self.text(labels[i], tr, &self.g().f_btn, 0xFFFFFF);
        }
    }

    /// 0: güneş modu (ufuktaki güneş), 1: ay, 2: güneş. `bg`: ay oyuğu için düğme rengi.
    fn glyph(&self, kind: usize, cx: f32, cy: f32, half: f32, color: u32, bg: u32) {
        let u = half * 2.0; // 16
        match kind {
            2 => {
                let r = u * 0.19;
                self.circle(cx, cy, r, color, 1.0);
                for i in 0..8 {
                    let a = (i as f32 * 45.0).to_radians();
                    let (r0, r1) = (r + u * 0.10, r + u * 0.22);
                    self.line(cx + r0 * a.cos(), cy + r0 * a.sin(), cx + r1 * a.cos(), cy + r1 * a.sin(), 1.4, color);
                }
            }
            1 => {
                self.circle(cx, cy, u * 0.34, color, 1.0);
                self.circle(cx + u * 0.18, cy - u * 0.12, u * 0.30, bg, 1.0);
            }
            _ => {
                let hy = cy + u * 0.2;
                let r = u * 0.2;
                self.circle(cx, hy, r, color, 1.0);
                // alt yarıyı düğme rengiyle kapat
                self.set_color(bg, 1.0);
                let rect = D2D_RECT_F { left: cx - r - 1.0, top: hy + 0.0, right: cx + r + 1.0, bottom: hy + r + 1.0 };
                unsafe { self.g().rt.FillRectangle(&rect, &self.g().brush) };
                for ang in [25.0f32, 65.0, 115.0, 155.0] {
                    let a = ang.to_radians();
                    let (r0, r1) = (r + u * 0.09, r + u * 0.20);
                    self.line(cx + r0 * a.cos(), hy - r0 * a.sin(), cx + r1 * a.cos(), hy - r1 * a.sin(), 1.4, color);
                }
                self.line(cx - u * 0.40, hy + u * 0.1, cx + u * 0.40, hy + u * 0.1, 1.4, color);
            }
        }
    }

    fn draw_custom_label(&self) {
        if self.model.mode == Mode::Custom {
            self.text("● Özel Mod Aktif", self.layout.custom, &self.g().f_center, 0x3399FF);
        }
    }

    fn draw_sun(&self) {
        if let Some(r) = self.layout.sun {
            self.fill_round(r, 12.0, 0x2A2A2A, 1.0);
            let l1 = R::new(r.l + 10.0, r.t + 8.0, r.w() - 20.0, 16.0);
            let l2 = R::new(r.l + 10.0, r.t + 25.0, r.w() - 20.0, 14.0);
            self.text(&self.model.sun_line1, l1, &self.g().f_small, 0xC8C8C8);
            self.text(&self.model.sun_line2, l2, &self.g().f_tiny, 0x8A8A8A);
        }
    }

    fn draw_rows(&self) {
        if self.model.rows.is_empty() {
            self.text(&self.model.empty_msg, self.layout.msg, &self.g().f_msg, 0xA0A0A0);
            return;
        }
        for (i, row) in self.model.rows.iter().enumerate() {
            let l = &self.layout.rows[i];
            self.fill_round(l.card, 12.0, 0x2A2A2A, 1.0);
            self.text(&row.name, l.name, &self.g().f_name, 0xA0A0A0);
            self.text(&format!("%{}", row.percent), l.value, &self.g().f_value, 0x3399FF);

            // kaydırıcı
            let cy = l.track.t + l.track.h() / 2.0;
            let groove = R { l: l.track.l, t: cy - 4.0, r: l.track.r, b: cy + 4.0 };
            self.fill_round(groove, 4.0, 0x3A3A3A, 1.0);
            let x = self.handle_x(i, row.percent);
            let fill = R { l: groove.l, t: groove.t, r: x, b: groove.b };
            self.fill_round(fill, 4.0, 0x0078D7, 1.0);
            let active = self.hover == Hit::Slider(i) || self.dragging == Some(i);
            self.circle(x, cy, HANDLE_R, if active { 0x1E90FF } else { 0x0078D7 }, 1.0);
        }
    }

    fn handle_x(&self, row: usize, percent: i32) -> f32 {
        let t = &self.layout.rows[row].track;
        let (l, r) = (t.l + HANDLE_R, t.r - HANDLE_R);
        l + (r - l) * (percent.clamp(0, 100) as f32 / 100.0)
    }

    // ---------------- fare ----------------

    pub fn to_dip(&self, x_px: i32, y_px: i32) -> (f32, f32) {
        let s = self.scale();
        (x_px as f32 / s, y_px as f32 / s)
    }

    pub fn hit(&self, x_px: i32, y_px: i32) -> Hit {
        let (x, y) = self.to_dip(x_px, y_px);
        for (i, b) in self.layout.buttons.iter().enumerate() {
            if b.contains(x, y) {
                return Hit::Button(i);
            }
        }
        for (i, l) in self.layout.rows.iter().enumerate() {
            // kaydırıcı satırı: tutamaç taşması için biraz geniş
            let area = R { l: l.track.l - 2.0, t: l.track.t - 6.0, r: l.track.r + 2.0, b: l.track.b + 8.0 };
            if area.contains(x, y) {
                return Hit::Slider(i);
            }
        }
        Hit::None
    }

    /// Fare konumundan kaydırıcı değeri (0..=100).
    pub fn slider_value(&self, row: usize, x_px: i32) -> i32 {
        let (x, _) = self.to_dip(x_px, 0);
        let t = &self.layout.rows[row].track;
        let (l, r) = (t.l + HANDLE_R, t.r - HANDLE_R);
        (((x - l) / (r - l)) * 100.0).round().clamp(0.0, 100.0) as i32
    }
}

impl Drop for Popup {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
            if !self.dib.is_invalid() {
                let _ = DeleteObject(HGDIOBJ(self.dib.0));
            }
            let _ = DeleteDC(self.mem_dc);
        }
    }
}

/// Düz bir UTF-16 metni PCWSTR yapmak için küçük yardımcı (yalnızca bu dosyada kullanılır).
#[allow(dead_code)]
pub fn pcwstr(buf: &Vec<u16>) -> PCWSTR {
    PCWSTR(buf.as_ptr())
}

#[allow(dead_code)]
fn _keep(_: &[u16]) {
    let _ = wide("");
}
