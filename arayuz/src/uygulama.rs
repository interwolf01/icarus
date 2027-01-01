//! Ekran ile motor arasındaki orta parça: motordan geleni gösterir, tıklananı motora iletir.
//! Sohbetlerin aslı motordadır; burada yalnız açık sohbetin kopyası ve henüz gönderilmemiş seçimler durur.
use crate::{Blok, Ek, Kayit, Pencere, Kaynak, Limit, Secenek, Serit, Sohbet, bloklar::{self, AYRAC, Acik, dizi, m, son_ad}, dil::{self, cevir, tr}, guncelle, icarus, motor::Motor, resim, sistem, tutamac, trf, yazi};
use serde_json::{Value, json};
use slint::{ComponentHandle, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    rc::Rc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const SAGLAYICILAR: [(&str, &str); 4] = [("claude", "Claude"), ("codex", "Codex"), ("antigravity", "Gemini"), ("opencode", "OpenCode")];
const IZINLER: [(&str, &str, &str); 4] = [
    ("oku", "Yalnız okur", "Dosya değiştirmez, komut çalıştırmaz"), ("sor", "Sorar", "Riskli adımda senden izin ister"),
    ("auto", "Denetler", "Riskli adımları kendisi denetler"), ("max", "Durmaz", "Hiçbir adımda durmaz"),
];
/// Bu sağlayıcının çalışabildiği izinler. OpenCode soramıyor, Gemini yalnız okuyamıyor.
fn izin_olur(sag: &str, izin: &str) -> bool {
    match sag { "antigravity" => matches!(izin, "auto" | "max"), "opencode" => matches!(izin, "oku" | "max"), _ => true }
}
const SECIMLER: [&str; 6] = ["saglayici", "model", "efor", "izin", "klasor", "hesap"];
const KAYIT_ADEDI: u32 = 20;

#[path = "yonetim.rs"]
mod yonetim;
use yonetim::{GRUP, Yonetim};
#[path = "hafiza_sayfasi.rs"]
mod hafiza_sayfasi;
use hafiza_sayfasi::HafizaSayfasi;

type Yanit = Box<dyn FnOnce(&Rc<Uygulama>, Result<Value, String>)>;

struct Canli {
    parcalar: Vec<Value>,
    basladi: Instant,
    /// Yanıt tamam, yalnız arka plan işi bekleniyor
    arka: bool,
}

#[derive(Default)]
struct Veri {
    /// En yeni önce
    sohbetler: Vec<Value>,
    /// Açık sohbet; boşsa yeni sohbet ekranı
    acik: String,
    kayitlar: Vec<Value>,
    /// Daha eski kayıtların yeri; 0 ise başa gelindi
    once: u64,
    canli: Option<Canli>,
    sorular: Vec<Value>,
    sira: Vec<Value>,
    /// Kutunun altındaki seçimler (`SECIMLER`); mesajla birlikte gider
    secim: Value,
    /// Kullanıcı seçimi değiştirdi, henüz göndermedi: motordan gelen bilgi üstüne yazmasın
    elle: bool,
    /// Öteki sohbetlerde değiştirilip henüz gönderilmemiş seçimler (yalnız değişenler)
    secimler: HashMap<String, Value>,
    /// Gemini'ye geçince değişen izin geri dönünce yerine konur
    onceki_izin: Option<String>,
    modeller: Value,
    kota: Value,
    /// Terminaldekinin yanındaki Claude hesapları: [{id, ad}]
    hesaplar: Vec<Value>,
    /// "kaynak|model"; kaynak "codex", "claude" ya da "claude:hesap"
    favoriler: Vec<String>,
    /// Menüden kapatılan modeller: `kaynak|model`
    gizli: Vec<String>,
    kapali_bolumler: Vec<String>,
    ekler: Vec<String>,
    /// Kutuda düzenlenen sıradaki mesaj
    duzenlenen: Option<String>,
    /// Bitti ama henüz bakılmadı
    yeni: HashSet<String>,
    arsiv: bool,
    /// Icarus'ta bekleyen konuşmalar: {id, ad, son, saglayici, klasor}
    devamlar: Vec<Value>,
    /// Icarus'un bütün konuşmaları, en yeni önce: {id, ad, an, durum, alt, sohbet}
    isler: Vec<Value>,
    isler_hepsi: bool,
    notlarda: bool,
    /// Icarus sekmesi açık: liste ve açık sohbet hafıza konuşmalarınındır
    icarus: bool,
    /// 0 sohbet, 1 yönetim, 2 Icarus
    sekme: i32,
    /// Her sekmede açık kalan sohbet
    sekmeler: [String; 3],
    /// Kutudaki yazının ait olduğu yer (`taslak_anahtari`); ötekilerin yarım kalanları `taslaklar`da bekler
    taslak_yeri: String,
    taslaklar: HashMap<String, Taslak>,
    y: Yonetim,
    /// Kullanıcının klasörleri: {id, ad, sabit}
    gruplar: Vec<Value>,
    /// Not klasörleri: {id, ad, sabit, kapali, notlar: [not]}
    not_gruplari: Vec<Value>,
    /// {id, metin, tur, acildi, guncel, bekliyor}
    hafiza: Vec<Value>,
    hafiza_sorular: Vec<Value>,
    hafiza_hata: Option<String>,
    /// "Başka soru" denenler sona kalır
    atlanan: Vec<String>,
    secili_kayit: String,
    h: HafizaSayfasi,
    /// {id, metin, son}, en son yazılan önce
    notlar: Vec<Value>,
    acik_not: String,
    /// Yazıldı, motor henüz diske geçirmedi
    kirli: HashSet<String>,
    /// Kenar çubuğunda aranan, küçük harfle
    aranan: String,
    bagli: bool,
    gorunum: Acik,
    /// Kayıtların blokları; akış sürerken yeniden hesaplanmaz
    gecmis: Vec<Blok>,
}

/// Gönderilmeden bırakılan yazı
#[derive(Default)]
struct Taslak { yazi: String, ekler: Vec<String>, duzenlenen: Option<String> }

/// Henüz açılmamış sohbetin taslağı sekmesine göre ayrılır.
fn taslak_anahtari(sekme: i32, id: &str) -> String { if id.is_empty() && sekme > 0 { format!("+{sekme}") } else { id.into() } }

pub struct Uygulama {
    p: slint::Weak<Pencere>,
    motor: Motor,
    no: Cell<u64>,
    bekleyen: RefCell<HashMap<u64, Yanit>>,
    d: RefCell<Veri>,
    bloklar: Rc<VecModel<Blok>>,
    serit: Rc<Serit>,
    bildirim: Timer,
    not_kaydi: Timer,
    devam_sorusu: Timer,
}

thread_local! {
    static UYGULAMA: RefCell<Option<Rc<Uygulama>>> = const { RefCell::new(None) };
}

fn uygulama() -> Option<Rc<Uygulama>> {
    UYGULAMA.with(|u| u.borrow().clone())
}

fn simdi() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn efor_adi(e: &str) -> &str {
    tr(match e {
        "low" => "Hafif", "medium" => "Orta", "high" => "Yüksek", "xhigh" => "Çok yüksek", "max" => "Azami", "ultra" => "Ultra", "persistent" => "Sürekli",
        _ => e,
    })
}

fn kaynak_id(secim: &Value) -> String {
    match m(secim, "hesap") { "" => m(secim, "saglayici").into(), h => format!("{}:{h}", m(secim, "saglayici")) }
}

/// Sağlayıcının kendi limitleri, kısa olan önce. Gemini ayrıca Claude/GPT limitlerini de veriyor, onlar dışarıda.
fn pencereler(kota: &Value) -> Vec<&Value> {
    let mut l: Vec<&Value> = dizi(&kota["pencereler"]).iter().filter(|x| !m(x, "ad").contains('/')).collect();
    l.sort_by_key(|x| m(x, "ad") == "Hafta");
    l
}

/// Kaynağın neden kullanılamadığı.
fn baglanti_yok(kota: &Value) -> Option<&'static str> {
    if kota["kurulu"] == false { Some(tr("kurulu değil")) } else if kota["giris"] == false { Some(tr("giriş yapılmadı")) } else { None }
}

fn kota_yazi(kota: &Value) -> String {
    pencereler(kota).iter().map(|x| trf!("{} %{}", cevir(m(x, "ad")), x["yuzde"].as_u64().unwrap_or(0))).collect::<Vec<_>>().join(" · ")
}

/// Limitin yenilenmesine kalan süre.
fn kalan(an: u64, simdi: u64) -> String {
    match an.saturating_sub(simdi).div_ceil(60_000) {
        0 => tr("yenilendi").into(),
        d if d < 60 => trf!("{} dk sonra yenilenir", d),
        d if d < 48 * 60 => trf!("{} sa {} dk sonra yenilenir", (d / 60), (d % 60)),
        d => trf!("{} gün sonra yenilenir", (d / 1440)),
    }
}

impl Veri {
    /// (kimlik, sağlayıcı, ad, hesap adı). Hesap adı yalnız birden çok Claude hesabı varken görünür.
    fn kaynaklar(&self) -> Vec<(String, &'static str, &'static str, String)> {
        SAGLAYICILAR.iter().flat_map(|&(id, ad)| {
            let ek = if id == "claude" { &self.hesaplar[..] } else { &[] };
            std::iter::once((id.to_string(), id, ad, if ek.is_empty() { String::new() } else { "Terminal".into() })).chain(ek.iter().map(move |h| (format!("{id}:{}", m(h, "id")), id, ad, cevir(m(h, "ad")).into_owned())))
        }).collect()
    }
}

impl Veri {
    /// Şu an konuşulan kayıt: ana ekranda ilk soru, Hafıza'da seçilen. (kimlik, Icarus'un sözü)
    fn konu(&self, hafizada: bool) -> Option<(String, String)> {
        if !self.icarus { return None }
        let ara = |l: &[Value]| l.iter().find(|k| k["id"] == *self.secili_kayit).cloned();
        let soz = |k: &Value| (m(k, "id").to_string(), icarus::soru_metni(k));
        if !hafizada { return self.hafiza_sorular.first().map(soz) }
        ara(&self.hafiza_sorular).as_ref().map(soz).or_else(|| ara(&self.hafiza).map(|k| (m(&k, "id").into(), trf!("“{}” kaydına bakıyoruz.", icarus::ozne_at(m(&k, "metin")).trim_end_matches('.')))))
    }

    /// Aynı söz üst üste iki kez yazılmaz.
    fn yeni_soz(&self, soz: &str) -> bool {
        self.kayitlar.iter().rev().map(|k| m(k, "soru")).find(|s| !s.is_empty()) != Some(soz)
    }
}

/// Başka programdaki konuşmanın listedeki kimliği böyle başlar
const DIS: &str = "icarus:";
const SONRA: &str = "Devam edilecekler";
const SABIT: &str = "Sabitlenenler";
/// Kapatılabilen bölüm başlığının kimliği böyle başlar: `bolum:sonra`, `bolum:sabit`
const BOLUM: &str = "bolum:";

fn not_adi(metin: &str) -> &str {
    metin.lines().map(|s| s.trim_start_matches('#').trim()).find(|s| !s.is_empty()).unwrap_or(tr("Boş not"))
}

thread_local! { static KAPANIS: Timer = Timer::default(); }

/// Kapanırken küçülen satırları listeden çıkarır.
fn kapananlari_at(v: &VecModel<Sohbet>) {
    KAPANIS.with(|t| t.stop());
    for i in (0..v.row_count()).rev() { if v.row_data(i).is_some_and(|s| s.kapaniyor) { v.remove(i); } }
}

