//! Plain-Turkish interactive feature guide system (`(? )` hover/click popups & inline ON/OFF helpers).

use egui::{CornerRadius, Margin, RichText, Stroke};

use crate::ui::theme::{self, CYAN, GREEN, PURPLE, SURFACE_BORDER, TEXT1, TEXT2, TEXT3, YELLOW};

#[derive(Clone, Copy)]
pub struct HelpTopic {
    pub id: &'static str,
    pub title: &'static str,
    pub what_it_does: &'static str,
    pub which_game: &'static str,
    pub caution: &'static str,
    pub on_desc: &'static str,
    pub off_desc: &'static str,
}

pub const HELP_ACTUATION: HelpTopic = HelpTopic {
    id: "actuation",
    title: "Tetikleme Mesafesi (Actuation)",
    what_it_does: "Tuşa kaç milimetre bastığında bilgisayarın o basışı algılayacağını belirler (0.10 – 3.50 mm).",
    which_game: "CS2 WASD ve KO 3-4-7-8 için 0.20–0.40 mm hız kazandırır; Enter/Esc gibi sohbet tuşlarında 2.00 mm kazara basımı önler.",
    caution: "Çok düşük (0.10 mm) değerde el ağırlığıyla yanlış basım olabilir; bunu Top Deadzone ile dengeleyebilirsin.",
    on_desc: "Düşük milimetrede tuş dokunur dokunmaz algılanır; yüksek milimetrede tuşu daha derine itmen gerekir.",
    off_desc: "Klasik mekanik his için 1.50 – 2.00 mm arası önerilir.",
};

pub const HELP_RAPID_TRIGGER: HelpTopic = HelpTopic {
    id: "rapid_trigger",
    title: "Rapid Trigger (RT)",
    what_it_does: "Tuşu yukarı çekmeye başladığın anda sabit noktayı beklemeden sıfırlar ve anında tekrar basıma hazır hale getirir.",
    which_game: "Knight Online'da 3-5 ok kombosu & minor spam'de, CS2'de ani durup ateş etmede (counter-strafe) en büyük farkı yaratır.",
    caution: "Çok hassas ayarlarda (0.10 mm altı) switch boşta titrerse çift basım olabilir; Wobble Sağlık Kontrolü seni uyarır.",
    on_desc: "AÇIK: Parmağını tuştan tam kaldırmana gerek kalmadan, yukarı çektiğin milimetrik anda tuş sıfırlanır ve tekrar basmaya hazır olur. KO'da 3-5 ok kombosu ve minor, CS2'de hızlı strafe için idealdir.",
    off_desc: "KAPALI: Tuş klasik mekanik klavye gibi sabit noktada sıfırlanır. Yazı yazarken veya sohbet tuşlarında kazara çift basımı önler.",
};

pub const HELP_TACHYON: HelpTopic = HelpTopic {
    id: "tachyon",
    title: "Tachyon Modu (Düşük Gecikme)",
    what_it_does: "Klavye işlemcisinin hareketli RGB animasyonlarını durdurup tüm gücünü tuş tarama hızına ayırmasını sağlar.",
    which_game: "8000 Hz ile oynanan rekabetçi CS2 ve Valorant maçları için tasarlanmıştır.",
    caution: "Aktifken dinamik/WASAPI/Topluluk RGB efektleri geçici durur, kapatınca eski aydınlatman geri gelir.",
    on_desc: "AÇIK: Klavye işlemcisi RGB animasyonlarını durdurup tüm gücünü 8000 Hz tuş okuma hızına ayırır. Rekabetçi CS2 maçları için en düşük gecikmeyi sağlar.",
    off_desc: "KAPALI: Tüm canlı, müzik uyumlu ve topluluk RGB animasyonları tam performansla çalışır.",
};

pub const HELP_POLLING: HelpTopic = HelpTopic {
    id: "polling",
    title: "USB Polling Rate (Raporlama Hızı)",
    what_it_does: "Klavyenin bilgisayara saniyede kaç kez durum raporu göndereceğini belirler (1000 – 8000 Hz).",
    which_game: "CS2 için 8000 Hz (0.125 ms) en hızlı tepkiyi verir. Knight Online gibi eski motorlarda 1000 Hz takılmayı önler.",
    caution: "8000 Hz yüksek USB bant genişliği ister; anakartın doğrudan arka USB portunu kullanman önerilir.",
    on_desc: "8000 Hz rekabetçi FPS'te en düşük gecikmeyi, 1000 Hz ise eski MMO motorlarında maksimum kararlılığı sunar.",
    off_desc: "Masaüstü kullanımında 1000 Hz yeterlidir.",
};

