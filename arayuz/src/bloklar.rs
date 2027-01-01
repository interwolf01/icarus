//! Motorun kayıtlarını ekrandaki bloklara çevirir. Buradaki her şey saf işlevdir.
use crate::{Blok, dil::{cevir, doldur, tr}, trf, yazi};
use serde_json::Value;
use std::{collections::{HashMap, HashSet}, path::Path};

/// Kimlik parçalarını ayırır; dosya adlarında ve soru metinlerinde geçmez
pub const AYRAC: char = '\u{1}';

/// Kullanıcının açtığı parçalar ve sonradan gelen ayrıntılar
#[derive(Default)]
pub struct Acik {
    pub acik: HashSet<String>,
    /// adım kimliği → çıktının tamamı
    pub cikti: HashMap<String, String>,
    /// nokta + AYRAC + yol → fark
    pub yama: HashMap<String, String>,
    /// Dosyaları sonradan değişmiş, yine de geri alınabilecek noktalar
    pub zorla: HashSet<String>,
    /// Ekli resmin yolu → (kare, geniş); yüklenirken ve açılamazsa boş
    pub resimler: HashMap<String, Option<(slint::Image, slint::Image)>>,
    /// soru + AYRAC + alt soru → seçilenler
    pub secilen: HashMap<String, Vec<String>>,
    /// Geri alınan hafıza değişiklikleri: kaydın anı + AYRAC + sırası
    pub alinan: HashSet<String>,
}

pub fn m<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}