/// Liste baştan kurulmazsa kaydırma yeri korunur.
fn liste_koy(p: &Pencere, l: Vec<Sohbet>) {
    let eski = p.get_sohbetler();
    if let Some(v) = eski.as_any().downcast_ref::<VecModel<Sohbet>>().filter(|v| v.row_count() != l.len()) {
        let kalan: Vec<(usize, Sohbet)> = v.iter().enumerate().filter(|(_, s)| !s.kapaniyor).collect();
        if kalan.len() < v.row_count() {
            // Küçülme sürerken gelen haber onu yarıda kesmez
            if kalan.len() == l.len() && kalan.iter().zip(&l).all(|(a, b)| ayni_satir(&a.1, b)) {
                for ((i, a), s) in kalan.into_iter().zip(l) { if a != s { v.set_row_data(i, s) } }
                return;
            }
            kapananlari_at(v);
        }
    }
    if let Some(v) = eski.as_any().downcast_ref::<VecModel<Sohbet>>().filter(|v| v.row_count() == l.len()) {
        for (i, s) in l.into_iter().enumerate() { if v.row_data(i).as_ref() != Some(&s) { v.set_row_data(i, s) } }
    } else if let Some((v, (yer, silinen, gelen))) = eski.as_any().downcast_ref::<VecModel<Sohbet>>().and_then(|v| Some((v, tek_fark(&v.iter().collect::<Vec<_>>(), &l)?))) {
        // Klasör açılıp kapanınca ya da sohbet eklenince öteki satırlar yerinde kalır, gelenler açılarak girer
        if gelen > 0 { p.invoke_satir_eklendi() }
        // Kapatılan klasör ya da bölüm: satırlar önce başlığın altına küçülür
        if silinen > 0 && yer > 0 && l[yer - 1].kapali && p.global::<crate::Tema>().get_hareket() {
            for i in 0..v.row_count() {
                let mut s = if i < yer { l[i].clone() } else if i < yer + silinen { v.row_data(i).unwrap() } else { l[i - silinen].clone() };
                s.kapaniyor = (yer..yer + silinen).contains(&i);
                if v.row_data(i).as_ref() != Some(&s) { v.set_row_data(i, s) }
            }
            let z = p.as_weak();
            return KAPANIS.with(|t| t.start(slint::TimerMode::SingleShot, std::time::Duration::from_millis(300), move || if let Some(p) = z.upgrade() {
                if let Some(v) = p.get_sohbetler().as_any().downcast_ref::<VecModel<Sohbet>>() { kapananlari_at(v) }
            }));
        }
        for _ in 0..silinen { v.remove(yer); }
        for (i, s) in l.iter().enumerate().skip(yer).take(gelen) { v.insert(i, s.clone()) }
        for (i, s) in l.into_iter().enumerate() { if v.row_data(i).as_ref() != Some(&s) { v.set_row_data(i, s) } }
    } else {
        p.set_sohbetler(ModelRc::new(VecModel::from(l)));
    }
}

fn ayni_satir(a: &Sohbet, b: &Sohbet) -> bool { a.baslik == b.baslik && a.id == b.id && (!a.id.is_empty() || a.ad == b.ad) }

/// İki liste yalnız tek yerde eklenen ya da yalnız tek yerde silinen satırlarla ayrılıyorsa (yer, silinen, gelen).
fn tek_fark(eski: &[Sohbet], yeni: &[Sohbet]) -> Option<(usize, usize, usize)> {
    let ayni = ayni_satir;
    let kisa = eski.len().min(yeni.len());
    let bas = eski.iter().zip(yeni).take_while(|(a, b)| ayni(a, b)).count();
    let son = eski.iter().rev().zip(yeni.iter().rev()).take(kisa - bas).take_while(|(a, b)| ayni(a, b)).count();
    (bas + son == kisa && kisa > 0).then_some((bas, eski.len() - kisa, yeni.len() - kisa))
}

/// Motorun sohbete özel açtığı boş klasör, kullanıcının projesi değildir.
fn klasorsuz(k: &str) -> bool {
    k.is_empty() || k.contains(r"\Sohbet\calisma\") || std::env::var("SOHBET_EV").is_ok_and(|e| k.starts_with(&e) && k.contains("calisma"))
}

/// Sonraya bırakılanların kopyalandığı "Devam Edilecek Sohbetler" klasörü proje değildir: başlık olursa listede iki "Devam edilecekler" görünür.
fn proje_adi(k: &str) -> &str {
    if klasorsuz(k) || k.split(['\\', '/']).any(|p| p.eq_ignore_ascii_case("Devam Edilecek Sohbetler")) { "" } else { k }
}

fn model<'a>(modeller: &'a Value, sag: &str, id: &str) -> Option<&'a Value> {
    let l = dizi(&modeller[sag]["liste"]);
    l.iter().find(|x| m(x, "id") == id).or_else(|| l.iter().find(|x| id.is_empty() && x["varsayilan"] == true))
}

/// Listeyi yerinde günceller: yalnız değişen satırlar yeniden çizilir.
fn yerlestir(l: &VecModel<Blok>, bas: usize, yeni: Vec<Blok>) {
    let son = bas + yeni.len();
    for (i, b) in (bas..).zip(yeni) {
        match l.row_data(i) {
            Some(e) if e == b => {}
            Some(_) => l.set_row_data(i, b),
            None => l.push(b),
        }
    }
    while l.row_count() > son { l.remove(l.row_count() - 1); }
}

impl Uygulama {
    pub fn kur(p: &Pencere, serit: Rc<Serit>, bloklar: Rc<VecModel<Blok>>) {
        let motor = Motor::baslat(|l| { let _ = slint::invoke_from_event_loop(move || if let Some(u) = uygulama() { u.gelen(l) }); });
        let secim = json!({"saglayici": "claude", "model": "", "efor": "", "izin": "sor", "klasor": ""});
        let u = Rc::new(Uygulama {
            p: p.as_weak(), motor, no: Cell::new(0), bekleyen: Default::default(), bloklar, serit, bildirim: Timer::default(), not_kaydi: Timer::default(), devam_sorusu: Timer::default(),
            d: RefCell::new(Veri { secim, modeller: json!({}), kota: json!({}), ..Default::default() }),
        });
        UYGULAMA.with(|x| *x.borrow_mut() = Some(u.clone()));

        let f = |g: fn(&Rc<Uygulama>, SharedString)| { let u = u.clone(); move |x| g(&u, x) };
        p.on_sohbet_ac(f(|u, id| if u.d.borrow().y.seciyor && !id.is_empty() {
            // Başka programdaki konuşma motorda yok, klasöre girmez
            if !id.starts_with(DIS) { let l = &mut u.d.borrow_mut().y.isaretli; if !l.remove(id.as_str()) { l.insert(id.into()); } }
            u.liste_ciz();
        } else if u.d.borrow().notlarda { u.not_ac(&id) } else if let Some(k) = id.strip_prefix(DIS) { u.devam_al(k) } else { u.ac(&id) }));
        p.on_sonra(f(|u, id| {
            if let Some(k) = id.strip_prefix(DIS) { return u.iste("devam_cikar", json!({"konusma": k}), Uygulama::hata_goster) }
            let sonra = !u.d.borrow().sohbetler.iter().any(|s| s["id"] == id.as_str() && s["sonra"] == true);
            u.iste("duzenle", json!({"sohbet": id.as_str(), "sonra": sonra, "arsiv": false}), Uygulama::hata_goster);
        }));
        p.on_not_goster({ let u = u.clone(); move || { let a = !u.d.borrow().notlarda; u.notlar_ac(a) } });
        p.on_sekme_ac({ let u = u.clone(); move |s| u.sekme_ac(s) });
        u.yonetim_kur(p);
        u.hafiza_kur(p);
        p.on_dil_degis({ let u = u.clone(); move || {
            if let Err(h) = dil::degistir() { return u.soyle(&trf!("Ayar kaydedilemedi: {}", h)) }
            dil::slint_dili();
            u.surum_ciz();
            u.icarus_ciz();
            u.liste_ciz();
            u.secim_ciz();
            u.durum_ciz();
            u.gecmis_ciz();
            u.yonetim_ciz();
        } });
        p.on_surum_bas(|| {
            SURUM_ELLE.store(true, std::sync::atomic::Ordering::Relaxed);
            match guncelle::durum() {
                guncelle::Durum::Var(_) | guncelle::Durum::Hata(_) => guncelle::kur(surum_haberi),
                _ => guncelle::denetle(surum_haberi),
            }
        });
        u.surum_ciz();
        // Denemede internete çıkılmaz
        if !cfg!(feature = "deneme") { guncelle::baslat(surum_haberi) }
        p.on_icarus_sayfa(f(|u, s| {
            // Sayfa satırı sayfanın başına döner: açık konuşma listede kalır
            { let mut d = u.d.borrow_mut(); d.secili_kayit.clear(); d.h.basa() }
            if let Some(p) = u.p.upgrade() { p.set_sayfa(s) }
            if !u.d.borrow().acik.is_empty() { u.ac("") }
            u.icarus_ciz();
        }));
        p.on_kayit_sec(f(|u, id| {
            // Ana ekrandan gelince süzgeç kaydı gizlemesin
            if u.p.upgrade().is_some_and(|p| p.get_sayfa() != "hafiza") { u.d.borrow_mut().h.basa() }
            { let mut d = u.d.borrow_mut(); d.secili_kayit = if d.secili_kayit == id.as_str() { String::new() } else { id.into() } }
            if let Some(p) = u.p.upgrade() { p.set_sayfa("hafiza".into()); p.invoke_odak() }
            u.icarus_ciz();
        }));
        p.on_is_ac(f(|u, id| u.is_ac(&id)));
        p.on_isler_hepsi({ let u = u.clone(); move || { { let mut d = u.d.borrow_mut(); d.isler_hepsi = !d.isler_hepsi; } u.icarus_ciz() } });
        p.on_soru_atla({ let u = u.clone(); move || {
            { let mut d = u.d.borrow_mut(); if let Some(id) = d.hafiza_sorular.first().map(|k| m(k, "id").to_string()) { d.atlanan.retain(|a| *a != id); d.atlanan.push(id) } d.sorulari_sirala() }
            u.icarus_ciz();
        } });
        p.on_not_degisti(f(|u, t| u.not_degisti(&t)));
        // Başka programda bekletilen konuşmalar da görünsün
        u.devam_sorusu.start(TimerMode::Repeated, Duration::from_secs(600), { let u = Rc::downgrade(&u); move || if let Some(u) = u.upgrade() { u.iste("devamlar", json!({}), |_, _| {}) } });
        p.on_menu_doldur(f(|u, ne| u.menu(&ne, "")));
        p.on_model_ara(f(|u, s| u.menu("model", &s.trim().to_lowercase())));
        p.on_favori(f(|u, id| {
            let mut l = u.d.borrow().favoriler.clone();
            match l.iter().position(|x| *x == id.as_str()) { Some(i) => { l.remove(i); } None => l.push(id.into()) }
            u.d.borrow_mut().favoriler = l.clone(); // art arda basılırsa yanıt beklenmesin
            u.iste("ayar", json!({"favoriler": l}), Uygulama::hata_goster);
        }));
        p.on_model_gizle(f(|u, id| u.model_gizle(&id)));
        p.on_favori_sec({ let u = u.clone(); move |n| { let id = { let d = u.d.borrow(); d.favoriler.iter().filter(|x| !d.gizli.contains(x)).nth(n as usize - 1).cloned() }; if let Some(id) = id { u.sec("model", &id) } } });
        p.on_hesap(f(|u, h| {
            if let Some(s) = h.strip_prefix('?') {
                return sistem::baglanti_ac(match s { "codex" => "https://openai.com/codex/", "antigravity" => "https://antigravity.google/download", _ => "https://claude.com/product/claude-code" })
            }
            if let Some(s) = h.strip_prefix('@') {
                u.soyle("Tarayıcıda giriş sayfası açılıyor. Onaylayınca burası kendiliğinden yenilenir.");
                return u.iste("hesap_giris", json!({"saglayici": s, "hesap": ""}), Uygulama::hata_goster)
            }
            if let Some(h) = h.strip_prefix('-') { return u.iste("hesap_sil", json!({"hesap": h}), Uygulama::hata_goster) }
            u.soyle("Tarayıcıda giriş sayfası açılıyor. Orada terminaldeki hesap açıksa önce masaüstündeki hesabına geç, sonra onayla.");
            if h == "+" { u.iste("hesap_ekle", json!({}), Uygulama::hata_goster) } else { u.iste("hesap_giris", json!({"hesap": h.as_str()}), Uygulama::hata_goster) }
        }));
        p.on_arsivle(f(|u, id| {
            if u.d.borrow().notlarda { return u.not_sil(&id) }
            let arsiv = !u.d.borrow().arsiv;
            u.iste("duzenle", json!({"sohbet": id.as_str(), "arsiv": arsiv, "sonra": false}), Uygulama::hata_goster);
        }));
        p.on_sohbet_ara(f(|u, s| { u.d.borrow_mut().aranan = s.trim().to_lowercase();
            if !u.d.borrow().icarus { return u.liste_ciz() }
            // Icarus sekmesinde kutu hafızada arar
            if let Some(p) = u.p.upgrade().filter(|_| !s.is_empty()) { p.set_sayfa("hafiza".into()) }
            u.aranan_degisti();
            u.icarus_ciz();
        }));
        p.on_ad_ver({ let u = u.clone(); move |id, ad| if !ad.trim().is_empty() {
            if let Some(g) = id.strip_prefix(GRUP) { return u.iste("grup_yaz", json!({"grup": g, "ad": ad.trim()}), Uygulama::hata_goster) }
            u.iste("duzenle", json!({"sohbet": id.as_str(), "ad": ad.trim()}), Uygulama::hata_goster);
        } });
        p.on_yapistir({ let u = u.clone(); move || { let l = sistem::panodan(); let var = !l.is_empty(); if var { u.ekle(l) } var } });
        p.on_sec({ let u = u.clone(); move |ne, id| u.sec(&ne, &id) });
        p.on_gonder({ let u = u.clone(); move |t, araya| u.gonder(&t, araya) });
        p.on_blok({ let u = u.clone(); move |ne, id| u.blok(&ne, &id) });
        p.on_durdur({ let u = u.clone(); move || u.durdur() });
        p.on_arsiv_goster({ let u = u.clone(); move || { let a = u.d.borrow().notlarda || !u.d.borrow().arsiv; u.d.borrow_mut().arsiv = a; if u.d.borrow().notlarda { u.notlar_ac(false) } else { u.liste_ciz() } } });
        p.on_ek_sil({ let u = u.clone(); move |i| {
            let mut d = u.d.borrow_mut();
            if (i as usize) < d.ekler.len() { sistem::pano_sil(&d.ekler.remove(i as usize)) }
            drop(d);
            u.secim_ciz();
        } });
        p.on_ek_sec({ let u = u.clone(); move || u.dosya_sec(false) });
        u.liste_ciz();
        u.secim_ciz();
        u.durum_ciz();
    }

