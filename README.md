<div align="center">

<img src="docs/hero-banner.jpg" alt="TahaKey — Havit KB900L Hall Effect Control Suite" width="100%" />

# TahaKey

**Havit Gamenote KB900L (%65 · 67 Tuş · Hall Effect) için Açık Kaynak, Saf Donanım, Ultra Hafif Kontrol Yazılımı**

[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011-0B0D11?style=for-the-badge&logo=windows&logoColor=FACC15)](https://github.com/tstman/TahaKey/releases/latest)
[![Built With](https://img.shields.io/badge/Rust-egui%20%2F%20hidapi-0B0D11?style=for-the-badge&logo=rust&logoColor=38BDF8)](https://www.rust-lang.org/)
[![Binary Size](https://img.shields.io/badge/Tek%20EXE-~7.3%20MB-0B0D11?style=for-the-badge&color=FACC15)](https://github.com/tstman/TahaKey/releases/latest)
[![Anti-Cheat](https://img.shields.io/badge/Mod-%25100%20Saf%20Donan%C4%B1m-22C55E?style=for-the-badge)](#%EF%B8%8F-güvenlik-ve-anti-cheat-mimarisi)
[![License](https://img.shields.io/badge/Lisans-MIT-A855F7?style=for-the-badge)](LICENSE)

[**🇹🇷 Türkçe Tanıtım & Rehber**](#-türkçe) • [**🇬🇧 English Overview**](#-english) • [**🛡️ Güvenlik Mimarisi**](#-güvenlik-ve-anti-cheat-mimarisi) • [**🛠️ Kurulum & Derleme**](#️-derleme-ve-kullanım)

</div>

---

## 🇹🇷 Türkçe

**TahaKey**, Havit Gamenote **KB900L** (`VID: 0x3151`, `PID: 0x502D` — Rongyuan RY5088 8K OEM) Hall-Effect manyetik klavye için sıfırdan **Rust** (`eframe/egui` + `hidapi windows-native` + Win32) ile geliştirilmiş, **tarayıcı/WebView/Electron bağımlılığı olmayan** tek dosyalık (`~7.3 MB`) masaüstü kontrol merkezidir.

Fabrika sürücülerinin aksine ayarlarınızı doğrudan klavyenin kendi mikrodenetleyicisine (MCU) yazar; programı kapatsanız bile tüm milimetre, Rapid Trigger, remap ve RGB ayarlarınız donanım belleğinde çalışmaya devam eder.

### ✨ Neden TahaKey?

| Özellik | Standart Web / OEM Sürücüler | **TahaKey** |
| :--- | :--- | :--- |
| **Tek Çalıştırılabilir `.exe`** | Tarayıcı veya ağır arka plan servisi ister | Tek `~7.3 MB` native EXE, kurulum yok (Taşınabilir `TahaKey_Data/`) |
| **59 Hayalet (Ghost) Slot Koruması** | 68 tuş varsayımıyla boş matris slotlarını ezebilir | KB900L'nin 67 aktif tuşunu (`FN = 71`) hedefler, **59 kalibrasyon slotunu korur** |
| **Otomatik İlk-Yazım Yedeği** | Uyarı veya otomatik yedek yok | İlk mutasyon öncesi `backups/initial_backup_*.json` yedeği almadan yazmaz |
| **Anti-Cheat (Saf Donanım)** | Süreç tarayan / hook atan sürücüler | Sıfır global klavye/fare hook (`SetWindowsHookExW` yok), sıfır `SendInput`, sıfır sanal kontrolcü |
| **Türkçe Wootility v5++ Arayüz** | İngilizce/Çince karışık ve kaydırma çubuklu | Kaydırma çubuğusuz (Zero-Scroll), her ayarda **"Nasıl Çalışır?"** Türkçe rehber |

---

### 🚀 Öne Çıkan Özellikler

#### 🎯 Performans, Hall-Effect & Rekabetçi Ayarlar
- **Milimetrik Tetikleme (`0.10 – 3.50 mm`):** Her tuş için ayrı veya grup halinde tetikleme/bırakma mesafesi ve canlı manyetik switch kesit animasyonu.
- **Rapid Trigger & Asimetrik "Rapid Stop":** `Press` ve `Release` hassasiyetini birbirinden bağımsız ayarlama (örn. `0.25 mm Press / 0.10 mm Release` ile anında durma) + **Continuous RT**.
- **Rappy Snappy & Opsiyonel SOCD:** Karşıt tuşlarda (`A`/`D` veya `3`/`4`) derinlik önceliği (Valve/FACEIT uyumlu) veya isteğe bağlı Last-Key-Wins SOCD eşleştirme + **Win-Key Kilidi**.
- **Tachyon Modu (`8000 Hz` Scan Önceliği):** `8000 Hz` polling altında MCU işlem gücünü tamamen tarama hızına ayırmak için RGB animasyonlarını geçici olarak statik tek renge alır, kapatınca önceki RGB efektini birebir geri yükler.
- **Üst Ölü Bölge (Top Deadzone) & Tepki Eğrisi:** Parmağı tuş üzerinde dinlendirirken kazara basımları filtreleme (`Agresif`, `Dengeli`, `Anti-Fatfinger`).
- **Dip Sekme Koruması (`Rebound Guard 0–8 ms`):** Ultra düşük RT'de bottom-out sıçramasından doğan sahte çift basımları önler.
- **Sıcaklık Kayması Telafisi (Auto-Zero Drift) & USB/Zamanlayıcı Koruması:** Oyun sırasında Windows USB Selective Suspend uykusunu engeller ve 10 sn boşta anlarda küçük ısınma kaymalarını sessizce dengeler.

#### 🏹 Hazır Oyun & Çalışma Profilleri (Otomatik `.exe` Geçişi)

<div align="center">
  <img src="docs/profiles-matrix.svg" alt="TahaKey CS2, Knight Online ve Productivity 67-Tuş Profilleri" width="100%" />
</div>

Ön plan penceresine göre otomatik geçiş (veya tek tıkla manuel / kısayolla döngü + RGB onay flaşı):
- **Masaüstü / Varsayılan (`1000 Hz`):** `1.50 mm`, Productivity `Fn` katmanı (`Fn + WASD` yön tuşları, `Q/E/M` ses, `Space` medya, `1..=` → `F1..F12`, `Backspace` → `Del`, `P` → `PrintScreen`).
- **Geliştirme / Çalışma Modu (`1000 Hz`):** `Code.exe`, `WindowsTerminal.exe`, `chrome.exe`, `explorer.exe` için dengeli `1.40 mm` yazım ve Productivity `Fn` katmanı.
- **CS2 (`cs2.exe` · `8000 Hz`):** **Tachyon Modu Açık**, `WASD` `0.20 mm` + `0.15 mm RT`, `Rappy Snappy (A/D)` açık, `SOCD` kapalı (FACEIT/Valve kurallarına uygun).
- **Knight Online — Archer (`KnightOnLine.exe` · `1000 Hz`):**
  - `3, 4, 7, 8` (3-5 Ok / Minor / HP Pot): `0.25 mm` + Continuous RT (`0.20 mm`)
  - `1, 2, 9` (R Attack / Ana Skill / MP Pot): `0.50 mm` + RT (`0.35 mm`)
  - `5, 6, Z, R` ve `WASD`: `0.40 mm` + RT
  - `Enter, Esc, Tab, H, Caps, Win L` (Chat Koruması): `2.00 mm`, RT kapalı
  - %65 düzen için **`Fn + 1..8 → F1..F8`** ve tek tıkla **`Del/PgUp/PgDn → F1..F3`** donanım katmanı, tuşlar üzerinde KO rol rozetleri (`R`, `SKL`, `3x`, `5x`, `LF`, `LUP`, `MNR`, `HP`, `MP`) ve TR saatine (`UTC+3`) göre pasif **BDW / JR / FT** hatırlatıcısı!
- **Knight Online — CC Priest (`1000 Hz`):** `1–8` & `Fn+1..8` Heal/Cure/Buff tuşlarına kalibre `0.30 mm` RT profili.

#### 💡 Donanım RGB Stüdyosu
- Klavye MCU'sunda titreşimsiz çalışan **22 gerçek donanım efekti** (`Sabit Renk`, `Nefes Alma`, `4 Yönlü Dalga`, `Kaleydoskop`, `Yılan`, `Lazer Işını`, `Dijital Yağmur`, `Meteor`, `Tren Dizisi`, `Havai Fişek`, `Dalgalanma`, `Basınca Yak`, vb.).
- **30 FPS Canlı Önizleme (Live Preview):** Her efekt ve yön varyantı sanal 67 tuşlu klavye üzerinde sıfır takılma ile canlı simüle edilir.
- **10 Çalışan 67-Tuş Per-Key (`#13`) Şablonu + Fırça Modu:** Tek tıkla `FPS WASD Pro`, `KO Archer Bar`, `KO CC Priest`, `Karus Kızıl`, `El Morad Buz`, `Cyberpunk Neon`, `Wootility Amber` vb. şablonları donanıma kalıcı yazar + JSON tema dışa/içe aktarma.

#### ⌨️ On-Board Tuş Atama (`Normal` & `Fn` Katmanı) & Canlı Test
- **Sürükle-Bırak Tuş Paleti**, **One-Shot Layer (OSL)**, **`Fn` Kilidi**, **DKS (Dynamic Keystroke)**, **Mod-Tap** ve **8 Donanım Makro Slotu** (doğrudan klavye belleğine yazılır).
- **Canlı Test & Kalibrasyon:** Gerçek zamanlı seyahat grafiği (**Osiloskop**), **Tuş Isı Haritası**, **Switch Bakım / Dip Mesafe (Bottom-Out)** analizi, **Gerçek USB 8000 Hz & Jitter Doğrulayıcı**, **Strafe / KO Ritim Antrenörü** ve tek tık **Sıfır Noktası Kalibrasyonu**.
- **Power User Araçları:** `Ctrl + K` Komut Paleti, `340×54 px` Mini-Bar modu, Windows Sistem Tepsisi, tek satırlık **`KB900L:...`** profil paylaşım kodu, tek tık **ZIP Yedeği**, **Turnuva / Salt-Okunur Mod** ve **Yedek Doğrula / Diff** önizlemesi.

---

### 🛡️ Güvenlik ve Anti-Cheat Mimarisi

<div align="center">
  <img src="docs/architecture.svg" alt="TahaKey Saf Donanım Mimarisi ve Güvenlik Sınırı" width="100%" />
</div>

- **Sadece İzinli Vendor HID Koleksiyonları:** Yalnızca `MI_02` (`Usage Page 0xFFFF`, `Usage 0x0002`) ve `MI_01&COL05` (`0xFFFF / 0x0001`) arayüzleri açılır; standart klavye/fare rapor arayüzlerine yazılmaz.
- **Sıfır Hook, Sıfır Enjeksiyon, Sıfır Sanal Sürücü:** TahaKey kaynak kodunda `SetWindowsHookExW`, `SendInput`, `keybd_event`, `CreateRemoteThread`, `WriteProcessMemory`, `ViGEmBus` gibi hiçbir API yoktur (`src/audit.rs` kaynak kodu denetim testleriyle otomatik doğrulanır).
- **DFU / Factory Reset Kilidi:** Firmware güncelleme, bootloader ve ayarları silen `SET_RESET (0x01)` komutu uygulamada kesinlikle çağrılmaz.
- **İlk Yazım Yedeği & Turnuva Kilidi:** İlk donanım yazımından önce otomatik `backups/initial_backup_*.json` snapshot'ı oluşturulur; yedek doğrulanamazsa yazma reddedilir.

---

### 🛠️ Derleme ve Kullanım

#### Hızlı Başlangıç (Son Kullanıcı)
1. [**Releases**](https://github.com/tstman/TahaKey/releases/latest) sayfasından `TahaKey.exe` dosyasını indirin (kurulum gerektirmez, yanındaki `TahaKey_Data/` klasöründe taşınabilir çalışır).
2. Aynı anda Havit/Rongyuan'ın kendi web veya masaüstü sürücüsü açıksa kapatın (`MI_02` çakışmasını önlemek için).
3. `TahaKey.exe`'yi çalıştırın; çarpıya (`X`) bastığınızda arka planda sistem tepsisinde çalışmaya devam eder (tamamen kapatmak için Tepsi Sağ Tık → **Çıkış (Exit)**).

#### CLI Tanı & Güvenli Test Bayrakları
```powershell
# Yalnızca salt-okunur donanım kimliği, firmware ve switch sağlığı raporu
.\TahaKey.exe --probe

# USB'ye hiçbir değişiklik yazmadan yalnızca ham HID paketlerini simüle et
.\TahaKey.exe --dry-run

# Klavyedeki tüm tabloları hemen JSON yedek dosyasına al
.\TahaKey.exe --backup

# Canlı matris indeks eşleme yardımcısı
.\TahaKey.exe --map-keys

# Doğrudan sistem tepsisinde başlat
.\TahaKey.exe --minimized
```

#### Kaynaktan Derleme (Rust 1.85+)
```bash
git clone https://github.com/tstman/TahaKey.git
cd TahaKey
cargo test
cargo build --release
```
*(Derlenen dosya `target/release/TahaKey.exe` konumunda oluşur.)*

---

## 🇬🇧 English

**TahaKey** is an open-source, pure-hardware desktop configuration suite for the **Havit Gamenote KB900L** (67-key compact 65%, Hall-Effect magnetic switches, `0.10–3.50 mm`, up to `8000 Hz`, Rongyuan RY5088 `VID: 0x3151 / PID: 0x502D`), written in pure **Rust** (`eframe/egui` + `windows-native hidapi`).

It compiles into a single **`~7.3 MB` native Windows binary** with zero WebView/Chromium overhead, zero global input hooks (`SetWindowsHookExW`), zero synthetic key injection (`SendInput`), and zero virtual controller drivers. Everything is stored directly in your keyboard's onboard memory.

### Highlights
- **67-Key Exact Matrix & 59 Ghost-Slot Protection:** Reads/merges hardware snapshots before every 126-entry write so untouched calibration slots can never be overwritten.
- **Safety Gate & Diff Validation:** Automatically captures an untouched `initial_backup_*.json` before the first hardware mutation, includes a Read-Only / Tournament Mode (`DeviceTransport::set_read_only`), dry-run backup diff inspection, and retention pruning.
- **Precision Hall-Effect Tuning:** Per-key actuation (`0.10–3.50 mm`), independent press/release Rapid Trigger + Continuous RT, Top Deadzone & Response Curves, Rebound Guard (`0–8 ms`), **Rappy Snappy** depth priority, optional SOCD, Auto-Zero thermal drift compensation, and `8000 Hz` **Tachyon Mode** with automatic lighting state save/restore.
- **22 Hardware MCU Lighting Effects + Live Preview:** Real-time 30 FPS zero-alloc 67-key preview covering all working `SET_LED` effects and directional variants (`Wave` 4-way, `Snake`, `Kaleidoscope`, `LineWave`, `CircleWave`, `Fireworks`) with verified color-mode bits (`8 = Rainbow`, `7 = Fixed`) and 10 one-click Per-Key `#13` presets.
- **On-Board Remap & Live Diagnostics:** Normal/`Fn` layer drag-and-drop editor, One-Shot Layer, `Fn` Lock, DKS, Mod-Tap, 8 onboard macro slots, real-time oscilloscope, key heatmap, bottom-out maintenance monitor, USB `8000 Hz` / jitter verifier, and compressed single-line `KB900L:...` profile share codes.

### CLI & Build
```powershell
cargo test
cargo build --release
.\target\release\TahaKey.exe --probe
.\target\release\TahaKey.exe --dry-run
```

---

<div align="center">

**Havit Gamenote KB900L (`3151:502D`)** topluluğu için geliştirildi • **MIT Lisansı**

</div>