pub fn dizi(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn b(tur: &str, id: impl Into<String>, metin: impl Into<slint::SharedString>) -> Blok {
    Blok { id: id.into().into(), ..yazi::blok(tur, metin) }
}

pub fn son_ad(yol: &str) -> &str {
    Path::new(yol).file_name().and_then(|a| a.to_str()).unwrap_or(yol)
}

pub fn sure(ms: u64) -> String {
    match ms / 1000 {
        s @ ..60 => trf!("{} sn", s),
        s @ ..3600 => trf!("{} dk {} sn", (s / 60), (s % 60)),
        s => trf!("{} sa {} dk", (s / 3600), (s % 3600 / 60)),
    }
}

/// Listede sağda duran kısa zaman.
pub fn once(gecen_ms: u64) -> String {
    match gecen_ms / 60_000 {
        0 => tr("şimdi").into(),
        d @ ..60 => trf!("{} dk", d),
        d @ ..1440 => trf!("{} sa", (d / 60)),
        d => trf!("{} gün", (d / 1440)),
    }
}

/// Adımın kullanıcıya görünen adı ve türü. Tek satırdır: çok satırlı komut satırın dışına taşıp başlığın üstüne biner.
fn adim_adi(a: &Value) -> (usize, String) {
    let t = &m(a, "title").lines().map(str::trim).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
    if a["agent"].is_string() { return (4, trf!("Alt ajan: {}", t.split_once(' ').map_or("", |x| x.1))) }
    if let Some(k) = t.strip_prefix("$ ") { return (1, format!("{}  {k}", tr("Çalıştırdı"))) }
    if let Some(k) = t.strip_prefix("dosya değişikliği: ") { return (2, format!("{}  {k}", tr("Değiştirdi"))) }
    if let Some(k) = t.strip_prefix("web: ") { return (3, format!("{}  {k}", tr("Web'de aradı"))) }
    let (ne, k) = t.split_once(' ').unwrap_or((t, ""));
    match ne {
        "Read" => (0, format!("{}  {k}", tr("Okudu"))),
        "Bash" | "PowerShell" => (1, format!("{}  {k}", tr("Çalıştırdı"))),
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => (2, format!("{}  {k}", tr("Değiştirdi"))),
        "WebSearch" | "WebFetch" => (3, format!("{}  {k}", tr("Web'e baktı"))),
        "Grep" | "Glob" => (5, format!("{}  {k}", tr("Aradı"))),
        _ => (5, cevir(t).into_owned()),
    }
}

fn adim_ozeti(l: &[&Value]) -> String {
    let mut n = [0; 6];
    for a in l { n[adim_adi(a).0] += 1 }
    let s: Vec<String> = ["{} dosya okudu", "{} komut çalıştırdı", "{} değişiklik yaptı", "{} kez web'e baktı", "{} alt ajan çalıştırdı", "{} başka adım attı"].iter().zip(n).filter(|x| x.1 > 0).map(|(ad, n)| doldur(tr(ad), &[n.to_string()])).collect();
    let s = s.join(", ");
    s[..1].to_uppercase() + &s[1..]
}

/// Art arda gelen adımlar tek satırda toplanır; açılınca her biri ayrıca açılabilir.
fn adimlar(l: &[&Value], g: &Acik, o: &mut Vec<Blok>) {
    let Some(ilk) = l.first() else { return };
    let id = format!("grup{}", m(ilk, "id"));
    let hata = l.iter().filter(|a| a["status"] == "error").count();
    let acik = g.acik.contains(&id);
    o.push(Blok { sag: if hata > 0 { trf!("{} hata", hata) } else { String::new() }.into(), acik, ..b("adim", id, adim_ozeti(l)) });
    if !acik { return }
    for a in l {
        let id = m(a, "id");
        let acik = g.acik.contains(id);
        let ad = adim_adi(a).1;
        o.push(Blok { sag: if a["status"] == "error" { tr("hata") } else { "" }.into(), acik, ..b("satir", id, if a["parent"].is_string() { format!("    {ad}") } else { ad }) });
        if acik {
            let t = g.cikti.get(id).map_or(m(a, "detail"), String::as_str);
            o.push(yazi::blok("ayrinti", if t.is_empty() { tr("Çıktı yok") } else { t }));
        }
    }
}

pub fn parcalar(l: &[Value], g: &Acik) -> Vec<Blok> {
    let mut o = Vec::new();
    let mut birikeni: Vec<&Value> = Vec::new();
    for p in l {
        if p["kind"] == "tool" { birikeni.push(p); continue }
        // Boş metin adımları bölmesin
        if m(p, "text").trim().is_empty() { continue }
        adimlar(&std::mem::take(&mut birikeni), g, &mut o);
        if p["kind"] == "araya" { o.extend(mesaj(m(p, "text"), "", Vec::new())) } else {
            // Hafıza bölümü programın işi: yanıt akarken de görünmez
            o.extend(yazi::bloklar(m(p, "text").split("```hafiza").next().unwrap_or_default()))
        }
    }
    adimlar(&birikeni, g, &mut o);
    o
}

fn degisen(baslik: &str, nokta: &str, dosyalar: &[Value], g: &Acik, o: &mut Vec<Blok>) {
    if dosyalar.is_empty() { return }
    let say = |k: &str| dosyalar.iter().filter_map(|d| d[k].as_u64()).sum::<u64>();
    let id = format!("nokta{nokta}");
    let acik = g.acik.contains(&id);
    // `yazi_dugme`: geri alma düğmesinin yazısı
    let dugme = if g.zorla.contains(nokta) { tr("Yine de geri al") } else { tr("Geri al") };
    o.push(Blok { sag: format!("+{} −{}", say("ek"), say("sil")).into(), acik, dugme: dugme.into(), ..b("degisen", nokta, doldur(tr(baslik), &[dosyalar.len().to_string()])) });
    if !acik { return }
    for d in dosyalar {
        let id = format!("{nokta}{AYRAC}{}", m(d, "yol"));
        let acik = g.acik.contains(&id);
        let tur = tr(match m(d, "tur") { "yeni" => "yeni  ", "silindi" => "silindi  ", _ => "" });
        o.push(Blok { sag: format!("{tur}+{} −{}", d["ek"].as_u64().unwrap_or(0), d["sil"].as_u64().unwrap_or(0)).into(), acik, ..b("dosya", &id, m(d, "yol")) });
        if acik { o.push(yazi::blok("ayrinti", g.yama.get(&id).map_or(tr("Yükleniyor"), String::as_str))) }
    }
}

/// `sira`: kaydın listedeki yeri; kopyalama için gerekir.
pub fn kayit(k: &Value, sira: usize, g: &Acik) -> Vec<Blok> {
    let mut o = Vec::new();
    match m(k, "tur") {
        "ben" => {
            // Resimler görünür, öteki dosyaların ve açılamayanların adı yazılır
            let (mut resimler, mut ekler) = (Vec::new(), Vec::new());
            for y in dizi(&k["ekler"]).iter().filter_map(|e| e.as_str()) { match g.resimler.get(y) { Some(Some(r)) => resimler.push(r), _ => ekler.push(son_ad(y)) } }
            let tek = resimler.len() == 1;
            let resimler: Vec<slint::Image> = resimler.into_iter().map(|r| if tek { &r.1 } else { &r.0 }.clone()).collect();
            // Hafıza sohbetinde bu mesajın cevapladığı soru
            o.extend(yazi::bloklar(m(k, "soru")));
            o.extend(mesaj(m(k, "metin"), &ekler.join(", "), resimler));
        }
        // Değişikliğin kendi satırı "Geri alındı" olur
        "hafiza_geri" => {}
        "geri" => {
            o.push(yazi::blok("not", tr("Değişiklikler geri alındı")));
            degisen("{} dosya eski hâline döndü", m(k, "nokta"), dizi(&k["degisen"]), g, &mut o);
        }
        _ => {
            o = parcalar(dizi(&k["parcalar"]), g);
            if let Some(h) = k["hata"].as_str() { o.push(yazi::blok(if h == "Durduruldu." { "not" } else { "hata" }, cevir(h).as_ref())) }
            for (i, h) in dizi(&k["hafiza"]).iter().enumerate() {
                let ne = tr(match m(h, "op") { "edit" => "Düzelttim", "archive" => "Eskiye ayırdım", "restore" => "Geri getirdim", "approve" => "Kaydettim", "reject" => "Kaydetmedim", "confirm" => "Hâlâ doğru", _ => "Hafızaya ekledim" });
                let id = format!("{}{AYRAC}{i}", k["an"]);
                let alindi = g.alinan.contains(&id);
                o.push(Blok { sag: if alindi { tr("Geri alındı") } else { ne }.into(), dugme: if alindi || dizi(&h["geri"]).is_empty() { "" } else { tr("Geri al") }.into(), ..b("hafiza", id, crate::icarus::ozne_at(m(h, "metin"))) });
            }
            if k["hafiza_olmayan"].is_u64() { o.push(yazi::blok("not", tr("Hafızada istenen bir değişiklik yapılmadı."))) }
            let d = &k["degisen"];
            degisen("{} dosya değişti", m(d, "nokta"), dizi(&d["dosyalar"]), g, &mut o);
            if let Some(n) = d["neden"].as_str() { o.push(yazi::blok("not", trf!("Bu yanıtın değişiklikleri geri alınamaz: {}", cevir(n)))) }
            let atlanan = dizi(&d["atlanan"]).len();
            if atlanan > 0 { o.push(yazi::blok("not", trf!("{} dosya korunamadı (çok büyük ya da o an açıktı), geri alma onları kapsamaz.", atlanan))) }
            o.push(b("alt", sira.to_string(), sure(k["sure_ms"].as_u64().unwrap_or(0))));
        }
    }
    o
}

/// Yanıtın yalnız yazısı.
pub fn yanit_metni(k: &Value) -> String {
    dizi(&k["parcalar"]).iter().filter(|p| p["kind"] == "text").map(|p| m(p, "text")).collect::<Vec<_>>().join("\n\n").trim().into()
}

/// Tek sorudan tek seçim: basınca hemen gönderilir.
pub fn tek_secim(s: &Value) -> bool {
    matches!(dizi(&s["sorular"]), [q] if q["coklu"] != true)
}

pub fn soru(s: &Value, g: &Acik) -> Vec<Blok> {
    let id = m(s, "id");
    if s["tur"] == "izin" {
        let bas = if m(s, "baslik").is_empty() { tr("Bu işlem için iznin gerekiyor").into() } else { trf!("İzin istiyor: {}", cevir(m(s, "baslik"))) };
        return vec![Blok { sag: m(s, "ayrinti").into(), ..b("izin", id, bas) }];
    }
    let mut o = Vec::new();
    for q in dizi(&s["sorular"]) {
        o.push(yazi::blok("soru", m(q, "soru")));
        let anahtar = format!("{id}{AYRAC}{}", m(q, "id"));
        let secilen = g.secilen.get(&anahtar);
        for x in dizi(&q["secenekler"]) {
            let ad = m(x, "ad");
            o.push(Blok { sag: m(x, "aciklama").into(), acik: secilen.is_some_and(|l| l.iter().any(|s| s == ad)), ..b("secenek", format!("{anahtar}{AYRAC}{ad}"), ad) });
        }
    }
    let tam = dizi(&s["sorular"]).iter().all(|q| g.secilen.get(&format!("{id}{AYRAC}{}", m(q, "id"))).is_some_and(|l| !l.is_empty()));
    o.push(Blok { sag: if tek_secim(s) { "" } else { tr("Gönder") }.into(), acik: tam, ..b("soru-alt", id, "") });
    o
}

/// Seçeneğe basılınca: tek seçimde yerine geçer, çokluda açılıp kapanır.
pub fn isaretle(s: &Value, alt: &str, anahtar: &str, ad: &str, g: &mut Acik) {
    let coklu = dizi(&s["sorular"]).iter().any(|q| m(q, "id") == alt && q["coklu"] == true);
    let l = g.secilen.entry(anahtar.into()).or_default();
    let vardi = l.iter().any(|x| x == ad);
    if coklu { l.retain(|x| x != ad) } else { l.clear() }
    if !vardi || !coklu { l.push(ad.into()) }
}

/// Bütün alt sorular yanıtlandıysa motora gidecek cevaplar.
pub fn cevaplar(s: &Value, g: &Acik) -> Option<serde_json::Map<String, Value>> {
    dizi(&s["sorular"]).iter().map(|q| Some((m(q, "id").to_string(), g.secilen.get(&format!("{}{AYRAC}{}", m(s, "id"), m(q, "id"))).filter(|l| !l.is_empty())?.clone().into()))).collect()
}

/// Mesajı kim yazdı: motorun haberi, yönetici ya da (boş) kullanıcı.
pub fn gonderen(metin: &str) -> (&'static str, &str) {
    match metin.split_once('\n') { Some(("[Yönetim]", k)) => ("haber", k), Some(("[Yönetici]", k)) => ("yonetici", k), _ => ("", metin) }
}

/// Kullanıcının sözü, yöneticinin yazdığı ve motorun haberi birbirinden ayrı görünür.
fn mesaj(metin: &str, ekler: &str, resimler: Vec<slint::Image>) -> Vec<Blok> {
    match gonderen(metin) {
        // Haber "ad (kimlik): ne" biçimindedir; kimlik okuyana bir şey söylemez
        ("haber", k) => k.split("\n\n").filter(|s| !s.trim().is_empty()).map(|s| yazi::blok("not", match s.split_once(" (").and_then(|(ad, kalan)| Some((ad, kalan.split_once("): ")?.1))) { Some((ad, ne)) => format!("{ad}: {}", cevir(ne)), None => cevir(s).into_owned() })).collect(),
        ("yonetici", k) => vec![yazi::blok("not", tr("Yönetici yazdı")), yazi::blok("ben", k)],
        _ => vec![Blok { sag: ekler.into(), resimler: slint::ModelRc::new(slint::VecModel::from(resimler)), ..yazi::blok("ben", metin) }],
    }
}

/// Süren yanıtta o an ne yapıldığı.
pub fn yapilan(l: &[Value]) -> String {
    match l.last() {
        Some(p) if p["kind"] == "tool" && p["status"] == "running" => {
            let ad = adim_adi(p).1;
            [("Okudu", "Okuyor"), ("Çalıştırdı", "Çalıştırıyor"), ("Değiştirdi", "Değiştiriyor"), ("Web'de aradı", "Web'de arıyor"), ("Web'e baktı", "Web'e bakıyor"), ("Aradı", "Arıyor")].iter()
                .find_map(|(oldu, olur)| ad.strip_prefix(tr(oldu)).filter(|k| k.starts_with("  ")).map(|k| format!("{}{k}", tr(olur)))).unwrap_or(ad)
        }
        Some(p) if p["kind"] == "text" => tr("Yazıyor").into(),
        _ => tr("Düşünüyor").into(),
    }
}

/// `metin` ve `adim` olayları (`PROTOKOL.md`).
pub fn isle(l: &mut Vec<Value>, olay: &Value) {
    if let Some(ek) = olay["ek"].as_str() {
        if let Some(p) = l.last_mut().filter(|p| p["kind"] == "text") {
            p["text"] = format!("{}{ek}", m(p, "text")).into();
        } else {
            l.push(serde_json::json!({"kind": "text", "text": ek}));
        }
        return;
    }
    let a = &olay["adim"];
    if let Some(p) = l.iter_mut().find(|p| p["kind"] == "tool" && p["id"] == a["id"]) {
        for (k, v) in a.as_object().into_iter().flatten().filter(|(_, v)| !v.is_null() && v.as_str() != Some("")) { p[k] = v.clone() }
    } else {
        let mut a = a.clone();
        a["kind"] = "tool".into();
        l.push(a);
    }
}

#[cfg(test)]
mod testler {
    use super::*;
    use serde_json::json;

    fn tur(l: &[Blok]) -> Vec<&str> { l.iter().map(|b| b.tur.as_str()).collect() }

    #[test]
    fn akis_yanita_donusur() {
        let mut l = Vec::new();
        for o in [json!({"ek": "Mer"}), json!({"ek": "haba"}), json!({"adim": {"id": "1", "title": "Read a.rs", "status": "running"}}), json!({"adim": {"id": "1", "title": "", "status": "done", "detail": "x"}}),
                  json!({"adim": {"id": "2", "title": "$ ls", "status": "error"}})] { isle(&mut l, &o) }
        assert_eq!((m(&l[0], "text"), l.len(), m(&l[1], "title"), m(&l[1], "detail")), ("Merhaba", 3, "Read a.rs", "x"));
        let mut g = Acik::default();
        let b = parcalar(&l, &g);
        assert_eq!((tur(&b), b[1].metin.as_str(), b[1].sag.as_str()), (vec!["p", "adim"], "1 dosya okudu, 1 komut çalıştırdı", "1 hata"));
        g.acik.extend(["grup1".into(), "1".into()]);
        assert_eq!(tur(&parcalar(&l, &g)), ["p", "adim", "satir", "ayrinti", "satir"]);
        assert_eq!(adim_adi(&json!({"title": "$ cd /c\r\n  git add\n\ngit push"})), (1, "Çalıştırdı  cd /c git add git push".into()));
    }

    #[test]
    fn degisiklik_ve_hata_gorunur() {
        let k = json!({"tur": "yanit", "parcalar": [{"kind": "text", "text": "tamam"}], "sure_ms": 61000, "hata": "Kota doldu", "degisen": {"nokta": "n", "dosyalar": [{"yol": "a", "tur": "yeni", "ek": 2, "sil": 0}], "atlanan": []}});
        let mut g = Acik::default();
        assert_eq!(tur(&kayit(&k, 3, &g)), ["p", "hata", "degisen", "alt"]);
        g.acik.extend(["noktan".into(), format!("n{AYRAC}a")]);
        g.zorla.insert("n".into());
        let b = kayit(&k, 3, &g);
        assert_eq!((tur(&b), b[2].dugme.as_str(), b.last().unwrap().metin.as_str()), (vec!["p", "hata", "degisen", "dosya", "ayrinti", "alt"], "Yine de geri al", "1 dk 1 sn"));
    }

    #[test]
    fn hafiza_degisikligi_gorunur() {
        let k = json!({"tur": "yanit", "an": 7, "parcalar": [{"kind": "text", "text": "Tamam.\n```hafiza\n[{"}], "hafiza": [{"op": "edit", "metin": "Kullanıcı çay sever.", "geri": [{}]}, {"op": "confirm", "metin": "x", "geri": []}], "hafiza_olmayan": 1});
        let mut g = Acik::default();
        let b = kayit(&k, 0, &g);
        assert_eq!((tur(&b), b[1].sag.as_str(), b[1].metin.as_str(), b[1].dugme.as_str(), b[2].dugme.as_str()), (vec!["p", "hafiza", "hafiza", "not", "alt"], "Düzelttim", "Çay sever.", "Geri al", ""));
        g.alinan.insert(b[1].id.to_string());
        assert_eq!(kayit(&k, 0, &g)[1].sag, "Geri alındı");
        assert_eq!(tur(&kayit(&json!({"tur": "hafiza_geri", "kayit": 7, "sira": 0}), 0, &g)), Vec::<&str>::new());
        assert_eq!(tur(&kayit(&json!({"tur": "ben", "metin": "evet", "soru": "Doğru mu?"}), 0, &g)), ["p", "ben"]);
    }

    #[test]
    fn mesajin_sahibi_belli() {
        let k = |metin: &str| { let b = kayit(&json!({"tur": "ben", "metin": metin}), 0, &Acik::default()); b.iter().map(|b| format!("{} {}", b.tur, b.metin)).collect::<Vec<_>>() };
        assert_eq!(k("[Yönetim]\nDock (1a-2): bitti (3 test): iyi\n\nb (c): d"), ["not Dock: bitti (3 test): iyi", "not b: d"]);
        assert_eq!((k("[Yönetici]\nyap"), k("[Yönetim] nedir?")), (vec!["not Yönetici yazdı".to_string(), "ben yap".into()], vec!["ben [Yönetim] nedir?".to_string()]));
    }

    #[test]
    fn resim_gorunur_dosyanin_adi_yazilir() {
        let k = json!({"tur": "ben", "metin": "bak", "ekler": ["C:\\a.png", "C:\\b.pdf", "C:\\c.png"]});
        let mut g = Acik::default();
        assert_eq!(kayit(&k, 0, &g)[0].sag, "a.png, b.pdf, c.png");
        g.resimler.extend([("C:\\a.png".into(), Some(Default::default())), ("C:\\c.png".into(), None)]);
        let b = &kayit(&k, 0, &g)[0];
        assert_eq!((b.sag.as_str(), slint::Model::row_count(&b.resimler)), ("b.pdf, c.png", 1));
    }

    #[test]
    fn soru_secilince_gonderilebilir() {
        let s = json!({"id": "r", "tur": "soru", "sorular": [{"id": "0", "soru": "Renk?", "coklu": true, "secenekler": [{"ad": "Mavi", "aciklama": "x"}]}]});
        let mut g = Acik::default();
        assert!(!tek_secim(&s) && !soru(&s, &g).last().unwrap().acik);
        g.secilen.insert(format!("r{AYRAC}0"), vec!["Mavi".into()]);
        let b = soru(&s, &g);
        assert!(tur(&b) == ["soru", "secenek", "soru-alt"] && b[1].acik && b[2].acik);
        // İzin isteğinin tamamı ekrana gider
        let uzun = "x".repeat(9000);
        assert_eq!(soru(&json!({"id": "i", "tur": "izin", "baslik": "", "ayrinti": uzun}), &g)[0].sag, uzun);
    }
}
