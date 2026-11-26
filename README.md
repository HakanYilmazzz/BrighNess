# ☀️ Windows Parlaklık Kontrolü (System Tray App)

![Python](https://img.shields.io/badge/Python-3.8+-blue.svg)
![GUI](https://img.shields.io/badge/GUI-PyQt6-green.svg)
![OS](https://img.shields.io/badge/OS-Windows-0078D7.svg)
![License](https://img.shields.io/badge/License-MIT-orange.svg)

Windows için çoklu monitör destekli, Windows 11 koyu temalı, **%100 çevrimdışı güneş yüksekliği (NOAA)** hesabıyla çalışan bir sistem tepsisi parlaklık kontrol uygulaması.

---

## 📸 Arayüz

![Parlaklık Kontrolü Arayüzü](ss.png)

---

## ✨ Özellikler

- 🌅 **Güneş Modu**: İnternet gerektirmez. Konumundaki güneş yüksekliğinden parlaklığı yumuşak bir sinüs eğrisiyle hesaplar ve dakikada bir günceller.
- 📈 **Güneş paneli**: Şu anki güneş yüksekliğini, otomatik hedef parlaklığı, gün doğumu/batımını ve bugünün parlaklık eğrisini (şimdiki anı gösteren işaretle) gösterir.
- 🌙 **Gece taban parlaklığı**: Otomatik ve Gece modunda ekran artık tamamen kararmaz. Alt sınır varsayılan %10, tepsi menüsünden (%0 / 5 / 10 / 15 / 20 / 30) değiştirilir.
- 💾 **Ayarlar hatırlanır**: Son mod, Gece Işığı durumu ve şiddeti, özel moddaki monitör değerleri yeniden başlatınca korunur.
- 🖥️ **Çoklu monitör ve sıcak takma**: Monitör takılıp çıkarıldığında arayüz yeniden kurulur, pencere içeriğe göre boyutlanır (1, 2, 3+ monitör).
- ⚡ **Arayüzü bekletmeyen donanım erişimi**: Monitör tarama (DDC/CI okuma) ve parlaklık yazma ayrı iş parçacıklarında yapılır. Popup açılırken arayüz donmaz, aynı monitör için art arda gelen yazmalar tek değere indirilir.
- 🔥 **Gece Işığı filtresi**: Windows API'lerine dokunmadan, tıklamaları geçiren, şiddeti ayarlanabilir turuncu bir katman çizer.
- 🎨 **Hazır profiller**: Güneş, Gece, Gündüz tek tıkla. Slider elle (fare, klavye ya da tekerlek) değiştirilince "Özel Mod" olur.
- 🔒 **Tekil çalışma**: Uygulama açıkken tekrar başlatılırsa mevcut pencere öne gelir.
- 📌 **Tepsi**: Fareyle üzerine gelince mod ve monitör parlaklıkları görünür. Ortadaki tuş Güneş Modu'nu açar. Simge yalnızca parlaklık ya da mod değişince yeniden çizilir (sürekli animasyon yok).
- 🔄 **Windows ile başlat**: Tepsi menüsünden `HKCU\...\Run` kaydı açılıp kapatılır.

---

## ⚙️ Ayar ve günlük dosyaları

Hepsi `%APPDATA%\ParlaklikKontrol\` altında:

| Dosya | Ne işe yarar |
| :--- | :--- |
| `settings.json` | Kalıcı ayarlar. Elle de düzenlenebilir (uygulama kapalıyken). |
| `app.log` | Hata ve olay günlüğü (256 KB'ta döner, `pythonw` altında konsol olmadığı için burada tutulur). |

`settings.json` anahtarları:

| Anahtar | Varsayılan | Açıklama |
| :--- | :--- | :--- |
| `lat`, `lon` | 39.6484, 27.8826 | Güneş hesabı için konum |
| `tz_offset` | `null` | `null` ise sistem saat dilimi kullanılır |
| `min_brightness` | 10 | Gece/otomatik modda en düşük parlaklık (%) |
| `mode` | `auto` | `auto`, `gece`, `gunduz`, `custom` |
| `night_light`, `night_light_strength` | `false`, 15 | Gece Işığı durumu ve şiddeti |
| `custom_values` | `{}` | Özel modda monitör başına parlaklık |

---

## 🛠️ Kurulum

```bash
pip install -r requirements.txt
```

## 🚀 Çalıştırma

```bash
pythonw brightness.pyw
```

> **Not:** "Windows ile Başlat" kaydı, betiğin ve Python'un tam yolunu saklar. Proje klasörünü taşırsan ya da Python'u başka bir dizine kurarsan menüden seçeneği kapatıp yeniden aç.

---

## 🦀 Rust sürümü ve performans karşılaştırması

Aynı uygulamanın çekirdeği (tepsi simgesi, Güneş/Gece/Gündüz modları, DDC/CI kaydırıcıları, geçiş, kayıtlı ayarlar, gece alt sınırı) **native Win32** ile Rust'ta yeniden yazıldı: [`rust/`](rust/). Gece Işığı katmanı ve güneş eğrisi paneli Rust sürümünde yok.

Ölçüm aynı makinede, 2 monitörle, DDC/CI okuması gerçek, parlaklık yazma kapalı yapıldı:

| Ölçüm | Python (PyQt6) | Rust |
| :--- | :--- | :--- |
| Başlangıç → hazır (medyan, 5 koşu) | 564 ms | **153 ms** |
| Boşta bellek (çalışma kümesi) | 69,6 MB | **11,0 MB** |
| Boşta bellek (özel çalışma kümesi) | 25,9 MB | **1,2 MB** |
| Popup açıkken bellek (çalışma kümesi) | 75,5 MB | **24,4 MB** |
| Boşta CPU (75 sn) | ~99 bin döngü/sn | **~17 bin döngü/sn** |
| Popup ilk açılış | 19,1 ms | 21,7 ms |
| Tutamaç sayısı (boşta) | 797 | **139** |
| Dağıtım boyutu | Python 310 MB + PyQt6 549 MB | **tek exe, 464 KB** |

Hesaplama mikro ölçümleri (ns/işlem):

| İş | Python | Rust |
| :--- | :--- | :--- |
| Güneş açısına göre parlaklık | 2.610 | **233** (~11x) |
| Gün doğumu/batımı (1440 dk tarama) | 4.323.695 | **257.606** (~17x) |
| Gün eğrisi (145 nokta) | 455.299 | **30.357** (~15x) |
| Tepsi simgesi çizimi (32x32) | **155.000** | 301.088 |

Notlar: Simge çizimi Rust'ta kendi yazdığım küçük çiziciyle yapılıyor, Qt'nin hazır çizicisi yaklaşık 2 kat hızlı. Popup ilk açılışında Rust'ın çizim nesneleri o anda oluşturulduğu için iki sürüm birbirine yakın. Monitör taraması donanıma bağlı, dile bağlı değil. Yalnızca masaüstü DDC/CI monitörleri denendi. Ayrıntılar ve ölçüm betikleri: [`rust/README.md`](rust/README.md).

---

## 📄 Lisans

Bu proje **MIT Lisansı** altında serbestçe kullanılabilir ve geliştirilebilir.
