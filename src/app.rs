//! Uygulama mantığı: modlar, geçiş efekti, monitör taraması, tepsi, menü ve pencere işlemcileri.
//! Python sürümündeki `SystemTrayApp` + `BrightnessWindow` mantığının çekirdek kısmının karşılığı.

use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
use std::sync::{mpsc, Arc, Mutex};

use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::{ERROR_SUCCESS, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, ScreenToClient, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu, GetCursorPos,
    GetSystemMetrics, KillTimer, PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW,
    SetForegroundWindow, SetTimer, TrackPopupMenu, HICON, MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING,
    MF_UNCHECKED, SM_CXSMICON, TPM_BOTTOMALIGN, TPM_RIGHTALIGN, TPM_RIGHTBUTTON, WINDOW_EX_STYLE, WINDOW_STYLE,
    WM_ACTIVATE, WM_APP, WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONUP,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NULL, WM_RBUTTONUP, WM_TIMER, WNDCLASSW,
};

/// Bu sürümün sabit tablosunda yok (0x02A3).
const WM_MOUSELEAVE: u32 = 0x02A3;

use crate::icon;
use crate::monitors::{spawn_writer, Hardware, ScanItem};
use crate::settings::{self, Settings};
use crate::solar::{self, Place};
use crate::ui::{Hit, Mode, Model, MonRow, Popup};
use crate::util::{epoch_ms, local_time, tz_offset_hours, wide};

pub const WM_APP_TRAY: u32 = WM_APP + 1;
pub const WM_APP_SHOW: u32 = WM_APP + 2;
const WM_APP_SCANNED: u32 = WM_APP + 3;

const TIMER_FADE: usize = 1;
const TIMER_MINUTE: usize = 2;
const TIMER_ICON: usize = 3;
const TIMER_SAVE: usize = 4;

const ID_REFRESH: usize = 100;
const ID_FLOOR_BASE: usize = 110;
const ID_STARTUP: usize = 120;
const ID_QUIT: usize = 130;
const FLOORS: [i32; 6] = [0, 5, 10, 15, 20, 30];

const RUN_NAME: PCWSTR = w!("ParlaklikKontrolRs_App");

static SCAN_RESULT: Mutex<Option<Vec<ScanItem>>> = Mutex::new(None);
static APP: AtomicPtr<App> = AtomicPtr::new(std::ptr::null_mut());

fn app() -> &'static mut App {
    // Tüm pencere işlemcileri aynı (arayüz) iş parçacığında çalışır.
    unsafe { &mut *APP.load(Ordering::Relaxed) }
}

pub struct Options {
    pub dry_run: bool,
    pub demo: bool,
}

pub struct App {
    hwnd: HWND,
    popup: Popup,
    settings: Settings,
    mode: Mode,
    rows: Vec<MonRow>,
    target: Option<i32>,
    hw: Arc<Hardware>,
    writer: mpsc::Sender<(String, i32)>,
    last_keys: Option<Vec<String>>,
    scanning: Arc<AtomicBool>,
    scanned_once: bool,
    ready_logged: bool,
    icon: Option<HICON>,
    icon_key: Option<(i32, bool)>,
    icon_pending: bool,
    save_pending: bool,
    taskbar_created: u32,
    sun_cache: Option<((i32, u32, u32, u32), (Option<u32>, Option<u32>))>,
    show_started_ms: Option<u128>,
}

impl App {
    fn place(&self) -> Place {
        Place {
            lat: self.settings.lat,
            lon: self.settings.lon,
            tz: self.settings.tz_offset.unwrap_or_else(tz_offset_hours),
        }
    }

    fn min_brightness(&self) -> i32 {
        self.settings.min_brightness
    }

    fn auto_target(&self) -> i32 {
        solar::auto_brightness(&local_time(), &self.place(), self.min_brightness())
    }

    fn mode_target(&self, mode: Mode) -> i32 {
        match mode {
            Mode::Auto => self.auto_target(),
            Mode::Gece => self.min_brightness(),
            Mode::Gunduz => 100,
            Mode::Custom => 100,
        }
    }

    // ---------------- modlar ----------------

    fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
        self.settings.mode = mode.as_str().to_string();
        self.schedule_save();
    }

    fn apply_auto_mode(&mut self) {
        self.set_mode(Mode::Auto);
        let t = self.auto_target();
        crate::log::info(&format!("Güneş Modu Aktif -> Hedef Parlaklık: %{t}"));
        self.apply_preset(t);
        self.after_change();
    }

    fn on_preset(&mut self, mode: Mode) {
        self.set_mode(mode);
        let t = self.mode_target(mode);
        self.apply_preset(t);
        self.after_change();
    }

    fn apply_preset(&mut self, target: i32) {
        self.target = Some(target);
        unsafe {
            SetTimer(self.hwnd, TIMER_FADE, 100, None);
        }
    }

    fn fade_step(&mut self) {
        let Some(target) = self.target else {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_FADE);
            }
            return;
        };
        let mut done = true;
        for row in &mut self.rows {
            if row.percent != target {
                row.percent = if row.percent < target { (row.percent + 3).min(target) } else { (row.percent - 3).max(target) };
                let _ = self.writer.send((row.key.clone(), row.percent));
                done = false;
            }
        }
        if done {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_FADE);
            }
        }
        self.after_change();
    }

    /// Başlangıçta ve monitör listesi değişince kayıtlı modu uygular.
    fn reapply_mode(&mut self) {
        if self.mode == Mode::Custom {
            for row in &mut self.rows {
                if let Some(v) = self.settings.custom_values.get(&row.key) {
                    row.percent = (*v).clamp(0, 100);
                    let _ = self.writer.send((row.key.clone(), row.percent));
                }
            }
            self.target = None;
        } else {
            let t = self.mode_target(self.mode);
            self.apply_preset(t);
        }
    }

    fn minute_tick(&mut self) {
        if self.mode == Mode::Auto {
            let t = self.auto_target();
            if self.target != Some(t) {
                crate::log::info(&format!("Güneş açısı değişti, parlaklık güncelleniyor: %{t}"));
                self.apply_preset(t);
            }
        }
        if self.popup.is_visible() {
            self.refresh_popup();
        }
    }

    fn set_percent_user(&mut self, row: usize, value: i32) {
        if row >= self.rows.len() {
            return;
        }
        // elle müdahale: süren geçişi durdur, özel moda geç
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_FADE);
        }
        self.target = None;
        self.rows[row].percent = value;
        let _ = self.writer.send((self.rows[row].key.clone(), value));
        if self.mode != Mode::Custom {
            self.set_mode(Mode::Custom);
        }
        for r in &self.rows {
            self.settings.custom_values.insert(r.key.clone(), r.percent);
        }
        self.schedule_save();
        self.after_change();
    }

    // ---------------- tarama ----------------

    fn request_scan(&mut self) {
        if self.scanning.swap(true, Ordering::SeqCst) {
            return;
        }
        let hw = self.hw.clone();
        let flag = self.scanning.clone();
        let hwnd_raw = self.hwnd.0 as isize;
        std::thread::spawn(move || {
            let items = hw.scan();
            *SCAN_RESULT.lock().unwrap() = Some(items);
            flag.store(false, Ordering::SeqCst);
            unsafe {
                let _ = PostMessageW(HWND(hwnd_raw as _), WM_APP_SCANNED, WPARAM(0), LPARAM(0));
            }
        });
    }

    fn on_scanned(&mut self) {
        let Some(items) = SCAN_RESULT.lock().unwrap().take() else { return };
        self.scanned_once = true;
        for it in &items {
            if let Some(p) = it.percent {
                self.hw.note_known(&it.key, p);
            }
        }
        let keys: Vec<String> = items.iter().map(|i| i.key.clone()).collect();
        let fading = self.target.map_or(false, |t| self.rows.iter().any(|r| r.percent != t));

        if self.last_keys.as_ref() != Some(&keys) {
            self.rows = items
                .iter()
                .map(|i| MonRow { key: i.key.clone(), name: i.name.clone(), percent: i.percent.unwrap_or(50) })
                .collect();
            self.last_keys = Some(keys);
            self.reapply_mode();
        } else if !fading {
            for (row, it) in self.rows.iter_mut().zip(items.iter()) {
                if let Some(p) = it.percent {
                    row.percent = p;
                }
            }
            if self.mode == Mode::Auto {
                let t = self.auto_target();
                if self.target != Some(t) {
                    self.apply_preset(t);
                }
            }
        }

        if !self.ready_logged {
            self.ready_logged = true;
            crate::log::info(&format!("hazır epoch_ms={}", epoch_ms()));
        }
        if let Some(t0) = self.show_started_ms.take() {
            crate::log::info(&format!("popup: tarama dahil {} ms", epoch_ms() - t0));
        }
        self.after_change();
    }

    // ---------------- görünüm ----------------

    fn sun_times_today(&mut self) -> (Option<u32>, Option<u32>) {
        let t = local_time();
        let p = self.place();
        let key = (t.year, t.month, t.day, (p.lat * 1000.0) as u32);
        if let Some((k, v)) = self.sun_cache {
            if k == key {
                return v;
            }
        }
        let v = solar::sun_times(t.year, t.month, t.day, &p);
        self.sun_cache = Some((key, v));
        v
    }

    fn build_model(&mut self) -> Model {
        let t = local_time();
        let p = self.place();
        let alt = solar::solar_altitude(&t, &p);
        let target = self.auto_target();
        let line1 = if alt <= -6.0 {
            format!("Gece · otomatik hedef %{target}")
        } else if alt < 0.0 {
            format!("Alacakaranlık · otomatik hedef %{target}")
        } else {
            format!("Güneş {:.0}° yükseklikte · otomatik hedef %{target}", alt)
        };
        let (rise, set) = self.sun_times_today();
        let fmt = |m: u32| format!("{:02}:{:02}", m / 60, m % 60);
        let line2 = match (rise, set) {
            (Some(r), Some(s)) => format!("↑ Gün doğumu {}      ↓ Gün batımı {}", fmt(r), fmt(s)),
            _ => String::new(),
        };
        Model {
            mode: self.mode,
            rows: self.rows.clone(),
            sun_line1: line1,
            sun_line2: line2,
            empty_msg: if self.scanned_once { "Monitör Bulunamadı".into() } else { "Monitörler aranıyor…".into() },
        }
    }

    fn refresh_popup(&mut self) {
        let m = self.build_model();
        self.popup.set_model(m);
        if self.popup.is_visible() {
            self.popup.render();
        }
    }

    fn after_change(&mut self) {
        self.refresh_popup();
        self.request_icon();
    }

    fn show_popup(&mut self) {
        self.show_started_ms = Some(epoch_ms());
        let t0 = std::time::Instant::now();
        unsafe {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(hmon, &mut mi);
            let (mut dx, mut dy) = (96u32, 96u32);
            let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);

            let m = self.build_model();
            self.popup.set_model(m);
            self.popup.show(mi.rcWork, dx.max(96));
            let _ = SetForegroundWindow(self.popup.hwnd);
        }
        crate::log::info(&format!("popup: ilk çizim {:.1} ms", t0.elapsed().as_secs_f64() * 1000.0));
        self.request_scan();
    }

    // ---------------- tepsi ----------------

    fn average_percent(&self) -> i32 {
        if self.rows.is_empty() {
            return 50;
        }
        (self.rows.iter().map(|r| r.percent as f64).sum::<f64>() / self.rows.len() as f64).round() as i32
    }

    fn tooltip(&self) -> String {
        let mode = match self.mode {
            Mode::Auto => "Güneş Modu",
            Mode::Gece => "Gece Modu",
            Mode::Gunduz => "Gündüz Modu",
            Mode::Custom => "Özel Mod",
        };
        let mut s = format!("Parlaklık Kontrolü ({mode})");
        if self.rows.is_empty() {
            s.push_str("\n• Monitör Bulunamadı");
        }
        for r in &self.rows {
            s.push_str(&format!("\n• {}: %{}", r.name, r.percent));
        }
        s
    }

    fn nid(&self, flags: windows::Win32::UI::Shell::NOTIFY_ICON_DATA_FLAGS) -> NOTIFYICONDATAW {
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            uFlags: flags,
            uCallbackMessage: WM_APP_TRAY,
            ..Default::default()
        };
        if let Some(i) = self.icon {
            nid.hIcon = i;
        }
        let tip: Vec<u16> = self.tooltip().encode_utf16().take(127).collect();
        nid.szTip[..tip.len()].copy_from_slice(&tip);
        nid
    }

    fn make_icon(&mut self) {
        let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16) as u32;
        let avg = self.average_percent();
        let night = self.mode == Mode::Gece;
        if let Some(new) = icon::make_hicon(size, avg as f64, night) {
            let old = self.icon.replace(new);
            if let Some(o) = old {
                unsafe {
                    let _ = DestroyIcon(o);
                }
            }
        }
        self.icon_key = Some((avg, night));
    }

    fn add_tray(&mut self) {
        self.make_icon();
        let nid = self.nid(NIF_MESSAGE | NIF_ICON | NIF_TIP);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_ADD, &nid);
        }
    }

    fn request_icon(&mut self) {
        if !self.icon_pending {
            self.icon_pending = true;
            unsafe {
                SetTimer(self.hwnd, TIMER_ICON, 150, None);
            }
        }
    }

    fn update_icon(&mut self) {
        self.icon_pending = false;
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_ICON);
        }
        let key = (self.average_percent(), self.mode == Mode::Gece);
        if Some(key) != self.icon_key {
            self.make_icon();
        }
        let nid = self.nid(NIF_ICON | NIF_TIP);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    fn remove_tray(&mut self) {
        let nid = self.nid(windows::Win32::UI::Shell::NOTIFY_ICON_DATA_FLAGS(0));
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        }
    }

    // ---------------- ayarlar ----------------

    fn schedule_save(&mut self) {
        if !self.save_pending {
            self.save_pending = true;
            unsafe {
                SetTimer(self.hwnd, TIMER_SAVE, 600, None);
            }
        }
    }

    fn flush_save(&mut self) {
        self.save_pending = false;
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_SAVE);
        }
        settings::save(&self.settings);
    }

    fn set_floor(&mut self, value: i32) {
        self.settings.min_brightness = value;
        self.schedule_save();
        if matches!(self.mode, Mode::Auto | Mode::Gece) {
            let t = self.mode_target(self.mode);
            self.apply_preset(t);
        }
        self.after_change();
    }

    // ---------------- menü ----------------

    fn show_menu(&mut self) {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
            let Ok(floor_menu) = CreatePopupMenu() else { return };
            let _ = AppendMenuW(menu, MF_STRING, ID_REFRESH, w!("Monitörleri Yenile"));
            for (i, f) in FLOORS.iter().enumerate() {
                let flags = MF_STRING | if *f == self.settings.min_brightness { MF_CHECKED } else { MF_UNCHECKED };
                let label = wide(&format!("%{f}"));
                let _ = AppendMenuW(floor_menu, flags, ID_FLOOR_BASE + i, PCWSTR(label.as_ptr()));
            }
            let _ = AppendMenuW(menu, MF_POPUP, floor_menu.0 as usize, w!("Gece taban parlaklığı"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let startup_flags = MF_STRING | if startup_enabled() { MF_CHECKED } else { MF_UNCHECKED };
            let _ = AppendMenuW(menu, startup_flags, ID_STARTUP, w!("Windows ile Başlat"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_STRING, ID_QUIT, w!("Çıkış"));

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = TrackPopupMenu(menu, TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_RIGHTALIGN, pt.x, pt.y, 0, self.hwnd, None);
            let _ = PostMessageW(self.hwnd, WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
        }
    }

    fn on_command(&mut self, id: usize) {
        match id {
            ID_REFRESH => {
                self.last_keys = None;
                self.request_scan();
            }
            ID_STARTUP => set_startup(!startup_enabled()),
            ID_QUIT => self.quit(),
            x if (ID_FLOOR_BASE..ID_FLOOR_BASE + FLOORS.len()).contains(&x) => {
                self.set_floor(FLOORS[x - ID_FLOOR_BASE]);
            }
            _ => {}
        }
    }

    fn quit(&mut self) {
        self.flush_save();
        self.remove_tray();
        self.popup.hide();
        self.hw.release();
        unsafe {
            PostQuitMessage(0);
        }
    }
}

// ---------------- Windows'la başlat (kayıt defteri) ----------------

fn run_key(write: bool) -> Option<HKEY> {
    let mut key = HKEY::default();
    let access = if write { KEY_SET_VALUE } else { KEY_QUERY_VALUE };
    let res = unsafe {
        RegOpenKeyExW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"), 0, access, &mut key)
    };
    if res == ERROR_SUCCESS {
        Some(key)
    } else {
        None
    }
}

fn startup_enabled() -> bool {
    let Some(key) = run_key(false) else { return false };
    let res = unsafe { RegQueryValueExW(key, RUN_NAME, None, None, None, None) };
    unsafe {
        let _ = RegCloseKey(key);
    }
    res == ERROR_SUCCESS
}

fn set_startup(on: bool) {
    let Some(key) = run_key(true) else { return };
    unsafe {
        if on {
            if let Ok(exe) = std::env::current_exe() {
                let cmd = wide(&format!("\"{}\"", exe.display()));
                let bytes = std::slice::from_raw_parts(cmd.as_ptr() as *const u8, cmd.len() * 2);
                let _ = RegSetValueExW(key, RUN_NAME, 0, REG_SZ, Some(bytes));
            }
        } else {
            let _ = RegDeleteValueW(key, RUN_NAME);
        }
        let _ = RegCloseKey(key);
    }
}

// ---------------- pencere işlemcileri ----------------

fn loword(v: isize) -> i32 {
    (v & 0xFFFF) as u16 as i16 as i32
}
fn hiword(v: isize) -> i32 {
    ((v >> 16) & 0xFFFF) as u16 as i16 as i32
}

unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if APP.load(Ordering::Relaxed).is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let a = app();
    match msg {
        WM_TIMER => {
            match wp.0 {
                TIMER_FADE => a.fade_step(),
                TIMER_MINUTE => a.minute_tick(),
                TIMER_ICON => a.update_icon(),
                TIMER_SAVE => a.flush_save(),
                _ => {}
            }
            LRESULT(0)
        }
        WM_APP_TRAY => {
            match (lp.0 & 0xFFFF) as u32 {
                WM_LBUTTONUP => {
                    if a.popup.is_visible() {
                        a.popup.hide();
                    } else {
                        a.show_popup();
                    }
                }
                WM_RBUTTONUP => a.show_menu(),
                WM_MBUTTONUP => a.apply_auto_mode(),
                _ => {}
            }
            LRESULT(0)
        }
        WM_APP_SHOW => {
            a.show_popup();
            LRESULT(0)
        }
        WM_CLOSE => {
            a.quit();
            LRESULT(0)
        }
        WM_APP_SCANNED => {
            a.on_scanned();
            LRESULT(0)
        }
        WM_COMMAND => {
            a.on_command(wp.0 & 0xFFFF);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        m if m == a.taskbar_created => {
            a.add_tray();
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub unsafe extern "system" fn popup_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if APP.load(Ordering::Relaxed).is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let a = app();
    match msg {
        WM_TIMER if wp.0 == crate::ui::TIMER_RELEASE => {
            a.popup.release_if_hidden();
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if (wp.0 & 0xFFFF) == 0 && a.popup.is_visible() {
                a.popup.hide();
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (x, y) = (loword(lp.0), hiword(lp.0));
            match a.popup.hit(x, y) {
                Hit::Button(i) => {
                    let modes = [Mode::Auto, Mode::Gece, Mode::Gunduz];
                    if i == 0 {
                        a.apply_auto_mode();
                    } else {
                        a.on_preset(modes[i]);
                    }
                }
                Hit::Slider(i) => {
                    a.popup.dragging = Some(i);
                    SetCapture(hwnd);
                    let v = a.popup.slider_value(i, x);
                    a.set_percent_user(i, v);
                }
                Hit::None => {}
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (x, y) = (loword(lp.0), hiword(lp.0));
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut tme);
            if let Some(i) = a.popup.dragging {
                let v = a.popup.slider_value(i, x);
                if a.rows.get(i).map_or(false, |r| r.percent != v) {
                    a.set_percent_user(i, v);
                }
            } else {
                let h = a.popup.hit(x, y);
                if h != a.popup.hover {
                    a.popup.hover = h;
                    a.popup.render();
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if a.popup.dragging.take().is_some() {
                let _ = ReleaseCapture();
                a.popup.render();
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            if a.popup.hover != Hit::None {
                a.popup.hover = Hit::None;
                a.popup.render();
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = hiword(wp.0 as isize);
            let mut pt = POINT { x: loword(lp.0), y: hiword(lp.0) };
            let _ = ScreenToClient(hwnd, &mut pt);
            if let Hit::Slider(i) = a.popup.hit(pt.x, pt.y) {
                if let Some(cur) = a.rows.get(i).map(|r| r.percent) {
                    let step = if delta > 0 { 3 } else { -3 };
                    a.set_percent_user(i, (cur + step).clamp(0, 100));
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wp.0 as u16 == VK_ESCAPE.0 {
                a.popup.hide();
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// Çalışan kopyaya mesaj gönderir (`--show` için WM_APP_SHOW, `--quit` için WM_CLOSE).
pub fn send_to_running(close: bool) -> bool {
    unsafe {
        match windows::Win32::UI::WindowsAndMessaging::FindWindowW(w!("BritsRsMain"), None) {
            Ok(existing) => {
                let msg = if close { WM_CLOSE } else { WM_APP_SHOW };
                PostMessageW(existing, msg, WPARAM(0), LPARAM(0)).is_ok()
            }
            Err(_) => false,
        }
    }
}

/// Uygulamayı kurar ve ileti döngüsünü çalıştırır. Başka bir kopya açıksa onu öne getirip çıkar.
pub fn run(opts: Options) -> Result<()> {
    unsafe {
        // Tekil çalışma: aynı ada sahip mutex varsa mevcut kopyaya "göster" mesajı gönder
        let _mutex = windows::Win32::System::Threading::CreateMutexW(None, true, w!("Local\\ParlaklikKontrolRs_Tek"))?;
        if windows::Win32::Foundation::GetLastError() == windows::Win32::Foundation::ERROR_ALREADY_EXISTS {
            if let Ok(existing) = windows::Win32::UI::WindowsAndMessaging::FindWindowW(w!("BritsRsMain"), None) {
                let _ = PostMessageW(existing, WM_APP_SHOW, WPARAM(0), LPARAM(0));
            }
            return Ok(());
        }

        let hinst = GetModuleHandleW(None)?;
        let wc = WNDCLASSW {
            lpfnWndProc: Some(main_proc),
            hInstance: hinst.into(),
            lpszClassName: w!("BritsRsMain"),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("BritsRsMain"),
            w!("Parlaklık Kontrolü"),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            None,
            None,
            hinst,
            None,
        )?;

        let settings = settings::load();
        let mode = Mode::parse(&settings.mode);
        let hw = Hardware::new(opts.dry_run, opts.demo);
        let writer = spawn_writer(hw.clone());
        let popup = Popup::new(hwnd, Some(popup_proc), 96)?;

        let app = Box::new(App {
            hwnd,
            popup,
            settings,
            mode,
            rows: Vec::new(),
            target: None,
            hw,
            writer,
            last_keys: None,
            scanning: Arc::new(AtomicBool::new(false)),
            scanned_once: false,
            ready_logged: false,
            icon: None,
            icon_key: None,
            icon_pending: false,
            save_pending: false,
            taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
            sun_cache: None,
            show_started_ms: None,
        });
        APP.store(Box::into_raw(app), Ordering::Relaxed);

        let a = self::app();
        a.add_tray();
        SetTimer(hwnd, TIMER_MINUTE, 60_000, None);
        crate::log::info("başlatıldı");
        a.request_scan();

        let mut msg = windows::Win32::UI::WindowsAndMessaging::MSG::default();
        while windows::Win32::UI::WindowsAndMessaging::GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = windows::Win32::UI::WindowsAndMessaging::TranslateMessage(&msg);
            windows::Win32::UI::WindowsAndMessaging::DispatchMessageW(&msg);
        }
        crate::log::info("kapandı");
    }
    Ok(())
}
