//! Sohbetlerin ikinci yeri: hafıza klasöründeki `sohbetler\` (`Documents\SecondBrain\sohbetler`). Uygulamanın klasörü silinir
//! ya da bozulursa açılışta buradan geri gelir. Kopyadan yalnız kullanıcının sildiği not ve sohbet silinir; bozuk dosya sağlam kopyanın üstüne yazılmaz.
//! Hafıza motorunun günlük tam yedeği bu klasörü de kapsar.
use crate::depo::{guvenli_yaz, json_oku, kimlik_mi};
use serde_json::Value;
use std::{fs, io::{self, Write}, path::{Path, PathBuf}, sync::Mutex};

pub struct Kopya {
    ev: PathBuf,
    yer: PathBuf,
    kilit: Mutex<()>,
}

fn alt(k: &Path) -> Vec<PathBuf> { fs::read_dir(k).into_iter().flatten().flatten().map(|k| k.path()).collect() }

/// Eksik ya da kaynağı daha yeni olan dosyalar; `yalniz_eksik` ise var olana hiç dokunulmaz.
fn klasor(a: &Path, b: &Path, yalniz_eksik: bool) -> io::Result<()> {
    for y in alt(a) {
        let h = b.join(y.file_name().unwrap_or_default());
        if y.is_dir() { klasor(&y, &h, yalniz_eksik)?; continue }
        let an = |y: &Path| fs::metadata(y).and_then(|m| m.modified()).ok();
        if h.exists() && (yalniz_eksik || an(&y) <= an(&h)) { continue }
        fs::create_dir_all(b)?;
        // Yarıda kesilen dosya tam sanılmasın
        let gecici = b.join("yarim.gecici");
        fs::copy(&y, &gecici)?;
        fs::rename(gecici, h)?;
    }
    Ok(())
}

/// Kopyadaki notların uzantısı `md` değildir: hafıza motoru klasöründeki `md`leri okur, notlar ise yapay zekâya gönderilmez.
const NOT: &str = "not";
fn notlar(a: &Path, au: &str, b: &Path, bu: &str, yalniz_eksik: bool) -> io::Result<()> {
    for y in alt(a).into_iter().filter(|y| y.extension().is_some_and(|u| u == au)) {
        let h = b.join(y.file_name().unwrap_or_default()).with_extension(bu);
        if h.exists() && (yalniz_eksik || fs::read(&y)? == fs::read(&h)?) { continue }
        fs::create_dir_all(b)?;
        let gecici = h.with_extension("gecici");
        fs::copy(&y, &gecici)?;
        fs::rename(gecici, h)?;
    }
    Ok(())
}

/// Okunamayan JSON hiçbir yöne geçmez.
fn json(a: &Path, b: &Path) -> io::Result<()> {
    match json_oku(a) {
        Some(v) if json_oku(b).as_ref() != Some(&v) => guvenli_yaz(b, &v),
        _ => Ok(()),
    }
}

/// Kayıt yalnız sona eklenerek büyür: kopya kaynağın başıyla aynıysa eksik kuyruk eklenir, değilse kaynak bozulmuştur.
fn kayit(a: &Path, b: &Path) -> io::Result<()> {
    let boy = |y: &Path| fs::metadata(y).map_or(0, |m| m.len());
    if boy(a) <= boy(b) { return Ok(()) }
    let (kaynak, kopya) = (fs::read(a)?, fs::read(b).unwrap_or_default());
    if !kaynak.starts_with(&kopya) { return Ok(()) }
    fs::OpenOptions::new().create(true).append(true).open(b)?.write_all(&kaynak[kopya.len()..])
}

fn kayit_kurtar(kopya: &Path, asil: &Path) -> io::Result<()> {
    let Ok(mut k) = fs::read(kopya) else { return Ok(()) };
    let eski = fs::read(asil).unwrap_or_default();
    if eski.starts_with(&k) { return Ok(()) }
    // Kopyanın son satırı yarım kaldıysa sonraki kayıt ona yapışmasın
    if k.last().is_some_and(|b| *b != b'\n') { k.push(b'\n') }
    if !eski.is_empty() { fs::write(asil.with_extension("bozuk"), eski)? }
    let gecici = asil.with_extension("gecici");
    fs::write(&gecici, k)?;
    fs::rename(gecici, asil)
}

impl Kopya {
    /// Hafıza klasörü yoksa kopya da yoktur.
    pub fn yeni(ev: &Path, hafiza: Option<PathBuf>) -> Option<Self> {
        let h = hafiza.filter(|h| h.is_dir())?;
        Some(Self { ev: ev.into(), yer: h.join("sohbetler"), kilit: Mutex::new(()) })
    }

