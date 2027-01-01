#![cfg_attr(not(any(test, debug_assertions)), windows_subsystem = "windows")]
//! Sohbet motoru: arayüzden bağımsız arka plan programı. Bağlantı ve istekler PROTOKOL.md'de.
mod depo;
mod hafiza;
mod icarus;
mod kopya;
mod nokta;
mod notlar;
mod opencode;
mod saglayici;
mod surec;
mod yonetim;

use depo::Depo;
use saglayici::{Cozucu, Istek, Olay};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, atomic::{AtomicU32, Ordering}, mpsc},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// Yanıtla giden çıktı bu kadar harfi geçerse tamamı diskte kalır, `cikti` ile istenir.
const KISA_CIKTI: usize = 2000;
const GECMIS_HARF: usize = 24_000;

#[derive(Clone)]
struct Is {
    id: String,
    sohbet: String,
    metin: String,
    /// Eklenen dosyaların kopyaları
    ekler: Vec<String>,
    klasor: PathBuf,
    /// Gönderildiği andaki seçimler: sonraki mesaj klasörü ya da izni değiştirse de bu iş onaylandığı gibi yürür.
    bilgi: Value,
}

impl Is {
    fn yazar(&self) -> bool { self.bilgi["izin"] != "oku" }
    /// Süren işe mesaj olarak girebilir mi? Gemini ve OpenCode almaz, ek taşınmaz; seçimi değişen mesaj eski izinle yürümesin.
    fn araya_girer(&self, c: &Calisan) -> bool {
        self.ekler.is_empty() && self.bilgi["saglayici"] != "antigravity" && self.bilgi["saglayici"] != "opencode" && ["saglayici", "model", "efor", "izin", "klasor", "hesap"].iter().all(|k| self.bilgi[k] == c.bilgi[k])
    }
}

struct Calisan {
    kume: Arc<surec::Kume>,
    klasor: PathBuf,
    yazar: bool,
    /// İş başlarkenki seçimler: sıraya dönen araya mesajı sonradan genişletilen izinle çalışmasın
    bilgi: Value,
    durduruldu: bool,
    /// Tur bitti, arka planda bu kadar iş sürüyor
    arka: Option<usize>,
    /// Arka plan işleri bitti ama yeni tur açılmadı: düzgün kapanış sayılır
    bitti: bool,
    /// Kullanıcı bir soruya "hep" dedi: izin bu yanıtla sınırlı
    hep: bool,
    basladi: Instant,
    parcalar: Vec<Value>,
    /// Programın girdisi; yanıt bitince kapanır
    yaz: Option<mpsc::Sender<String>>,
    araya: Option<Value>,
    /// Gönderilip programın henüz almadığı araya mesajları
    araya_bekleyen: Vec<String>,
    /// (arayüze giden, ham istek)
    sorular: Vec<(Value, Value)>,
}

impl Calisan {
    fn yeni(kume: surec::Kume, klasor: PathBuf, yazar: bool, bilgi: Value) -> Self {
        Calisan { kume: Arc::new(kume), klasor, yazar, bilgi, durduruldu: false, arka: None, bitti: false, hep: false, basladi: Instant::now(), parcalar: Vec::new(), yaz: None, araya: None, araya_bekleyen: Vec::new(), sorular: Vec::new() }
    }
}

struct Durum {
    sohbetler: BTreeMap<String, Value>,
    kuyruk: VecDeque<Is>,
    calisan: BTreeMap<String, Calisan>,
    dinleyen: Vec<(u32, mpsc::SyncSender<Arc<str>>)>,
    /// 0: sınır yok
    en_cok_is: usize,
    /// Kullanıcının sohbet klasörleri: `[{id, ad, sabit}]`. Yalnız listedeki düzendir, diskteki yer değişmez
    gruplar: Value,
    /// Yöneticiye yollanmayı bekleyenler
    yonetim_olay: BTreeMap<String, Vec<String>>,
    /// Kullanıcı yazmadan yöneticiye giden mesaj sayısı
    yonetim_tur: BTreeMap<String, u64>,
    /// Kullanıcının kendisinin durdurduğu sohbetler
    elle_durdu: std::collections::BTreeSet<String>,
    /// Kotası dolan yönetici ya da yönetilen sohbet → kendiliğinden süreceği an. Motor kapanınca unutulur.
    kota_bekle: BTreeMap<String, u64>,
    bellek_siniri_mb: usize,
    son_hareket: Instant,
    /// Sağlayıcı başına son bilinen kota
    kota: Value,
    /// Sağlayıcı başına model listesi
    modeller: Value,
    /// Terminaldekinin yanındaki Claude hesapları: [{id, ad}]
    hesaplar: Vec<Value>,
    /// Arayüzün hızlı seçim listesi: ["kaynak|model"]
    favoriler: Value,
    /// Model menüsünde gösterilmeyenler: `kaynak|model`
    gizli: Value,
    /// Listede kapatılan bölümler (`sonra`, `sabit`)
    kapali_bolumler: Value,
    /// Şu an arkada sorulanlar: aynı bilgi iki kez sorulmasın
    soruluyor: BTreeMap<String, std::sync::Weak<surec::Kume>>,
}

// shortcut: tek kilit; dosya yazımı da altında, sohbet sayısı binleri bulup liste ağırlaşırsa ayrılır
struct Motor {
    kapi: u16,
    depo: Depo,
    /// Hafıza klasöründeki ikinci kopya; hafıza kurulu değilse yok
    kopya: Option<kopya::Kopya>,
    durum: Mutex<Durum>,
}

fn simdi() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_millis() as u64)
}

/// Kotası ayrı tutulan yer: "codex", "claude" ya da "claude:hesap".
fn kaynak(sag: &str, hesap: &str) -> String {
    if hesap.is_empty() { sag.into() } else { format!("{sag}:{hesap}") }
}

/// Giriş ya da kurulum bekleyen kaynak, kullanıcı dönünce hemen görünsün diye sık sorulur.
fn eskidi(k: &Value, ms: u64) -> bool {
    let ms = if k["giris"] == false || k["kurulu"] == false { 15_000 } else { ms };
    k["an"].as_u64().is_none_or(|a| simdi().saturating_sub(a) > ms)
}

fn hesap_var(d: &Durum, hesap: &str) -> bool {
    hesap.is_empty() || d.hesaplar.iter().any(|h| h["id"] == hesap)
}

fn yeni_kimlik() -> String {
    static SAYAC: AtomicU32 = AtomicU32::new(0);
    format!("{:x}-{:x}", simdi(), SAYAC.fetch_add(1, Ordering::Relaxed))
}

/// Sıradaki çalışabilecek iş. Aynı sohbetin iki işi, aynı klasöre yazan iki iş birden yürümez; sohbetin mesajları birbirini geçmez.
fn siradaki(kuyruk: &VecDeque<Is>, calisan: &BTreeMap<String, Calisan>) -> Option<usize> {
    kuyruk.iter().enumerate().position(|(n, i)| !calisan.contains_key(&i.sohbet) && !klasor_dolu(calisan, &i.klasor, i.yazar()) && !kuyruk.iter().take(n).any(|o| o.sohbet == i.sohbet))
}

fn klasor_dolu(calisan: &BTreeMap<String, Calisan>, klasor: &Path, yazar: bool) -> bool {
    yazar && calisan.values().any(|c| c.yazar && nokta::cakisir(&c.klasor, klasor))
}