    /// Icarus sekmesindeki sürüm satırı.
    fn surum_ciz(self: &Rc<Self>) {
        use guncelle::Durum as G;
        let Some(p) = self.p.upgrade() else { return };
        let surum = trf!("Sürüm {}", guncelle::surum());
        let (ad, dugme, alt) = match guncelle::durum() {
            G::Bakilmadi => (surum, "Denetle", String::new()),
            G::Bakiliyor => (surum, "Bakılıyor…", String::new()),
            G::Guncel => (surum, "Güncel", String::new()),
            G::Bakilamadi(h) => (surum, "Yeniden dene", h),
            G::Var(no) => (trf!("Yeni sürüm {}", no), "Güncelle", String::new()),
            G::Iniyor => (tr("Yeni sürüm iniyor…").into(), "", String::new()),
            G::Hazir => (tr("Yeniden açılıyor…").into(), "", String::new()),
            G::Hata(h) => (surum, "Güncelle", h),
        };
        p.set_surum(ad.into());
        p.set_surum_dugme(tr(dugme).into());
        p.set_surum_alt(if alt.is_empty() { guncelle::hafiza_yazisi().map_or(String::new(), |s| trf!("Hafıza motoru {}", s)) } else { cevir(&alt).into_owned() }.into());
    }

    fn surum_degisti(self: &Rc<Self>) {
        self.surum_ciz();
        match guncelle::durum() {
            guncelle::Durum::Var(no) if !self.d.borrow().icarus => self.soyle(&trf!("Yeni sürüm {} hazır. Icarus sekmesinden güncelleyebilirsin.", no)),
            // Satır dar: kullanıcının başlattığı işin hatası bütünüyle bildirimde yazar
            guncelle::Durum::Hata(h) | guncelle::Durum::Bakilamadi(h) if SURUM_ELLE.load(std::sync::atomic::Ordering::Relaxed) => self.soyle(&h),
            guncelle::Durum::Hazir => {
                self.notlari_kaydet();
                // Önce dosyalar değişir, sonra motor kapanır: yeniden bağlanan arayüz yeni motoru açar
                if let Err(h) = guncelle::yerlestir() { guncelle::vazgec(h); return self.surum_degisti() }
                self.iste("kapat", json!({}), |u, r| match r {
                    Ok(_) => { let _ = slint::quit_event_loop(); }
                    Err(_) => { guncelle::vazgec("Çalışan iş var. O bitince yeniden bas.".into()); u.surum_degisti() }
                });
            }
            _ => {}
        }
    }

    /// Pencere kapanırken son yazılanlar da gider.
    pub fn kapanis() {
        if let Some(u) = uygulama() { u.notlari_kaydet(); u.motor.kapat() }
    }

    fn sekme_ac(self: &Rc<Self>, s: i32) {
        if self.d.borrow().sekme == s { return }
        let ac = s == 2;
        self.notlari_kaydet();
        let Some(p) = self.p.upgrade() else { return };
        let mut id = {
            let mut d = self.d.borrow_mut();
            let eski = std::mem::replace(&mut d.sekme, s) as usize;
            d.y.seciyor = false;
            d.y.isaretli.clear();
            (d.icarus, d.notlarda, d.arsiv) = (ac, false, false);
            d.aranan.clear();
            d.sekmeler[eski] = d.acik.clone();
            std::mem::take(&mut d.sekmeler[s as usize])
        };
        if s == 1 && id.is_empty() && self.d.borrow().taslaklar.get("+1").is_none_or(|t| t.yazi.is_empty()) { id = self.ilk_yonetici() }
        p.set_not_acik(false);
        p.set_sekme(s);
        p.set_bildirim("".into());
        self.ac(&id);
        p.invoke_odak();
        if ac { self.icarus_ciz(); self.iste("hafiza", json!({}), Uygulama::hata_goster); self.iste("devamlar", json!({}), |_, _| {}) }
    }

    fn icarus_ciz(&self) {
        let Some(p) = self.p.upgrade() else { return };
        {
            let d = self.d.borrow();
            p.set_selam(icarus::selam().into());
            p.set_icarus_hata(cevir(d.hafiza_hata.as_deref().unwrap_or_default()).as_ref().into());
            p.set_hafiza_sayi(d.hafiza.len() as i32);
            p.set_soru_sayi(d.hafiza_sorular.len() as i32);
            p.set_icarus_soru(d.hafiza_sorular.first().map(icarus::soru_metni).unwrap_or_default().into());
            p.set_kayit(d.secili_kayit.as_str().into());
            let mut yeni: Vec<&Value> = d.hafiza.iter().collect();
            yeni.sort_by_key(|k| std::cmp::Reverse(m(k, "acildi")));
            // Aynı liste yeniden konmaz: kaydırma yeri korunur
            let koy = |eski: ModelRc<Kayit>, l: Vec<Kayit>, yaz: &dyn Fn(ModelRc<Kayit>)| if !eski.iter().eq(l.iter().cloned()) { yaz(ModelRc::new(VecModel::from(l))) };
            koy(p.get_yeniler(), yeni.iter().take(3).map(|k| icarus::satir(k)).collect(), &|l| p.set_yeniler(l));
            koy(p.get_isler(), icarus::isler(&d.isler, d.isler_hepsi), &|l| p.set_isler(l));
            p.set_isler_cok(d.isler.len() > 3);
            p.set_isler_acik(d.isler_hepsi);
        }
        self.hafiza_ciz(&p);
        self.canli_ciz();
        self.durum_ciz();
    }

    fn notlar_ac(self: &Rc<Self>, ac: bool) {
        self.notlari_kaydet();
        { let mut d = self.d.borrow_mut(); d.notlarda = ac; if ac { d.arsiv = false } }
        if let Some(p) = self.p.upgrade() { p.set_menu("".into()); p.set_not_acik(ac); p.invoke_odak() }
        self.liste_ciz();
        if ac { self.notlari_oku() }
    }

    fn notlari_oku(self: &Rc<Self>) {
        self.iste("notlar", json!({}), |u, r| match r {
            Ok(l) => {
                {
                    let mut d = u.d.borrow_mut();
                    // Henüz kaydedilmemiş olanın yenisi buradadır
                    let mut l: Vec<Value> = dizi(&l).iter().filter(|n| !d.kirli.contains(m(n, "id"))).cloned().collect();
                    l.extend(d.notlar.iter().filter(|n| d.kirli.contains(m(n, "id"))).cloned());
                    l.sort_by_key(|n| std::cmp::Reverse(n["son"].as_u64()));
                    d.notlar = l;
                }
                u.liste_ciz();
            }
            Err(h) => u.soyle(&h),
        });
    }

    fn not_ac(self: &Rc<Self>, id: &str) {
        self.notlari_kaydet();
        let metin = { let mut d = self.d.borrow_mut(); d.acik_not = id.into(); d.notlar.iter().find(|n| n["id"] == id).map(|n| m(n, "metin").to_string()).unwrap_or_default() };
        let Some(p) = self.p.upgrade() else { return };
        p.set_not_id(id.into());
        p.set_not_metni(metin.into());
        p.invoke_not_basa();
    }

    fn not_degisti(self: &Rc<Self>, metin: &str) {
        {
            let mut d = self.d.borrow_mut();
            if d.acik_not.is_empty() {
                if metin.is_empty() { return }
                d.acik_not = format!("{:x}", simdi());
            }
            let id = d.acik_not.clone();
            d.notlar.retain(|n| n["id"] != id.as_str());
            d.notlar.insert(0, json!({"id": id, "metin": metin, "son": simdi()}));
            d.kirli.insert(id.clone());
            if let Some(p) = self.p.upgrade() { p.set_not_id(id.into()) }
        }
        self.liste_ciz();
        let z = Rc::downgrade(self);
        self.not_kaydi.start(TimerMode::SingleShot, Duration::from_millis(600), move || if let Some(u) = z.upgrade() { u.notlari_kaydet() });
    }

    /// Kaydedilemeyen not kirli kalır; motor yeniden bağlanınca bir daha denenir.
    fn notlari_kaydet(self: &Rc<Self>) {
        self.not_kaydi.stop();
        let l: Vec<Value> = { let mut d = self.d.borrow_mut(); let k = std::mem::take(&mut d.kirli); d.notlar.iter().filter(|n| k.contains(m(n, "id"))).cloned().collect() };
        for n in l {
            let id = m(&n, "id").to_string();
            self.iste("not_yaz", json!({"not": id, "metin": n["metin"]}), move |u, r| if let Err(h) = r {
                u.d.borrow_mut().kirli.insert(id);
                u.soyle(&trf!("Not henüz kaydedilemedi, pencereyi kapatma. {}", h));
            });
        }
    }

    fn not_sil(self: &Rc<Self>, id: &str) {
        self.notlari_kaydet();
        let id = id.to_string();
        self.iste("not_sil", json!({"not": id}), move |u, r| {
            if let Err(h) = r { return u.soyle(&h) }
            let acik = { let mut d = u.d.borrow_mut(); d.notlar.retain(|n| n["id"] != id.as_str()); d.kirli.remove(&id); d.acik_not == id };
            if acik { u.not_ac("") }
            u.liste_ciz();
            u.soyle("Not Geri Dönüşüm Kutusu'na gitti.");
        });
    }

    /// Ana ekrandaki iş, sohbet sekmesinde açılır; burada karşılığı yoksa önce buraya alınır.
    fn is_ac(self: &Rc<Self>, konusma: &str) {
        let sohbet = {
            let d = self.d.borrow();
            d.isler.iter().find(|k| k["id"] == konusma).map(|k| m(k, "sohbet").to_string()).filter(|s| d.sohbetler.iter().any(|b| b["id"] == s.as_str()))
        };
        match sohbet { Some(s) => { let sekme = { let d = self.d.borrow(); d.sohbetler.iter().find(|b| b["id"] == s.as_str()).map_or(0, |b| d.sekmesi(b)) }; self.sekme_ac(sekme); self.ac(&s) } None => self.devam_al(konusma) }
    }

    fn devam_al(self: &Rc<Self>, konusma: &str) {
        self.iste("devam_al", json!({"konusma": konusma}), |u, r| match r {
            Ok(v) => { u.sekme_ac(0); u.ac(m(&v, "sohbet")); u.soyle("Yazınca kaldığı yerden devam eder. Eski konuşma kendi programında olduğu gibi kalır.") }
            Err(h) => u.soyle(&h),
        });
    }

    pub fn efor_sec(i: usize) {
        let Some(u) = uygulama() else { return };
        {
            let mut d = u.d.borrow_mut();
            let Some(e) = model(&d.modeller, m(&d.secim, "saglayici"), m(&d.secim, "model")).and_then(|x| x["eforlar"].get(i).cloned()) else { return };
            if d.secim["efor"] == e { return }
            d.secim["efor"] = e;
            d.elle = true;
        }
        u.secim_ciz();
    }

    fn iste(self: &Rc<Self>, is: &str, mut v: Value, sonra: impl FnOnce(&Rc<Uygulama>, Result<Value, String>) + 'static) {
        let no = self.no.get() + 1;
        self.no.set(no);
        v["no"] = no.into();
        v["is"] = is.into();
        self.bekleyen.borrow_mut().insert(no, Box::new(sonra));
        if !self.motor.yolla(&v) && let Some(f) = self.bekleyen.borrow_mut().remove(&no) {
            // Çağıranın elindeki işi bölmesin
            Timer::single_shot(Duration::ZERO, move || if let Some(u) = uygulama() { f(&u, Err("Motora ulaşılamıyor, yeniden bağlanılıyor.".into())) });
        }
    }

