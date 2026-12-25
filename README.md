<div align="center">

<img src="docs/tkey-hero-banner.jpg" alt="TKey — Havit Gamenote KB900L & KB9000L Hall Effect Driver & Pure-Hardware Control Suite" width="100%" />

# TKey — Havit KB900L / KB9000L Driver & Control Suite

**Havit Gamenote KB900L (67-Tuş, %65 Kompakt, Hall-Effect, 8000 Hz) için açık kaynaklı, ultra hafif, tek `.exe` native sürücü ve kontrol yazılımı**

[![Rust](https://img.shields.io/badge/Rust-1.85+-0B0D11?style=for-the-badge&logo=rust&logoColor=FACC15)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011-0B0D11?style=for-the-badge&logo=windows&logoColor=FACC15)](https://github.com/tstman/TKey/releases/latest)
[![USB HID](https://img.shields.io/badge/VID%3APID-0x3151%3A0x502D%20(RY5088)-0B0D11?style=for-the-badge&color=38BDF8)](https://github.com/tstman/TKey)
[![Anti-Cheat](https://img.shields.io/badge/Anti--Cheat-Saf%20Donan%C4%B1m%20Modu-0B0D11?style=for-the-badge&color=22C55E)](#%EF%B8%8F-saf-donan%C4%B1m-mimarisi--anti-cheat-g%C3%BCvenli%C4%9Fi)
[![Release](https://img.shields.io/github/v/release/tstman/TKey?style=for-the-badge&color=FACC15&label=Download%20TKey.exe)](https://github.com/tstman/TKey/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-0B0D11?style=for-the-badge&color=A855F7)](LICENSE)

[⚡ Öne Çıkanlar](#-neden-tkey) • [🎬 Canlı GIF Önizlemeleri](#-canl%C4%B1-tu%C5%9F-telemetrisi--grafik-%C3%B6nizlemeleri) • [🎮 Oyun Profilleri](#-haz%C4%B1r-oyun-ve-%C3%BCretkenlik-profilleri) • [🛡️ Güvenlik & Mimarî](#%EF%B8%8F-saf-donan%C4%B1m-mimarisi--anti-cheat-g%C3%BCvenli%C4%9Fi) • [📥 İndir](#-h%C4%B1zl%C4%B1-kurulum) • [❓ SSS](#-s%C4%B1k%C3%A7a-sorulan-sorular-faq--seo) • [🇬🇧 English](#-english-overview)

</div>

---

**TKey**, resmi sürücüde sık yaşanan tarayıcı/WebView hantallığını ortadan kaldırmak için **sıfırdan Rust (`eframe/egui` + `windows-native hidapi`)** ile yazılmış; **Havit Gamenote KB900L** (toplulukta sıklıkla **KB9000L** veya **KB 900L** olarak da aranan `VID: 0x3151 / PID: 0x502D` Rongyuan RY5088 8K Hall-Effect) klavyeler için tek çalıştırılabilir (`TKey.exe`) açık kaynak **driver ve kontrol programıdır**.

> **Arama / Model Notu (`KB900L` vs `KB9000L`):** Google'da sıklıkla yazım hatasıyla **"havit kb9000l driver"** veya **"kb9000l program"** olarak aranan Havit'in 67 tuşlu %65 manyetik (Hall Effect) klavyesinin gerçek donanım modeli **KB900L**'dir (`0x3151:0x502D`). **TKey**, başka hiçbir sürücü veya ek servis kurulumu gerektirmeden doğrudan bu donanımla konuşur.

---

## 🎬 Canlı Tuş Telemetrisi & Grafik Önizlemeleri

### 1. Manyetik Switch Kesiti & Anlık Rapid Trigger Osiloskopu
`0.10 mm – 3.50 mm` arasındaki tuş hareketini gerçek zamanlı dikey switch kesiti ve canlı seyahat osiloskopu üzerinden milimetrik olarak izleyin. Parmağınızı tuştan tamamen kaldırmadan havada tetikleme sıfırlamayı (`Rapid Trigger`) ve bırakış öncelikli asimetrik frenlemeyi (`Rapid Stop`) görsel olarak ayarlayın.

<div align="center">
  <img src="docs/switch-actuation.gif" alt="TKey Manyetik Hall-Effect Switch Kesiti ve Canlı Rapid Trigger Osiloskopu" width="96%" />
</div>

### 2. Canlı 67-Tuş Matrisi, Rappy Snappy (A/D) & Knight Online Kombo Görünümü
Basılan her tuş klavye görseli üzerinde alttan yukarıya anlık milimetre dolumu (`#38BDF8 → #FACC15`) ile parlar. **Rappy Snappy (`A` vs `D`)** aktifken iki tuşa aynı anda basıldığında fiziksel olarak hangisine daha derine basıldığını gerçek zamanlı karşılaştırır.

<div align="center">
  <img src="docs/live-keyboard.gif" alt="TKey Canlı 67-Tuş Basım Matrisi, Rappy Snappy A/D ve Knight Online 3-5 Ok Kombo Önizlemesi" width="96%" />
</div>

### 3. 22 Donanım RGB Efekti & Per-Key Matris Önizleme
Sıfır bellek tahsisli 30 FPS canlı kanvas önizleme motoru, **Fırça / Doldur** araçları ve `SET_LED` / `SET_PIC` donanım yazımı (beyaz sapma düzeltmesi `#FFFFFF → #FAFFFA` ve alt nibble katman koruması dahil). **Tachyon Modu** açıkken `8000 Hz` tarama kararlılığı için dinamik animasyonları otomatik statik renge indirger ve kapatıldığında eski efekti geri yükler.

<div align="center">
  <img src="docs/rgb-modes.gif" alt="TKey 22 Donanım RGB Efekti ve Per-Key Matris Canlı Önizleme" width="96%" />
</div>

---

## ✨ Neden TKey?

| Özellik | Standart Web / OEM Sürücüler | **TKey (Native Rust Suite)** |
| :--- | :--- | :--- |
| **Kurulum & Boyut** | Tarayıcı tabanlı veya ağır arka plan servisi | Tek portable native EXE (~7.6 MB), kurulum yok (`TKey_Data/`) |
| **Anında Otomatik Kayıt** | Her değişiklikte "Uygula" bekletir | Ayar değiştiğinde akıllı debounce ile anında klavyeye yazar |
| **Canlı Switch & Osiloskop** | Yok veya sınırlı | Dikey manyetik switch kesiti, canlı `mm` grafiği, Heatmap & 8K Jitter ölçer |
| **Otomatik Oyun Profilleri** | Manuel seçim | `GetForegroundWindow` ile `.exe` tabanlı tek seferlik otomatik profil geçişi |
| **Güvenli Matris Koruması** | Tüm tabloyu ezme riski | Yalnızca **67 fiziksel tuş** yazılır (`FN = 71`); **59 hayalet slot** donanımdan korunur |
| **Anti-Cheat Uyumluluğu** | Makro/servis çakışmaları | Sıfır global hook (`SetWindowsHookExW = 0`), sıfır `SendInput`, sıfır sanal sürücü |
| **Kapsamlı Türkçe Rehber** | Sadece İngilizce/Çince teknik terimler | Her özellikte sade Türkçe *"Ne İşe Yarar?"* canlı durum kutusu & `(?)` balonu |

---

## 🎮 Hazır Oyun ve Üretkenlik Profilleri

<div align="center">
  <img src="docs/profiles-matrix.svg" alt="TKey Counter-Strike 2, Knight Online ve Productivity 67-Tuş Profilleri" width="100%" />
</div>

- **Counter-Strike 2 (`cs2.exe`) — `8000 Hz` + Tachyon + Rappy Snappy:** `W/A/S/D` tuşlarında `0.20 mm` actuation + asimetrik **Rapid Stop** (`0.15 mm`), `A/D` derinlik öncelikli **Rappy Snappy** (Valve / FACEIT yasal; SOCD varsayılan kapalı) ve `Win` tuşu kilidi.
- **Knight Online — Archer & CC Priest (`KnightOnLine.exe`) — `1000 Hz`:** DX9/DX11 kararlılığı için `1000 Hz`; `3, 4, 7, 8` (3'lü/5'li Ok, Minor, HP) tuşlarında `0.25 mm` + Continuous Rapid Trigger; `Enter / Esc / Tab / Caps` tuşlarında `2.00 mm` chat koruması; **`Fn + 1..8 → F1..F8`** ve **`Del/PgUp/PgDn → F1..F3`** donanım katmanı; canlı KO rol rozetleri (`R, SKL, 3X, 5X, LF, LUP, MNR, HP, MP`) ve pasif **UTC+3 BDW / JR / FT** hatırlatıcı.
- **Masaüstü & Geliştirme (`Code.exe`, `WindowsTerminal.exe`, `chrome.exe`):** `1.40–1.50 mm` dengeli yazım + **Productivity Katmanı** (`Fn+WASD → Yön Okları`, `Fn+Q/E/M → Ses`, `Fn+1..= → F1..F12`, `Fn+Backspace → Delete`).

---

## ⚡ Tam Özellik Listesi

1. **Performans & Sensör Kalibrasyonu (`0.10 – 3.50 mm`):** Per-key / çoklu seçim + sürükle-seç (marquee), hızlı tuş grup seçicileri, Asimetrik Rapid Trigger (`Press` / `Release` / `Continuous RT` / `Rapid Stop`), **Dip Sekme / Rebound Guard (`0–8 ms`)**, **Tepki Eğrileri & Üst Ölü Bölge**, **Rappy Snappy**, **Seçici Yüksek Tarama Odağı**, **Sıfır Noktası Kalibrasyonu** ve boşta **Dinamik Sıcaklık Drift Telafisi (`<= 0.15 mm`)**.
2. **Aydınlatma & Tachyon Modu:** **22 donanım `SET_LED` efekti** + **10 Per-Key Custom şablonu**, Fırça (Brush) & Doldur boyama araçları, **WASAPI Ses Görselleştirici**, **DXGI Ekran Ambilight**, **Katman Bazlı RGB Göstergesi**, **AFK/Ekran Kilidi Akıllı Uyku**, **5 Keycap Renk Teması** ve `8000 Hz` **Tachyon Modu**.
3. **Donanım Tuş Atama & Katmanlar:** **Normal** ve **`Fn` katmanları**, sürükle-bırak tuş paleti (`Temel`, `F1–F12`, `Navigasyon`, `Medya`, `KO Özel`), **One-Shot Layer (OSL)**, **Katman Kilidi (`Fn Lock`)**, **DKS (Dynamic Keystroke)**, **Mod-Tap** ve **On-Board Donanım Makroları (8 slot)**.
4. **Canlı Test, Tanılama & Sistem Araçları:** Gerçek **USB 8000 Hz Polling & Jitter Doğrulayıcı**, **Switch Bakım & Bottom-Out Analizi**, **CS2 Counter-Strafe & KO Kombo Ritim Ölçer**, **Pasif Logitech Superlight 2 DEX Batarya Göstergesi**, **USB Selective Suspend Koruması**, **Hookless Game-Boost (`0.5 ms` timer)**, **Click-Through OSD**, **`Ctrl + K` Komut Paleti**, **Mini-Bar Modu**, **Tek Satırlık Profil Kodu (`KB900L:...`)**, **Localhost Bearer-Token REST/WS API**, **Sistem Tepsisi** ve tek tık **Tam ZIP Yedek / Geri Yükle**.

---

## 🛡️ Saf Donanım Mimarisi & Anti-Cheat Güvenliği

<div align="center">
  <img src="docs/architecture.svg" alt="TKey %100 Saf Donanım Veri Akışı ve Anti-Cheat Güvenlik Mimarisi" width="100%" />
</div>

- **Sıfır Hook, Sıfır Enjeksiyon, Sıfır Sanal Sürücü:** TKey kaynak kodunda `SetWindowsHookExW`, `SendInput`, `keybd_event`, `mouse_event`, `CreateRemoteThread`, `WriteProcessMemory`, `ViGEmBus` gibi hiçbir API bulunmaz. `src/audit.rs` test paketi her derlemede tüm `.rs` kaynaklarını otomatik tarar.
- **Yalnızca Yetkili Vendor HID Arayüzleri:** Sadece **`MI_02`** (`0xFFFF/0x0002`, Feature Report) ve **`MI_01&COL05`** (`0xFFFF/0x0001`, canlı sensör) açılır.
- **Sıfır Firmware/DFU Riski & Ghost Slot Koruması:** Bootloader ve `SET_RESET (0x01)` komutları uygulanmaz. İlk yazma öncesinde tüm donanım tabloları otomatik olarak `TKey_Data/backups/initial_backup_*.json` dosyasına yedeklenir; 126 slotlu matrisin yalnızca 67 fiziksel tuşu değiştirilir, **59 hayalet slot** donanım snapshot'ından korunur.

---

## 📥 Hızlı Kurulum

### Hazır `.exe` İndir (Kurulum Yok)
1. [**Releases**](https://github.com/tstman/TKey/releases/latest) sayfasından `TKey.exe` dosyasını indirin (yanındaki `TKey_Data/` klasöründe taşınabilir çalışır; eski `TahaKey_Data/` klasörünüz varsa ilk açılışta otomatik taşınır).
2. Havit'in orijinal sürücüsü açıksa kapatın (`MI_02` arayüzüne aynı anda tek uygulama erişmelidir).
3. `TKey.exe`'yi çalıştırın; çarpıya (`X`) bastığınızda arka planda sistem tepsisinde çalışmaya devam eder (tamamen kapatmak için Tepsi Sağ Tık → **Çıkış (Exit)**).

### CLI Tanılama Komutları
```powershell
# Donanım sürümü, aktif profil, 67-tuş sağlığı ve salt-okunur kontrol:
.\TKey.exe --probe

# USB'ye hiçbir şey yazmadan tüm paketleri logla (Dry-Run):
.\TKey.exe --dry-run

# Mevcut klavye belleğinin tam snapshot yedeğini al:
.\TKey.exe --backup

# Canlı tuş matris indeksi doğrulama aracı:
.\TKey.exe --map-keys

# Doğrudan sistem tepsisinde simge durumunda başlat:
.\TKey.exe --minimized
```

### Kaynaktan Derleme (Windows / `x86_64-pc-windows-gnullvm`)
```powershell
git clone https://github.com/tstman/TKey.git
cd TKey
cargo test
cargo build --release
```
*(Derlenen dosya `target/release/TKey.exe` konumunda oluşur; dış araç gerektirmeden gömülü `.ico` ve `windows_subsystem = "windows"` ile konsol penceresi açmadan çalışır.)*

---

## ❓ Sıkça Sorulan Sorular (FAQ / SEO)

- **Havit KB9000L driver arıyorum, bu program uyumlu mu?**
  Evet. Piyasada ve Google aramalarında sıkça **KB9000L** olarak yazılan model, Havit'in **Gamenote KB900L** (`0x3151:0x502D`, 67 tuş %65 Hall Effect) klavyesidir. TKey bu donanımın tam yerel sürücüsü ve kontrol programıdır.
- **TKey kapalıyken yaptığım ayarlar (0.2 mm, Rapid Trigger, F1-F8, RGB) geçerliliğini korur mu?**
  Evet. Tüm ayarlar doğrudan klavyenin kendi mikrodenetleyicisine (on-board memory) yazılır; isterseniz uygulamayı tamamen kapatıp kullanmaya devam edebilirsiniz.
- **CS2 FACEIT veya Knight Online XIGNCODE3 ile sorun çıkarır mı?**
  Hayır. TKey içinde klavye/fare dinleyen global hook veya tuş gönderen yazılım makro motoru bulunmaz; yalnızca klavyeye donanım yapılandırma raporları yazar.

---

## 🇬🇧 English Overview

**TKey** is an open-source, pure-hardware desktop driver and configuration suite for the **Havit Gamenote KB900L** (frequently searched as **KB9000L** — 67-key compact 65%, Hall-Effect magnetic switches, `0.10–3.50 mm`, up to `8000 Hz`, Rongyuan RY5088 `VID: 0x3151 / PID: 0x502D`), written in pure **Rust** (`eframe/egui` + `windows-native hidapi`).

### Key Capabilities
- **Zero Bloat, Portable Single Binary:** ~7.6 MB standalone executable with portable `TKey_Data/` storage, embedded multi-res icon, and tray minimization (`--minimized`).
- **Hall-Effect Precision Tuning:** Per-key Actuation (`0.10–3.50 mm`), Rapid Trigger, Asymmetric **Rapid Stop**, **Rebound Guard**, Response Curves & Top Deadzone, **Rappy Snappy** (depth-priority A/D), DKS, Mod-Tap, Dynamic Auto-Zero Drift Compensation, and `8000 Hz` Tachyon Mode.
- **Live Switch & Matrix Visualizations:** Animated magnetic switch cutaway, live travel oscilloscope, 67-key bottom-to-top fill matrix, Counter-Strafe / Combo rhythm analyzer, and true USB polling/jitter validator.
- **Hardware RGB & Anti-Cheat Safety:** 22 hardware `SET_LED` effects, 10 Per-Key custom presets, live 30 FPS preview, zero global hooks (`SetWindowsHookExW = 0`), zero input injection (`SendInput = 0`), zero virtual drivers, automatic pre-write snapshot backups, and 59 ghost-slot preservation enforced by build-time audit tests (`src/audit.rs`).

### Build & Diagnostics
```powershell
cargo test
cargo build --release
.\target\release\TKey.exe --probe
.\target\release\TKey.exe --dry-run
```

## 📄 Lisans
[MIT License](LICENSE) — Havit Gamenote KB900L topluluğu için açık kaynak olarak geliştirilmiştir.