    /// Değişenleri kopyalar. Bir sohbetteki sorun ötekileri engellemez.
    pub fn esitle(&self) {
        let _k = self.kilit.lock().unwrap_or_else(|z| z.into_inner());
        if fs::create_dir_all(self.yer.join("sohbetler")).is_err() { return }
        // Hafıza klasörü bir git deposu olabilir: konuşmalar oraya girmesin
        let g = self.yer.join(".gitignore");
        if !g.exists() { let _ = fs::write(g, "*\n"); }
        for s in alt(&self.ev.join("sohbetler")) {
            let ad = s.file_name().unwrap_or_default().to_string_lossy().into_owned();
            if !kimlik_mi(&ad) || !s.join("bilgi.json").is_file() { continue }
            let h = self.yer.join("sohbetler").join(ad);
            let _ = fs::create_dir_all(&h);
            let _ = kayit(&s.join("kayit.jsonl"), &h.join("kayit.jsonl"));
            let _ = json(&s.join("bilgi.json"), &h.join("bilgi.json"));
            let _ = klasor(&s.join("cikti"), &h.join("cikti"), false);
        }
        let _ = klasor(&self.ev.join("ekler"), &self.yer.join("ekler"), false);
        let _ = notlar(&self.ev.join("notlar"), "md", &self.yer.join("notlar"), NOT, false);
        let _ = json(&self.ev.join("gruplar.json"), &self.yer.join("gruplar.json"));
    }

    /// Kullanıcının sildiği not açılışta geri gelmesin.
    pub fn not_sil(&self, id: &str) {
        let _k = self.kilit.lock().unwrap_or_else(|z| z.into_inner());
        if kimlik_mi(id) { let _ = fs::remove_file(self.yer.join("notlar").join(id).with_extension(NOT)); }
    }

    /// Sohbetin aslı `sil` ile gidince kopyası da gider. Arada eşitleme çalışmaz, yoksa silineni yeniden kopyalardı.
    pub fn sohbet_sil(&self, id: &str, ekler: &[PathBuf], sil: impl FnOnce() -> bool) -> bool {
        let _k = self.kilit.lock().unwrap_or_else(|z| z.into_inner());
        if !kimlik_mi(id) || !sil() { return false }
        let _ = fs::remove_dir_all(self.yer.join("sohbetler").join(id));
        for e in ekler.iter().filter_map(|e| e.file_name()) { let _ = fs::remove_dir_all(self.yer.join("ekler").join(e)); }
        true
    }

    /// Açılışta, sohbetler okunmadan önce: eksik ya da bozuk olanı geri getirir.
    pub fn kurtar(&self) {
        for h in alt(&self.yer.join("sohbetler")) {
            let ad = h.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let Some(b) = json_oku(&h.join("bilgi.json")).filter(|b| kimlik_mi(&ad) && b["id"] == ad.as_str()) else { continue };
            let s = self.ev.join("sohbetler").join(&ad);
            if fs::create_dir_all(&s).is_err() { continue }
            let _ = kayit_kurtar(&h.join("kayit.jsonl"), &s.join("kayit.jsonl"));
            let _ = klasor(&h.join("cikti"), &s.join("cikti"), true);
            if json_oku(&s.join("bilgi.json")).is_none() {
                let _ = guvenli_yaz(&s.join("bilgi.json"), &b);
                // Sohbetin kendi çalışma klasörü de gitmişse boş olarak açılır, yoksa sohbet sürdürülemez
                if let Some(k) = b["klasor"].as_str().map(Path::new).filter(|k| k.starts_with(self.ev.join("calisma"))) { let _ = fs::create_dir_all(k); }
            }
        }
        let _ = klasor(&self.yer.join("ekler"), &self.ev.join("ekler"), true);
        let _ = notlar(&self.yer.join("notlar"), NOT, &self.ev.join("notlar"), "md", true);
        let g = self.ev.join("gruplar.json");
        if json_oku(&g).is_none_or(|v| !v.is_array()) && let Some(v) = json_oku(&self.yer.join("gruplar.json")).filter(Value::is_array) { let _ = guvenli_yaz(&g, &v); }
    }
}