    fn hata_goster(self: &Rc<Self>, r: Result<Value, String>) {
        if let Err(h) = r { self.soyle(&h) }
    }

    /// Kutunun üstünde kısa süre duran söz.
    fn soyle(self: &Rc<Self>, metin: &str) {
        let Some(p) = self.p.upgrade() else { return };
        p.set_bildirim(cevir(metin).as_ref().into());
        let z = self.p.clone();
        self.bildirim.start(TimerMode::SingleShot, Duration::from_secs(7), move || if let Some(p) = z.upgrade() { p.set_bildirim("".into()) });
    }

    fn gelen(self: &Rc<Self>, l: Vec<Value>) {
        let mut canli = false;
        for v in l {
            if v["olay"].is_string() { canli |= self.olay(v); continue }
            let Some(f) = v["no"].as_u64().and_then(|n| self.bekleyen.borrow_mut().remove(&n)) else { continue };
            f(self, match v["hata"].as_str() { Some(h) => Err(cevir(h).into()), None => Ok(v["sonuc"].clone()) });
        }
        if canli { self.canli_ciz() }
    }

    /// Süren yanıt değiştiyse true; o, toplu gelenlerin sonunda bir kez çizilir.
    fn olay(self: &Rc<Self>, v: Value) -> bool {
        let id = m(&v, "sohbet").to_string();
        let acik = !id.is_empty() && self.d.borrow().acik == id;
        if v["olay"] == "gruplar" { self.d.borrow_mut().gruplari_al(&v["liste"]); self.liste_ciz() }
        if v["olay"] != "sohbet" { self.yonetim_olayi(&id, &v) }
        match m(&v, "olay") {
            "baglandi" => {
                self.d.borrow_mut().bagli = true;
                self.iste("listele", json!({}), |u, r| if let Ok(l) = r {
                    let mut d = u.d.borrow_mut();
                    d.sohbetler = dizi(&l).to_vec();
                    let son = d.sohbetler.iter().find(|s| d.sekmede(s)).cloned();
                    // Yeni sohbet son kullanılan seçimlerle başlar
                    if let Some(s) = son.filter(|_| d.acik.is_empty() && !d.elle) { d.secim = secimleri(&s) }
                    drop(d);
                    u.liste_ciz();
                    u.secim_ciz();
                    u.uyeleri_oku();
                    u.yonetim_ciz();
                });
                self.iste("gruplar", json!({}), |u, r| if let Ok(l) = r { u.d.borrow_mut().gruplari_al(&l); u.liste_ciz(); u.yonetim_ciz() });
                self.iste("devamlar", json!({}), |_, _| {});
                if self.d.borrow().icarus { self.iste("hafiza", json!({}), |_, _| {}) }
                self.notlari_kaydet();
                self.iste("modeller", json!({}), |u, r| if let Ok(v) = r { u.d.borrow_mut().modeller = v; u.secim_ciz() });
                self.iste("kota", json!({}), |u, r| if let Ok(v) = r { u.d.borrow_mut().kota = v; u.secim_ciz(); u.kaynak_ciz() });
                self.iste("ayar", json!({}), |u, r| if let Ok(v) = r { u.ayar(&v) });
                let acik = self.d.borrow().acik.clone();
                if !acik.is_empty() { self.oku(&acik) }
                self.durum_ciz();
            }
            "koptu" | "motor_yok" => {
                self.d.borrow_mut().bagli = false;
                let l: Vec<Yanit> = self.bekleyen.borrow_mut().drain().map(|x| x.1).collect();
                for f in l { f(self, Err("Motorla bağlantı koptu, yeniden bağlanılıyor.".into())) }
                if let Some(h) = v["hata"].as_str() { self.soyle(h) }
                self.durum_ciz();
            }
            "sohbet" => {
                let b = &v["bilgi"];
                {
                    let mut d = self.d.borrow_mut();
                    let eski_klasor = d.sohbetler.iter().find(|s| s["id"] == b["id"]).map(|s| s["klasor"].clone());
                    d.sohbetler.retain(|s| s["id"] != b["id"]);
                    d.sohbetler.push(b.clone());
                    d.sohbetler.sort_by_key(|s| std::cmp::Reverse(s["son"].as_u64()));
                    if acik && !d.elle { d.secim = secimleri(b) }
                    // Sohbet ayrı dala geçtiyse eski klasör geri yollanıp dalından çıkarılmasın
                    if acik && d.elle && eski_klasor.is_some_and(|k| d.secim["klasor"] == k && k != b["klasor"]) { d.secim["klasor"] = b["klasor"].clone() }
                }
                if acik {
                    self.secim_ciz();
                    self.durum_ciz();
                    // Sıra değişmiş olabilir
                    self.iste("oku", json!({"sohbet": id, "adet": 1}), move |u, r| if let Ok(v) = r && u.d.borrow().acik == id {
                        u.d.borrow_mut().sira = dizi(&v["sira"]).to_vec();
                        u.canli_ciz();
                    });
                }
                self.liste_ciz();
                self.yonetim_olayi(m(&v, "sohbet"), &v);
            }
            "basladi" if acik => {
                {
                    let mut d = self.d.borrow_mut();
                    d.kayitlar.push(json!({"tur": "ben", "metin": v["metin"], "ekler": v["ekler"], "soru": v["soru"]}));
                    d.canli = Some(Canli { parcalar: Vec::new(), basladi: Instant::now(), arka: false });
                    d.sorular.clear();
                }
                self.gecmis_ciz();
                self.durum_ciz();
            }
            "arka" => {
                if acik {
                    if let Some(c) = &mut self.d.borrow_mut().canli { c.arka = v["sayi"].as_u64() > Some(0) }
                    self.canli_ciz();
                    self.durum_ciz();
                }
                self.yonetim_olayi(&id, &v);
            }
            "metin" | "adim" | "araya" if acik => if let Some(c) = &mut self.d.borrow_mut().canli {
                if v["olay"] == "araya" { c.parcalar.push(json!({"kind": "araya", "text": v["metin"]})) } else { bloklar::isle(&mut c.parcalar, &v) }
                return true;
            },
            "soru" => {
                if acik { self.d.borrow_mut().sorular.push(v["soru"].clone()); self.durum_ciz() }
                self.soru_haberi(&id, v["soru"]["tur"] == "izin");
                return acik;
            }
            "soru_bitti" if acik => {
                self.d.borrow_mut().sorular.retain(|s| s["id"] != v["soru"]);
                self.durum_ciz();
                return true;
            }
            "bitti" => {
                let k = &v["kayit"];
                if k["hata"] != "Durduruldu." {
                    let metin = k["hata"].as_str().map_or_else(|| bloklar::yanit_metni(k), String::from);
                    self.haber_ver(&id, if metin.is_empty() { tr("İş bitti.") } else { &metin });
                }
                if acik {
                    let mut d = self.d.borrow_mut();
                    d.kayitlar.push(k.clone());
                    d.canli = None;
                    d.sorular.clear();
                    drop(d);
                    self.gecmis_ciz();
                    self.durum_ciz();
                } else {
                    self.d.borrow_mut().yeni.insert(id);
                    self.liste_ciz();
                }
            }
            "hafiza" => {
                {
                    let mut d = self.d.borrow_mut();
                    d.hafiza_hata = v["hata"].as_str().map(String::from);
                    // Icarus kapanınca son bilinen liste ekranda kalır
                    if d.hafiza_hata.is_none() { d.hafiza = dizi(&v["aktif"]).to_vec(); d.hafiza_sorular = dizi(&v["sorular"]).to_vec(); d.sorulari_sirala() }
                    if !d.hafiza.iter().chain(&d.hafiza_sorular).any(|k| k["id"] == *d.secili_kayit) { d.secili_kayit.clear() }
                }
                if self.d.borrow().icarus { self.icarus_ciz() }
            }
            "geri_alindi" if acik => { self.d.borrow_mut().kayitlar.push(v["kayit"].clone()); self.gecmis_ciz() }
            "modeller" => { self.d.borrow_mut().modeller[m(&v, "saglayici")]["liste"] = v["liste"].clone(); self.secim_ciz() }
            "kota" => { self.d.borrow_mut().kota[m(&v, "saglayici")] = v["kota"].clone(); self.secim_ciz(); self.kaynak_ciz() }
            "ayar" => self.ayar(&v["ayar"]),
            "silindi" => {
                { let mut d = self.d.borrow_mut(); d.sohbetler.retain(|s| s["id"] != *id); d.yeni.remove(&id); d.secimler.remove(&id); d.y.isaretli.remove(&id); for s in &mut d.sekmeler { if *s == id { s.clear() } } }
                if acik { self.ac("") } else { self.liste_ciz() }
                if let Some(t) = self.d.borrow_mut().taslaklar.remove(&id) { t.ekler.iter().for_each(|y| sistem::pano_sil(y)) }
                self.yonetim_ciz();
            }
            "devamlar" => {
                { let mut d = self.d.borrow_mut(); d.devamlar = dizi(&v["liste"]).to_vec(); if v["isler"].is_array() { d.isler = dizi(&v["isler"]).to_vec() } }
                self.liste_ciz();
                if self.d.borrow().icarus { self.icarus_ciz() }
                if let Some(h) = v["hata"].as_str() { self.soyle(h) }
            }
            "giris" if m(&v, "durum") == "oldu" && m(&v, "hesap").is_empty() => { let ad = SAGLAYICILAR.iter().find(|s| v["saglayici"] == s.0).map_or("Claude", |s| s.1); self.soyle(&trf!("{} bağlandı.", ad)) }
            "giris" => self.soyle(match m(&v, "durum") {
                "oldu" => "Claude hesabı bağlandı.",
                "ayni" => "Bağlandı, ama bu terminaldeki hesabın aynısı. Tarayıcıda öteki hesabına geçip yeniden ekle.",
                _ => "Giriş tamamlanmadı. Limitlerden yeniden deneyebilirsin.",
            }),
            _ => {}
        }
        false
    }

    /// Bekleyen soru önce Notch'ta gösterilir, olmazsa Windows bildirimiyle; pencere öndeyse ikisi de çıkmaz.
    fn soru_haberi(&self, id: &str, izin: bool) {
        let notchta = {
            let Some(h) = self.p.upgrade().and_then(|p| tutamac(&p)) else { return };
            if sistem::onde(h) { return }
            let d = self.d.borrow();
            d.sohbetler.iter().find(|s| s["id"] == id).is_some_and(|s| sistem::notchta_goster(h, m(s, "saglayici"), m(s, "ad"), izin))
        };
        if !notchta { self.haber_ver(id, tr(if izin { "Senden izin bekliyor." } else { "Sana bir sorusu var." })) }
    }

    /// Windows bildirimi; pencere öndeyse çıkmaz.
    fn haber_ver(&self, id: &str, metin: &str) {
        let Some(h) = self.p.upgrade().and_then(|p| tutamac(&p)) else { return };
        let d = self.d.borrow();
        let ad = d.sohbetler.iter().find(|s| s["id"] == id).map_or("Icarus", |s| m(s, "ad"));
        sistem::bildir(h, ad, metin);
    }

    /// Gönderilemeyen yazı kendi sohbetinin kutusuna döner; orada yeni bir şey yazıldıysa onun üstüne gelmez.
    fn taslaga_koy(&self, yer: &str, yazi: &str) {
        let mut d = self.d.borrow_mut();
        if d.taslak_yeri != yer {
            let t = d.taslaklar.entry(yer.into()).or_default();
            if t.yazi.is_empty() { t.yazi = yazi.into() }
            return;
        }
        drop(d);
        if let Some(p) = self.p.upgrade().filter(|p| p.get_taslak().is_empty()) { p.set_taslak(yazi.into()) }
    }

    /// Yeni sohbet kurulurken yazılanlar onunla gider.
    fn taslagi_tasi(&self, eski: &str, yeni: &str) {
        let mut d = self.d.borrow_mut();
        if d.taslak_yeri == eski { d.taslak_yeri = yeni.into() } else if let Some(t) = d.taslaklar.remove(eski) { d.taslaklar.insert(yeni.into(), t); }
    }