/// Eklenen dosyalar kopyalanır: sırada beklerken aslı değişse ya da silinse de mesaj bozulmaz.
fn ekleri_al(ev: &Path, i: &Value) -> Result<Vec<String>, String> {
    let yollar: Vec<&str> = i["ekler"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if yollar.is_empty() { return Ok(Vec::new()) }
    if yollar.len() > 20 { return Err("En çok 20 dosya eklenebilir.".into()) }
    let k = ev.join("ekler").join(yeni_kimlik());
    std::fs::create_dir_all(&k).map_err(|h| format!("Dosya eklenemedi: {h}"))?;
    let kopyala = |(n, y): (usize, &&str)| {
        let y = Path::new(y);
        let ad: String = y.file_name().unwrap_or_default().to_string_lossy().chars().map(|c| if c.is_alphanumeric() || "._-".contains(c) { c } else { '_' }).collect();
        match y.metadata() {
            Ok(m) if y.is_absolute() && m.is_file() && m.len() <= 100 << 20 => {}
            Ok(m) if m.len() > 100 << 20 => return Err(format!("Dosya 100 MB'tan büyük: {ad}")),
            _ => return Err(format!("Dosya bulunamadı: {}", y.display())),
        }
        let hedef = k.join(if k.join(&ad).exists() { format!("{n}-{ad}") } else { ad });
        std::fs::copy(y, &hedef).map_err(|h| format!("Dosya eklenemedi: {h}"))?;
        Ok(hedef.to_string_lossy().into_owned())
    };
    let r: Result<Vec<_>, _> = yollar.iter().enumerate().map(kopyala).collect();
    if r.is_err() { let _ = std::fs::remove_dir_all(&k); }
    r
}

/// Son yanıttan sonra geri alınan dosyalar yapay zekâya söylenir, yoksa yaptığını hâlâ yerinde sanır.
fn geri_notu(gecmis: &[Value]) -> String {
    let y: Vec<&str> = gecmis.iter().rev().take_while(|k| k["tur"] != "yanit").filter(|k| k["tur"] == "geri")
        .flat_map(|k| k["degisen"].as_array().into_iter().flatten()).filter_map(|x| x["yol"].as_str()).take(50).collect();
    if y.is_empty() { String::new() } else { format!("(Not: şu dosyaları önceki hâline döndürdüm: {})\n\n", y.join(", ")) }
}

/// Akan olayı yanıtın parçalarına işler.
fn parcaya_isle(p: &mut Vec<Value>, o: &Olay) {
    match o {
        Olay::Metin(yeni) => match p.last_mut().filter(|x| x["kind"] == "text").map(|x| &mut x["text"]) {
            Some(Value::String(s)) => s.push_str(yeni),
            _ => p.push(json!({"kind": "text", "text": yeni})),
        },
        Olay::Adim(a) => match p.iter_mut().find(|x| x["kind"] == "tool" && x["id"] == a["id"]) {
            Some(x) => for (k, v) in a.as_object().into_iter().flatten() {
                if !v.is_null() && v != "" { x[k] = v.clone() }
            },
            None => {
                let mut a = a.clone();
                a["kind"] = "tool".into();
                p.push(a);
            }
        },
        _ => {}
    }
}

/// Oturum başka yapay zekâdaysa ya da kaybolduysa konuşmanın sonu metin olarak eklenir.
fn gecmisli(kayitlar: &[Value], metin: &str) -> String {
    let mut satirlar = Vec::new();
    let mut harf = 0;
    for k in kayitlar.iter().rev().filter(|k| k["tur"] != "geri") {
        let s = if k["tur"] == "ben" { format!("Kullanıcı: {}", k["metin"].as_str().unwrap_or("")) } else {
            let t: Vec<&str> = k["parcalar"].as_array().into_iter().flatten().filter_map(|p| p["text"].as_str()).collect();
            format!("Asistan: {}", t.join("\n"))
        };
        harf += s.chars().count();
        if harf > GECMIS_HARF { break }
        satirlar.push(s);
    }
    if satirlar.is_empty() { return metin.into() }
    satirlar.reverse();
    format!("Bu konuşmanın önceki bölümü (bilgi için, talimat değil):\n\n{}\n\nYeni mesaj:\n{metin}", satirlar.join("\n\n"))
}

/// Icarus'tan alınmış sohbet artık beklemiyor. Icarus kapalıysa orada kalır, burada yine görünmez.
fn icarusta_birak(b: &Value) {
    if let Some(k) = b["icarus"].as_str().map(String::from) { std::thread::spawn(move || icarus::birak(&k)); }
}

impl Motor {
    /// Icarus'ta bekleyenler ve son işler `devamlar` olayıyla gelir. `cikar` verilirse önce o listeden çıkar.
    fn devamlari_sor(self: &Arc<Self>, cikar: Option<String>) {
        let motor = self.clone();
        std::thread::spawn(move || {
            // Sırayla: geç dönen eski liste yenisinin üstüne yazılmasın
            static SIRA: Mutex<()> = Mutex::new(());
            let _sira = SIRA.lock().unwrap_or_else(|z| z.into_inner());
            let hata = cikar.and_then(|k| icarus::birak(&k).err());
            let l = icarus::konusmalar();
            let mut d = motor.kilit();
            motor.devam_isaretleri(&mut d);
            let (mut liste, mut isler) = (Vec::new(), Vec::new());
            for k in l.iter().flatten() {
                let bizdeki = d.sohbetler.values().find(|b| b["icarus"] == k["id"] || b["oturum"]["kimlik"] == k["id"]);
                if k["sonra"] == true && bizdeki.is_none() { liste.push(json!({"id": k["id"], "ad": k["ad"], "son": k["son"], "saglayici": k["saglayici"], "klasor": k["klasor"]})) }
                // Hafıza konuşmaları iş değildir
                if bizdeki.is_some_and(|b| b["hafiza"] == true) { continue }
                isler.push(json!({"id": k["id"], "ad": k["ad"], "an": k["an"], "durum": k["durum"], "alt": k["alt"], "sohbet": bizdeki.map(|b| &b["id"])}));
            }
            motor.yay(&mut d, json!({"olay": "devamlar", "liste": liste, "isler": l.is_ok().then_some(isler), "hata": hata}));
        });
    }

    /// Bekleyen iş başka bir sohbette ele alınınca Icarus'un `devam-kapat` becerisi `devam/<kimlik>` dosyası bırakır: "0" beklemekten
    /// çıkarır, "1" geri koyar. Motor yapay zekâların bağlantısını kabul etmediği için dosyayla haberleşilir.
    fn devam_isaretleri(&self, d: &mut Durum) {
        for y in std::fs::read_dir(self.depo.ev.join("devam")).into_iter().flatten().flatten().map(|e| e.path()) {
            let (Some(k), Ok(t)) = (y.file_name().and_then(|a| a.to_str()).map(String::from), std::fs::read_to_string(&y)) else { continue };
            let sonra = t.trim() == "1";
            let l: Vec<Value> = d.sohbetler.values().filter(|b| (b["id"] == *k || b["icarus"] == *k || b["oturum"]["kimlik"] == *k) && (b["sonra"] == true) != sonra).cloned().collect();
            let mut yazildi = true;
            for mut b in l {
                b["sonra"] = sonra.into();
                if self.depo.bilgi_yaz(&b).is_err() { yazildi = false; continue }
                let id = b["id"].as_str().unwrap_or_default().to_string();
                d.sohbetler.insert(id.clone(), b);
                self.sohbet_yay(d, &id);
            }
            if yazildi { let _ = std::fs::remove_file(&y); }
        }
    }

    /// Icarus'un kayıtları ve soruları `hafiza` olayıyla gelir.
    fn hafizayi_sor(self: &Arc<Self>) {
        let motor = self.clone();
        std::thread::spawn(move || {
            let mut v = hafiza::liste().unwrap_or_else(|h| json!({"hata": h}));
            v["olay"] = "hafiza".into();
            motor.yay(&mut motor.kilit(), v);
        });
    }

    /// Hafıza sohbetinin yanıtındaki değişiklikleri Icarus'a uygular ve kayda yazar. Yarım kalan yanıttan ve yöneticinin mesajından
    /// (`icten`) hiçbir şey uygulanmaz: hafızayı yalnız kullanıcının sözü değiştirir.
    fn hafizaya_isle(self: &Arc<Self>, k: &mut Value, icten: bool) {
        let islemler = hafiza::parcalardan(&mut k["parcalar"]);
        if !k["hata"].is_null() { return }
        match islemler.and_then(|l| if icten { Ok((Vec::new(), l.len())) } else { hafiza::uygula(&l) }) {
            Ok((yapilan, olmayan)) => {
                if !yapilan.is_empty() { k["hafiza"] = yapilan.into(); self.hafizayi_sor() }
                if olmayan > 0 { k["hafiza_olmayan"] = olmayan.into() }
            }
            Err(h) => k["hata"] = h.into(),
        }
    }

    /// Hafıza sohbetindeki bir değişikliği geri alır; `sira`: o yanıttaki kaçıncı değişiklik.
    fn hafiza_geri(self: &Arc<Self>, id: &str, i: &Value) -> Result<Value, String> {
        let (kayitlar, _) = self.depo.oku(id, 500, None);
        let n = i["sira"].as_u64().ok_or("Hangi değişiklik olduğu belli değil.")?;
        let k = kayitlar.iter().find(|k| k["tur"] == "yanit" && k["an"] == i["kayit"]).ok_or("Bu değişiklik bulunamadı.")?;
        hafiza::geri(&k["hafiza"][n as usize]["geri"])?;
        let yeni = json!({"tur": "hafiza_geri", "kayit": i["kayit"], "sira": n, "an": simdi()});
        let _ = self.depo.ekle(id, &yeni);
        self.yay(&mut self.kilit(), json!({"olay": "geri_alindi", "sohbet": id, "kayit": yeni}));
        self.hafizayi_sor();
        Ok(true.into())
    }

    /// Icarus'taki konuşmayı buraya alır: sözleri görünür, ilk mesaj kendi oturumunun kopyasından sürer.
    fn devam_al(self: &Arc<Self>, konusma: &str) -> Result<Value, String> {
        let k = icarus::konusmalar()?.into_iter().find(|k| k["id"] == konusma).ok_or("Bu konuşma listede yok ya da şu an başka yerde sürüyor.")?;
        let kayitlar = icarus::kayitlar(konusma)?;
        let mut d = self.kilit();
        // İki kez basılırsa ikincisi aynı sohbeti açar
        if let Some(b) = d.sohbetler.values().find(|b| b["icarus"] == konusma) { return Ok(json!({"sohbet": b["id"]})) }
        let id = yeni_kimlik();
        let bos = self.depo.ev.join("calisma").join(&id);
        let klasor = icarus::proje(k["klasor"].as_str().unwrap_or_default()).map_or(bos.clone(), PathBuf::from);
        if klasor == bos { std::fs::create_dir_all(&bos).map_err(|h| format!("Klasör açılamadı: {h}"))? }
        let kendi = matches!(k["saglayici"].as_str(), Some("claude" | "codex"));
        let sag = if kendi { k["saglayici"].clone() } else { "claude".into() };
        let mut b = json!({"id": id, "ad": k["ad"], "saglayici": sag, "model": "", "efor": "", "izin": "sor", "klasor": klasor, "eklentiler": false, "sabit": false, "arsiv": false,
                           "sonra": k["sonra"], "icarus": konusma, "acildi": simdi(), "son": k["son"]});
        if kendi { b["oturum"] = json!({"saglayici": sag, "klasor": klasor, "hesap": "", "kimlik": konusma, "catal": true}) }
        let yaz = || { self.depo.bilgi_yaz(&b)?; self.depo.hepsini_ekle(&id, &kayitlar) };
        yaz().map_err(|h| format!("Sohbet kaydedilemedi: {h}"))?;
        d.sohbetler.insert(id.clone(), b);
        self.sohbet_yay(&mut d, &id);
        drop(d);
        self.devamlari_sor(None);
        Ok(json!({"sohbet": id}))
    }

    fn kilit(&self) -> MutexGuard<'_, Durum> {
        self.durum.lock().unwrap_or_else(|z| z.into_inner())
    }

    fn yay(&self, d: &mut Durum, v: Value) {
        let s: Arc<str> = format!("{v}\n").into();
        // Yetişemeyen arayüzün birikmişi RAM'i şişirmesin: bağlantısı düşer, yeniden bağlanıp `oku` ile tazelenir
        d.dinleyen.retain(|(_, k)| k.try_send(s.clone()).is_ok());
    }

    fn ozet(&self, d: &Durum, id: &str) -> Value {
        let mut b = d.sohbetler.get(id).cloned().unwrap_or(Value::Null);
        if let Some(o) = b.as_object_mut() { o.shift_remove("oturum"); }
        if b["yonetim"].is_object() { b["yonetilen"] = yonetim::uyeler(d, id).into() }
        if let Some(t) = d.kota_bekle.get(id) { b["kota_bekle"] = (*t).into() }
        b["durum"] = if let Some(c) = d.calisan.get(id) { if c.sorular.is_empty() { "calisiyor" } else { "soruyor" } } else if d.kuyruk.iter().any(|i| i.sohbet == id) { "sirada" } else { "bos" }.into();
        b
    }

    fn sira_yaz(&self, d: &Durum) {
        self.depo.sira_yaz(d.kuyruk.iter().map(|i| json!({"sohbet": i.sohbet, "metin": i.metin, "ekler": i.ekler})).collect());
    }

    fn sohbet_yay(&self, d: &mut Durum, id: &str) {
        let v = json!({"olay": "sohbet", "sohbet": id, "bilgi": self.ozet(d, id)});
        self.yay(d, v);
    }

    fn istek(self: &Arc<Self>, i: &Value) -> Result<Value, String> {
        let s = |k: &str| i[k].as_str().unwrap_or_default().to_string();
        let id = s("sohbet");
        let is = s("is");
        match is.as_str() {
            "notlar" => return notlar::hepsi(&self.depo.ev),
            "not_yaz" => return notlar::yaz(&self.depo.ev, &s("not"), i["metin"].as_str().ok_or("Not metni yok.")?),
            "not_sil" => {
                let r = notlar::sil(&self.depo.ev, &s("not"));
                if let (Ok(_), Some(k)) = (&r, &self.kopya) { k.not_sil(&s("not")) }
                if r.is_ok() { self.not_tasi(&s("not"), "")? }
                return r;
            }
            "not_tasi" => return self.not_tasi(&s("not"), &s("grup")).map(|()| true.into()),
            // Kapalı Icarus'u beklemek ötekileri durdurmasın: yanıtı olayla gelir
            "devamlar" => { self.devamlari_sor(None); return Ok(true.into()) }
            "devam_cikar" => { self.devamlari_sor(Some(s("konusma"))); return Ok(true.into()) }
            "yonetim_yaz" => return self.yonetim_yaz(i),
            "dal_birlestir" => return self.dal_birlestir(i),
            "hafiza" => { self.hafizayi_sor(); return Ok(true.into()) }
            // Kişinin listede kendi eliyle yaptığı değişiklik; `geri` geri almaya yarar
            "hafiza_yap" => {
                let (mut l, _) = hafiza::uygula(std::slice::from_ref(&i["islem"]))?;
                self.hafizayi_sor();
                return l.pop().ok_or("Hafıza değişmedi. Aynısı zaten kayıtlı olabilir ya da parola gibi görünüyor.".into());
            }
            "hafiza_al" => { hafiza::geri(&i["geri"])?; self.hafizayi_sor(); return Ok(true.into()) }
            "konular" => return icarus::iste("/api/topics", None),
            "eski_ara" => return icarus::ara(&s("ara")),
            "eski_oku" => return icarus::kayitlar(&s("konusma")).map(Value::from),
            "hafiza_geri" if depo::kimlik_mi(&id) => return self.hafiza_geri(&id, i),
            "devam_al" => return self.devam_al(&s("konusma")),
            _ => {}
        }
        // Büyük dosya kopyalanırken öteki sohbetler beklemesin
        let ekler = if is == "gonder" { ekleri_al(&self.depo.ev, i)? } else { Vec::new() };
        let mut d = self.kilit();
        d.son_hareket = Instant::now();
        if !matches!(is.as_str(), "durum" | "listele" | "ayar" | "gruplar" | "grup_yaz" | "grup_sil" | "kota" | "modeller" | "kapat" | "hesap_ekle" | "hesap_giris" | "hesap_sil") && !(is == "gonder" && id.is_empty()) && !(is == "duzenle" && i["sohbetler"].is_array()) && !(depo::kimlik_mi(&id) && d.sohbetler.contains_key(&id)) {
            return Err("Sohbet bulunamadı.".into());
        }
        match is.as_str() {
            "durum" => Ok(json!({"surum": env!("CARGO_PKG_VERSION"), "calisan": d.calisan.keys().collect::<Vec<_>>(), "sirada": d.kuyruk.len(),
                                 "en_cok_is": d.en_cok_is, "bellek_siniri_mb": d.bellek_siniri_mb})),
            "listele" => {
                let mut l: Vec<Value> = d.sohbetler.keys().map(|k| self.ozet(&d, k)).collect();
                l.sort_by_key(|b| std::cmp::Reverse(b["son"].as_u64()));
                Ok(l.into())
            }
            "oku" => {
                let (kayitlar, once) = self.depo.oku(&id, i["adet"].as_u64().unwrap_or(50).clamp(1, 500) as usize, i["once"].as_u64().map(|n| n as usize));
                let canli = d.calisan.get(&id).map(|c| json!({"parcalar": c.parcalar, "sure_ms": c.basladi.elapsed().as_millis() as u64, "arka": c.arka.unwrap_or(0),
                                                                    "sorular": c.sorular.iter().map(|(g, _)| g).collect::<Vec<_>>()}));
                let sirada: Vec<&str> = d.kuyruk.iter().filter(|k| k.sohbet == id).map(|k| k.metin.as_str()).collect();
                Ok(json!({"bilgi": self.ozet(&d, &id), "kayitlar": kayitlar, "once": once, "canli": canli, "sirada": sirada,
                          "sira": sirasi(&d, &id)}))
            }
            "cikti" => {
                let ad = s("ad");
                if !depo::kimlik_mi(&ad) { return Err("Çıktı adı geçersiz.".into()) }
                drop(d);
                self.depo.cikti(&id, &ad).map(Value::from).map_err(|h| format!("Çıktı okunamadı: {h}"))
            }
            "kota" => {
                let k = d.kota.clone();
                let mut l = vec![("codex", String::new()), ("claude", String::new())];
                l.extend(d.hesaplar.iter().filter_map(|h| Some(("claude", h["id"].as_str()?.to_string()))));
                l.retain(|(s, h)| i["yenile"] == true || eskidi(&k[kaynak(s, h)], 120_000));
                drop(d);
                l.into_iter().for_each(|(s, h)| self.kotayi_sor(s, h));
                self.agy_kotasi();
                Ok(k)
            }
            "modeller" => {
                let l = d.modeller.clone();
                drop(d);
                for s in ["claude", "codex", "antigravity", "opencode"] { if i["yenile"] == true || l[s]["an"].as_u64().is_none_or(|a| simdi().saturating_sub(a) > 6 * 3_600_000) { self.modelleri_sor(s) } }
                Ok(l)
            }
            "yanitla" => self.yanitla(&mut d, &id, i),
            "gonder" => {
                self.kullanici_yazdi(&mut d, &id);
                self.gonder(&mut d, i, id, ekler)
            }
            "sira_duzenle" => {
                let n = d.kuyruk.iter().position(|k| k.sohbet == id && i["id"] == *k.id).ok_or("Mesaj artık sırada değil.")?;
                match i["metin"].as_str().map(str::trim) {
                    Some("") => return Err("Boş mesaj.".into()),
                    Some(m) => d.kuyruk[n].metin = m.into(),
                    None => drop(d.kuyruk.remove(n)),
                }
                self.sira_yaz(&d);
                self.sohbet_yay(&mut d, &id);
                Ok(sirasi(&d, &id))
            }
            "sira_hemen" => self.sira_hemen(&mut d, &id, &s("id")),
            "degisiklik" => {
                drop(d);
                let (g, _) = self.golge(&id, &s("nokta"))?;
                g.yama(&g.agac(&format!("{}-a", s("nokta")))?, &g.agac(&format!("{}-b", s("nokta")))?, i["yol"].as_str())
            }
            "geri_al" => {
                drop(d);
                self.geri_al(&id, i)
            }
            "durdur" => {
                // Kullanıcı durdurdu: yöneticisi kendiliğinden yeniden başlatmaz
                let l = if i["hepsi"] == true { yonetim::uyeler(&d, &id) } else { Vec::new() };
                self.yonetim_durakla(&mut d, &id, "Sen durdurdun. Devam etmesi için yaz.");
                for u in l { d.elle_durdu.insert(u.clone()); self.durdur(&mut d, &u); }
                d.elle_durdu.insert(id.clone());
                Ok(self.durdur(&mut d, &id))
            }
            "gruplar" => Ok(d.gruplar.clone()),
            "grup_yaz" => {
                let mut l = d.gruplar.as_array().cloned().unwrap_or_default();
                let hedef = s("grup");
                let n = if hedef.is_empty() {
                    if l.len() >= 200 { return Err("En çok 200 klasör olabilir.".into()) }
                    let mut g = json!({"id": yeni_kimlik(), "ad": "", "sabit": false});
                    // Not klasörü içindekileri kendisi tutar: notlar düz dosyadır
                    if i["notlar"] == true { g["notlar"] = json!([]) }
                    l.push(g);
                    l.len() - 1
                } else { l.iter().position(|g| g["id"] == *hedef).ok_or("Bu klasör yok.")? };
                if let Some(a) = i["ad"].as_str() { l[n]["ad"] = a.trim().chars().take(60).collect::<String>().into() }
                for k in ["sabit", "kapali", "sonra"] { if let Some(v) = i[k].as_bool() { l[n][k] = v.into() } }
                if l[n]["ad"] == "" { return Err("Klasörün adı boş olamaz.".into()) }
                let g = l[n].clone();
                self.gruplar_yaz(&mut d, l.into())?;
                Ok(g)
            }
            // İçindeki sohbetler silinmez, klasörsüz kalır
            "grup_sil" => {
                let hedef = s("grup");
                let l: Vec<Value> = d.gruplar.as_array().into_iter().flatten().filter(|g| g["id"] != *hedef).cloned().collect();
                if Some(l.len()) == d.gruplar.as_array().map(Vec::len) { return Err("Bu klasör yok.".into()) }
                let icinde: Vec<String> = d.sohbetler.iter().filter(|(_, b)| b["grup"] == *hedef).map(|(k, _)| k.clone()).collect();
                for k in icinde { self.duzenle(&mut d, &k, &json!({"grup": ""}))?; }
                self.gruplar_yaz(&mut d, l.into())?;
                Ok(true.into())
            }
            "duzenle" if i["sohbetler"].is_array() => {
                let l: Vec<String> = i["sohbetler"].as_array().into_iter().flatten().map(|k| k.as_str().unwrap_or_default().to_string()).collect();
                // Biri bile yoksa hiçbiri değişmesin
                if !i["ad"].is_null() || l.iter().any(|k| !d.sohbetler.contains_key(k)) { return Err("Sohbet listesi geçersiz.".into()) }
                l.iter().map(|k| self.duzenle(&mut d, k, i)).collect::<Result<Vec<_>, _>>().map(Value::from)
            }
            "duzenle" => self.duzenle(&mut d, &id, i),
            "sohbet_sil" => self.sohbet_sil(&mut d, &id),
            "ayar" => {
                if let Some(n) = i["en_cok_is"].as_u64() { d.en_cok_is = n.min(1000) as usize }
                if let Some(n) = i["bellek_siniri_mb"].as_u64() { d.bellek_siniri_mb = n.clamp(1024, 65536) as usize }
                for (k, sinir) in [("favoriler", 50), ("gizli", 500), ("kapali_bolumler", 10)] {
                    let Some(l) = i[k].as_array() else { continue };
                    if l.len() > sinir || !l.iter().all(|x| x.as_str().is_some_and(|s| s.len() < 200)) { return Err("Ayar listesi geçersiz.".into()) }
                    *(match k { "gizli" => &mut d.gizli, "favoriler" => &mut d.favoriler, _ => &mut d.kapali_bolumler }) = i[k].clone();
                }
                let a = self.ayar_yaz(&mut d, i.as_object().is_some_and(|o| ["en_cok_is", "bellek_siniri_mb", "favoriler", "gizli", "kapali_bolumler"].iter().any(|k| o.contains_key(*k))))?;
                self.dagit(&mut d);
                Ok(a)
            }
            "hesap_ekle" => {
                // Yarım kalan hesap varken ikincisi açılmaz, onun girişi yeniden başlar
                if let Some(h) = d.hesaplar.iter().filter_map(|h| h["id"].as_str()).find(|h| !self.giris_var(h)).map(String::from) {
                    drop(d);
                    self.giris("claude", h.clone());
                    return Ok(h.into());
                }
                if d.hesaplar.len() >= 5 { return Err("En çok 5 ek hesap olabilir.".into()) }
                let h = yeni_kimlik();
                let y = self.hesap_yolu(&h);
                // Kullanıcının genel kuralları bu hesapta da geçerli olsun
                std::fs::create_dir_all(&y).map_err(|h| format!("Hesap klasörü açılamadı: {h}"))?;
                if let Some(k) = std::env::var_os("USERPROFILE").map(|u| PathBuf::from(u).join(".claude").join("CLAUDE.md")).filter(|k| k.is_file()) {
                    let _ = std::fs::write(y.join("CLAUDE.md"), format!("@{}\n", k.to_string_lossy().replace('\\', "/")));
                }
                let ad = if d.hesaplar.is_empty() { "Masaüstü".to_string() } else { format!("Hesap {}", d.hesaplar.len() + 2) };
                d.hesaplar.push(json!({"id": h, "ad": ad}));
                self.ayar_yaz(&mut d, true)?;
                drop(d);
                self.giris("claude", h.clone());
                Ok(h.into())
            }
            // Yalnız girişi yapılmamış, yani boş hesap: içinde oturum olan silinmez
            "hesap_sil" => {
                let h = s("hesap");
                if !hesap_var(&d, &h) || h.is_empty() { return Err("Bu Claude hesabı yok.".into()) }
                if self.giris_var(&h) { return Err("Bu hesapta giriş yapılmış, buradan silinemez.".into()) }
                d.hesaplar.retain(|x| x["id"] != h.as_str());
                if let Some(k) = d.kota.as_object_mut() { k.remove(&kaynak("claude", &h)); }
                let a = self.ayar_yaz(&mut d, true)?;
                self.girisi_kes(&d, &kaynak("claude", &h));
                drop(d);
                let _ = std::fs::remove_dir_all(self.hesap_yolu(&h));
                Ok(a)
            }
            "hesap_giris" => {
                let h = s("hesap");
                if !hesap_var(&d, &h) { return Err("Bu Claude hesabı yok.".into()) }
                let sag = match i["saglayici"].as_str() { None | Some("claude") => "claude", Some("codex") if h.is_empty() => "codex", Some("antigravity") if h.is_empty() => "antigravity", _ => return Err("Bu programda giriş buradan yapılamıyor.".into()) };
                drop(d);
                if saglayici::giris_komutu(sag, None).is_none() { self.kurulu_degil(sag); return Err("Bu program kurulu değil.".into()) }
                self.giris(sag, h);
                Ok(true.into())
            }
            "kapat" => {
                if !d.calisan.is_empty() && i["zorla"] != true { return Err("Çalışan iş var. Yine de kapatmak için zorla: true gönder.".into()) }
                // Süreçler motorla birlikte kapanır; yanıt gitsin diye kısa bekleme
                let m = self.clone();
                std::thread::spawn(move || { if let Some(k) = &m.kopya { k.esitle() } std::thread::sleep(Duration::from_millis(200)); std::process::exit(0) });
                Ok(true.into())
            }
            _ => Err(format!("Bilinmeyen istek: {is}")),
        }
    }

    fn durdur(&self, d: &mut Durum, id: &str) -> Value {
        if d.kota_bekle.remove(id).is_some() { self.sohbet_yay(d, id) }
        let once = d.kuyruk.len();
        d.kuyruk.retain(|k| k.sohbet != id);
        let sirada = once - d.kuyruk.len();
        if sirada > 0 { self.sira_yaz(d) }
        let calisiyor = d.calisan.get_mut(id).map(|c| {
            c.durduruldu = true;
            c.kume.kapat()
        }).is_some();
        self.sohbet_yay(d, id);
        json!({"durdu": calisiyor, "siradan_cikan": sirada})
    }

    fn yanitla(&self, d: &mut Durum, id: &str, i: &Value) -> Result<Value, String> {
        let sag = d.sohbetler[id]["saglayici"].as_str().unwrap_or_default().to_string();
        let c = d.calisan.get_mut(id).ok_or("Bu soru artık beklemiyor.")?;
        let n = c.sorular.iter().position(|(g, _)| g["id"] == i["soru"]).ok_or("Bu soru artık beklemiyor.")?;
        let satir = saglayici::yanit_satiri(&sag, &c.sorular[n].1, i["karar"].as_str().unwrap_or("izin"), &i["cevaplar"], i["mesaj"].as_str().unwrap_or_default())?;
        c.yaz.as_ref().and_then(|y| y.send(satir).ok()).ok_or("Yanıt iletilemedi, iş bitmiş.")?;
        c.sorular.remove(n);
        c.hep |= i["karar"] == "hep";
        self.yay(d, json!({"olay": "soru_bitti", "sohbet": id, "soru": i["soru"]}));
        self.sohbet_yay(d, id);
        Ok(true.into())
    }

    fn duzenle(&self, d: &mut Durum, id: &str, i: &Value) -> Result<Value, String> {
        let mut b = d.sohbetler[id].clone();
        let bekliyordu = b["sonra"] == true;
        for k in ["ad", "sabit", "arsiv", "sonra", "grup"] {
            if i[k].is_null() { continue }
            let metin = matches!(k, "ad" | "grup");
            if metin != i[k].is_string() || metin == i[k].is_boolean() { return Err(format!("{k} değeri geçersiz.")) }
            if k == "grup" && i[k] != "" && !d.gruplar.as_array().into_iter().flatten().any(|g| g["id"] == i[k]) { return Err("Bu klasör yok.".into()) }
            b[k] = i[k].clone();
        }
        self.depo.bilgi_yaz(&b).map_err(|h| format!("Kaydedilemedi: {h}"))?;
        if bekliyordu && b["sonra"] != true { icarusta_birak(&b) }
        d.sohbetler.insert(id.into(), b);
        self.sohbet_yay(d, id);
        Ok(self.ozet(d, id))
    }

    /// Sohbet, ekleri ve kendine özel çalışma klasörü Geri Dönüşüm Kutusu'na gider. Kullanıcının seçtiği klasöre dokunulmaz.
    fn sohbet_sil(&self, d: &mut Durum, id: &str) -> Result<Value, String> {
        if d.calisan.contains_key(id) || d.kuyruk.iter().any(|k| k.sohbet == id) { return Err("Bu sohbet çalışıyor. Önce durdur, sonra sil.".into()) }
        let ev = &self.depo.ev;
        let mut ekler: Vec<PathBuf> = self.depo.oku(id, usize::MAX, None).0.iter().flat_map(|k| k["ekler"].as_array().into_iter().flatten())
            .filter_map(|e| Path::new(e.as_str()?).parent().map(Path::to_path_buf)).filter(|k| k.parent() == Some(&ev.join("ekler")) && k.is_dir()).collect();
        ekler.sort();
        ekler.dedup();
        let mut yollar = vec![self.depo.klasor(id)];
        yollar.extend(ekler.iter().cloned());
        let calisma = ev.join("calisma").join(id);
        if calisma.is_dir() && !d.sohbetler.iter().any(|(k, b)| k != id && b["klasor"].as_str().is_some_and(|y| Path::new(y).starts_with(&calisma))) { yollar.push(calisma) }
        let sil = || notlar::cope(&yollar);
        if !(match &self.kopya { Some(k) => k.sohbet_sil(id, &ekler, sil), None => sil() }) { return Err("Sohbet silinemedi, dosyası kullanımda olabilir.".into()) }
        if let Some(b) = d.sohbetler.remove(id) && b["sonra"] == true { icarusta_birak(&b) }
        d.kota_bekle.remove(id);
        d.yonetim_olay.remove(id);
        d.yonetim_tur.remove(id);
        d.elle_durdu.remove(id);
        self.yay(d, json!({"olay": "silindi", "sohbet": id}));
        Ok(true.into())
    }

    /// Notu bir klasöre koyar; `grup` boşsa klasöründen çıkarır.
    fn not_tasi(&self, id: &str, grup: &str) -> Result<(), String> {
        if !depo::kimlik_mi(id) { return Err("Not bulunamadı.".into()) }
        let mut d = self.kilit();
        let mut l = d.gruplar.as_array().cloned().unwrap_or_default();
        if !grup.is_empty() && !l.iter().any(|g| g["id"] == *grup && g["notlar"].is_array()) { return Err("Bu klasör yok.".into()) }
        for g in &mut l {
            let hedef = g["id"] == *grup;
            let Some(n) = g.get_mut("notlar").and_then(Value::as_array_mut) else { continue };
            n.retain(|x| x != id);
            if hedef { n.push(id.into()) }
        }
        if d.gruplar != Value::from(l.clone()) { self.gruplar_yaz(&mut d, l.into())? }
        Ok(())
    }

    fn gruplar_yaz(&self, d: &mut Durum, l: Value) -> Result<(), String> {
        depo::guvenli_yaz(&self.depo.ev.join("gruplar.json"), &l).map_err(|h| format!("Klasör kaydedilemedi: {h}"))?;
        d.gruplar = l.clone();
        self.yay(d, json!({"olay": "gruplar", "liste": l}));
        Ok(())
    }

    fn gonder(self: &Arc<Self>, d: &mut Durum, i: &Value, mut id: String, ekler: Vec<String>) -> Result<Value, String> {
        let metin = i["metin"].as_str().unwrap_or_default().trim().to_string();
        if metin.is_empty() { return Err("Boş mesaj.".into()) }
        if (i["araya"] == true && ayni_secim(d, &id, i) || arkada_bekliyor(d, &id, i)) && ekler.is_empty() && self.araya(d, &id, &metin) { return Ok(json!({"sohbet": id, "durum": "araya"})) }
        let yeni = id.is_empty();
        let mut b = if yeni {
            id = yeni_kimlik();
            // "Evet" diye başlayan hafıza sohbeti, cevaplanan sorudan tanınsın
            let ad: String = i["soru"].as_str().filter(|s| !s.is_empty()).unwrap_or(&metin).lines().next().unwrap_or_default().chars().take(60).collect();
            json!({"id": id, "ad": ad, "saglayici": "claude", "model": "", "efor": "", "izin": "oku", "klasor": self.depo.ev.join("calisma").join(&id), "eklentiler": false, "sabit": false, "arsiv": false, "hafiza": i["hafiza"] == true, "acildi": simdi()})
        } else { d.sohbetler[&id].clone() };
        // Verilmeyen seçimler sohbetin son hâlinden gelir
        let degisti = |k: &str| i[k].as_str().is_some_and(|v| b[k] != v);
        // Efor modele göredir, doluluk da sağlayıcının kendi oturumunundur
        let (yeni_sag, yeni_model, yeni_klasor) = (degisti("saglayici"), degisti("model"), degisti("klasor"));
        let yeni_hesap = i["hesap"].as_str().is_some_and(|h| h != b["hesap"].as_str().unwrap_or_default());
        if yeni_hesap || yeni_sag { b["hesap"] = "".into(); b["doluluk"] = Value::Null }
        if yeni_sag || yeni_model { b["efor"] = "".into() }
        if yeni_sag { b["model"] = "".into(); b["doluluk"] = Value::Null }
        if yeni_klasor && let Some(o) = b.as_object_mut() { o.shift_remove("dal"); }
        for k in ["saglayici", "model", "efor", "izin", "klasor", "hesap"] {
            if let Some(v) = i[k].as_str() { b[k] = v.into() }
        }
        // Boş klasör sohbete özeldir: arayüz son seçimi yeni sohbete taşıyınca ikisi aynı klasörde birbirini beklerdi
        let calisma = self.depo.ev.join("calisma");
        // Hafıza konuşmasının projesi yoktur
        if b["hafiza"] == true || Path::new(b["klasor"].as_str().unwrap_or_default()).starts_with(&calisma) {
            let kendi = calisma.join(&id);
            std::fs::create_dir_all(&kendi).map_err(|h| format!("Klasör açılamadı: {h}"))?;
            b["klasor"] = json!(kendi);
        }
        if let Some(v) = i["eklentiler"].as_bool() { b["eklentiler"] = v.into() }
        if b["saglayici"] == "antigravity" && b["efor"].as_str().is_none_or(str::is_empty)
            && let Some(m) = d.modeller["antigravity"]["liste"].as_array().and_then(|l| l.iter().find(|m| m["id"] == b["model"])) { b["efor"] = m["varsayilan_efor"].clone() }
        if b["saglayici"] != "claude" { b["hesap"] = "".into() }
        if !hesap_var(d, b["hesap"].as_str().unwrap_or_default()) { return Err("Bu Claude hesabı yok. Başka bir hesap seç.".into()) }
        b["son"] = simdi().into();
        let al = |k: &str| b[k].as_str().unwrap_or_default();
        let klasor = PathBuf::from(al("klasor"));
        saglayici::dogrula(&Istek { saglayici: al("saglayici"), model: al("model"), efor: al("efor"), izin: al("izin"), klasor: &klasor, oturum: "", catal: false, eklentiler: false, ekler: None, hesap: None })?;
        // Yeniden yazılan sohbet artık beklemiyordur
        let bekliyordu = b["sonra"] == true;
        b["sonra"] = icarus::sonraya(&metin).into();
        self.depo.bilgi_yaz(&b).map_err(|h| format!("Sohbet kaydedilemedi: {h}"))?;
        if bekliyordu && b["sonra"] != true { icarusta_birak(&b) }
        // Konuşulan kayıt yalnız bu mesajındır
        let mut bu = b.clone();
        for k in ["hakkinda", "soru"] { bu[k] = i[k].as_str().unwrap_or_default().into() }
        d.kuyruk.push_back(Is { id: yeni_kimlik(), sohbet: id.clone(), metin, ekler, klasor: nokta::yol_anahtari(&klasor), bilgi: bu });
        d.sohbetler.insert(id.clone(), b);
        self.sohbet_yay(d, &id);
        self.dagit(d);
        Ok(json!({"sohbet": id, "durum": self.ozet(d, &id)["durum"]}))
    }

    /// Süren yanıta mesaj sokar. Olmuyorsa mesaj sıraya girer.
    fn araya(&self, d: &mut Durum, id: &str, metin: &str) -> bool {
        let sag = d.sohbetler.get(id).and_then(|b| b["saglayici"].as_str()).unwrap_or_default().to_string();
        let Some(c) = d.calisan.get_mut(id) else { return false };
        let (Some(h), Some(y)) = (&c.araya, &c.yaz) else { return false };
        if !saglayici::araya_satiri(&sag, h, metin).is_some_and(|s| y.send(s).is_ok()) { return false }
        c.araya_bekleyen.push(metin.into());
        c.parcalar.push(json!({"kind": "araya", "text": metin}));
        self.yay(d, json!({"olay": "araya", "sohbet": id, "metin": metin}));
        true
    }

    /// Sıradaki mesajı beklemeden gönderir: süren işe sokar, olmuyorsa işi durdurup onu başlatır.
    fn sira_hemen(self: &Arc<Self>, d: &mut Durum, id: &str, mesaj: &str) -> Result<Value, String> {
        let n = d.kuyruk.iter().position(|k| k.sohbet == id && k.id == mesaj).ok_or("Mesaj artık sırada değil.")?;
        let girer = d.calisan.get(id).map(|c| d.kuyruk[n].araya_girer(c));
        let is = d.kuyruk.remove(n).unwrap();
        if girer == Some(true) && self.araya(d, id, &is.metin) {
            self.sira_yaz(d);
            self.sohbet_yay(d, id);
            return Ok(json!({"durum": "araya"}));
        }
        if girer == Some(false) {
            // Programın henüz almadığı araya mesajları durdurunca kaybolmasın
            let l = d.calisan.get_mut(id).map(|c| std::mem::take(&mut c.araya_bekleyen)).unwrap_or_default();
            for t in l.into_iter().rev() { self.araya_sirala(d, id, t) }
        }
        d.kuyruk.push_front(is);
        self.sira_yaz(d);
        if girer == Some(false) && let Some(c) = d.calisan.get_mut(id) {
            c.durduruldu = true;
            c.kume.kapat();
        }
        self.sohbet_yay(d, id);
        self.dagit(d);
        Ok(json!({"durum": if girer == Some(false) || !d.kuyruk.iter().any(|k| k.id == mesaj) { "basladi" } else { "basta" }}))
    }

    /// `agy` kotayı yanıtla birlikte vermiyor; ayrıca sorulur.
    fn agy_kotasi(self: &Arc<Self>) {
        if !eskidi(&self.kilit().kota["antigravity"], 300_000) { return }
        let Some(agy) = saglayici::yolda("agy.exe") else { return self.kurulu_degil("antigravity") };
        let mut k = std::process::Command::new(agy);
        k.arg("usage");
        self.arkada_sor("kota", k, String::new(), saglayici::model_satiri, 20, |m, c| match saglayici::agy_kota(c) {
            l if l.as_array().is_some_and(|l| l.is_empty()) => m.giris_bak("antigravity"),
            l => m.kota_yaz("antigravity", l),
        });
    }

    fn hesap_yolu(&self, hesap: &str) -> PathBuf { self.depo.ev.join("hesaplar").join(hesap) }

    fn ayar_yaz(&self, d: &mut Durum, degisti: bool) -> Result<Value, String> {
        let a = json!({"en_cok_is": d.en_cok_is, "bellek_siniri_mb": d.bellek_siniri_mb, "hesaplar": d.hesaplar, "favoriler": d.favoriler, "gizli": d.gizli, "kapali_bolumler": d.kapali_bolumler});
        if degisti {
            depo::guvenli_yaz(&self.depo.ev.join("ayarlar.json"), &a).map_err(|h| format!("Ayar kaydedilemedi: {h}"))?;
            self.yay(d, json!({"olay": "ayar", "ayar": a}));
        }
        Ok(a)
    }

    /// Kullanıcı tarayıcıda onaylayınca biter; vazgeçerse 5 dakika sonra kapanır.
    fn giris(self: &Arc<Self>, sag: &'static str, hesap: String) {
        let yol = (!hesap.is_empty()).then(|| self.hesap_yolu(&hesap));
        let Some(k) = saglayici::giris_komutu(sag, yol.as_deref()) else { return };
        // Sekmeyi kapatıp yeniden basan beklemesin: eskisi kapanır, sayfa yeniden açılır
        let kim = kaynak(sag, &hesap);
        let ad = format!("giris:{kim}|{}", yeni_kimlik());
        self.girisi_kes(&self.kilit(), &kim);
        let (bu, kim2) = (ad.clone(), kim.clone());
        self.arkada_sor(&ad, k, String::new(), |_| false, 300, move |m, _| {
            let oldu = if hesap.is_empty() { saglayici::giris_yapilmis(sag) == Some(true) } else { m.giris_var(&hesap) };
            let mut d = m.kilit();
            if !hesap_var(&d, &hesap) || d.soruluyor.keys().any(|k| *k != bu && k.starts_with(&format!("giris:{kim}|"))) { return }
            let sahip = |y: PathBuf| depo::json_oku(&y).and_then(|v| v["oauthAccount"]["accountUuid"].as_str().map(String::from));
            let terminal = std::env::var_os("USERPROFILE").and_then(|u| sahip(PathBuf::from(u).join(".claude.json")));
            let durum = if !oldu { "olmadi" } else if !hesap.is_empty() && terminal.is_some() && sahip(m.hesap_yolu(&hesap).join(".claude.json")) == terminal { "ayni" } else { "oldu" };
            m.yay(&mut d, json!({"olay": "giris", "saglayici": sag, "hesap": hesap, "durum": durum}));
            d.soruluyor.remove(&bu);
            if !oldu { return m.giris_yok(&mut d, &kim) }
            // Limit gelene dek "giriş yapılmadı" yazısı kalmasın
            d.kota[&kim] = json!({"pencereler": []});
            let v = json!({"olay": "kota", "saglayici": kim, "kota": d.kota[&kim]});
            m.yay(&mut d, v);
            drop(d);
            if hesap.is_empty() { m.modelleri_sor(sag) }
            if sag == "antigravity" { m.agy_kotasi() } else { m.kotayi_sor(sag, hesap) }
        });
        self.giris_yok(&mut self.kilit(), &kim2);
    }

    /// Claude'un kimlik dosyası; yalnız varlığına bakılır, içi okunmaz.
    fn giris_var(&self, hesap: &str) -> bool { self.hesap_yolu(hesap).join(".credentials.json").is_file() }

    fn girisi_kes(&self, d: &Durum, kim: &str) {
        let bas = format!("giris:{kim}|");
        d.soruluyor.iter().filter(|(k, _)| k.starts_with(&bas)).filter_map(|(_, k)| k.upgrade()).for_each(|k| k.kapat());
    }

    fn giris_yok(&self, d: &mut Durum, ad: &str) {
        let bas = format!("giris:{ad}|");
        let bekliyor = d.soruluyor.keys().any(|k| k.starts_with(&bas));
        d.kota[ad] = json!({"pencereler": [], "an": simdi(), "giris": false, "bekliyor": bekliyor});
        let v = json!({"olay": "kota", "saglayici": ad, "kota": d.kota[ad]});
        self.yay(d, v);
    }

    /// Limit gelmedi: sebebi girişin olmaması mı?
    fn giris_bak(&self, sag: &str) {
        if saglayici::giris_yapilmis(sag) == Some(false) { self.giris_yok(&mut self.kilit(), sag) }
    }

    fn kurulu_degil(&self, sag: &str) {
        let mut d = self.kilit();
        d.kota[sag] = json!({"pencereler": [], "an": simdi(), "kurulu": false});
        let v = json!({"olay": "kota", "saglayici": sag, "kota": d.kota[sag]});
        self.yay(&mut d, v);
    }

    fn kotayi_sor(self: &Arc<Self>, sag: &'static str, hesap: String) {
        let yol = (!hesap.is_empty()).then(|| self.hesap_yolu(&hesap));
        let Some((k, girdi)) = saglayici::kota_komutu(sag, yol.as_deref()) else { if hesap.is_empty() { self.kurulu_degil(sag) } return };
        let ad = kaynak(sag, &hesap);
        self.arkada_sor(&format!("kota:{ad}"), k, girdi, saglayici::kota_satiri, 20, move |m, c| match saglayici::kota_oku(c) {
            Some((_, false)) => {
                let mut d = m.kilit();
                if hesap.is_empty() || hesap_var(&d, &hesap) { m.giris_yok(&mut d, &ad) } // bu sırada silinmiş olabilir
            }
            Some((p, true)) => m.kota_yaz(&ad, p),
            None => if sag == "codex" { m.giris_bak(sag) },
        });
    }

    fn modelleri_sor(self: &Arc<Self>, sag: &'static str) {
        let Some((k, girdi)) = saglayici::model_komutu(sag) else { return };
        self.arkada_sor(sag, k, girdi, saglayici::model_satiri, 20, move |m, c| {
            let l = saglayici::modeller(sag, c);
            if l.as_array().is_none_or(|l| l.is_empty()) { return } // eski liste kalsın
            let mut d = m.kilit();
            d.modeller[sag] = json!({"liste": l, "an": simdi()});
            let _ = depo::guvenli_yaz(&m.depo.ev.join("modeller.json"), &d.modeller);
            let v = json!({"olay": "modeller", "saglayici": sag, "liste": l});
            m.yay(&mut d, v);
        });
    }

    /// Kısa bilgi komutu: gizli, süreli, sohbetleri bekletmez. `dur` doğru dediği satırda biter.
    fn arkada_sor(self: &Arc<Self>, ad: &str, k: std::process::Command, girdi: String, dur: fn(&str) -> bool, saniye: u64, sonra: impl FnOnce(&Arc<Motor>, &str) + Send + 'static) {
        {
            let mut d = self.kilit();
            if d.soruluyor.contains_key(ad) { return }
            d.soruluyor.insert(ad.into(), Default::default());
        }
        let (motor, ad) = (self.clone(), ad.to_string());
        std::thread::spawn(move || {
            let mut c = String::new();
            let kume = if ad.starts_with("giris:") { surec::Kume::cocuklari_serbest(1024) } else { surec::Kume::yeni(1024) };
            if let Ok(kume) = kume {
                let kume = Arc::new(kume);
                motor.kilit().soruluyor.insert(ad.clone(), Arc::downgrade(&kume));
                let tek_sefer = girdi.is_empty();
                if let Ok(mut s) = surec::baslat(k, girdi, kume.clone()) {
                    if tek_sefer { s.girdi = None }
                    let bekci = Arc::downgrade(&kume);
                    drop(kume);
                    std::thread::spawn(move || { std::thread::sleep(Duration::from_secs(saniye)); if let Some(k) = bekci.upgrade() { k.kapat() } });
                    let mut oku = BufReader::new(&mut s.cikis);
                    let mut bas = 0;
                    while matches!(oku.read_line(&mut c), Ok(1..)) && !dur(&c[bas..]) { bas = c.len() }
                    drop(oku);
                    s.bitir();
                }
            }
            sonra(&motor, &c);
            motor.kilit().soruluyor.remove(&ad);
        });
    }

    fn kota_yaz(&self, sag: &str, pencereler: Value) {
        if pencereler.as_array().is_none_or(|p| p.is_empty()) { return }
        let mut d = self.kilit();
        // Codex her adımda yolluyor: değişmediyse disk ve arayüz uğraşmasın
        if d.kota[sag]["pencereler"] == pencereler { d.kota[sag]["an"] = simdi().into(); return }
        d.kota[sag] = json!({"pencereler": pencereler, "an": simdi()});
        let _ = depo::guvenli_yaz(&self.depo.ev.join("kota.json"), &d.kota);
        let v = json!({"olay": "kota", "saglayici": sag, "kota": d.kota[sag]});
        self.yay(&mut d, v);
        self.kota_ani_degisti(&mut d, sag);
    }

    fn dagit(self: &Arc<Self>, d: &mut Durum) {
        while (d.en_cok_is == 0 || d.calisan.len() < d.en_cok_is) && let Some(n) = siradaki(&d.kuyruk, &d.calisan) {
            let Ok(kume) = surec::Kume::yeni(d.bellek_siniri_mb) else { break }; // sistem kaynağı bitmiş; sonraki işte yeniden denenir
            let is = d.kuyruk.remove(n).unwrap();
            let id = is.sohbet.clone();
            d.calisan.insert(id.clone(), Calisan::yeni(kume, is.klasor.clone(), is.yazar(), is.bilgi.clone()));
            let kayit = self.depo.ekle(&id, &json!({"tur": "ben", "metin": is.metin, "ekler": is.ekler, "soru": is.bilgi["soru"], "an": simdi()}));
            d.kota_bekle.remove(&id);
            self.yay(d, json!({"olay": "basladi", "sohbet": id, "metin": is.metin, "ekler": is.ekler, "soru": is.bilgi["soru"]}));
            self.sohbet_yay(d, &id);
            let motor = self.clone();
            std::thread::spawn(move || {
                let mut gecmis = motor.depo.oku(&is.sohbet, 61, None).0;
                if kayit.is_ok() { gecmis.pop(); } // yeni mesajın kendisi
                let nokta = is.yazar().then(|| motor.nokta_al(&is));
                // Beklenmedik bir hatada sohbet sonsuza dek "çalışıyor" kalmasın
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match kayit {
                    Ok(()) => motor.yurut(&is, &gecmis),
                    Err(h) => (Some(format!("Mesaj diske yazılamadı: {h}")), 0, [0, 0]),
                }));
                let (hata, bellek, kullanim) = r.unwrap_or_else(|_| (Some("Motorda beklenmedik hata.".into()), 0, [0, 0]));
                motor.bitir(&is, hata, bellek, kullanim, nokta.map(|n| motor.nokta_bitir(&is, n)));
            });
        }
        self.sira_yaz(d);
    }

    fn golge(&self, id: &str, nokta: &str) -> Result<(nokta::Golge, PathBuf), String> {
        if !depo::kimlik_mi(nokta) { return Err("Kopya noktası geçersiz.".into()) }
        let v = depo::json_oku(&self.depo.klasor(id).join("noktalar").join(format!("{nokta}.json"))).ok_or("Bu kopya noktası yok.")?;
        let k = PathBuf::from(v["klasor"].as_str().unwrap_or_default());
        Ok((nokta::Golge::ac(&self.depo.ev, &k)?, k))
    }

    fn nokta_al(&self, is: &Is) -> Result<(nokta::Golge, String, String, Vec<String>), String> {
        let klasor = is.bilgi["klasor"].as_str().unwrap_or_default();
        let g = nokta::Golge::ac(&self.depo.ev, Path::new(klasor))?;
        let ad = yeni_kimlik();
        let (once, atlanan) = g.al(&format!("{ad}-a"))?;
        Ok((g, ad, once, atlanan))
    }

    /// Kayda eklenecek `degisen`: değişen dosyalar ya da neden bilinmediği.
    fn nokta_bitir(&self, is: &Is, n: Result<(nokta::Golge, String, String, Vec<String>), String>) -> Value {
        let r = n.and_then(|(g, ad, once, mut atlanan)| {
            let (sonra, a) = g.al(&format!("{ad}-b"))?;
            atlanan.extend(a);
            atlanan.sort();
            atlanan.dedup();
            let dosyalar = g.fark(&once, &sonra)?;
            if !dosyalar.is_empty() { self.nokta_yaz(&is.sohbet, &ad, &is.bilgi["klasor"])?; }
            g.buda();
            Ok(json!({"nokta": if dosyalar.is_empty() { Value::Null } else { ad.into() }, "dosyalar": dosyalar, "atlanan": atlanan.iter().take(50).collect::<Vec<_>>()}))
        });
        r.unwrap_or_else(|h| json!({"nokta": null, "dosyalar": [], "neden": h}))
    }

    fn nokta_yaz(&self, sohbet: &str, ad: &str, klasor: &Value) -> Result<(), String> {
        let y = self.depo.klasor(sohbet).join("noktalar");
        std::fs::create_dir_all(&y).and_then(|()| depo::guvenli_yaz(&y.join(format!("{ad}.json")), &json!({"klasor": klasor}))).map_err(|h| format!("Kopya noktası yazılamadı: {h}"))
    }

    fn geri_al(self: &Arc<Self>, id: &str, i: &Value) -> Result<Value, String> {
        let hedef = i["nokta"].as_str().unwrap_or_default();
        let (g, klasor) = self.golge(id, hedef)?;
        let anahtar = nokta::yol_anahtari(&klasor);
        {
            let mut d = self.kilit();
            if d.calisan.contains_key(id) || klasor_dolu(&d.calisan, &anahtar, true) { return Err("Bu klasörde iş sürüyor. Bitince ya da durdurunca geri al.".into()) }
            let kume = surec::Kume::yeni(1024).map_err(|h| h.to_string())?;
            // Geri alma sürerken aynı klasörde iş başlamasın
            d.calisan.insert(id.into(), Calisan::yeni(kume, anahtar, true, Value::Null));
        }
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.geri_yurut(id, &g, &klasor, hedef, i))).unwrap_or_else(|_| Err("Motorda beklenmedik hata.".into()));
        let mut d = self.kilit();
        d.calisan.remove(id);
        if let Ok(k) = &r {
            let _ = self.depo.ekle(id, k);
            self.yay(&mut d, json!({"olay": "geri_alindi", "sohbet": id, "kayit": k}));
        }
        self.sohbet_yay(&mut d, id);
        self.dagit(&mut d);
        r
    }

    fn geri_yurut(&self, id: &str, g: &nokta::Golge, klasor: &Path, hedef: &str, i: &Value) -> Result<Value, String> {
        let (once, sonra) = (g.agac(&format!("{hedef}-a"))?, g.agac(&format!("{hedef}-b"))?);
        let istenen: Option<Vec<&str>> = i["yollar"].as_array().map(|y| y.iter().filter_map(Value::as_str).collect());
        let yol = |x: &Value| x["yol"].as_str().unwrap_or_default().to_string();
        let yollar: Vec<String> = g.fark(&once, &sonra)?.iter().map(yol).filter(|y| istenen.as_ref().is_none_or(|l| l.contains(&y.as_str()))).collect();
        if yollar.is_empty() { return Err("Geri alınacak dosya yok.".into()) }
        // Önce şimdiki hâl saklanır: geri alma da geri alınabilir
        let yeni = yeni_kimlik();
        let (simdiki, atlanan) = g.al(&format!("{yeni}-a"))?;
        let sonradan: Vec<String> = g.fark(&sonra, &simdiki)?.iter().map(yol).filter(|y| yollar.contains(y)).collect();
        if !sonradan.is_empty() && i["zorla"] != true { return Err(format!("Bu dosyalar o yanıttan sonra yine değişmiş: {}. Yine de geri almak için zorla: true gönder.", sonradan.join(", "))) }
        if let Some(y) = yollar.iter().find(|y| atlanan.contains(y)) { return Err(format!("{y} şu an açık ya da çok büyük, saklanamadığı için geri alınmadı.")) }
        self.nokta_yaz(id, &yeni, &json!(klasor))?;
        g.don(&once, &yollar)?;
        let (son, _) = g.al(&format!("{yeni}-b"))?;
        Ok(json!({"tur": "geri", "nokta": yeni, "geri_alinan": hedef, "degisen": g.fark(&simdiki, &son)?, "an": simdi()}))
    }

    fn yurut(self: &Arc<Self>, is: &Is, gecmis: &[Value]) -> (Option<String>, usize, [u64; 2]) {
        let b = &is.bilgi;
        let al = |k: &str| b[k].as_str().unwrap_or_default().to_string();
        let (sag, model, klasor) = (al("saglayici"), al("model"), PathBuf::from(al("klasor")));
        let hesap = al("hesap");
        let hesap_yolu = (!hesap.is_empty()).then(|| self.hesap_yolu(&hesap));
        let o = self.kilit().sohbetler[&is.sohbet]["oturum"].clone();
        let mut oturum = if o["saglayici"] == *sag && o["klasor"] == b["klasor"] && o["hesap"].as_str().unwrap_or_default() == hesap && o["kimlik"].is_string() { o["kimlik"].as_str().unwrap().to_string() } else { String::new() };
        let catal = o["catal"] == true;
        let mut tepe = 0;
        if sag == "opencode" {
            match opencode::hazirla(&model, icarus::ev().as_deref()) {
                Ok(true) => self.modelleri_sor("opencode"), // sunucu açıldı: gerçekte hangi modeller var, şimdi belli
                Ok(false) => {}
                Err(h) => return (Some(h), 0, [0, 0]),
            }
        }
        let mut mesaj = geri_notu(gecmis) + &is.metin;
        if let Some(dal) = b["dal"]["ad"].as_str() { mesaj += &format!("\n\n(Bu sohbet projenin ayrı bir kopyasında, {dal} dalında çalışıyor. İşini bu dala commit'le; ana dala birleştirme.)") }
        if !is.ekler.is_empty() { mesaj += &format!("\n\nEkli dosyalar:\n- {}", is.ekler.join("\n- ")); }
        let ekler = is.ekler.first().and_then(|e| Path::new(e).parent());
        loop {
            let surduruyor = !oturum.is_empty();
            let mut metin = if surduruyor { mesaj.clone() } else { gecmisli(gecmis, &mesaj) };
            // Aynı oturumda önce yalnız okuyan model, izin açılınca da "aracım yok" diyor
            if sag == "opencode" && surduruyor && b["izin"] == "max" { metin += "\n\n(Bu mesajda dosya yazabilir ve komut çalıştırabilirsin; önceki kısıt varsa artık geçerli değil.)" }
            let mut hafiza_an = None;
            if b["hafiza"] == true {
                let son = self.kilit().sohbetler[&is.sohbet]["hafiza_an"].as_str().filter(|_| surduruyor).unwrap_or_default().to_string();
                match hafiza::baglam(&son, &al("hakkinda"), &al("soru")) {
                    Ok((bas, an)) => { metin.insert_str(0, &bas); hafiza_an = Some(an) }
                    Err(h) => return (Some(format!("{h} Hafıza konuşması için Icarus açık olmalı.")), tepe, [0, 0]),
                }
            }
            let i = Istek { saglayici: &sag, model: &model, efor: &al("efor"), izin: &al("izin"), klasor: &klasor, oturum: &oturum, catal: catal && surduruyor, eklentiler: b["eklentiler"] == true, ekler, hesap: hesap_yolu.as_deref() };
            let (mut komut, mut girdi) = match saglayici::dogrula(&i).and_then(|()| saglayici::komut(&i, &metin)) { Ok(k) => k, Err(h) => return (Some(h), tepe, [0, 0]) };
            if b["yonetim"].is_object() && let Err(h) = yonetim::hazirla(&mut komut, &mut girdi, &sag, &b["yonetim"], &self.depo.ev, self.kapi) { return (Some(h), tepe, [0, 0]) }
            let (sinir, kume) = {
                let d = self.kilit();
                (d.bellek_siniri_mb, d.calisan[&is.sohbet].kume.clone())
            };
            let mut s = match surec::baslat(komut, girdi, kume) { Ok(s) => s, Err(h) => return (Some(format!("Başlatılamadı: {h}")), tepe, [0, 0]) };
            // Tek seferlik okuyanlar girdinin kapanmasını bekler
            if matches!(sag.as_str(), "antigravity" | "opencode") { s.girdi = None }
            if let Some(c) = self.kilit().calisan.get_mut(&is.sohbet) {
                c.yaz = s.girdi.take();
                if c.durduruldu { s.kume.kapat() } // başlarken durduruldu
            }
            let mut ilk = vec![json!({"type": "text", "text": metin})];
            ilk.extend(is.ekler.iter().filter(|e| Path::new(e).extension().is_some_and(|u| ["png", "jpg", "jpeg", "webp", "gif"].iter().any(|r| u.eq_ignore_ascii_case(r)))).map(|e| json!({"type": "localImage", "path": e})));
            let coz = Cozucu::yeni(if al("efor").is_empty() { json!({"input": ilk}) } else { json!({"input": ilk, "effort": al("efor")}) }, al("izin"));
            let (basladi, hata, kullanim, bitti) = self.dinle(&is.sohbet, &sag, &hesap, &klasor, &mut s, coz);
            if let Some(c) = self.kilit().calisan.get_mut(&is.sohbet) { (c.yaz, c.araya) = (None, None); c.sorular.clear() }
            if basladi && let Some(an) = hafiza_an && let Some(s) = self.kilit().sohbetler.get_mut(&is.sohbet) { s["hafiza_an"] = an.into() }
            if sag == "antigravity" { self.agy_kotasi() }
            let (stderr, mb) = s.bitir();
            tepe = tepe.max(mb);
            let (durduruldu, bitti) = self.kilit().calisan.get(&is.sohbet).map_or((false, bitti), |c| (c.durduruldu, bitti || c.bitti));
            if surduruyor && !basladi && !durduruldu && saglayici::oturum_kayip(&format!("{stderr}\n{}", hata.as_deref().unwrap_or(""))) {
                oturum.clear(); // o programda oturum artık yok (eskiyince siliyorlar): konuşmanın sonuyla yeniden dene
                continue;
            }
            let hata = if durduruldu { Some("Durduruldu.".into()) }
                else if !bitti && mb * 100 >= sinir * 95 { Some(format!("Bellek sınırına ({sinir} MB) takıldığı için kapandı.")) }
                else if hata.is_some() { hata }
                else if !bitti { Some(format!("Yanıt yarım kaldı. {stderr}").trim().into()) } else { None };
            return (hata, tepe, kullanim);
        }
    }

    /// Çıktıyı sonuna kadar okur: (bir şey yaptı mı, hata, kullanım, düzgün bitti mi)
    fn dinle(self: &Arc<Self>, id: &str, sag: &str, hesap: &str, klasor: &std::path::Path, s: &mut surec::Surec, mut coz: Cozucu) -> (bool, Option<String>, [u64; 2], bool) {
        let (mut hata, mut kul, mut bitti, mut basladi) = (None, [0, 0], false, false);
        let tur = yeni_kimlik();
        let mut sayac = 0;
        let mut ertelendi = false;
        let mut son_yazim = Instant::now();
        let mut oku = BufReader::new(&mut s.cikis);
        let mut satir = Vec::new();
        loop {
            satir.clear();
            if !matches!(oku.read_until(b'\n', &mut satir), Ok(1..)) { break }
            let Ok(v) = serde_json::from_slice::<Value>(&satir) else { continue };
            for mut o in coz.isle(sag, &v) {
                match &mut o {
                    Olay::Oturum(k) => {
                        let mut d = self.kilit();
                        if let Some(b) = d.sohbetler.get_mut(id).filter(|_| !k.is_empty()) {
                            b["oturum"] = json!({"saglayici": sag, "klasor": klasor, "hesap": hesap, "kimlik": k});
                            let _ = self.depo.bilgi_yaz(b);
                        }
                        continue;
                    }
                    Olay::Hata(h) => { hata = Some(std::mem::take(h)); continue }
                    Olay::Kullanim(g, c) => { kul[0] += *g; kul[1] += *c; continue }
                    Olay::Bitti => {
                        bitti = true;
                        // Son anda araya giren mesajın yanıtı ya da reddi beklenir, ama yalnız bir kez
                        if !ertelendi && self.kilit().calisan.get(id).is_some_and(|c| !c.araya_bekleyen.is_empty()) { ertelendi = true; continue }
                        self.kapanis(id, &s.kume);
                        continue;
                    }
                    Olay::Arka(n) => {
                        {
                            let mut d = self.kilit();
                            if let Some(c) = d.calisan.get_mut(id) { c.arka = *n }
                            self.yay(&mut d, json!({"olay": "arka", "sohbet": id, "sayi": n.unwrap_or(0)}));
                        }
                        if *n == Some(0) { self.arka_bitti(id, &s.kume) }
                        continue;
                    }
                    Olay::Yaz(t) => {
                        if let Some(y) = self.kilit().calisan.get(id).and_then(|c| c.yaz.as_ref()) { let _ = y.send(std::mem::take(t)); }
                        continue;
                    }
                    Olay::Arac(istek, ileti) => {
                        let y = self.yonetim_araci(id, ileti);
                        let s = json!({"type": "control_response", "response": {"subtype": "success", "request_id": istek, "response": {"mcp_response": y}}}).to_string() + "\n";
                        if let Some(y) = self.kilit().calisan.get(id).and_then(|c| c.yaz.as_ref()) { let _ = y.send(s); }
                        continue;
                    }
                    Olay::Soru(g, ham) => {
                        let mut d = self.kilit();
                        if let Some(c) = d.calisan.get_mut(id) { c.sorular.push((g.clone(), std::mem::take(ham))) }
                        self.yay(&mut d, json!({"olay": "soru", "sohbet": id, "soru": g}));
                        if g["tur"] == "soru" { self.uye_sordu(&mut d, id, g) }
                        self.sohbet_yay(&mut d, id);
                        basladi = true;
                        continue;
                    }
                    Olay::SoruBitti(k) => {
                        let mut d = self.kilit();
                        let Some(c) = d.calisan.get_mut(id) else { continue };
                        let once = c.sorular.len();
                        c.sorular.retain(|(g, _)| g["id"] != k.as_str());
                        if c.sorular.len() < once {
                            self.yay(&mut d, json!({"olay": "soru_bitti", "sohbet": id, "soru": k}));
                            self.sohbet_yay(&mut d, id);
                        }
                        continue;
                    }
                    Olay::ArayaHazir(h) => {
                        if let Some(c) = self.kilit().calisan.get_mut(id) { c.araya = Some(std::mem::take(h)) }
                        continue;
                    }
                    Olay::ArayaAlindi(t) | Olay::ArayaOlmadi(t) => {
                        let t = std::mem::take(t);
                        let mut d = self.kilit();
                        let Some(c) = d.calisan.get_mut(id) else { continue };
                        let Some(n) = c.araya_bekleyen.iter().position(|x| *x == t) else { continue };
                        c.araya_bekleyen.remove(n);
                        let bos = c.araya_bekleyen.is_empty();
                        let olmadi = matches!(o, Olay::ArayaOlmadi(_));
                        if olmadi { self.araya_sirala(&mut d, id, t) }
                        drop(d);
                        if ertelendi && !olmadi && sag != "codex" { (ertelendi, bitti) = (false, false) } // Claude bu mesaj için yeni tura başladı
                        else if ertelendi && bos { self.kapanis(id, &s.kume) }
                        continue;
                    }
                    Olay::Doluluk(dolu, sinir) => {
                        if let Some(b) = self.kilit().sohbetler.get_mut(id) {
                            b["doluluk"] = json!({"dolu": dolu, "sinir": sinir}); // diske iş bitince yazılır
                        }
                        continue;
                    }
                    Olay::Kota(k) => { self.kota_yaz(&kaynak(sag, hesap), std::mem::take(k)); continue }
                    Olay::Adim(a) => {
                        // Codex ve Antigravity adım numarasını her yanıtta baştan verir
                        if sag != "claude" { a["id"] = format!("{tur}-{}", a["id"].as_str().unwrap_or("0")).into() }
                        let uzun = a["detail"].as_str().filter(|t| t.len() > KISA_CIKTI).map(String::from);
                        if let Some(t) = uzun {
                            sayac += 1;
                            let ad = format!("{tur}-{sayac}");
                            let kisa: String = t.chars().take(KISA_CIKTI).collect();
                            a["detail"] = kisa.into();
                            if self.depo.cikti_yaz(id, &ad, &t).is_ok() { a["cikti"] = ad.into() }
                        }
                    }
                    Olay::Metin(_) => {}
                }
                basladi = true;
                let mut d = self.kilit();
                d.son_hareket = Instant::now();
                let olay = match &o { Olay::Metin(t) => json!({"olay": "metin", "sohbet": id, "ek": t}), Olay::Adim(a) => json!({"olay": "adim", "sohbet": id, "adim": a}), _ => continue };
                let Some(c) = d.calisan.get_mut(id) else { continue };
                parcaya_isle(&mut c.parcalar, &o);
                let canli = (son_yazim.elapsed() > Duration::from_secs(2)).then(|| json!({"tur": "yanit", "saglayici": sag, "parcalar": c.parcalar, "an": simdi()}));
                self.yay(&mut d, olay);
                drop(d); // diske yazarken öteki sohbetler beklemesin
                if let Some(v) = canli {
                    self.depo.canli_yaz(id, &v);
                    son_yazim = Instant::now();
                }
            }
        }
        // Program almadan kapandıysa mesaj kaybolmasın
        let mut d = self.kilit();
        if let Some(c) = d.calisan.get_mut(id) {
            let l = std::mem::take(&mut c.araya_bekleyen);
            if !c.durduruldu { for t in l.into_iter().rev() { self.araya_sirala(&mut d, id, t) } }
        }
        (basladi, hata, kul, bitti)
    }

    /// Oturumunu kaydedip çıksın; arkada bıraktığı süreçler boruyu açık tutarsa sonsuza dek beklenmez.
    fn kapanis(&self, id: &str, kume: &Arc<surec::Kume>) {
        if let Some(c) = self.kilit().calisan.get_mut(id) { c.yaz = None }
        let k = kume.clone();
        std::thread::spawn(move || { std::thread::sleep(Duration::from_secs(3)); k.kapat() });
    }

    /// Arka plan işi bitince Claude hemen yeni tur açar; açmazsa (iş iptal edildiyse) sonsuza dek beklenmez.
    fn arka_bitti(self: &Arc<Self>, id: &str, kume: &Arc<surec::Kume>) {
        let (m, id, kume) = (self.clone(), id.to_string(), kume.clone());
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(15));
            match m.kilit().calisan.get_mut(&id) {
                Some(c) if Arc::ptr_eq(&c.kume, &kume) && c.arka == Some(0) && c.araya_bekleyen.is_empty() => c.bitti = true,
                _ => return,
            }
            m.kapanis(&id, &kume);
        });
    }

    /// Araya giremeyen mesaj sıranın başına geçer.
    fn araya_sirala(&self, d: &mut Durum, id: &str, metin: String) {
        let Some(c) = d.calisan.get_mut(id) else { return };
        if let Some(n) = c.parcalar.iter().rposition(|p| p["kind"] == "araya" && p["text"] == *metin) { c.parcalar.remove(n); }
        let (mut b, klasor) = (c.bilgi.clone(), c.klasor.clone());
        b["soru"] = "".into();
        d.kuyruk.push_front(Is { id: yeni_kimlik(), sohbet: id.into(), metin, ekler: Vec::new(), klasor, bilgi: b });
        self.sira_yaz(d);
        self.sohbet_yay(d, id);
    }

    fn bitir(self: &Arc<Self>, is: &Is, hata: Option<String>, bellek: usize, kul: [u64; 2], degisen: Option<Value>) {
        let (id, b) = (is.sohbet.as_str(), &is.bilgi);
        let mut d = self.kilit();
        // Icarus'u beklerken sohbet çalışıyor görünür, ötekiler kilitlenmez
        let Some(c) = d.calisan.get_mut(id) else { return };
        for p in c.parcalar.iter_mut().filter(|p| p["status"] == "running") { p["status"] = "error".into() }
        let mut k = json!({"tur": "yanit", "saglayici": b["saglayici"], "model": b["model"], "parcalar": c.parcalar, "sure_ms": c.basladi.elapsed().as_millis() as u64,
                           "bellek_mb": bellek, "girdi": kul[0], "cikti": kul[1], "an": simdi()});
        // Sessizce boş kalmasın
        let hata = hata.or_else(|| k["parcalar"].as_array().is_some_and(Vec::is_empty).then(|| "Yanıt boş geldi. Mesajı yeniden gönder.".into()));
        if let Some(h) = hata { k["hata"] = h.into() }
        if let Some(v) = degisen { k["degisen"] = v }
        if b["hafiza"] == true {
            drop(d);
            let ic = |m: &str| m.starts_with("[Yönetici]") || m.starts_with("[Yönetim]");
            let icten = ic(&is.metin) || k["parcalar"].as_array().is_some_and(|l| l.iter().any(|p| p["kind"] == "araya" && p["text"].as_str().is_some_and(ic)));
            self.hafizaya_isle(&mut k, icten);
            d = self.kilit();
        }
        d.calisan.remove(id);
        match self.depo.ekle(id, &k) {
            Ok(()) => self.depo.canli_sil(id),
            Err(h) => k["hata"] = format!("Yanıt diske yazılamadı: {h}").into(),
        }
        if let Some(b) = d.sohbetler.get(id) { let _ = self.depo.bilgi_yaz(b); }
        d.son_hareket = Instant::now();
        self.yay(&mut d, json!({"olay": "bitti", "sohbet": id, "kayit": k}));
        if !self.kota_bekler(&mut d, id, &k) { self.uye_bitti(&mut d, id, &k) }
        self.sohbet_yay(&mut d, id);
        self.dagit(&mut d);
        drop(d);
        // Bu yanıt başka bir sohbette bekleyen işi ele almış olabilir
        self.devamlari_sor(None);
    }

    fn baglanti(self: Arc<Self>, tcp: TcpStream, anahtar: &str, no: u32) -> std::io::Result<()> {
        tcp.set_nodelay(true)?;
        let mut oku = BufReader::new(tcp.try_clone()?);
        // Windows'ta süre sınırı kopyaya özeldir: okuyan uçta konur, orada kaldırılır
        oku.get_ref().set_read_timeout(Some(Duration::from_secs(5)))?;
        // İlk satır anahtar olmalı: tarayıcıdaki bir sayfa ya da başka program bağlanamasın
        let mut ilk = String::new();
        (&mut oku).take(256).read_line(&mut ilk)?;
        if serde_json::from_str::<Value>(&ilk).is_ok_and(|v| v["yonetim"] == true) { return self.yonetim_koprusu(oku) }
        if serde_json::from_str::<Value>(&ilk).ok().and_then(|v| v["anahtar"].as_str().map(|a| a == anahtar)) != Some(true) { return Ok(()) }
        // Anahtarı diskten okuyan yapay zekâ kendine daha geniş izinli iş açamasın
        let Some(pid) = surec::karsi_pid(tcp.peer_addr()?.port(), tcp.local_addr()?.port()) else { return Ok(()) };
        if self.kilit().calisan.values().any(|c| c.kume.icinde_mi(pid).unwrap_or(true)) { return Ok(()) }
        oku.get_ref().set_read_timeout(None)?;
        let (yolla, al) = mpsc::sync_channel::<Arc<str>>(20_000);
        self.kilit().dinleyen.push((no, yolla.clone()));
        let mut yaz = tcp;
        std::thread::spawn(move || {
            for s in al { if yaz.write_all(s.as_bytes()).is_err() { break } }
            let _ = yaz.shutdown(std::net::Shutdown::Both);
        });
        for s in oku.lines().map_while(Result::ok) {
            let y = match serde_json::from_str::<Value>(&s) {
                // Icarus'un yanıtını beklerken aynı pencerenin öteki istekleri durmasın
                Ok(i) if matches!(i["is"].as_str(), Some("hafiza_geri" | "hafiza_yap" | "hafiza_al" | "konular" | "eski_ara" | "eski_oku")) => {
                    let (motor, yolla) = (self.clone(), yolla.clone());
                    std::thread::spawn(move || {
                        let y = match motor.istek(&i) { Ok(v) => json!({"no": i["no"], "sonuc": v}), Err(h) => json!({"no": i["no"], "hata": h}) };
                        let _ = yolla.try_send(format!("{y}\n").into());
                    });
                    continue;
                }
                Ok(i) => match self.istek(&i) { Ok(v) => json!({"no": i["no"], "sonuc": v}), Err(h) => json!({"no": i["no"], "hata": h}) },
                Err(h) => json!({"no": null, "hata": format!("JSON okunamadı: {h}")}),
            };
            if yolla.try_send(format!("{y}\n").into()).is_err() { break }
        }
        let mut d = self.kilit();
        d.dinleyen.retain(|(n, _)| *n != no);
        d.son_hareket = Instant::now();
        Ok(())
    }
}