pub const HELP_SOCD: HelpTopic = HelpTopic {
    id: "socd",
    title: "SOCD (Last-Key-Wins)",
    what_it_does: "Aynı anda iki yön tuşuna (örn. A ve D) basıldığında önceki tuşu yazılımsal olarak bırakıp sadece son basılanı gönderir.",
    which_game: "Genel tek oyunculu veya izin verilen arcade oyunlarda anında yön değişimi sağlar.",
    caution: "DİKKAT: CS2 Valve resmi sunucularında ve FACEIT'te yasaktır (kick sebebi). CS2 için alttaki Rappy Snappy özelliğini kullan!",
    on_desc: "AÇIK: Seçili çiftte her zaman son basılan tuş kazanır, diğeri anında kesilir.",
    off_desc: "KAPALI: İki zıt tuşa aynı anda basıldığında standart davranış korunur (CS2/FACEIT güvenli).",
};

pub const HELP_RAPPY_SNAPPY: HelpTopic = HelpTopic {
    id: "rappy_snappy",
    title: "Rappy Snappy (Derinlik Önceliği)",
    what_it_does: "İki rakip tuşun (örn. A ve D) anlık basılma derinliklerini ölçer ve hangisine daha derine basıldıysa ona öncelik verir.",
    which_game: "CS2 & FACEIT'te tamamen yasal strafe önceliği; Knight Online'da 3 ve 4 ok skilleri arasında parmak baskısı önceliği.",
    caution: "Tuşu otomatik iptal (null-bind) etmediği için anti-cheat kurallarına %100 uygundur.",
    on_desc: "AÇIK: SOCD'nin aksine CS2 ve FACEIT'te tamamen yasaldır. A ve D'ye aynı anda bastığında hangisine parmağınla daha derine basıyorsan karakter o yöne gider.",
    off_desc: "KAPALI: Karşılıklı tuş derinlik karşılaştırması yapılmaz.",
};

pub const HELP_OSL_LOCK: HelpTopic = HelpTopic {
    id: "osl_lock",
    title: "One-Shot Layer & Katman Kilidi (Fn Lock)",
    what_it_does: "Tek dokunuşla bir tuşluk üst katman (Fn) açar veya kısayolla 1–8 sırasını kalıcı F1–F8'e kilitler.",
    which_game: "Knight Online'da tek elle oynarken skill bar / F1–F8 geçişlerinde büyük rahatlık sağlar.",
    caution: "Klavye kendi katman belleğini (SET_KEYMATRIX) kullanır; arka planda hook çalıştırmaz.",
    on_desc: "AÇIK: KB900L'de fiziksel F1–F12 tuşları olmadığı için tek dokunuşla (One-Shot) veya Fn+kısayol kilidiyle F1–F8 kullanmanı sağlar.",
    off_desc: "KAPALI: Fn tuşu yalnızca basılı tutulduğu sürece üst katmanı aktif eder.",
};

pub const HELP_TOP_DEADZONE_CURVE: HelpTopic = HelpTopic {
    id: "curve_deadzone",
    title: "Üst Ölü Bölge (Top Deadzone) & Tepki Eğrisi",
    what_it_does: "Tuşun en üst 0.00–0.30 mm kısmındaki hafif parmak dokunuşlarını görmezden gelir ve basış hissini eğriye göre ayarlar.",
    which_game: "CS2'de elini W/A/S/D veya Q/4 üzerinde dinlendirirken kazara ses çıkarma / bomba atmayı önler; KO'da skill/chat tuşlarını korur.",
    caution: "Hızlı refleks tuşlarında 'Agresif', yazı ve sohbet tuşlarında 'Yumuşatılmış / Anti-Fatfinger' idealdir.",
    on_desc: "AÇIK: Parmağını tuşun üstünde bekletirken yanlışlıkla skill veya bomba atmanı engeller; eğri tuş hassasiyetini oyun tarzına uydurur.",
    off_desc: "Lineer / Dengeli modda tuş basışı baştan sona eşit oranlı çalışır.",
};