    fn ac(self: &Rc<Self>, id: &str) {
        let Some(p) = self.p.upgrade() else { return };
        let mut yazi = None;
        {
            let mut d = self.d.borrow_mut();
            // Yeni sohbet, aynı sekmenin son sohbeti gibi başlar; ilk hafıza sohbeti yalnız okur
            let son = |sekme: i32| d.sohbetler.iter().find(|s| d.sekmesi(s) == sekme).map(secimleri);
            let secim = if !id.is_empty() { d.sohbetler.iter().find(|s| s["id"] == id).map(secimleri) } else if d.sekme == 0 { son(0) } else {
                son(d.sekme).or_else(|| son(0).map(|mut s| { s["izin"] = if s["saglayici"] == "antigravity" { "auto" } else { "oku" }.into(); s }))
            };
            let d = &mut *d;
            if d.elle && let Some(b) = d.sohbetler.iter().find(|s| s["id"] == *d.acik) {
                let fark: serde_json::Map<_, _> = SECIMLER.iter().filter(|k| m(&d.secim, k) != m(b, k)).map(|k| (k.to_string(), d.secim[*k].clone())).collect();
                d.secimler.insert(d.acik.clone(), fark.into());
            }
            let bekleyen = d.secimler.remove(id);
            d.acik = id.into();
            d.yeni.remove(id);
            d.secim = secim.unwrap_or(d.secim.take());
            (d.elle, d.onceki_izin, d.canli, d.once) = (false, None, None, 0);
            let yer = taslak_anahtari(d.sekme, id);
            if yer != d.taslak_yeri {
                let yeni = d.taslaklar.remove(&yer).unwrap_or_default();
                let t = Taslak { yazi: p.get_taslak().into(), ekler: std::mem::replace(&mut d.ekler, yeni.ekler), duzenlenen: std::mem::replace(&mut d.duzenlenen, yeni.duzenlenen) };
                let eski = std::mem::replace(&mut d.taslak_yeri, yer);
                if !t.yazi.is_empty() || !t.ekler.is_empty() { d.taslaklar.insert(eski, t); }
                yazi = Some(yeni.yazi);
            }
            for (k, v) in bekleyen.iter().filter_map(Value::as_object).flatten() { d.secim[k] = v.clone(); d.elle = true }
            d.kayitlar.clear();
            d.sorular.clear();
            d.sira.clear();
            let mut resimler = std::mem::take(&mut d.gorunum.resimler);
            resimler.retain(|y, _| d.ekler.contains(y));
            d.gorunum = Acik { resimler, ..Default::default() };
        }
        if let Some(y) = yazi { p.set_taslak(y.into()) }
        p.set_menu("".into());
        p.set_sohbet(id.into());
        p.invoke_dibe_in();
        self.yonetim_acildi(id);
        self.gecmis_ciz();
        self.liste_ciz();
        self.secim_ciz();
        self.durum_ciz();
        if !id.is_empty() { self.oku(id) }
    }

    fn oku(self: &Rc<Self>, id: &str) {
        let id = id.to_string();
        self.iste("oku", json!({"sohbet": id, "adet": KAYIT_ADEDI}), move |u, r| {
            if u.d.borrow().acik != id { return }
            let v = match r { Ok(v) => v, Err(h) => return u.soyle(&h) };
            {
                let mut d = u.d.borrow_mut();
                d.kayitlar = dizi(&v["kayitlar"]).to_vec();
                d.once = v["once"].as_u64().unwrap_or(0);
                d.sira = dizi(&v["sira"]).to_vec();
                let c = &v["canli"];
                d.sorular = dizi(&c["sorular"]).to_vec();
                d.canli = c.is_object().then(|| {
                    let gecen = Duration::from_millis(c["sure_ms"].as_u64().unwrap_or(0));
                    Canli { parcalar: dizi(&c["parcalar"]).to_vec(), basladi: Instant::now().checked_sub(gecen).unwrap_or_else(Instant::now), arka: c["arka"].as_u64() > Some(0) }
                });
            }
            u.gecmis_ciz();
            u.durum_ciz();
        });
    }

    fn gonder(self: &Rc<Self>, metin: &str, araya: bool) {
        let Some(p) = self.p.upgrade() else { return };
        let metin = metin.trim().to_string();
        if metin.is_empty() { return }
        p.set_taslak("".into());
        // Hata olursa yazı kaybolmaz
        let yer = self.d.borrow().taslak_yeri.clone();
        let (t, y) = (metin.clone(), yer.clone());
        let geri_koy = move |u: &Rc<Uygulama>, h: &str| { u.soyle(h); u.taslaga_koy(&y, &t) };
        let (acik, soru, duzenlenen) = { let mut d = self.d.borrow_mut(); (d.acik.clone(), d.sorular.first().cloned(), d.duzenlenen.take()) };
        if let Some(k) = duzenlenen {
            self.durum_ciz();
            return self.iste("sira_duzenle", json!({"sohbet": acik, "id": k, "metin": metin}), move |u, r| if let Err(h) = r { geri_koy(u, &h) });
        }
        if let Some(s) = soru {
            if s["tur"] == "izin" { return self.yanitla(m(&s, "id"), json!({"karar": "ret", "mesaj": metin})) }
            // Yanıtlanmamış ilk soruya kendi cevabı
            let bos = { let d = self.d.borrow(); dizi(&s["sorular"]).iter().map(|q| format!("{}{AYRAC}{}", m(&s, "id"), m(q, "id"))).find(|a| d.gorunum.secilen.get(a).is_none_or(|l| l.is_empty())) };
            if let Some(a) = bos {
                self.d.borrow_mut().gorunum.secilen.insert(a, vec![metin]);
                return self.soru_gonder(m(&s, "id"));
            }
        }
        if self.d.borrow().kuruyor() {
            let t = metin.clone();
            return self.yonetici_kur(&metin, move |u, r| match r { Ok(id) => { u.taslagi_tasi(&yer, &id); u.ac(&id); u.gonder(&t, false) } Err(h) => geri_koy(u, &h) });
        }
        let mut v = { let d = self.d.borrow(); let mut v = d.secim.clone(); v["ekler"] = d.ekler.clone().into(); v };
        if v["klasor"] == "" && let Some(o) = v.as_object_mut() { o.remove("klasor"); }
        v["metin"] = metin.into();
        if araya { v["araya"] = true.into() }
        {
            let d = self.d.borrow();
            if d.icarus { v["hafiza"] = true.into() }
            if let Some((id, soz)) = d.konu(p.get_sayfa() == "hafiza") {
                v["hakkinda"] = id.into();
                if d.yeni_soz(&soz) { v["soru"] = soz.into() }
            }
        }
        if !acik.is_empty() { v["sohbet"] = acik.as_str().into() }
        let ekler = std::mem::take(&mut self.d.borrow_mut().ekler);
        self.secim_ciz();
        self.iste("gonder", v, move |u, r| match r {
            Ok(v) => {
                ekler.iter().for_each(|y| sistem::pano_sil(y)); // motor kendi kopyasını aldı
                let ayni = u.d.borrow().taslak_yeri == yer;
                if ayni { u.d.borrow_mut().elle = false } else { u.d.borrow_mut().secimler.remove(&acik); }
                if acik.is_empty() && ayni { u.taslagi_tasi(&yer, m(&v, "sohbet")); u.ac(m(&v, "sohbet")) }
            }
            Err(h) => {
                {
                    let d = &mut *u.d.borrow_mut();
                    let l = if d.taslak_yeri == yer { &mut d.ekler } else { &mut d.taslaklar.entry(yer).or_default().ekler };
                    if l.is_empty() { *l = ekler }
                }
                u.secim_ciz();
                geri_koy(u, &h);
            }
        });
    }

    fn durdur(self: &Rc<Self>) {
        // Durdur sırayı da siler: bekleyen yazılar kutuya döner
        let (id, yer, bekleyen) = { let d = self.d.borrow(); (d.acik.clone(), d.taslak_yeri.clone(), d.sira.iter().map(|s| m(s, "metin")).collect::<Vec<_>>().join("\n\n")) };
        self.iste("durdur", json!({"sohbet": id}), move |u, r| {
            if r.is_ok() && !bekleyen.is_empty() { u.taslaga_koy(&yer, &bekleyen) }
            u.hata_goster(r);
        });
    }

    fn yanitla(self: &Rc<Self>, soru: &str, mut v: Value) {
        v["sohbet"] = self.d.borrow().acik.as_str().into();
        v["soru"] = soru.into();
        self.iste("yanitla", v, Uygulama::hata_goster);
    }

    fn soru_gonder(self: &Rc<Self>, id: &str) {
        let c = {
            let d = self.d.borrow();
            let Some(s) = d.sorular.iter().find(|s| m(s, "id") == id) else { return };
            bloklar::cevaplar(s, &d.gorunum)
        };
        // Başka soru da varsa önce o da yanıtlanır
        match c { Some(c) => self.yanitla(id, json!({"karar": "izin", "cevaplar": c})), None => self.canli_ciz() }
    }

    fn secenek(self: &Rc<Self>, id: &str) {
        let Some((anahtar, ad)) = id.rsplit_once(AYRAC) else { return };
        let Some((soru, alt)) = anahtar.split_once(AYRAC) else { return };
        let tek = {
            let mut d = self.d.borrow_mut();
            let d = &mut *d;
            let Some(s) = d.sorular.iter().find(|s| m(s, "id") == soru) else { return };
            bloklar::isaretle(s, alt, anahtar, ad, &mut d.gorunum);
            bloklar::tek_secim(s)
        };
        if tek { self.soru_gonder(soru) } else { self.canli_ciz() }
    }

    fn blok(self: &Rc<Self>, ne: &str, id: &str) {
        let sohbet = self.d.borrow().acik.clone();
        let ac_kapa = || { let mut d = self.d.borrow_mut(); let a = !d.gorunum.acik.remove(id); if a { d.gorunum.acik.insert(id.into()); } a };
        let Some(p) = self.p.upgrade() else { return };
        match ne {
            "ac" => { ac_kapa(); self.gecmis_ciz() }
            "adim-ac" => {
                // Kısaltılmış çıktının tamamı ilk açılışta istenir
                let ad = ac_kapa().then(|| {
                    let d = self.d.borrow();
                    if d.gorunum.cikti.contains_key(id) { return None }
                    let ara = |l: &[Value]| l.iter().find(|p| m(p, "id") == id).and_then(|p| p["cikti"].as_str()).map(String::from);
                    d.kayitlar.iter().find_map(|k| ara(dizi(&k["parcalar"]))).or_else(|| d.canli.as_ref().and_then(|c| ara(&c.parcalar)))
                }).flatten();
                self.gecmis_ciz();
                if let Some(ad) = ad {
                    let id = id.to_string();
                    self.iste("cikti", json!({"sohbet": sohbet, "ad": ad}), move |u, r| if let Ok(Value::String(t)) = r {
                        // shortcut: 200 bin harften sonrası ekrana gelmez, çok uzun günlük okunacaksa dosyada açılmalı
                        let t = if t.len() > 200_000 { t.chars().take(200_000).chain(tr("\n… devamı uzun olduğu için gösterilmedi").chars()).collect() } else { t };
                        u.d.borrow_mut().gorunum.cikti.insert(id, t);
                        u.gecmis_ciz();
                    });
                }
            }
            "dosya-ac" => {
                let sor = ac_kapa() && !self.d.borrow().gorunum.yama.contains_key(id);
                self.gecmis_ciz();
                if let Some((nokta, yol)) = id.split_once(AYRAC).filter(|_| sor) {
                    let id = id.to_string();
                    self.iste("degisiklik", json!({"sohbet": sohbet, "nokta": nokta, "yol": yol}), move |u, r| {
                        let t = match r {
                            Ok(v) => fark_sade(m(&v, "metin")) + if v["kesildi"] == true { tr("\n… devamı uzun olduğu için gösterilmedi") } else { "" },
                            Err(h) => h,
                        };
                        u.d.borrow_mut().gorunum.yama.insert(id, t);
                        u.gecmis_ciz();
                    });
                }
            }
            "hafiza-geri" => if let Some((kayit, sira)) = id.split_once(AYRAC) {
                self.iste("hafiza_geri", json!({"sohbet": sohbet, "kayit": kayit.parse::<u64>().unwrap_or(0), "sira": sira.parse::<u64>().unwrap_or(0)}), Uygulama::hata_goster);
            },
            "geri" => {
                let zorla = self.d.borrow_mut().gorunum.zorla.remove(id);
                let id = id.to_string();
                self.iste("geri_al", json!({"sohbet": sohbet, "nokta": id, "zorla": zorla}), move |u, r| match r {
                    Err(h) if h.contains("zorla: true") => {
                        u.soyle("Bu dosyalar o yanıttan sonra yine değişmiş. Yine de geri alırsan sonraki değişiklikler de gider; bunu da sonra geri alabilirsin.");
                        u.d.borrow_mut().gorunum.zorla.insert(id);
                        u.gecmis_ciz();
                    }
                    r => { u.hata_goster(r); u.gecmis_ciz() }
                });
            }
            "kopyala" => { p.invoke_panoya(id.into()); self.soyle("Kopyalandı.") }
            "yanit-kopyala" => {
                let t = id.parse::<usize>().ok().and_then(|i| self.d.borrow().kayitlar.get(i).map(bloklar::yanit_metni)).unwrap_or_default();
                p.invoke_panoya(t.into());
                self.soyle("Yanıt kopyalandı.");
            }
            "link" => sistem::baglanti_ac(id),
            "izin" | "hep" | "ret" => self.yanitla(id, json!({"karar": ne})),
            "secenek" => self.secenek(id),
            "soru-gonder" => self.soru_gonder(id),
            "sira-sil" => self.iste("sira_duzenle", json!({"sohbet": sohbet, "id": id}), Uygulama::hata_goster),
            "sira-hemen" => self.iste("sira_hemen", json!({"sohbet": sohbet, "id": id}), |u, r| match r {
                Ok(v) if v["durum"] == "basta" => u.soyle("Şu an başlayamadı, ilk sıraya alındı."),
                Ok(_) => {}
                Err(h) => u.soyle(&h),
            }),
            "sira-duzenle" => {
                let t = self.d.borrow().sira.iter().find(|s| m(s, "id") == id).map(|s| m(s, "metin").to_string());
                if let Some(t) = t {
                    if !p.get_taslak().is_empty() { return self.soyle("Önce kutudaki yazıyı gönder ya da sil.") }
                    self.d.borrow_mut().duzenlenen = Some(id.into());
                    p.set_taslak(t.into());
                    self.durum_ciz();
                }
            }
            "once" => {
                let once = self.d.borrow().once;
                self.iste("oku", json!({"sohbet": sohbet, "adet": KAYIT_ADEDI, "once": once}), move |u, r| {
                    let v = match r { Ok(v) => v, Err(h) => return u.soyle(&h) };
                    {
                        let mut d = u.d.borrow_mut();
                        if d.acik != sohbet || d.once != once { return }
                        d.kayitlar.splice(0..0, dizi(&v["kayitlar"]).iter().cloned());
                        d.once = v["once"].as_u64().unwrap_or(0);
                    }
                    u.gecmis_ciz();
                });
            }
            _ => {}
        }
    }

