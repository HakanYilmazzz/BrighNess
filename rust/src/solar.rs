//! Çevrimdışı güneş hesabı (NOAA). Python sürümündeki (`brightness.pyw`) formüllerle birebir aynıdır.

use std::f64::consts::PI;

/// Yerel saat (saat dilimi uygulanmış), saniye çözünürlüğünde.
#[derive(Clone, Copy, Debug)]
pub struct LocalTime {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

/// Konum ve UTC farkı (saat).
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub lat: f64,
    pub lon: f64,
    pub tz: f64,
}

fn is_leap(y: i32) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

/// Yılın kaçıncı günü (1..=366).
pub fn day_of_year(y: i32, m: u32, d: u32) -> u32 {
    const CUM: [u32; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let mut n = CUM[(m - 1) as usize] + d;
    if m > 2 && is_leap(y) {
        n += 1;
    }
    n
}

/// Güneşin ufuktan yüksekliği (derece).
pub fn solar_altitude(t: &LocalTime, p: &Place) -> f64 {
    let doy = day_of_year(t.year, t.month, t.day) as f64;
    let gamma = (2.0 * PI / 365.0) * (doy - 1.0 + (t.hour as f64 - 12.0) / 24.0);

    let eqtime = 229.18
        * (0.000075 + 0.001868 * gamma.cos() - 0.032077 * gamma.sin()
            - 0.014615 * (2.0 * gamma).cos()
            - 0.040849 * (2.0 * gamma).sin());

    let decl = 0.006918 - 0.399912 * gamma.cos() + 0.070257 * gamma.sin()
        - 0.006758 * (2.0 * gamma).cos()
        + 0.000907 * (2.0 * gamma).sin()
        - 0.002697 * (3.0 * gamma).cos()
        + 0.00148 * (3.0 * gamma).sin();

    let time_offset = eqtime + 4.0 * p.lon - 60.0 * p.tz;
    let tst = t.hour as f64 * 60.0 + t.minute as f64 + t.second as f64 / 60.0 + time_offset;

    let ha = ((tst / 4.0) - 180.0).to_radians();
    let lat = p.lat.to_radians();

    let sin_alpha = (lat.sin() * decl.sin() + lat.cos() * decl.cos() * ha.cos()).clamp(-1.0, 1.0);
    sin_alpha.asin().to_degrees()
}

/// Güneş yüksekliğini %0-100 parlaklığa çevirir; `min_brightness` alt sınırdır.
pub fn altitude_to_brightness(alt: f64, min_brightness: i32) -> i32 {
    let b = if alt <= -6.0 {
        0
    } else if alt >= 45.0 {
        100
    } else {
        let norm = (alt + 6.0) / 51.0;
        // Python'daki round() çifte yuvarlar; aynı davranış için ties_even
        (100.0 * (norm * (PI / 2.0)).sin()).round_ties_even() as i32
    };
    b.clamp(min_brightness, 100.max(min_brightness))
}

pub fn auto_brightness(t: &LocalTime, p: &Place, min_brightness: i32) -> i32 {
    altitude_to_brightness(solar_altitude(t, p), min_brightness)
}

/// Gün doğumu ve batımı, günün dakikası (0..1439) olarak.
pub fn sun_times(y: i32, m: u32, d: u32, p: &Place) -> (Option<u32>, Option<u32>) {
    let at = |minute: u32| LocalTime {
        year: y,
        month: m,
        day: d,
        hour: minute / 60,
        minute: minute % 60,
        second: 0,
    };
    let mut rise = None;
    let mut set = None;
    let mut prev = solar_altitude(&at(0), p);
    for minute in 1..1440u32 {
        let alt = solar_altitude(&at(minute), p);
        if prev < 0.0 && alt >= 0.0 && rise.is_none() {
            rise = Some(minute);
        }
        if prev >= 0.0 && alt < 0.0 {
            set = Some(minute);
        }
        prev = alt;
    }
    (rise, set)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn balikesir() -> Place {
        Place { lat: 39.6484, lon: 27.8826, tz: 3.0 }
    }

    #[test]
    fn night_is_floor_and_noon_is_high() {
        let p = balikesir();
        let night = LocalTime { year: 2026, month: 10, day: 26, hour: 3, minute: 0, second: 0 };
        let noon = LocalTime { year: 2026, month: 10, day: 26, hour: 13, minute: 0, second: 0 };
        assert_eq!(auto_brightness(&night, &p, 10), 10);
        assert!(auto_brightness(&noon, &p, 10) > 90);
    }

    #[test]
    fn sunrise_before_sunset() {
        let (r, s) = sun_times(2026, 10, 26, &balikesir());
        assert!(r.unwrap() < s.unwrap());
    }

    #[test]
    fn leap_year_day_of_year() {
        assert_eq!(day_of_year(2024, 3, 1), 61);
        assert_eq!(day_of_year(2026, 3, 1), 60);
    }
}