pub const HELP_SHARE_CODE: HelpTopic = HelpTopic {
    id: "share_code",
    title: "Tek Satırlık Profil Paylaşım Kodu (KB900L:...)",
    what_it_does: "Profilindeki tüm milimetre, Rapid Trigger, Remap ve RGB ayarlarını sıkıştırılmış tek bir metin koduna çevirir.",
    which_game: "Klan arkadaşlarınla Knight Online kombo profilini veya CS2 ayarını Discord'dan saniyeler içinde paylaşmak için kullanılır.",
    caution: "İçe aktarma öncesi kod bütünlüğü CRC32 kontrolüyle doğrulanır; bozuk kodlar uygulanmaz.",
    on_desc: "Paylaşım kodunu kopyalayıp başkasına gönderebilir veya aldığın KB900L:... kodunu yapıştırıp profil olarak yükleyebilirsin.",
    off_desc: "Kodu doğrudan mevcut profillerinin yanına yeni/güncel profil olarak ekler.",
};

pub const HELP_MAINTENANCE: HelpTopic = HelpTopic {
    id: "maintenance",
    title: "Switch Bakım & Dip Mesafe (Bottom-Out) Analizi",
    what_it_does: "Tuşların dibe kadar (3.50 mm) ulaşıp ulaşamadığını, basım sayısını ve boşta sensör kararlılığını ölçer.",
    which_game: "Yoğun Knight Online minor veya CS2 strafe kullanılan tuşlarda toz/kırıntı kaynaklı takılmaları erken yakalar.",
    caution: "Bir tuş sürekli 3.30 mm altında kalıyorsa keycap'i çıkarıp hava tutman ve Sıfır Noktası kalibrasyonu yapman önerilir.",
    on_desc: "Canlı test sırasında bastığın her tuşun maksimum dip derinliği ve sensör stabilite skoru anlık kaydedilir.",
    off_desc: "Sıfırla butonuyla sadece oturum test verilerini temizleyebilirsin.",
};

pub const HELP_CYCLE_FLASH: HelpTopic = HelpTopic {
    id: "cycle_flash",
    title: "Kısayolla Alt-Profil Döngüsü & RGB Flaş",
    what_it_does: "Oyundan Alt-Tab yapmadan tek kısayolla profiller arasında geçiş yapar ve klavyeyi 0.5 sn imza renginde yakarak onay verir.",
    which_game: "Knight Online'da partide Archer'dan CC Priest'e geçerken veya CS2/Masaüstü geçişinde ekranı terk etmeden profil değiştirir.",
    caution: "Onay flaşı donanım LED'ini 0.5 saniye yakıp otomatik önceki rengine döndürür; oyuna hiçbir tuş göndermez.",
    on_desc: "AÇIK: Fn + seçili kısayola bastığında sıradaki profile geçilir ve klavye yarım saniye profil rengiyle parlar.",
    off_desc: "KAPALI: Profiller sadece uygulama içinden veya aktif pencere (.exe) eşleşmesiyle değişir.",
};

pub const HELP_HOTPLUG_AUTOSTART: HelpTopic = HelpTopic {
    id: "hotplug_autostart",
    title: "Hot-Plug Watchdog & Windows Başlangıcı",
    what_it_does: "Kablo çıkıp takıldığında veya PC uykudan uyandığında klavyeyi otomatik yeniden bağlayıp son profili yükler.",
    which_game: "Bilgisayarı her açtığında programın sessizce sistem tepsisinde hazır beklemesini ve oyun açılınca profili geçirmesini sağlar.",
    caution: "Kayıt yalnızca kullanıcının kendi HKCU\\...\\Run anahtarına yazılır; yönetici yetkisi veya gizli servis kurmaz.",
    on_desc: "AÇIK: Klavye yeniden takıldığında bağlantı otomatik onarılır ve aktif profilin klavyeye geri yüklenir.",
    off_desc: "KAPALI: Bağlantı koptuğunda 'Yeniden Bağlan' butonuna manuel basman gerekir.",
};

