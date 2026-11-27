//! Kalıcı ayarlar. Python sürümüyle aynı JSON anahtarları, ayrı bir klasörde
//! (`%APPDATA%\ParlaklikKontrolRs`), böylece iki sürüm birbirinin dosyasını bozmaz.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;

static CONFIG_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Ayar klasörünü komut satırından değiştirmek için (test ve karşılaştırma ölçümleri).
pub fn set_config_dir(path: PathBuf) {
    let _ = CONFIG_DIR.set(path);
}

pub fn config_dir() -> PathBuf {
    CONFIG_DIR
        .get_or_init(|| {
            let base = std::env::var_os("APPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."));
            base.join("ParlaklikKontrolRs")
        })
        .clone()
}

pub fn settings_path() -> PathBuf {
    config_dir().join("settings.json")
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    pub lat: f64,
    pub lon: f64,
    /// `None`: sistem saat dilimi kullanılır
    pub tz_offset: Option<f64>,
    /// Gece/otomatik modda inilecek en düşük parlaklık (%)
    pub min_brightness: i32,
    /// auto | gece | gunduz | custom
    pub mode: String,
    pub night_light: bool,
    pub night_light_strength: i32,
    /// Özel modda monitör başına parlaklık
    pub custom_values: BTreeMap<String, i32>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            lat: 39.6484,
            lon: 27.8826,
            tz_offset: None,
            min_brightness: 10,
            mode: "auto".to_string(),
            night_light: false,
            night_light_strength: 15,
            custom_values: BTreeMap::new(),
        }
    }
}

impl Settings {
    fn sanitize(mut self) -> Self {
        if !matches!(self.mode.as_str(), "auto" | "gece" | "gunduz" | "custom") {
            self.mode = "auto".to_string();
        }
        self.min_brightness = self.min_brightness.clamp(0, 50);
        self.night_light_strength = self.night_light_strength.clamp(0, 100);
        for v in self.custom_values.values_mut() {
            *v = (*v).clamp(0, 100);
        }
        self
    }
}

pub fn load() -> Settings {
    match std::fs::read_to_string(settings_path()) {
        Ok(text) => match serde_json::from_str::<Settings>(&text) {
            Ok(s) => s.sanitize(),
            Err(e) => {
                crate::log::warn(&format!("Ayar dosyası okunamadı, varsayılanlar kullanılıyor: {e}"));
                Settings::default()
            }
        },
        Err(_) => Settings::default(),
    }
}

pub fn save(s: &Settings) {
    let dir = config_dir();
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = settings_path();
    let tmp = path.with_extension("json.tmp");
    match serde_json::to_string_pretty(s) {
        Ok(text) => {
            if std::fs::write(&tmp, text).is_ok() {
                if let Err(e) = std::fs::rename(&tmp, &path) {
                    crate::log::warn(&format!("Ayarlar kaydedilemedi: {e}"));
                }
            }
        }
        Err(e) => crate::log::warn(&format!("Ayarlar serileştirilemedi: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_fixes_bad_values() {
        let mut s = Settings::default();
        s.mode = "bozuk".into();
        s.min_brightness = 900;
        s.custom_values.insert("m".into(), -5);
        let s = s.sanitize();
        assert_eq!(s.mode, "auto");
        assert_eq!(s.min_brightness, 50);
        assert_eq!(s.custom_values["m"], 0);
    }

    #[test]
    fn partial_json_uses_defaults() {
        let s: Settings = serde_json::from_str(r#"{"mode":"gece"}"#).unwrap();
        assert_eq!(s.mode, "gece");
        assert_eq!(s.min_brightness, 10);
    }
}
