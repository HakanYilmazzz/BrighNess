//! Monitör parlaklığı: Windows Monitor Configuration API (DDC/CI, dxva2).
//! Python sürümünün `screen_brightness_control`'ünün yaptığı işin doğrudan sistem çağrılarıyla karşılığı.

use std::collections::HashMap;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Instant;

use windows::Win32::Devices::Display::{
    DestroyPhysicalMonitor, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
    GetPhysicalMonitorsFromHMONITOR, SetMonitorBrightness, PHYSICAL_MONITOR,
};
use windows::Win32::Foundation::{BOOL, HANDLE, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};

use crate::util::from_wide;

#[derive(Clone, Debug)]
pub struct ScanItem {
    /// Ayarlarda kullanılan sabit anahtar (açıklama + sıra)
    pub key: String,
    /// Arayüzde gösterilen ad
    pub name: String,
    /// Okunabildiyse mevcut parlaklık (%)
    pub percent: Option<i32>,
}

struct Phys {
    key: String,
    handle: isize,
    min: u32,
    max: u32,
}

pub struct Hardware {
    phys: Mutex<Vec<Phys>>,
    last_written: Mutex<HashMap<String, i32>>,
    /// DDC/CI çağrıları aynı anda tek iş parçacığından yapılır
    ddc: Mutex<()>,
    /// true: donanıma yazma (ölçüm ve deneme için)
    pub dry_run: bool,
    /// true: gerçek monitör yerine sahte liste (ekran görüntüsü ve test için)
    pub demo: bool,
}

unsafe extern "system" fn enum_proc(hmon: HMONITOR, _hdc: HDC, _rc: *mut RECT, lparam: LPARAM) -> BOOL {
    let list = &mut *(lparam.0 as *mut Vec<HMONITOR>);
    list.push(hmon);
    BOOL(1)
}

impl Hardware {
    pub fn new(dry_run: bool, demo: bool) -> Arc<Hardware> {
        Arc::new(Hardware {
            phys: Mutex::new(Vec::new()),
            last_written: Mutex::new(HashMap::new()),
            ddc: Mutex::new(()),
            dry_run,
            demo,
        })
    }

    /// Bağlı monitörleri ve mevcut parlaklıklarını okur.
    pub fn scan(&self) -> Vec<ScanItem> {
        if self.demo {
            return vec![
                ScanItem { key: "demo0".into(), name: "Monitör 1".into(), percent: Some(18) },
                ScanItem { key: "demo1".into(), name: "Dell S2721HS".into(), percent: Some(62) },
            ];
        }
        let t0 = Instant::now();

        let mut hmons: Vec<HMONITOR> = Vec::new();
        unsafe {
            let _ = EnumDisplayMonitors(
                HDC::default(),
                None,
                Some(enum_proc),
                LPARAM(&mut hmons as *mut Vec<HMONITOR> as isize),
            );
        }

        let _guard = self.ddc.lock().unwrap();
        let mut items = Vec::new();
        let mut fresh: Vec<Phys> = Vec::new();
        let mut seen: HashMap<String, u32> = HashMap::new();

        for hmon in hmons {
            let mut count = 0u32;
            if unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut count) }.is_err() || count == 0 {
                continue;
            }
            let mut arr = vec![PHYSICAL_MONITOR::default(); count as usize];
            if unsafe { GetPhysicalMonitorsFromHMONITOR(hmon, &mut arr) }.is_err() {
                continue;
            }
            for p in arr {
                // yapı "packed": alanları referans almadan önce kopyala
                let desc_buf = p.szPhysicalMonitorDescription;
                let phys_handle = p.hPhysicalMonitor;
                let desc = from_wide(&desc_buf);
                let n = seen.entry(desc.clone()).or_insert(0);
                let key = format!("{desc}#{n}");
                *n += 1;

                let (mut min, mut cur, mut max) = (0u32, 0u32, 0u32);
                let ok = unsafe { GetMonitorBrightness(phys_handle, &mut min, &mut cur, &mut max) } != 0;
                let percent = if ok && max > min {
                    Some((((cur.saturating_sub(min)) as f64) * 100.0 / (max - min) as f64).round() as i32)
                } else {
                    None
                };
                let name = if desc.trim().is_empty() || desc.to_lowercase().contains("generic") {
                    format!("Monitör {}", items.len() + 1)
                } else {
                    desc.clone()
                };
                items.push(ScanItem { key: key.clone(), name, percent });
                fresh.push(Phys { key, handle: phys_handle.0 as isize, min, max });
            }
        }

        // eski tutamaçları bırak, yenileri sakla
        let mut slot = self.phys.lock().unwrap();
        for old in slot.drain(..) {
            unsafe {
                let _ = DestroyPhysicalMonitor(HANDLE(old.handle as _));
            }
        }
        *slot = fresh;
        drop(slot);

        crate::log::info(&format!("tarama: {} monitör, {} ms", items.len(), t0.elapsed().as_millis()));
        items
    }

    /// Ekrandan okunan değeri bilinen son değer olarak işler (monitörün kendi düğmeleriyle değişmiş olabilir).
    pub fn note_known(&self, key: &str, percent: i32) {
        self.last_written.lock().unwrap().insert(key.to_string(), percent);
    }

    /// Parlaklığı yazar. Aynı değer zaten yazıldıysa atlar.
    pub fn write(&self, key: &str, percent: i32) {
        let percent = percent.clamp(0, 100);
        {
            let mut last = self.last_written.lock().unwrap();
            if last.get(key) == Some(&percent) {
                return;
            }
            last.insert(key.to_string(), percent);
        }
        if self.dry_run || self.demo {
            return;
        }
        let _guard = self.ddc.lock().unwrap();
        let phys = self.phys.lock().unwrap();
        if let Some(p) = phys.iter().find(|p| p.key == key) {
            let value = p.min + ((percent as u32) * (p.max - p.min) + 50) / 100;
            let ok = unsafe { SetMonitorBrightness(HANDLE(p.handle as _), value) } != 0;
            if !ok {
                crate::log::warn(&format!("'{key}' parlaklık ayarı başarısız"));
            }
        }
    }

    pub fn release(&self) {
        let mut slot = self.phys.lock().unwrap();
        for old in slot.drain(..) {
            unsafe {
                let _ = DestroyPhysicalMonitor(HANDLE(old.handle as _));
            }
        }
    }
}

/// Yazma işlerini arka planda yürüten iş parçacığı. Aynı monitör için art arda gelen
/// istekleri tek değere indirir, kanal boşken hiç uyanmaz (bloklayıcı `recv`).
pub fn spawn_writer(hw: Arc<Hardware>) -> mpsc::Sender<(String, i32)> {
    let (tx, rx) = mpsc::channel::<(String, i32)>();
    std::thread::spawn(move || {
        while let Ok(first) = rx.recv() {
            let mut latest: HashMap<String, i32> = HashMap::new();
            latest.insert(first.0, first.1);
            while let Ok(next) = rx.try_recv() {
                latest.insert(next.0, next.1);
            }
            for (key, value) in latest {
                hw.write(&key, value);
            }
        }
    });
    tx
}
