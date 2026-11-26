# Parlaklık Kontrolü — Rust sürümü

`brightness.pyw` (Python / PyQt6) uygulamasının, **native Win32** (`windows` crate, Direct2D + DirectWrite) ile baştan yazılmış çekirdek sürümü.
Amaç: aynı işi yapan iki uygulamanın performansını karşılaştırmak.

## Kapsam

Var: tepsi simgesi (parlaklığa göre çizilen güneş), Güneş / Gece / Gündüz modları, DDC/CI ile monitör kaydırıcıları, yumuşak geçiş (fade),
kayıtlı ayarlar, gece alt sınırı, tek kopya çalışma, Windows ile başlat.
Yok: Night Light ekran katmanı ve güneş eğrisi paneli.

## Derleme

```powershell
# GNU araç zinciri (MinGW kurmadan): rustup default stable-x86_64-pc-windows-gnu
cargo build --release
cargo test --release
```

`windows` crate'i bilerek 0.58 sürümüne sabit: sonraki sürümler GNU hedefinde `dlltool`/`as` ister.

## Çalıştırma

```powershell
.\target\release\brits.exe                 # normal
.\target\release\brits.exe --show          # çalışan kopyada popup'ı aç
.\target\release\brits.exe --quit          # çalışan kopyayı kapat
.\target\release\brits.exe --no-hw-write --config-dir C:\tmp\cfg   # ölçüm/test: donanıma yazmaz
.\target\release\brits.exe --bench-compute # hesaplama mikro ölçümleri
```

Ayarlar `%APPDATA%\ParlaklikKontrolRs` altında tutulur (Python sürümünün klasöründen ayrı).

## Ölçüm sonuçları (aynı makine, 2 monitör, DDC/CI okuma gerçek, yazma kapalı)

| Ölçüm | Python (PyQt6) | Rust |
|---|---|---|
| Başlangıç → hazır (medyan, 5 koşu) | 564 ms | 153 ms |
| Bellek, boşta, çalışma kümesi | 69,6 MB | 11,0 MB |
| Bellek, boşta, özel çalışma kümesi | 25,9 MB | 1,2 MB |
| Bellek, popup açıkken, çalışma kümesi | 75,5 MB | 24,4 MB |
| Bellek, popup açıkken, özel çalışma kümesi | 28,8 MB | 5,1 MB |
| Boşta CPU (75 sn) | ~99 bin döngü/sn | ~17 bin döngü/sn |
| Popup ilk açılış (tetikten görünüre) | 19,1 ms | 21,7 ms |
| Tutamaç sayısı (boşta) | 797 | 139 |
| Dağıtım boyutu | Python 310 MB + PyQt6 549 MB | tek exe, 464 KB |

Hesaplama mikro ölçümleri (ns/işlem):

| İş | Python | Rust | Oran |
|---|---|---|---|
| Güneş açısına göre parlaklık | 2.610 | 233 | ~11x |
| Gün doğumu/batımı (1440 dk tarama) | 4.323.695 | 257.606 | ~17x |
| Gün eğrisi (145 nokta) | 455.299 | 30.357 | ~15x |
| Tepsi simgesi çizimi (32x32) | 155.000 | 301.088 | 0,5x (Qt daha hızlı) |

Notlar:
- Popup ilk açılışında Rust, Direct2D/DirectWrite nesnelerini o anda oluşturur; bu yüzden Python ile aynı seviyede. Popup kapanınca 20 sn sonra bu nesneler bırakılır.
- Simge çizimi Rust'ta kendi yazdığım küçük rasterleştiriciyle yapılıyor; Qt'nin hazır çizicisi ~2 kat hızlı. Mutlak değer yine de mikro saniye düzeyi.
- Monitör taraması donanıma bağlı (DDC/CI ~100-130 ms), dile bağlı değil.
- Başlangıç süresi "tepsi kuruldu ve ilk tarama bitti" işaretine kadar ölçüldü.
- Yalnızca masaüstü DDC/CI monitörleri denendi.

Ölçüm betikleri `bench/` klasöründe.