pub const HELP_PER_KEY_PRESETS: HelpTopic = HelpTopic {
    id: "per_key_presets",
    title: "Özel 67-Tuş (Per-Key #13) & Hazır Şablonlar",
    what_it_does: "Her tuşa bağımsız kalıcı RGB renk atar ve tek tıkla oyunlara göre hazırlanmış 10 renk haritasını klavye belleğine yazar.",
    which_game: "Knight Online (Skill bar vurgusu), FPS (WASD + yetenek tuşları) ve kodlama profilleri için idealdir.",
    caution: "Ayarlar doğrudan klavye çipine yazıldığı için uygulama kapansa bile sıfırlanmaz.",
    on_desc: "AÇIK: 67 tuşun her biri boyadığın veya şablondan seçtiğin sabit renkte yanar.",
    off_desc: "KAPALI: Klavye seçili dahili MCU animasyonunu çalıştırır.",
};

pub const HELP_GUIDE_MODE: HelpTopic = HelpTopic {
    id: "guide_mode",
    title: "Acemi / Rehber Modu",
    what_it_does: "Tüm ayarların altında günlük dille o seçeneğin Açık/Kapalı etkisini anlatan bilgi kutularını gösterir.",
    which_game: "Hall-Effect ve Rapid Trigger ayarlarını ilk kez keşfederken hangi ayarın ne yaptığını hızla öğrenmek içindir.",
    caution: "Kapattığında sadece inline açıklama kutuları gizlenir; yanlardaki (?) yardım butonları her zaman kalır.",
    on_desc: "AÇIK: Her özelliğin altında sade Türkçe canlı etki açıklamaları gösterilir.",
    off_desc: "KAPALI: Arayüz daha sade ve kompakt görünür; detaylar için (?) ikonlarının üzerine gelebilirsin.",
};

pub const HELP_OSD: HelpTopic = HelpTopic {
    id: "osd",
    title: "Şeffaf Masaüstü OSD Bildirimi",
    what_it_does: "Profil değişimi, Fn Kilidi veya Tachyon tetiklendiğinde ekran köşesinde 1.5 sn yarı saydam bildirim kartı gösterir.",
    which_game: "Tam ekran veya çerçevesiz oyun oynarken Alt-Tab yapmadan hangi profilin yüklendiğini görmeni sağlar.",
    caution: "Tıklamaları tamamen arka plana geçirir (click-through) ve kesinlikle oyun odağını çalmaz.",
    on_desc: "AÇIK: Kısayol veya otomatik geçişlerde 1.5 saniyelik şeffaf köşe bildirimi gösterilir.",
    off_desc: "KAPALI: Köşe OSD bildirimi gizlenir; sadece klavye ışık onayı/uygulama içi bildirim çalışır.",
};

pub const HELP_LOCAL_API: HelpTopic = HelpTopic {
    id: "local_api",
    title: "Yerel Otomasyon API'si (127.0.0.1)",
    what_it_does: "Sadece bilgisayarının kendi içinde (localhost) çalışan HTTP REST & WebSocket kontrol ucu açar.",
    which_game: "Elgato Stream Deck, masaüstü kısayolları veya topluluk araçlarıyla tek tıkla profil / Tachyon değiştirmek içindir.",
    caution: "Yalnızca 127.0.0.1'e bağlanır ve her istek kuruluma özel Bearer token ister; tokensiz veya yanlış tokenlı yazma istekleri 401 ile reddedilir.",
    on_desc: "AÇIK: API tokenını Authorization: Bearer başlığıyla göndererek GET /status, POST /profile/{ad} ve POST /tachyon/toggle çağırabilirsin.",
    off_desc: "KAPALI: Yerel HTTP sunucusu durdurulur, hiçbir port dinlenmez. Token boşsa sunucu güvenlik için hiç başlamaz.",
};

pub const HELP_IDLE_RGB: HelpTopic = HelpTopic {
    id: "idle_rgb",
    title: "Akıllı Uyku / Ekran Kilidi RGB (AFK Modu)",
    what_it_does: "Windows ekranını kilitlediğinde (Win+L) veya bilgisayar başında belirlenen süre hareketsiz kaldığında klavye ışığını kısar.",
    which_game: "Bilgisayar başından kalktığında veya gece AFK bırakıldığında LED ömrünü korur; fareyi oynattığın an ışığı geri açar.",
    caution: "Klavye girişine veya aktif oyuna müdahale etmez; yalnızca Windows boşta süresini pasif okur.",
    on_desc: "AÇIK: Win+L veya hareketsizlikte klavye ışığı kısılır/kapanır, dokunduğun milisaniye eski profile döner.",
    off_desc: "KAPALI: Bilgisayar başında olmasan bile klavye ışığı tam parlaklıkta yanmaya devam eder.",
};