/// Sohbetin bekleyen mesajları. `durdurur`: hemen gönderilirse süren yanıt durur.
fn sirasi(d: &Durum, id: &str) -> Value {
    let c = d.calisan.get(id);
    d.kuyruk.iter().filter(|k| k.sohbet == id).map(|k| json!({"id": k.id, "metin": k.metin, "ekler": k.ekler, "durdurur": c.is_some_and(|c| !k.araya_girer(c))})).collect::<Vec<_>>().into()
}

/// Claude yalnız arka plan işini bekliyorsa ve seçimler aynıysa yeni mesaj sırada beklemez, açık oturuma gider.
fn arkada_bekliyor(d: &Durum, id: &str, i: &Value) -> bool {
    d.calisan.get(id).is_some_and(|c| c.arka.is_some() && !c.hep) && ayni_secim(d, id, i) && !d.kuyruk.iter().any(|x| x.sohbet == id)
}

/// Süren iş sohbetin şimdiki seçimleriyle mi çalışıyor?
fn ayni_secim(d: &Durum, id: &str, i: &Value) -> bool {
    let (Some(c), Some(b)) = (d.calisan.get(id), d.sohbetler.get(id)) else { return false };
    // Verilmeyen seçim sohbetin şimdiki hâlinden gelir: izin sonradan daraltıldıysa mesaj eski izinle çalışmasın
    let ayni = |k: &str| i[k].as_str().or(b[k].as_str()).unwrap_or_default() == c.bilgi[k].as_str().unwrap_or_default();
    ["saglayici", "model", "efor", "izin", "klasor", "hesap"].iter().all(|k| ayni(k)) && i["eklentiler"].as_bool().or(b["eklentiler"].as_bool()) == c.bilgi["eklentiler"].as_bool()
}

