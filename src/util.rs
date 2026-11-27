//! Küçük yardımcılar: UTF-16, yerel saat, saat dilimi, epoch.

use crate::solar::LocalTime;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Time::GetTimeZoneInformation;

/// Sonu NUL ile biten UTF-16 dizi.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// NUL'a kadar olan UTF-16 diziyi String'e çevirir.
pub fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

pub fn local_time() -> LocalTime {
    let t = unsafe { GetLocalTime() };
    LocalTime {
        year: t.wYear as i32,
        month: t.wMonth as u32,
        day: t.wDay as u32,
        hour: t.wHour as u32,
        minute: t.wMinute as u32,
        second: t.wSecond as u32,
    }
}

/// Sistemin şu anki UTC farkı (saat). Yaz saati uygulaması varsa dahildir.
pub fn tz_offset_hours() -> f64 {
    let mut info = Default::default();
    let id = unsafe { GetTimeZoneInformation(&mut info) };
    // id: 1 = standart, 2 = gün ışığından yararlanma
    let extra = if id == 2 { info.DaylightBias } else { info.StandardBias };
    -((info.Bias + extra) as f64) / 60.0
}

pub fn epoch_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}