pub const HELP_RHYTHM_TRAINER: HelpTopic = HelpTopic {
    id: "rhythm_trainer",
    title: "Strafe & Kombo Ritim Antrenörü",
    what_it_does: "CS2'de A↔D counter-strafe boşluk/çakışma süresini, Knight Online'da 3–4 / 7–8 ok kombo ritim tutarlılığını ölçer.",
    which_game: "CS2'de mermi sapmasını sıfırlayan A-D duruş zamanlamasını ve KO'da elinin minör/kombo hızını geliştirmek içindir.",
    caution: "Tamamen pasif bir kronometre ekranıdır; oyuna kesinlikle tuş veya makro göndermez.",
    on_desc: "Test açıkken A↔D veya 3↔4 tuşlarına bastığında her geçişin milisaniye tutarlılığı canlı grafikle çizilir.",
    off_desc: "Ölçümleri temizle butonuyla skorları baştan sıfırlayabilirsin.",
};

pub const HELP_PORTABLE_ZIP: HelpTopic = HelpTopic {
    id: "portable_zip",
    title: "Taşınabilir Mod (TahaKey_Data/) & Tam ZIP Yedeği",
    what_it_does: "Tüm profillerini, özel temalarını ve donanım yedeklerini .exe yanındaki TahaKey_Data klasöründe saklar ve tek ZIP dosyasına paketler.",
    which_game: "Format sonrası, başka bilgisayara geçerken veya arkadaşının kurulumunu kendi USB diskinle taşırken kullanılır.",
    caution: "Fabrika Ayarlarına Sıfırla butonu kullanıcı ayarlarını sıfırlar ancak güvenlik için ilk donanım yedeğini korur.",
    on_desc: "Taşınabilir klasörü doğrudan USB belleğe kopyalayabilir veya tek tıkla .zip arşivine alıp geri yükleyebilirsin.",
    off_desc: "Varsayılan yapılandırma her açılışta otomatik oluşturulur.",
};

pub const HELP_SELECTIVE_SCAN: HelpTopic = HelpTopic {
    id: "selective_scan",
    title: "Seçici Yüksek Hızlı Tarama Odağı (High-Scan Zone)",
    what_it_does: "4000/8000 Hz modlarında aktif profilin ana oyun tuşlarını (CS2 WASD/1-5, KO 1-9/WASD/Z/R) birincil tarama bölgesi olarak işaretler.",
    which_game: "CS2 ve Knight Online'da kenar tuşların tarama yükünü azaltarak asıl hareket ve skill tuşlarında gecikmeyi düşürür.",
    caution: "Odak tuşları klavye kanvasında camgöbeği/mor çerçeveyle işaretlenir; hiçbir tuşu devre dışı bırakmaz.",
    on_desc: "AÇIK: Aktif oyunun kritik tuşlarına tarama önceliği verilerek ana aksiyon gecikmesi en aza indirilir.",
    off_desc: "KAPALI: Tüm 67 tuş eşit standart tarama önceliğiyle çalışır.",
};

pub const HELP_USB_SUSPEND: HelpTopic = HelpTopic {
    id: "usb_suspend",
    title: "USB Selective Suspend (Güç Tasarrufu) Koruması",
    what_it_does: "Windows'un USB kök portunu mikro-uykuya sokarak 8000 Hz paket düşüşü yaratmasını standart güç API'siyle engeller.",
    which_game: "CS2 (8000 Hz) ve uzun Knight Online seanslarında anlık takılma (stutter / drop) yaşamamak için kullanılır.",
    caution: "Yalnızca oyun sırasında veya aktifken uygulanır; oyun ya da TahaKey kapandığında güç durumu normale döner.",
    on_desc: "AÇIK: USB portu aktif oyun boyunca uyanık tutulur, 8000 Hz rapor akışında güç kaynaklı paket düşüşü önlenir.",
    off_desc: "KAPALI: Windows varsayılan USB güç tasarrufu yönetimi devrededir.",
};