    fn ekle(&self, l: Vec<String>) {
        let mut d = self.d.borrow_mut();
        for y in l { if !d.ekler.contains(&y) { d.ekler.push(y) } }
        drop(d);
        self.secim_ciz();
    }

    /// Henüz görüntüsü olmayan resimleri arkada yükler, gelince yeniden çizer.
    fn resimleri_iste<'a>(&self, yollar: impl Iterator<Item = &'a str>, var: &mut HashMap<String, Option<(slint::Image, slint::Image)>>) {
        let l: Vec<String> = yollar.filter(|y| resim::resim_mi(y) && !var.contains_key(*y)).map(String::from).collect();
        let Some(p) = self.p.upgrade().filter(|_| !l.is_empty()) else { return };
        var.extend(l.iter().map(|y| (y.clone(), None)));
        let olcek = p.window().scale_factor();
        std::thread::spawn(move || {
            let l: Vec<_> = l.into_iter().filter_map(|y| { let r = resim::yukle(&y, olcek)?; Some((y, r)) }).collect();
            if l.is_empty() { return }
            let _ = slint::invoke_from_event_loop(move || if let Some(u) = uygulama() {
                u.d.borrow_mut().gorunum.resimler.extend(l.into_iter().map(|(y, (a, b))| (y, Some((slint::Image::from_rgba8_premultiplied(a), slint::Image::from_rgba8_premultiplied(b))))));
                u.secim_ciz();
                u.gecmis_ciz();
            });
        });
    }

    /// Pencereye bırakılan dosyalar.
    pub fn birakildi(l: Vec<String>) {
        if let Some(u) = uygulama() { u.ekle(l) }
    }

    fn dosya_sec(self: &Rc<Self>, klasor: bool) {
        let Some(h) = self.p.upgrade().and_then(|p| tutamac(&p)) else { return };
        sistem::sec(h, klasor, move |l| { let _ = slint::invoke_from_event_loop(move || if let Some(u) = uygulama() {
            {
                let mut d = u.d.borrow_mut();
                if klasor {
                    if let Some(k) = l.first() { d.secim["klasor"] = k.as_str().into(); d.elle = true }
                }
            }
            if klasor { u.secim_ciz() } else { u.ekle(l) }
        }); });
    }

    fn sec(self: &Rc<Self>, ne: &str, id: &str) {
        if ne == "klasor" && id == "+" { return self.dosya_sec(true) }
        let mut soz = "";
        {
            let mut d = self.d.borrow_mut();
            let d = &mut *d;
            match ne {
                "klasor" | "izin" => d.secim[ne] = id.into(),
                _ => {
                    let Some((k, model)) = id.split_once('|') else { return };
                    let (sag, hesap) = k.split_once(':').unwrap_or((k, ""));
                    d.secim["hesap"] = hesap.into();
                    if d.secim["model"] != model || d.secim["saglayici"] != sag { d.secim["efor"] = "".into() }
                    (d.secim["saglayici"], d.secim["model"]) = (sag.into(), model.into());
                    let izin = m(&d.secim, "izin").to_string();
                    let asil = d.onceki_izin.take().unwrap_or(izin.clone());
                    if izin_olur(sag, &asil) { d.secim["izin"] = asil.into() } else {
                        d.onceki_izin = Some(asil);
                        // Yetki kendiliğinden artmasın: OpenCode'da okumaya iner
                        if !izin_olur(sag, &izin) {
                            d.secim["izin"] = if sag == "opencode" { "oku" } else { "auto" }.into();
                            soz = if sag == "opencode" { "OpenCode modelleri \"Sorar\" ve \"Denetler\" izinleriyle çalışamıyor. İzin \"Yalnız okur\" oldu; dosya değiştirecekse \"Durmaz\" seç." }
                                else { "Gemini \"Yalnız okur\" ve \"Sorar\" izinleriyle çalışamıyor. İzin \"Denetler\" oldu." };
                        }
                    }
                }
            }
            if ne == "izin" { d.onceki_izin = None }
            d.elle = true;
        }
        if !soz.is_empty() { self.soyle(soz) }
        self.secim_ciz();
    }

    fn ayar(&self, v: &Value) {
        {
            let mut d = self.d.borrow_mut();
            d.hesaplar = dizi(&v["hesaplar"]).to_vec();
            let yazilar = |k: &str| dizi(&v[k]).iter().filter_map(|x| x.as_str().map(String::from)).collect();
            (d.favoriler, d.gizli) = (yazilar("favoriler"), yazilar("gizli"));
            d.kapali_bolumler = yazilar("kapali_bolumler");
        }
        self.liste_ciz();
        if let Some(p) = self.p.upgrade() { p.set_en_cok_is(v["en_cok_is"].as_i64().unwrap_or(0) as i32); }
        self.secim_ciz();
        self.kaynak_ciz();
        if let Some(p) = self.p.upgrade().filter(|p| p.get_menu() == "model") { self.model_menusu(&p, "") }
    }

    /// Limit paneli.
    fn kaynak_ciz(&self) {
        let Some(p) = self.p.upgrade() else { return };
        let d = self.d.borrow();
        // OpenCode limit bildirmiyor
        let l: Vec<Kaynak> = d.kaynaklar().into_iter().filter(|k| k.1 != "opencode").map(|(id, sag, ad, alt)| {
            let k = &d.kota[&id];
            let limitler: Vec<Limit> = pencereler(k).into_iter().map(|x| {
                let y = x["yuzde"].as_u64().unwrap_or(0);
                Limit { ad: cevir(m(x, "ad")).as_ref().into(), oran: y.min(100) as f32 / 100., yazi: trf!("%{}", y).into(), kalan: x["sifirlanma"].as_u64().map_or(String::new(), |s| kalan(s, simdi())).into() }
            }).collect();
            let bekliyor = k["bekliyor"] == true;
            let giris = k["giris"] == false || id.contains(':') && k.is_null();
            let kurulsuz = k["kurulu"] == false;
            Kaynak { kurulsuz, not: tr(if kurulsuz { "kurulu değil" } else if giris && bekliyor { "tarayıcıda onayını bekliyor" } else if giris { "giriş yapılmadı" } else if limitler.is_empty() { "limit bilinmiyor" } else { "" }).into(), giris, bekliyor, id: id.split_once(':').map_or("", |x| x.1).into(), ad: ad.into(), alt: alt.into(), saglayici: sag.into(), limitler: ModelRc::new(VecModel::from(limitler)), ..Default::default() }
        }).collect();
        p.set_limitler(ModelRc::new(VecModel::from(l)));
    }

    /// Bir modeli ya da (yalnız kaynak verilirse) kaynağın bütün modellerini menüden kaldırır, yeniden basınca geri getirir.
    fn model_gizle(self: &Rc<Self>, id: &str) {
        let l = {
            let mut d = self.d.borrow_mut();
            let bu: Vec<String> = if id.contains('|') { vec![id.into()] } else {
                let sag = id.split(':').next().unwrap_or(id);
                dizi(&d.modeller[sag]["liste"]).iter().filter(|x| x["eski"] != true).map(|x| format!("{id}|{}", m(x, "id"))).collect()
            };
            let kapali = bu.iter().all(|x| d.gizli.contains(x));
            d.gizli.retain(|x| !bu.contains(x));
            if !kapali { d.gizli.extend(bu) }
            d.gizli.clone()
        };
        self.iste("ayar", json!({"gizli": l}), Uygulama::hata_goster);
    }

    fn model_menusu(&self, p: &Pencere, aranan: &str) {
        let d = self.d.borrow();
        let fav = |id: &str| d.favoriler.iter().any(|f| f == id);
        let gizli = |id: &str| d.gizli.iter().any(|f| f == id);
        let yonet = p.get_model_yonet();
        let mut gruplar: Vec<(Kaynak, Vec<Secenek>)> = Vec::new();
        let favoriler: Vec<Secenek> = if aranan.is_empty() && !yonet { d.favoriler.iter().filter(|x| !gizli(x)).enumerate().filter_map(|(i, id)| {
            let (k, mid) = id.split_once('|')?;
            let (_, sag, ad, alt) = d.kaynaklar().into_iter().find(|x| x.0 == k)?;
            let x = model(&d.modeller, sag, mid)?;
            Some(Secenek { id: id.into(), ad: cevir(m(x, "ad")).as_ref().into(), alt: if alt.is_empty() { ad.into() } else { slint::format!("{ad} · {alt}") }, sag: if i < 9 { slint::format!("Ctrl+{}", i + 1) } else { "".into() }, favori: true, ..Default::default() })
        }).collect() } else { Vec::new() };
        if !favoriler.is_empty() { gruplar.push((Kaynak { ad: tr("Favoriler").into(), ..Default::default() }, favoriler)) }
        for (id, sag, ad, alt) in d.kaynaklar() {
            // Eski modeller yalnız aranınca çıkar
            let l: Vec<Secenek> = dizi(&d.modeller[sag]["liste"]).iter().filter(|x| (x["eski"] != true || !aranan.is_empty()) && format!("{ad} {alt} {}", cevir(m(x, "ad"))).to_lowercase().contains(aranan))
                .map(|x| { let id = format!("{id}|{}", m(x, "id")); Secenek { ad: cevir(m(x, "ad")).as_ref().into(), alt: if sag == "opencode" { cevir(m(x, "aciklama")).as_ref().into() } else { "".into() }, favori: fav(&id), gizli: gizli(&id), id: id.into(), ..Default::default() } })
                .filter(|s| yonet || !s.gizli).collect();
            if !l.is_empty() || aranan.is_empty() && !yonet && baglanti_yok(&d.kota[&id]).is_some() { gruplar.push((Kaynak { id: id.into(), ad: ad.into(), alt: alt.into(), saglayici: sag.into(), ..Default::default() }, l)) }
        }
        let (mut yer, mut kaynaklar, mut satirlar) = (0., Vec::new(), Vec::new());
        for (mut k, l) in gruplar {
            let kota = &d.kota[k.id.as_str()];
            let sag = baglanti_yok(kota).map_or_else(|| kota_yazi(kota), String::from);
            satirlar.push(Secenek { id: k.id.clone(), gizli: l.iter().all(|s| s.gizli), ad: k.ad.clone(), alt: k.alt.clone(), saglayici: k.saglayici.clone(), sag: sag.into(), baslik: true, ..Default::default() });
            k.yer = yer;
            yer += 38. + 34. * l.len() as f32;
            satirlar.extend(l);
            kaynaklar.push(k);
        }
        // Arama sürerken soldaki kaynaklar yerinde kalır
        if aranan.is_empty() { p.set_kaynaklar(ModelRc::new(VecModel::from(kaynaklar))) }
        p.set_secenekler(ModelRc::new(VecModel::from(satirlar)));
    }

    fn menu(self: &Rc<Self>, ne: &str, aranan: &str) {
        let Some(p) = self.p.upgrade() else { return };
        // Limitler menüde görünüyor: eskidiyse motor arkada tazeler
        if aranan.is_empty() && matches!(ne, "model" | "limit") { self.iste("kota", json!({}), |u, r| if let Ok(v) = r { u.d.borrow_mut().kota = v; u.secim_ciz(); u.kaynak_ciz() }) }
        match ne { "limit" => return self.kaynak_ciz(), "model" => return self.model_menusu(&p, aranan), _ => {} }
        let d = self.d.borrow();
        let s = |id: &str, ad: &str, alt: &str| Secenek { id: id.into(), ad: ad.into(), alt: alt.into(), ..Default::default() };
        let v: Vec<Secenek> = match ne {
            "klasor" => {
                let mut l = vec![s("+", tr("Klasör seç…"), tr("Bilgisayarından bir klasör")), s("", tr("Klasörsüz"), tr("Sohbete özel boş bir klasör açılır"))];
                let mut var = HashSet::new();
                let secili = m(&d.secim, "klasor");
                l.extend(std::iter::once(secili).chain(d.sohbetler.iter().map(|x| m(x, "klasor"))).filter(|k| !klasorsuz(k) && var.insert(k.to_lowercase())).take(12).map(|k| s(k, son_ad(k), k)));
                l
            }
            "satir" => {
                let var = !p.get_menu_satir().grup.is_empty();
                if d.notlarda { &d.not_gruplari } else { &d.gruplar }.iter().map(|g| s(&format!("{GRUP}{}", m(g, "id")), m(g, "ad"), "")).chain(var.then(|| s("yok", tr("Klasörden çıkar"), ""))).collect()
            }
            "grup" => d.gruplar.iter().map(|g| s(&format!("{GRUP}{}", m(g, "id")), m(g, "ad"), "")).chain(d.sohbetler.iter().any(|x| d.y.isaretli.contains(m(x, "id")) && !m(x, "grup").is_empty()).then(|| s("yok", tr("Klasörden çıkar"), ""))).collect(),
            _ => IZINLER.iter().filter(|i| izin_olur(m(&d.secim, "saglayici"), i.0)).map(|i| s(i.0, tr(i.1), tr(i.2))).collect(),
        };
        p.set_secenekler(ModelRc::new(VecModel::from(v)));
    }

    fn liste_ciz(&self) {
        let Some(p) = self.p.upgrade() else { return };
        let d = self.d.borrow();
        p.set_sohbet_ad(d.sohbetler.iter().find(|s| m(s, "id") == d.acik).map_or("", |s| m(s, "ad")).into());
        if d.sekme == 1 { return liste_koy(&p, d.yonetim_listesi()) }
        let mut gruplar: Vec<(String, Vec<Sohbet>)> = Vec::new();
        let an = simdi();
        if d.notlarda {
            let l = d.not_listesi(an);
            return liste_koy(&p, l);
        }
        let dis: Vec<Value> = d.devamlar.iter().map(|k| { let mut k = k.clone(); k["dis"] = true.into(); k["sonra"] = true.into(); k }).collect();
        let mut hepsi: Vec<&Value> = d.sohbetler.iter().chain(dis.iter().filter(|_| !d.arsiv)).collect();
        hepsi.sort_by_key(|s| (std::cmp::Reverse(s["son"].as_u64())));
        for s in hepsi.into_iter().filter(|s| d.sekmede(s) && (s["arsiv"] == true) == d.arsiv && (d.aranan.is_empty() || d.icarus || format!("{} {} {}", m(s, "ad"), son_ad(m(s, "klasor")), d.grup_adi(m(s, "grup")).map_or("", |g| m(g, "ad"))).to_lowercase().contains(&d.aranan))) {
            let (sonra, dis) = (s["sonra"] == true, s["dis"] == true);
            // Kullanıcının koyduğu klasör "Devam edilecekler"den önce gelir
            let grup = d.grup_adi(m(s, "grup")).map_or(String::new(), |g| format!("{GRUP}{}", m(g, "id")));
            let k = if !grup.is_empty() { grup.clone() } else if sonra { SONRA.into() } else if s["sabit"] == true { SABIT.into() } else { proje_adi(m(s, "klasor")).to_string() };
            let (canli, sag) = d.durum_yazi(s);
            let derin = d.grup_adi(m(s, "grup")).is_some_and(|g| g["sonra"] == true);
            let simge = match d.simgesi(s) { "" if sonra && !grup.is_empty() && !derin => "\u{E823}", x => x };
            let satir = Sohbet { derin, grup: grup.into(), simge: simge.into(), id: if dis { format!("{DIS}{}", m(s, "id")) } else { m(s, "id").into() }.into(), ad: m(s, "ad").into(), sag: sag.into(), canli, sonra, dis, sabit: s["sabit"] == true, isaretli: d.y.isaretli.contains(m(s, "id")), ..Default::default() };
            match gruplar.iter_mut().find(|g| g.0.eq_ignore_ascii_case(&k)) { Some(g) => g.1.push(satir), None => gruplar.push((k, vec![satir])) }
        }
        // Boş klasör de görünür, yoksa kaldırılamazdı
        if d.sekme == 0 && !d.arsiv && d.aranan.is_empty() {
            for g in &d.gruplar { let k = format!("{GRUP}{}", m(g, "id")); if !gruplar.iter().any(|x| x.0 == k) { gruplar.push((k, Vec::new())) } }
        }
        // Sabitlenenler grubunun başında durur
        for g in &mut gruplar { g.1.sort_by_key(|s| !s.sabit) }
        // Üstte devam edilecekler, sonra sabit klasörler, sabit sohbetler, öteki klasörler ve projeler. Klasörlerin yeri oynamaz
        gruplar.sort_by_key(|(k, _)| match d.gruplar.iter().position(|g| k.strip_prefix(GRUP) == g["id"].as_str()) {
            Some(i) => (if d.gruplar[i]["sonra"] == true { 0 } else if d.gruplar[i]["sabit"] == true { 1 } else { 3 }, i),
            // Bölümün içinde önce klasörler, sonra klasörsüzler
            None => (if k == SONRA { return (0, usize::MAX) } else if k == SABIT { 2 } else { 4 }, 0),
        });
        // Aranırken kapalı klasörün içi de görünür
        let kapali = |k: &str| d.aranan.is_empty() && k.strip_prefix(GRUP).and_then(|g| d.grup_adi(g)).is_some_and(|g| g["kapali"] == true);
        let baslik = |k: &str, l: &[Sohbet]| match k.strip_prefix(GRUP).and_then(|g| d.grup_adi(g)) {
            Some(g) => Sohbet { id: k.into(), grup: k.into(), ad: m(g, "ad").into(), sag: if l.is_empty() { tr("boş").into() } else { slint::format!("{}", l.len()) }, sabit: g["sabit"] == true, sonra: g["sonra"] == true, derin: g["sonra"] == true, kapali: kapali(k), canli: kapali(k) && l.iter().any(|s| s.canli), baslik: true, ..Default::default() },
            None => Sohbet { ad: if d.icarus && k.is_empty() { tr("Hafıza sohbetleri") } else if k.is_empty() { tr("Klasörsüz") } else { son_ad(k) }.into(), baslik: true, ..Default::default() },
        };
        // Devam edilecekler ve Sabitlenenler başlığına basılınca kapanır
        let bolum = |ne: &str, ad: &str, l: &[&Sohbet]| {
            let kapali = d.sekme == 0 && !d.arsiv && d.aranan.is_empty() && d.kapali_bolumler.iter().any(|b| b == ne);
            Sohbet { id: format!("{BOLUM}{ne}").into(), ad: ad.into(), sag: slint::format!("{}", l.len()), bolum: true, baslik: true, kapali, canli: kapali && l.iter().any(|s| s.canli), ..Default::default() }
        };
        let bekler = |k: &str| k == SONRA || k.strip_prefix(GRUP).and_then(|g| d.grup_adi(g)).is_some_and(|g| g["sonra"] == true);
        let bekleyen: Vec<&Sohbet> = gruplar.iter().filter(|g| bekler(&g.0)).flat_map(|g| &g.1).collect();
        let ust = bolum("sonra", tr(SONRA), &bekleyen);
        let mut l: Vec<Sohbet> = Vec::new();
        for (k, ic) in gruplar {
            if bekler(&k) {
                if l.is_empty() { l.push(ust.clone()) }
                if ust.kapali { continue }
                if k == SONRA { l.extend(ic); continue }
            }
            let b = if k == SABIT { bolum("sabit", tr(SABIT), &ic.iter().collect::<Vec<_>>()) } else { baslik(&k, &ic) };
            let kapali = b.kapali;
            l.push(b);
            if !kapali { l.extend(ic) }
        }
        liste_koy(&p, l);
        p.set_arsiv(d.arsiv);
        p.set_seciyor(d.y.seciyor);
        p.set_isaretli_sayi(d.y.isaretli.len() as i32);
        drop(d);
        p.set_isaretli_sabit(self.isaretli_sabit());
    }

    fn secim_ciz(&self) {
        let Some(p) = self.p.upgrade() else { return };
        { let d = &mut *self.d.borrow_mut(); self.resimleri_iste(d.ekler.iter().map(String::as_str), &mut d.gorunum.resimler) }
        let d = self.d.borrow();
        let (sag, mid, klasor, izin) = (m(&d.secim, "saglayici"), m(&d.secim, "model"), m(&d.secim, "klasor"), m(&d.secim, "izin"));
        let mo = model(&d.modeller, sag, mid);
        let ad = SAGLAYICILAR.iter().find(|s| s.0 == sag).map_or(sag, |s| s.1);
        p.set_saglayici(sag.into());
        let (kaynak, _, _, hesap_adi) = d.kaynaklar().into_iter().find(|k| k.0 == kaynak_id(&d.secim)).unwrap_or((sag.into(), "", "", String::new()));
        p.set_model_id(format!("{kaynak}|{}", mo.map_or(mid, |x| m(x, "id"))).into());
        p.set_model(mo.map_or(if mid.is_empty() { ad } else { mid }.into(), |x| cevir(m(x, "ad"))).as_ref().into());
        p.set_klasor(if klasorsuz(klasor) { tr("yok") } else { son_ad(klasor) }.into());
        p.set_klasor_yol(if klasorsuz(klasor) { "" } else { klasor }.into());
        p.set_izin(izin.into());
        p.set_izin_ad(IZINLER.iter().find(|i| i.0 == izin).map_or(izin, |i| tr(i.1)).into());
        let ekler: Vec<Ek> = d.ekler.iter().map(|y| Ek { ad: son_ad(y).into(), resimli: resim::resim_mi(y), resim: d.gorunum.resimler.get(y).cloned().flatten().unwrap_or_default().0 }).collect();
        if !p.get_ekler().iter().eq(ekler.iter().cloned()) { p.set_ekler(ModelRc::new(VecModel::from(ekler))) }

        let yok = baglanti_yok(&d.kota[&kaynak]);
        let kota = yok.map_or_else(|| kota_yazi(&d.kota[&kaynak]), String::from);
        let mut k = vec![if kota.is_empty() { tr("Limitler").to_string() } else { format!("{}: {kota}", if hesap_adi.is_empty() && yok.is_some() { ad } else if hesap_adi.is_empty() { tr("Kota") } else { &hesap_adi }) }];
        let bilgi = d.sohbetler.iter().find(|s| m(s, "id") == d.acik);
        if let Some((dolu, sinir)) = bilgi.and_then(|b| Some((b["doluluk"]["dolu"].as_u64()?, b["doluluk"]["sinir"].as_u64().filter(|s| *s > 0)?))) { k.push(trf!("Sohbet %{} dolu", (dolu * 100).div_ceil(sinir))) }
        p.set_kullanim(k.join(" · ").into());

        let eforlar = mo.map_or(&[][..], |x| dizi(&x["eforlar"]));
        let secili = Some(m(&d.secim, "efor")).filter(|e| !e.is_empty()).or_else(|| mo.map(|x| m(x, "varsayilan_efor")).filter(|e| !e.is_empty()));
        let yer = secili.and_then(|e| eforlar.iter().position(|x| x == e));
        let ad = match (eforlar.is_empty(), secili) { (true, _) => "", (_, None) => tr("Varsayılan efor"), (_, Some(e)) => efor_adi(e) };
        self.serit.ayarla(eforlar.len().max(1), yer.unwrap_or(eforlar.len() / 2), ad);
    }

    /// Çalışıyor mu, kutu ne diyor.
    fn durum_ciz(&self) {
        let Some(p) = self.p.upgrade() else { return };
        let d = self.d.borrow();
        self.serit.is(d.canli.as_ref().filter(|c| !c.arka).map(|c| c.basladi));
        let bekleyen = d.sorular.first();
        p.set_ipucu(tr(if !d.bagli { "Motora bağlanılıyor" }
            else if d.duzenlenen.is_some() { "Sıradaki mesajı düzenle" }
            else if bekleyen.is_some_and(|s| s["tur"] == "izin") { "Buraya yazarsan izin verilmez, yazdığın nedeni olarak iletilir" }
            else if bekleyen.is_some() { "Bir seçenek seç ya da kendi cevabını yaz" }
            else if d.canli.as_ref().is_some_and(|c| c.arka) { "Yazabilirsin, arkadaki iş sürer" }
            else if d.canli.is_some() && matches!(m(&d.secim, "saglayici"), "antigravity" | "opencode") { "Yazdığın sıraya girer" }
            else if d.canli.is_some() { "Enter hemen iletir, Ctrl+Enter sıraya koyar" }
            else if d.icarus { match d.konu(p.get_sayfa() == "hafiza") { Some((_, s)) if s.ends_with('?') => "Cevabını yaz", Some(_) => "Bu kaydı sor ya da düzelt", None => "Hafızanı sor ya da düzelt" } }
            else if d.kuruyor() { "Ne bitirilsin? Yazıp gönderince başlar" }
            else if d.sekme == 1 && d.sohbetler.iter().any(|s| s["id"] == *d.acik && yonetim::yonetici_mi(s)) { "Yöneticiye yaz" }
            else if d.acik.is_empty() { "Bir iş ya da soru yaz" } else { "Devam et" }).into());
    }

    fn gecmis_ciz(&self) {
        {
            let mut d = self.d.borrow_mut();
            { let d = &mut *d; self.resimleri_iste(d.kayitlar.iter().flat_map(|k| dizi(&k["ekler"])).filter_map(|y| y.as_str()), &mut d.gorunum.resimler) }
            let mut l = Vec::new();
            if d.once > 0 { l.push(yazi::blok("once", "")) }
            let alinan = d.kayitlar.iter().filter(|k| k["tur"] == "hafiza_geri").map(|k| format!("{}{AYRAC}{}", k["kayit"], k["sira"])).collect();
            d.gorunum.alinan = alinan;
            for (i, k) in d.kayitlar.iter().enumerate() { l.extend(bloklar::kayit(k, i, &d.gorunum)) }
            yerlestir(&self.bloklar, 0, l.clone());
            d.gecmis = l;
        }
        self.canli_ciz();
    }

    // shortcut: süren yanıt her çizimde baştan bloklara bölünür; çok uzun tek yanıtta ağırlaşırsa yalnız son parça işlenmeli
    fn canli_ciz(&self) {
        let d = self.d.borrow();
        let mut l = Vec::new();
        if let Some(c) = &d.canli {
            l = bloklar::parcalar(&c.parcalar, &d.gorunum);
            if c.arka { l.push(yazi::blok("canli", tr("Yanıt tamam, arkada iş sürüyor. Durdur onu da keser"))) }
            else if d.sorular.is_empty() { l.push(Blok { sag: bloklar::sure(c.basladi.elapsed().as_millis() as u64).into(), ..yazi::blok("canli", bloklar::yapilan(&c.parcalar)) }) }
        }
        for s in &d.sorular { l.extend(bloklar::soru(s, &d.gorunum)) }
        for s in &d.sira { l.push(Blok { id: m(s, "id").into(), dugme: tr(if s["durdurur"] == true { "Durdurup gönder" } else { "Hemen gönder" }).into(), ..yazi::blok("sira", bloklar::gonderen(m(s, "metin")).1.lines().next().unwrap_or_default()) }) }
        // Icarus sorusunu sohbetin içinde sorar; yanıt sürerken araya girmez
        if d.icarus && d.canli.is_none() && d.sira.is_empty() {
            match d.konu(self.p.upgrade().is_some_and(|p| p.get_sayfa() == "hafiza")) {
                Some((_, soz)) => if d.yeni_soz(&soz) { l.extend(yazi::bloklar(&soz)) },
                None if d.kayitlar.is_empty() => l.extend(yazi::bloklar(tr("Bildiklerim burada. Yanlış ya da eskimiş bir şey görürsen söyle, düzelteyim. Aklımda kalmasını istediğin bir şeyi de yazman yeter."))),
                None => {}
            }
        }
        yerlestir(&self.bloklar, d.gecmis.len(), l);
    }
}

