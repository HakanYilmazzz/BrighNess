# ☀️ Windows Parlaklık Kontrolü (System Tray App)

![Rust](https://img.shields.io/badge/Rust-stable-orange.svg)
![UI](https://img.shields.io/badge/UI-Native%20Win32%20%2B%20Direct2D-blue.svg)
![OS](https://img.shields.io/badge/OS-Windows-0078D7.svg)
![License](https://img.shields.io/badge/License-MIT-green.svg)

Windows için çoklu monitör destekli, **%100 çevrimdışı güneş yüksekliği (NOAA)** hesabıyla çalışan, sistem tepsisinde duran hafif bir parlaklık kontrol uygulaması.
Rust ile **native Win32** (Direct2D + DirectWrite) olarak yazıldı: tek exe, ek çalışma zamanı yok, boşta yaklaşık 11 MB bellek.

---

## 📸 Arayüz

![Parlaklık Kontrolü Arayüzü](ss.png)

---

## ✨ Özellikler

- 🌅 **Güneş Modu**: İnternet gerektirmez. Konumundaki güneş yüksekliğinden parlaklığı hesaplar, dakikada bir günceller. Popup'ta güneş yüksekliği, hedef parlaklık, gün doğumu ve batımı görünür.
- 🌙 **Gece taban parlaklığı**: Otomatik ve Gece modunda ekran tamamen kararmaz. Alt sınır varsayılan %10, tepsi menüsünden (%0 / 5 / 10 / 15 / 20 / 30) değiştirilir.
- 🎨 **Hazır modlar**: Güneş, Gece, Gündüz tek tıkla, yumuşak geçişle. Kaydırıcı elle (fare ya da tekerlek) değiştirilince "Özel Mod" olur.
- 🖥️ **Çoklu monitör (DDC/CI)**: Her monitör için ayrı kaydırıcı. Popup her açıldığında monitörler yeniden taranır, takılıp çıkarılanlar algılanır.
- ⚡ **Arayüzü bekletmeyen donanım erişimi**: Tarama ve parlaklık yazma ayrı iş parçacıklarında yapılır, aynı monitöre art arda gelen yazmalar tek değere indirilir.
- 💾 **Ayarlar hatırlanır**: Son mod ve özel moddaki monitör değerleri yeniden başlatınca korunur.
- 🔍 **Yüksek DPI**: Monitör başına DPI farkındalığı, her ölçekte keskin çizim.
- 📌 **Tepsi**: Simge parlaklığa göre çizilen bir güneş. Üzerine gelince mod ve monitör değerleri görünür. Sol tık popup, orta tık Güneş Modu, sağ tık menü.
- 🔒 **Tekil çalışma**: Uygulama açıkken tekrar başlatılırsa mevcut popup açılır.
- 🔄 **Windows ile başlat**: Tepsi menüsünden `HKCU\...\Run` kaydı açılıp kapatılır.

---

## 🛠️ Derleme

[Rust](https://rustup.rs) gerekir. MinGW kurmadan GNU araç zinciriyle de derlenir:

```powershell
rustup default stable-x86_64-pc-windows-gnu   # isteğe bağlı; MSVC araç zinciri de olur
cargo build --release
cargo test --release
```

Çıktı: `target\release\brits.exe` (yaklaşık 460 KB).

> `windows` crate'i bilerek 0.58 sürümüne sabitlendi: sonraki sürümler GNU hedefinde `dlltool` ve `as` ister.

> **Antivirüs notu:** İmzasız yeni bir exe olduğu için bazı antivirüsler (ör. Kaspersky "VHO:Trojan.Win32.Agent.gen") sezgisel olarak işaretleyebilir. Kaynak kod buradadır; gerekirse `target` klasörünü dışlamalara ekle.

## 🚀 Çalıştırma

```powershell
.\target\release\brits.exe                    # tepsiye yerleşir
.\target\release\brits.exe --show             # çalışan kopyada popup'ı aç
.\target\release\brits.exe --quit             # çalışan kopyayı kapat
.\target\release\brits.exe --bench-compute    # hesaplama mikro ölçümleri
.\target\release\brits.exe --no-hw-write --config-dir C:\tmp\cfg   # test: donanıma yazmaz, ayrı ayar klasörü
```

> **Not:** "Windows ile Başlat" kaydı exe'nin tam yolunu saklar. Exe'yi taşırsan menüden seçeneği kapatıp yeniden aç.

---

## ⚙️ Ayar ve günlük dosyaları

Hepsi `%APPDATA%\ParlaklikKontrolRs\` altında:

| Dosya | Ne işe yarar |
| :--- | :--- |
| `settings.json` | Kalıcı ayarlar. Elle de düzenlenebilir (uygulama kapalıyken). |
| `app.log` | Olay ve hata günlüğü. |

`settings.json` anahtarları:

| Anahtar | Varsayılan | Açıklama |
| :--- | :--- | :--- |
| `lat`, `lon` | 39.6484, 27.8826 | Güneş hesabı için konum |
| `tz_offset` | `null` | `null` ise sistem saat dilimi kullanılır |
| `min_brightness` | 10 | Gece/otomatik modda en düşük parlaklık (%) |
| `mode` | `auto` | `auto`, `gece`, `gunduz`, `custom` |
| `custom_values` | `{}` | Özel modda monitör başına parlaklık |

---

## 🗂️ Proje yapısı

| Dosya | İçerik |
| :--- | :--- |
| `src/main.rs` | Komut satırı seçenekleri, giriş noktası |
| `src/app.rs` | Uygulama mantığı, tepsi, menü, zamanlayıcılar, pencere iletileri |
| `src/ui.rs` | Popup: yerleşim, Direct2D/DirectWrite çizimi, katmanlı pencere |
| `src/monitors.rs` | DDC/CI ile monitör tarama ve parlaklık yazma |
| `src/solar.rs` | NOAA güneş yüksekliği ve parlaklık eğrisi |
| `src/icon.rs` | Tepsi simgesi çizimi (kendi rasterleştiricisi) |
| `src/settings.rs`, `src/log.rs`, `src/util.rs` | Ayarlar, günlük, yardımcılar |
| `bench/` | Etkileşim testi (`functest.ps1`) ve ölçüm betiği (`bench.ps1`) |

---

## 📊 Python sürümüyle karşılaştırma

Uygulama önceden Python (PyQt6) ile yazılmıştı; Rust'a geçince aynı makinede (2 monitör, DDC/CI okuma gerçek, yazma kapalı) ölçüldü:

| Ölçüm | Python (PyQt6) | Rust |
| :--- | :--- | :--- |
| Başlangıç → hazır (medyan, 5 koşu) | 564 ms | **153 ms** |
| Boşta bellek (çalışma kümesi) | 69,6 MB | **11,0 MB** |
| Boşta bellek (özel çalışma kümesi) | 25,9 MB | **1,2 MB** |
| Popup açıkken bellek (çalışma kümesi) | 75,5 MB | **24,4 MB** |
| Boşta CPU (75 sn) | ~99 bin döngü/sn | **~17 bin döngü/sn** |
| Popup ilk açılış | 19,1 ms | 21,7 ms |
| Tutamaç sayısı (boşta) | 797 | **139** |
| Dağıtım boyutu | Python 310 MB + PyQt6 549 MB | **tek exe, ~460 KB** |

Hesaplama mikro ölçümleri (ns/işlem):

| İş | Python | Rust |
| :--- | :--- | :--- |
| Güneş açısına göre parlaklık | 2.610 | **233** (~11x) |
| Gün doğumu/batımı (1440 dk tarama) | 4.323.695 | **257.606** (~17x) |
| Gün eğrisi (145 nokta) | 455.299 | **30.357** (~15x) |
| Tepsi simgesi çizimi (32x32) | **155.000** | 301.088 |

Notlar: Simge çizimi kendi yazılmış küçük bir rasterleştiriciyle yapılıyor; Qt'nin hazır çizicisi yaklaşık 2 kat hızlıydı. Popup ilk açılışta çizim nesneleri o anda oluşturulduğu için iki sürüm birbirine yakın; popup 20 sn kapalı kalınca bu nesneler bırakılır. Monitör taraması donanıma bağlıdır (~100-130 ms). Python sürümündeki Gece Işığı katmanı ve güneş eğrisi paneli Rust sürümünde yok.

Python sürümünün son hali git geçmişinde [`python-son`](https://github.com/HakanYilmazzz/BrighNess/tree/python-son) etiketiyle duruyor.

---

## 📄 Lisans

Bu proje **MIT Lisansı** altında serbestçe kullanılabilir ve geliştirilebilir.