pub const HELP_AUTO_ZERO_DRIFT: HelpTopic = HelpTopic {
    id: "auto_zero_drift",
    title: "Otomatik Sıcaklık & Voltaj Kayması Telafisi",
    what_it_does: "Klavye ısındıkça oluşan 0.03–0.08 mm sıfır noktası kaymasını, hiçbir tuşa basılmayan 10 sn boşta anlarda sessizce düzeltir.",
    which_game: "Uzun CS2 maçları veya saatler süren Knight Online farm/PK sırasında sensörlerin kendiliğinden basılı kalmasını önler.",
    caution: "Güvenlik için yalnızca <= 0.15 mm boşta kaymalarda çalışır; basılı tuş varken kesinlikle müdahale etmez.",
    on_desc: "AÇIK: 10 saniye tuşa dokunulmadığında tüm 67 switch'in 0.00 mm tabanı otomatik güncellenir.",
    off_desc: "KAPALI: Yalnızca daha önce elle yaptığın sıfır kalibrasyonu geçerli kalır.",
};

pub const HELP_GAME_BOOST: HelpTopic = HelpTopic {
    id: "game_boost",
    title: "Oyun İçi Hookless İşlemci & Zamanlayıcı Optimizasyonu",
    what_it_does: "Oyuna hiç dokunmadan Windows sistem zamanlayıcısını 0.5 ms'ye çeker ve TahaKey'in arka plan efektlerini duraklatıp CPU'yu oyuna bırakır.",
    which_game: "CS2 ve Knight Online açıldığında FPS düşüşünü ve zamanlayıcı gecikmesini azaltmak için otomatik devreye girer.",
    caution: "DLL enjeksiyonu, uzak sürece yazma veya tuş/makro enjeksiyonu kullanmaz. Ön plan penceresinin yalnızca .exe adını okumak için OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION) kullanır; oyun kapandığı an zamanlayıcı ve efektler normale döner.",
    on_desc: "AÇIK: Oyun öndeyken sistem zamanlayıcısı 0.5 ms hassasiyete alınır ve Ambilight/WASAPI gibi görsel yükler duraklatılır.",
    off_desc: "KAPALI: Standart Windows zamanlayıcısı ve arka plan RGB çizimleri tam hız çalışır.",
};

pub const HELP_REBOUND_GUARD: HelpTopic = HelpTopic {
    id: "rebound_guard",
    title: "Akıllı Dip Sekme / Rebound Çift Basım Filtresi",
    what_it_does: "0.15–0.25 mm Rapid Trigger'da tuş dibe vurup yukarı sekerken oluşan parmak titreşimi kaynaklı istem dışı ikinci basımı filtreler.",
    which_game: "KO'da 3-5 ok / minor spam ve CS2'de sert strafe yaparken tuşun iki kez yazmasını (chatter) önler.",
    caution: "0–8 ms arası yalnızca bottom-out sekmesini sönümler; normal ardışık basış hızını yavaşlatmaz.",
    on_desc: "AÇIK: Seçilen milisaniye penceresinde dip sekmesinden doğan sahte çift basımlar engellenir.",
    off_desc: "KAPALI: Sekme filtresi uygulanmaz (0 ms); çok hafif switch'lerde parmak titreşimi çift yazabilir.",
};

pub const HELP_RAPID_STOP: HelpTopic = HelpTopic {
    id: "rapid_stop",
    title: "Asimetrik Press / Release 'Rapid Stop' Frenleme",
    what_it_does: "Basış (Press) ve Bırakış (Release) mesafelerini ayrı ayrı ayarlar; parmağı yukarı çektiğin ilk 0.10 mm'de tuşu anında keser.",
    which_game: "CS2'de A/D counter-strafe'de karakteri zınk diye durdurmak ve KO'da elini çeker çekmez komboyu kesmek için idealdir.",
    caution: "Null-bind/SOCD kullanmadığı için CS2 Valve ve FACEIT kurallarına %100 uygundur.",
    on_desc: "Asimetrik Rapid Stop aktif: Release (0.10 mm) basıştan daha hassas ayarlanarak anında durma sağlar.",
    off_desc: "Simetrik veya klasik Release: Tuş standart bırakış mesafesinde sıfırlanır.",
};