impl Veri {
    /// Motor bütün klasörleri tek listede tutar; `notlar` alanı olan not klasörüdür.
    fn gruplari_al(&mut self, l: &Value) {
        (self.not_gruplari, self.gruplar) = dizi(l).iter().cloned().partition(|g| g["notlar"].is_array());
    }

    /// Notlar listesi: sabit klasörler, öteki klasörler, klasörsüz notlar.
    fn not_listesi(&self, an: u64) -> Vec<Sohbet> {
        let satir = |n: &Value, grup: &str| Sohbet { id: m(n, "id").into(), ad: not_adi(m(n, "metin")).into(), grup: grup.into(), sag: bloklar::once(an.saturating_sub(n["son"].as_u64().unwrap_or(0))).into(), ..Default::default() };
        let icinde = |g: &Value, n: &Value| dizi(&g["notlar"]).contains(&n["id"]);
        let (araniyor, mut l) = (!self.aranan.is_empty(), Vec::new());
        let mut klasorler: Vec<&Value> = self.not_gruplari.iter().collect();
        klasorler.sort_by_key(|g| g["sabit"] != true);
        for g in klasorler {
            let (k, ad) = (format!("{GRUP}{}", m(g, "id")), m(g, "ad"));
            // Aranan klasörün adıysa içindekilerin hepsi görünür
            let ic: Vec<Sohbet> = self.notlar.iter().filter(|n| icinde(g, n) && format!("{} {ad}", m(n, "metin")).to_lowercase().contains(&self.aranan)).map(|n| satir(n, &k)).collect();
            if araniyor && ic.is_empty() { continue }
            let kapali = !araniyor && g["kapali"] == true;
            l.push(Sohbet { id: k.as_str().into(), grup: k.as_str().into(), ad: ad.into(), sag: if ic.is_empty() { tr("boş").into() } else { slint::format!("{}", ic.len()) }, sabit: g["sabit"] == true, kapali, baslik: true, ..Default::default() });
            if !kapali { l.extend(ic) }
        }
        let serbest: Vec<Sohbet> = self.notlar.iter().filter(|n| !self.not_gruplari.iter().any(|g| icinde(g, n)) && m(n, "metin").to_lowercase().contains(&self.aranan)).map(|n| satir(n, "")).collect();
        if !l.is_empty() && !serbest.is_empty() { l.push(Sohbet { ad: tr("Klasörsüz").into(), baslik: true, ..Default::default() }) }
        l.extend(serbest);
        l
    }