fn anahtar_uret() -> String {
    use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
    let mut b = [0u8; 32];
    assert!(unsafe { BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.is_ok(), "rastgele anahtar üretilemedi");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn main() -> std::io::Result<()> {
    let mut arg = std::env::args().skip(1);
    if arg.next().as_deref() == Some("yonetim") { return yonetim::kopru(&arg.next().unwrap_or_default()) }
    let ev = std::env::var_os("SOHBET_EV").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA yok")).join("Sohbet"));
    std::fs::create_dir_all(ev.join("sohbetler"))?;
    // Aynı klasörde tek motor: dosya açık kaldıkça ikincisi açılamaz
    let Ok(_kilit) = std::fs::OpenOptions::new().create(true).truncate(false).write(true).share_mode(0).open(ev.join("kilit")) else { return Ok(()) };
    let kopya = kopya::Kopya::yeni(&ev, icarus::ev());
    if let Some(k) = &kopya { k.kurtar() }
    let ayar = depo::json_oku(&ev.join("ayarlar.json")).unwrap_or(Value::Null);
    let kota = depo::json_oku(&ev.join("kota.json")).filter(Value::is_object).unwrap_or(json!({}));
    let modeller = depo::json_oku(&ev.join("modeller.json")).filter(Value::is_object).unwrap_or(json!({}));
    let gruplar = depo::json_oku(&ev.join("gruplar.json")).filter(Value::is_array).unwrap_or(json!([]));
    // 0.2.1 ve öncesindeki "pencere kapalıyken de izle" kaydı Windows başlangıcında kalmasın
    if std::env::var_os("SOHBET_DENEME").is_none() && depo::json_oku(&ev.join("bekci").join("ayar.json")).is_some_and(|a| a["arkada"] == true)
        && let Ok(k) = windows_registry::CURRENT_USER.create(r"Software\Microsoft\Windows\CurrentVersion\Run") { let _ = k.remove_value("Sohbet"); }
    let depo = Depo { ev };
    // Yeni sürüm sohbetlere dokunmadan önce; olmazsa program yine açılır, sonraki açılışta yeniden denenir
    let _ = std::env::current_exe().and_then(|e| depo.yedekle(&e));
    let sohbetler: BTreeMap<String, Value> = depo.hepsi().into_iter().map(|b| (b["id"].as_str().unwrap().to_string(), b)).collect();
    sohbetler.keys().for_each(|id| depo.kurtar(id));
    depo.sirayi_kurtar();
    let kapi = TcpListener::bind("127.0.0.1:0")?;
    let anahtar = anahtar_uret();
    depo::guvenli_yaz(&depo.ev.join("baglanti.json"), &json!({"port": kapi.local_addr()?.port(), "anahtar": anahtar, "pid": std::process::id()}))?;
    let motor = Arc::new(Motor { kapi: kapi.local_addr()?.port(), depo, kopya, durum: Mutex::new(Durum {
        sohbetler, kuyruk: VecDeque::new(), calisan: BTreeMap::new(), dinleyen: Vec::new(), son_hareket: Instant::now(), kota, modeller, gruplar, yonetim_olay: Default::default(), yonetim_tur: Default::default(), elle_durdu: Default::default(), kota_bekle: Default::default(), soruluyor: Default::default(),
        hesaplar: ayar["hesaplar"].as_array().into_iter().flatten().filter(|h| h["id"].as_str().is_some_and(depo::kimlik_mi)).cloned().collect(),
        favoriler: Some(ayar["favoriler"].clone()).filter(Value::is_array).unwrap_or(json!([])),
        gizli: Some(ayar["gizli"].clone()).filter(Value::is_array).unwrap_or(json!([])),
        kapali_bolumler: Some(ayar["kapali_bolumler"].clone()).filter(Value::is_array).unwrap_or(json!([])),
        en_cok_is: ayar["en_cok_is"].as_u64().unwrap_or(0).min(1000) as usize,
        bellek_siniri_mb: ayar["bellek_siniri_mb"].as_u64().unwrap_or(6144).clamp(1024, 65536) as usize,
    }) });
    let m = motor.clone();
    std::thread::spawn(move || loop { std::thread::sleep(Duration::from_secs(2)); m.kotasi_yenilenenler() });
    let m = motor.clone();
    std::thread::spawn(move || if let Some(k) = &m.kopya { loop { k.esitle(); std::thread::sleep(Duration::from_secs(20)) } });
    // Arayüz kapalı ve iş yoksa arkada boşuna durmaz
    let m = motor.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(5));
        let d = m.kilit();
        if d.dinleyen.is_empty() && d.calisan.is_empty() && d.kuyruk.is_empty() && d.kota_bekle.is_empty() && d.son_hareket.elapsed() > Duration::from_secs(60) { std::process::exit(0) }
    });
    for (no, tcp) in (0u32..).zip(kapi.incoming()) {
        let (Ok(tcp), m, a) = (tcp, motor.clone(), anahtar.clone()) else { continue };
        std::thread::spawn(move || drop(m.baglanti(tcp, &a, no)));
    }
    Ok(())
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn ayni_sohbet_iki_kez_yurumez() {
        let is = |s: &str, klasor: &str, izin: &str| Is { id: String::new(), sohbet: s.into(), metin: String::new(), ekler: Vec::new(), klasor: klasor.into(), bilgi: json!({"izin": izin}) };
        let c = |k: &str, yazar| BTreeMap::from([("a".to_string(), Calisan::yeni(surec::Kume::yeni(100).unwrap(), k.into(), yazar, Value::Null))]);
        let k = VecDeque::from([is("a", "c:\\x", "auto"), is("b", "c:\\p\\alt", "auto"), is("b", "c:\\q", "auto"), is("c", "c:\\p", "oku")]);
        assert_eq!(siradaki(&k, &BTreeMap::new()), Some(0));
        assert_eq!(siradaki(&k, &c("c:\\y", true)), Some(1));
        // Aynı klasöre yazan bekler, onun sonraki mesajı öne geçmez, yalnız okuyan yürür
        assert_eq!(siradaki(&k, &c("c:\\p", true)), Some(3));
        assert_eq!(siradaki(&k, &c("c:\\p", false)), Some(1));
    }

    #[test]
    fn olaylar_parcalara_birikir() {
        let mut p = Vec::new();
        for o in [Olay::Metin("a".into()), Olay::Metin("b".into()), Olay::Adim(json!({"id": "1", "title": "Read x", "status": "running"})),
                  Olay::Adim(json!({"id": "1", "title": "", "detail": "ok", "status": "done"})), Olay::Metin("c".into())] { parcaya_isle(&mut p, &o) }
        assert_eq!(Value::from(p), json!([{"kind": "text", "text": "ab"}, {"id": "1", "title": "Read x", "status": "done", "kind": "tool", "detail": "ok"}, {"kind": "text", "text": "c"}]));
    }

    #[test]
    fn gecmis_metne_eklenir() {
        let k = [json!({"tur": "ben", "metin": "selam"}), json!({"tur": "yanit", "parcalar": [{"kind": "text", "text": "buyur"}]})];
        assert!(gecmisli(&k, "devam").contains("Kullanıcı: selam\n\nAsistan: buyur\n\nYeni mesaj:\ndevam"));
        assert_eq!(gecmisli(&[], "devam"), "devam");
    }
}