pub const HELP_POLLING_VERIFIER: HelpTopic = HelpTopic {
    id: "polling_verifier",
    title: "Gerçek USB 8000 Hz Polling & Jitter Doğrulayıcı",
    what_it_does: "Klavyeden gelen paket aralıklarını mikro-saniye hassasiyetiyle ölçüp gerçek Hz, Jitter sapması ve port darboğazını gösterir.",
    which_game: "8000 Hz modunun gerçekten tam hızda çalışıp çalışmadığını ve USB portunun darboğaz yapıp yapmadığını anlamak içindir.",
    caution: "Doğru ölçüm için test açıkken birkaç saniye boyunca klavye tuşlarına seri şekilde basın veya basılı tutun.",
    on_desc: "Gerçek zamanlı Hz, Jitter (±ms) ve paket kaybı ölçülüyor; 8000 Hz seçiliyken 2000 Hz altı kalırsa port uyarısı verilir.",
    off_desc: "Ölçümü başlatmak için Canlı Test açıkken herhangi bir tuşa basın.",
};

pub const HELP_HW_LIGHTING: HelpTopic = HelpTopic {
    id: "hw_lighting",
    title: "Donanım RGB Efektleri & Canlı Önizleme",
    what_it_does: "Doğrudan KB900L klavye mikrodenetleyicisinde çalışan 22 gerçek efekti sıfır takılma ile çalıştırır ve üstteki klavyede anlık simüle eder.",
    which_game: "Masaüstü ve tüm oyunlarda gecikmesiz çalışır; tuşa basmanı asla engellemez.",
    caution: "8000 Hz Tachyon Modu açıldığında tarama hızını korumak için animasyonlar sabit renge çekilir.",
    on_desc: "AÇIK: Seçtiğin donanım efekti doğrudan klavye MCU'sunda akıcı olarak çalışır ve ekranda canlı önizlenir.",
    off_desc: "Tachyon Modu devredeyse MCU tarama kararlılığı için efekt geçici olarak statik kalır.",
};

/// Compact `(?)` capsule icon with instant 3-point tooltip & click toggle support.
pub fn help_badge(ui: &mut egui::Ui, topic: &HelpTopic) {
    let btn = egui::Button::new(RichText::new("(?)").size(10.5).strong().color(CYAN))
        .fill(theme::CYAN_SOFT)
        .stroke(Stroke::new(1.0_f32, CYAN.gamma_multiply(0.45)))
        .corner_radius(CornerRadius::same(10));
    ui.add(btn).on_hover_ui(|ui| {
        ui.set_max_width(340.0);
        ui.label(RichText::new(topic.title).size(13.0).strong().color(YELLOW));
        ui.add_space(4.0);
        ui.label(RichText::new("• Ne Yapar?").size(11.0).strong().color(CYAN));
        ui.label(RichText::new(topic.what_it_does).size(11.5).color(TEXT1));
        ui.add_space(3.0);
        ui.label(RichText::new("• Hangi Oyunda Kullanılır?").size(11.0).strong().color(GREEN));
        ui.label(RichText::new(topic.which_game).size(11.5).color(TEXT1));
        ui.add_space(3.0);
        ui.label(RichText::new("• Dikkat Edilmesi Gerekenler").size(11.0).strong().color(PURPLE));
        ui.label(RichText::new(topic.caution).size(11.5).color(TEXT2));
    });
}

/// Inline smart helper card displayed underneath a toggle/control when Guide Mode is ON.
pub fn inline_status(ui: &mut egui::Ui, guide_mode: bool, is_on: bool, topic: &HelpTopic) {
    if !guide_mode {
        return;
    }
    let accent = if is_on { GREEN } else { TEXT3 };
    let text = if is_on { topic.on_desc } else { topic.off_desc };
    inline_box(ui, text, accent);
}

pub fn inline_hint(ui: &mut egui::Ui, guide_mode: bool, text: &str, accent: egui::Color32) {
    if !guide_mode {
        return;
    }
    inline_box(ui, text, accent);
}

fn inline_box(ui: &mut egui::Ui, text: &str, accent: egui::Color32) {
    ui.add_space(4.0);
    egui::Frame::new()
        .fill(theme::WELL)
        .stroke(Stroke::new(1.0_f32, accent.gamma_multiply(0.35)))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(9, 6))
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.label(RichText::new("💡").size(11.5));
                ui.label(RichText::new(text).size(11.0).color(if accent == TEXT3 { TEXT2 } else { TEXT1 }));
            });
        });
}

#[allow(dead_code)]
pub fn section_help_row(ui: &mut egui::Ui, title: &str, topic: &HelpTopic) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).size(15.5).strong().color(TEXT1));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            help_badge(ui, topic);
        });
    });
    let _ = SURFACE_BORDER;
}