    fn sorulari_sirala(&mut self) {
        let a = &self.atlanan;
        self.hafiza_sorular.sort_by_key(|s| a.iter().position(|x| s["id"] == *x).map_or(0, |i| i + 1));
    }
}

/// Sürüm satırına basıldı mı? Açılıştaki sessiz denetim hatayı bildirmez.
static SURUM_ELLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Güncelleyici başka iş parçacığından haber verir.
fn surum_haberi() { let _ = slint::invoke_from_event_loop(|| if let Some(u) = uygulama() { u.surum_degisti() }); }

fn secimleri(b: &Value) -> Value {
    SECIMLER.iter().map(|k| (k.to_string(), if *k == "klasor" && klasorsuz(m(b, k)) && b["id"].is_null() { "".into() } else { m(b, k).into() })).collect::<serde_json::Map<_, _>>().into()
}

/// Farkın git'e özgü başlıkları okuyana bir şey söylemez.
fn fark_sade(s: &str) -> String {
    match s.find("\n@@") { Some(i) => s[i + 1..].trim_end().into(), None => s.trim_end().into() }
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn liste_farki_tek_yerdeyse_bulunur() {
        let l = |a: &str| a.chars().map(|c| Sohbet { id: c.to_string().into(), baslik: c.is_uppercase(), ..Default::default() }).collect::<Vec<_>>();
        assert_eq!(tek_fark(&l("Axy"), &l("Aabxy")), Some((1, 0, 2)));
        assert_eq!(tek_fark(&l("Aabxy"), &l("Axy")), Some((1, 2, 0)));
        assert_eq!(tek_fark(&l("xy"), &l("xyz")), Some((2, 0, 1)));
        assert_eq!(tek_fark(&l("xyz"), &l("zaxy")), None);
        assert_eq!(tek_fark(&l(""), &l("xy")), None);
    }

    #[test]
    fn notlar_klasore_ayrilir() {
        let mut v = Veri { notlar: ["a", "b", "c"].map(|x| json!({"id": x, "metin": format!("Not {x}"), "son": 0})).to_vec(), ..Default::default() };
        let l = |v: &Veri| v.not_listesi(0).iter().map(|s| format!("{}{}", s.ad, if s.grup.is_empty() || s.baslik { "" } else { "*" })).collect::<Vec<_>>();
        assert_eq!(l(&v), ["Not a", "Not b", "Not c"]); // klasör yoksa başlık da yok
        v.gruplari_al(&json!([{"id": "s", "ad": "Sohbet"}, {"id": "1", "ad": "Ev", "kapali": true, "notlar": ["a"]}, {"id": "2", "ad": "İş", "sabit": true, "notlar": ["c"]}]));
        assert_eq!((v.gruplar.len(), l(&v)), (1, ["İş", "Not c*", "Ev", "Klasörsüz", "Not b"].map(String::from).to_vec()));
        v.aranan = "ev".into();
        assert_eq!(l(&v), ["Ev", "Not a*"]);
    }

    #[test]
    fn limitler_kaynaga_gore() {
        let v = Veri { hesaplar: vec![json!({"id": "x", "ad": "Masaüstü"})], ..Default::default() };
        assert_eq!(v.kaynaklar().iter().map(|k| format!("{} {}", k.0, k.3)).collect::<Vec<_>>(), ["claude Terminal", "claude:x Masaüstü", "codex ", "antigravity ", "opencode "]);
        assert_eq!(kaynak_id(&json!({"saglayici": "claude", "hesap": "x"})), "claude:x");
        assert_eq!(kota_yazi(&json!({"pencereler": [{"ad": "Hafta", "yuzde": 3}, {"ad": "5 saat", "yuzde": 7}, {"ad": "Claude/GPT 5 saat", "yuzde": 0}]})), "5 saat %7 · Hafta %3");
        assert_eq!((kalan(5, 9), kalan(90 * 60_000, 0), kalan(3 * 86_400_000, 0)), ("yenilendi".into(), "1 sa 30 dk sonra yenilenir".into(), "3 gün sonra yenilenir".into()));
    }

    #[test]
    fn liste_yerinde_guncellenir() {
        let l = VecModel::default();
        let b = |t: &str| yazi::blok("not", t);
        yerlestir(&l, 0, vec![b("a"), b("b"), b("c")]);
        yerlestir(&l, 1, vec![b("x")]);
        assert_eq!(l.iter().map(|b| b.metin.to_string()).collect::<Vec<_>>(), ["a", "x"]);
        yerlestir(&l, 1, vec![b("x"), b("y")]);
        assert_eq!(l.row_count(), 3);
    }

    #[test]
    fn bekleyenler_klasoru_baslik_olmaz() {
        assert_eq!([proje_adi(r"C:\Projeler\Dock"), proje_adi(r"C:\Users\x\Documents\Devam Edilecek Sohbetler"), proje_adi(r"C:\d\devam edilecek sohbetler\2026 Dock"), proje_adi("")], [r"C:\Projeler\Dock", "", "", ""]);
    }

    #[test]
    fn varsayilan_model_bulunur() {
        let l = json!({"codex": {"liste": [{"id": "a"}, {"id": "b", "varsayilan": true}]}, "claude": {"liste": [{"id": "", "varsayilan": true}]}});
        assert_eq!([model(&l, "codex", ""), model(&l, "codex", "a"), model(&l, "claude", ""), model(&l, "codex", "yok")].map(|x| x.map(|x| m(x, "id"))), [Some("b"), Some("a"), Some(""), None]);
        assert_eq!(fark_sade("diff --git a b\n--- a\n+++ b\n@@ -1 +1 @@\n-x\n+y\n"), "@@ -1 +1 @@\n-x\n+y");
    }
}