#[test]
fn silinen_ve_bozulan_sohbet_geri_gelir() {
    use crate::depo::Depo;
    use serde_json::json;
    let kok = std::env::temp_dir().join(format!("sohbet-kopya-{}", std::process::id()));
    let (ev, haf) = (kok.join("ev"), kok.join("hafiza"));
    assert!(Kopya::yeni(&ev, Some(haf.clone())).is_none(), "hafıza yoksa klasör açılmaz");
    fs::create_dir_all(&haf).unwrap();
    let (d, k) = (Depo { ev: ev.clone() }, Kopya::yeni(&ev, Some(haf.clone())).unwrap());
    let calisma = ev.join("calisma").join("a1");
    for id in ["a1", "b2"] {
        d.bilgi_yaz(&json!({"id": id, "ad": "Şarkı", "klasor": calisma})).unwrap();
        d.ekle(id, &json!({"i": 1})).unwrap();
        d.cikti_yaz(id, "c", "uzun").unwrap();
    }
    fs::create_dir_all(ev.join("ekler/x")).unwrap();
    fs::write(ev.join("ekler/x/r.png"), "resim").unwrap();
    guvenli_yaz(&ev.join("gruplar.json"), &json!([{"ad": "Akşam"}])).unwrap();
    k.esitle();
    d.ekle("a1", &json!({"i": 2})).unwrap();
    k.esitle();
    let oku = |id: &str| fs::read_to_string(d.klasor(id).join("kayit.jsonl")).unwrap();
    let iki = "{\"i\":1}\n{\"i\":2}\n";
    assert_eq!(fs::read_to_string(haf.join("sohbetler/sohbetler/a1/kayit.jsonl")).unwrap(), iki);
    // Bozulan asıl, kopyayı bozmaz; açılışta düzelir, bozuk hâli de saklanır
    fs::write(d.klasor("a1").join("kayit.jsonl"), [0u8; 99]).unwrap();
    fs::write(d.klasor("a1").join("bilgi.json"), "{yarım").unwrap();
    k.esitle();
    k.kurtar();
    assert_eq!((oku("a1").as_str(), d.hepsi().len(), d.klasor("a1").join("kayit.bozuk").exists()), (iki, 2, true));
    // Kopyadan yeni olan asıl geri sarılmaz
    d.ekle("b2", &json!({"i": 3})).unwrap();
    d.bilgi_yaz(&json!({"id": "b2", "ad": "Yeni ad"})).unwrap();
    k.kurtar();
    assert!(oku("b2").ends_with("{\"i\":3}\n") && d.hepsi().iter().any(|b| b["ad"] == "Yeni ad"));
    // Uygulamanın klasörü bütünüyle giderse hepsi döner
    k.esitle();
    fs::remove_dir_all(&ev).unwrap();
    fs::create_dir_all(&ev).unwrap();
    k.esitle(); // boş klasör kopyayı boşaltmaz
    k.kurtar();
    assert_eq!((oku("a1").as_str(), d.hepsi().len(), d.cikti("b2", "c").unwrap().as_str()), (iki, 2, "uzun"));
    assert!(calisma.is_dir() && fs::read(ev.join("ekler/x/r.png")).unwrap() == b"resim" && json_oku(&ev.join("gruplar.json")).unwrap()[0]["ad"] == "Akşam");
    fs::remove_dir_all(kok).unwrap();
}

/// Kopyalama sürerken sohbetin kendi yazımı hiç geri çevrilmemeli.
#[test]
fn kopyalama_yazmayi_engellemez() {
    use crate::depo::Depo;
    use serde_json::json;
    let kok = std::env::temp_dir().join(format!("sohbet-yaris-{}", std::process::id()));
    let (ev, haf) = (kok.join("ev"), kok.join("hafiza"));
    fs::create_dir_all(&haf).unwrap();
    let (d, k) = (Depo { ev: ev.clone() }, Kopya::yeni(&ev, Some(haf)).unwrap());
    let dur = std::sync::atomic::AtomicBool::new(false);
    let hata = std::thread::scope(|s| {
        s.spawn(|| while !dur.load(std::sync::atomic::Ordering::Relaxed) { k.esitle() });
        let l: Vec<String> = (0..200).filter_map(|n| d.bilgi_yaz(&json!({"id": "a1", "n": n})).and_then(|()| d.ekle("a1", &json!({"n": n}))).err()).map(|h| h.to_string()).collect();
        dur.store(true, std::sync::atomic::Ordering::Relaxed);
        l
    });
    k.esitle();
    assert_eq!((hata.len(), hata.first()), (0, None));
    assert_eq!(fs::read(k.yer.join("sohbetler/a1/kayit.jsonl")).unwrap(), fs::read(d.klasor("a1").join("kayit.jsonl")).unwrap());
    fs::remove_dir_all(kok).unwrap();
}
