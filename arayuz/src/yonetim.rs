//! Yönetim sekmesi, sohbet klasörleri ve çoklu seçim. `uygulama.rs`in parçasıdır.
use super::*;
use crate::{Secim, Uye, bloklar::soru};

/// Soru ve blok kimliğinin önündeki sohbeti ayırır: iki sohbetin soruları aynı numarayı taşıyabilir
const SAHIP: char = '\u{2}';
/// Kenar çubuğunda klasör başlığının kimliği böyle başlar
pub(super) const GRUP: &str = "grup:";

#[derive(Default)]
pub(super) struct Yonetim {
    /// Açık yönetici; boşsa yenisi kuruluyor
    yonetici: String,
    /// Kurma ya da değiştirme ekranında seçilenler
    uyeler: HashSet<String>,
    gruplar: HashSet<String>,
    cevap: String,
    yeni: bool,
    duzenliyor: bool,
    /// Bütün sohbetlerin bekleyen soruları: (sohbet, kimliği sohbetle başlayan soru)
    sorular: Vec<(String, Value)>,
    gorunum: Acik,
    /// Sohbetin son sözü ya da o an yaptığı iş
    soz: HashMap<String, String>,
    /// Dal gösterilenden sonra değiştiyse yeni hâli: {commit, degisen}
    dal: HashMap<String, Value>,
    /// Kenar çubuğunda işaretlenenler
    pub(super) isaretli: HashSet<String>,
    pub(super) seciyor: bool,
}

pub(super) fn yonetici_mi(s: &Value) -> bool { s["yonetim"].is_object() }

/// Kayıttaki ilk dolu satır, listede bir satıra sığacak kadarı.
fn ozet(t: &str) -> String {
    let s = t.lines().map(|s| s.trim_matches(['#', '*', '-', ' '])).find(|s| !s.is_empty()).unwrap_or_default().replace("**", "").replace('`', "");
    if s.chars().count() > 160 { s.chars().take(159).chain(['…']).collect() } else { s }
}

/// `git diff --stat` çıktısından dosya adları: "3 dosya değişti: a.rs, b.rs, c.rs"
fn degisen_ozeti(stat: &str) -> String {
    let l: Vec<&str> = stat.lines().filter_map(|s| s.rsplit_once(" | ")).map(|x| son_ad(x.0.trim())).collect();
    if l.is_empty() { return String::new() }
    trf!("{} dosya değişti: {}", l.len(), l.iter().take(4).copied().collect::<Vec<_>>().join(", ") + if l.len() > 4 { tr(" ve ötekiler") } else { "" })
}

/// Sürüklenen satırın üst kenarından `y` uzaktaki satırın klasörü; klasör dışında boş. Boylar sohbet.slint'teki listeyle aynı.
fn klasor_bul(l: &[Sohbet], mut sira: usize, mut y: f32) -> SharedString {
    let boy = |s: &Sohbet| if s.baslik { 38. } else { 34. };
    while y < 0. {
        if sira == 0 { return SharedString::new() }
        sira -= 1;
        y += l.get(sira).map_or(34., boy);
    }
    for s in l.iter().skip(sira) {
        if y < boy(s) { return s.grup.clone() }
        y -= boy(s);
    }
    SharedString::new()
}

impl Veri {
    /// Listede sohbetin solundaki simge: önce ne yaptığı, sonra sabit olduğu
    pub(super) fn simgesi(&self, s: &Value) -> &'static str {
        match m(s, "durum") {
            "calisiyor" => "\u{E895}",
            "soruyor" => "\u{E9CE}",
            "sirada" => "\u{E916}",
            _ if self.yeni.contains(m(s, "id")) => "\u{E73E}",
            _ if s["sabit"] == true => "\u{E718}",
            _ => "",
        }
    }

    /// Sohbet hangi sekmenin listesinde: 0 sohbet, 1 yönetim, 2 Icarus. Arşivdeki yönetici Sohbet'in arşivinde bulunur.
    pub(super) fn sekmesi(&self, s: &Value) -> i32 {
        if s["hafiza"] == true { 2 } else if yonetici_mi(s) && s["arsiv"] != true { 1 } else { 0 }
    }
    pub(super) fn sekmede(&self, s: &Value) -> bool { self.sekmesi(s) == self.sekme }

    fn bul(&self, id: &str) -> Option<&Value> { self.sohbetler.iter().find(|s| s["id"] == id) }

    fn uyeleri(&self) -> Vec<&Value> {
        let l = self.bul(&self.y.yonetici).map_or(&[][..], |y| dizi(&y["yonetilen"]));
        l.iter().filter_map(|u| self.bul(u.as_str()?)).collect()
    }

    /// Yeni yönetici kuruluyor: ortada yalnız ayarlar ve yazı kutusu var.
    pub(super) fn kuruyor(&self) -> bool { self.sekme == 1 && self.acik.is_empty() }

    fn dal_hali(&self, s: &Value) -> (String, String) {
        let y = self.y.dal.get(m(s, "id")).unwrap_or(&s["dal"]);
        (m(y, "commit").into(), m(y, "degisen").into())
    }

    /// Kullanıcının seçtiği klasörün adı; yoksa boş.
    pub(super) fn grup_adi(&self, id: &str) -> Option<&Value> { self.gruplar.iter().chain(&self.not_gruplari).find(|g| !id.is_empty() && g["id"] == id) }

    /// Sohbetin durumunun listedeki yazısı
    pub(super) fn durum_yazi(&self, s: &Value) -> (bool, String) {
        match m(s, "durum") {
            "calisiyor" => (true, tr("çalışıyor").into()),
            "soruyor" => (true, tr("seni bekliyor").into()),
            "sirada" => (true, tr("sırada").into()),
            _ if s["kota_bekle"].is_u64() => (false, tr("kotayı bekliyor").into()),
            _ if self.yeni.contains(m(s, "id")) => (true, tr("bitti").into()),
            _ if yonetici_mi(s) && s["yonetim"]["acik"] != true => (false, tr("durdu").into()),
            _ => (false, bloklar::once(simdi().saturating_sub(s["son"].as_u64().unwrap_or(0)))),
        }
    }

    pub(super) fn yonetim_listesi(&self) -> Vec<Sohbet> {
        let baslik = |ad: &str| Sohbet { ad: ad.into(), baslik: true, ..Default::default() };
        let satir = |s: &Value| { let (canli, sag) = self.durum_yazi(s); Sohbet { id: m(s, "id").into(), ad: m(s, "ad").into(), sag: sag.into(), canli, sonra: s["sonra"] == true, simge: self.simgesi(s).into(), ..Default::default() } };
        let mut l: Vec<Sohbet> = self.sohbetler.iter().filter(|s| self.sekmede(s) && m(s, "ad").to_lowercase().contains(&self.aranan)).map(satir).collect();
        if !l.is_empty() { l.insert(0, baslik(tr("Yöneticiler"))) }
        let u = self.uyeleri();
        if !u.is_empty() { l.push(baslik(self.bul(&self.y.yonetici).map_or("", |y| m(y, "ad")))); l.extend(u.into_iter().map(satir)) }
        l
    }

    fn secim_satirlari(&self) -> Vec<Secim> {
        let y = &self.y;
        let mut l: Vec<Secim> = self.gruplar.iter().map(|g| {
            let n = self.sohbetler.iter().filter(|s| s["grup"] == g["id"] && s["arsiv"] != true && !yonetici_mi(s)).count();
            Secim { id: slint::format!("{GRUP}{}", m(g, "id")), ad: m(g, "ad").into(), alt: trf!("klasör, {} sohbet, sonradan eklenenler de girer", n).into(), klasor: true, secili: y.gruplar.contains(m(g, "id")) }
        }).collect();
        // Seçili klasörün içindekiler zaten yönetilir, ayrıca gösterilmez
        l.extend(self.sohbetler.iter().filter(|s| self.sekmesi(s) == 0 && s["arsiv"] != true && !y.gruplar.contains(m(s, "grup"))).map(|s| {
            let k = m(s, "klasor");
            Secim { id: m(s, "id").into(), ad: m(s, "ad").into(), alt: if klasorsuz(k) { tr("klasörsüz") } else { son_ad(k) }.into(), klasor: false, secili: y.uyeler.contains(m(s, "id")) }
        }));
        l
    }
}

/// Aynı liste yeniden konmaz: kaydırma yeri ve üstünde durulan düğme korunur.
fn koy<T: Clone + PartialEq + 'static>(eski: ModelRc<T>, l: Vec<T>, yaz: impl Fn(ModelRc<T>)) {
    if let Some(v) = eski.as_any().downcast_ref::<VecModel<T>>().filter(|v| v.row_count() == l.len()) {
        for (i, s) in l.into_iter().enumerate() { if v.row_data(i).as_ref() != Some(&s) { v.set_row_data(i, s) } }
    } else { yaz(ModelRc::new(VecModel::from(l))) }
}

impl Uygulama {
    pub(super) fn yonetim_kur(self: &Rc<Self>, p: &Pencere) {
        let f = |g: fn(&Rc<Uygulama>, SharedString)| { let u = self.clone(); move |x| g(&u, x) };
        p.on_yonetim_sec(f(|u, id| {
            {
                let mut d = u.d.borrow_mut();
                let (l, id) = match id.strip_prefix(GRUP) { Some(g) => (&mut d.y.gruplar, g), None => (&mut d.y.uyeler, id.as_str()) };
                if !l.remove(id) { l.insert(id.into()); }
            }
            u.yonetim_ciz();
        }));
        p.on_yonetim_cevap(f(|u, c| { u.d.borrow_mut().y.cevap = c.into(); u.yonetim_ciz() }));
        p.on_yonetim_yeni({ let u = self.clone(); move || { { let y = &mut u.d.borrow_mut().y; y.yeni = !y.yeni } u.yonetim_ciz() } });
        p.on_yonetim_duzenle({ let u = self.clone(); move |ac| { if ac { u.yonetim_doldur(true) } else { u.d.borrow_mut().y.duzenliyor = false; u.yonetim_ciz() } } });
        p.on_yonetim_kaydet({ let u = self.clone(); move || {
            let mut v = u.yonetim_ayari();
            v["sohbet"] = u.d.borrow().y.yonetici.as_str().into();
            u.iste("yonetim_yaz", v, |u, r| match r {
                Ok(v) => { u.d.borrow_mut().y.duzenliyor = false; u.uyarilari_soyle(&v); u.yonetim_ciz(); u.uyeleri_oku() }
                Err(h) => u.soyle(&h),
            });
        } });
        p.on_yonetim_durdur({ let u = self.clone(); move || { let y = u.d.borrow().y.yonetici.clone(); u.iste("durdur", json!({"sohbet": y, "hepsi": true}), Uygulama::hata_goster) } });
        p.on_yonetici_ac({ let u = self.clone(); move || { let y = u.d.borrow().y.yonetici.clone(); u.ac(&y) } });
        p.on_yonetim_blok({ let u = self.clone(); move |ne, id| u.yonetim_blok(&ne, &id) });
        p.on_is_siniri({ let u = self.clone(); move |n| { let n = n.max(0); if let Some(p) = u.p.upgrade() { p.set_en_cok_is(n) } u.iste("ayar", json!({"en_cok_is": n}), Uygulama::hata_goster) } });
        p.on_seciyor_degis({ let u = self.clone(); move || { { let y = &mut u.d.borrow_mut().y; y.seciyor = !y.seciyor; y.isaretli.clear() } if let Some(p) = u.p.upgrade() { p.set_menu("".into()) } u.liste_ciz() } });
        p.on_secilenler(f(|u, ne| { let l = u.d.borrow().y.isaretli.iter().cloned().collect(); let sabit = u.isaretli_sabit(); u.sohbetleri(l, &ne, sabit) }));
        p.on_satir({ let u = self.clone(); move |id, ne| {
            if u.d.borrow().notlarda { return u.notu_tasi(&id, &ne) }
            if ne == "sil" { return u.iste("sohbet_sil", json!({"sohbet": id.as_str()}), |u, r| match r { Ok(_) => u.soyle("Sohbet Geri Dönüşüm Kutusu'na gitti."), Err(h) => u.soyle(&h) }) }
            let sabit = u.d.borrow().bul(&id).is_some_and(|s| s["sabit"] == true); u.sohbetleri(vec![id.into()], &ne, sabit) } });
        p.on_klasor_bul({ let p = self.p.clone(); move |sira, y| p.upgrade().map_or(SharedString::new(), |p| klasor_bul(&p.get_sohbetler().iter().collect::<Vec<_>>(), sira as usize, y)) });
        p.on_grup(  { let u = self.clone(); move |ne, id| {
            // Yeni klasör açılır açılmaz adı yazılır
            if ne == "yeni" || ne == "yeni-sonra" {
                return u.iste("grup_yaz", json!({"ad": tr("Yeni klasör"), "sonra": ne == "yeni-sonra", "notlar": u.d.borrow().notlarda}), |u, r| match r {
                    Ok(g) => if let Some(p) = u.p.upgrade() { p.set_adlanan(format!("{GRUP}{}", m(&g, "id")).into()); p.invoke_liste_basa() },
                    Err(h) => u.soyle(&h),
                });
            }
            if let Some(b) = id.strip_prefix(super::BOLUM) {
                let l = { let l = &mut u.d.borrow_mut().kapali_bolumler; match l.iter().position(|x| x == b) { Some(i) => { l.remove(i); } None => l.push(b.into()) } l.clone() };
                u.liste_ciz();
                return u.iste("ayar", json!({"kapali_bolumler": l}), Uygulama::hata_goster);
            }
            let Some(id) = id.strip_prefix(GRUP) else { return };
            match ne.as_str() {
                "sabit" | "kapali" | "sonra" => { let s = u.d.borrow().grup_adi(id).is_some_and(|g| g[ne.as_str()] == true); u.iste("grup_yaz", json!({"grup": id, ne.as_str(): !s}), Uygulama::hata_goster) }
                _ => u.iste("grup_sil", json!({"grup": id}), |u, r| match r { Ok(_) => u.soyle("Klasör kaldırıldı, içindekiler duruyor."), Err(h) => u.soyle(&h) }),
            }
        } });
    }

    /// Notu klasöre koyar: `grup:id`, `yeni:ad` ya da `yok`.
    fn notu_tasi(self: &Rc<Self>, id: &str, ne: &str) {
        let id = id.to_string();
        if let Some(ad) = ne.strip_prefix("yeni:") {
            return self.iste("grup_yaz", json!({"ad": ad.trim(), "notlar": true}), move |u, r| match r {
                Ok(g) => u.iste("not_tasi", json!({"not": id, "grup": g["id"]}), Uygulama::hata_goster),
                Err(h) => u.soyle(&h),
            });
        }
        self.iste("not_tasi", json!({"not": id, "grup": ne.strip_prefix(GRUP).unwrap_or("")}), Uygulama::hata_goster);
    }

    fn uyarilari_soyle(self: &Rc<Self>, v: &Value) {
        let l: Vec<&str> = dizi(&v["uyari"]).iter().filter_map(Value::as_str).collect();
        if !l.is_empty() { self.soyle(&l.iter().map(|s| cevir(s)).collect::<Vec<_>>().join("\n")) }
    }

    /// Sohbetlere yapılacak: `sabit` (`sabitli` ise kaldırır), ya da konulacağı klasör (`grup:id`, `yeni:ad`, `yok`).
    fn sohbetleri(self: &Rc<Self>, l: Vec<String>, ne: &str, sabitli: bool) {
        if l.is_empty() { return }
        let bitti = |u: &Rc<Uygulama>, r: Result<Value, String>| match r {
            Ok(_) => { { let y = &mut u.d.borrow_mut().y; y.isaretli.clear(); y.seciyor = false } u.liste_ciz() }
            Err(h) => u.soyle(&h),
        };
        if let Some(p) = self.p.upgrade() { p.set_menu("".into()) }
        // Başka programdaki konuşma önce buraya alınır, sonra klasöre girer
        if let [tek] = &l[..] && let Some(k) = tek.strip_prefix(super::DIS) {
            let ne = ne.to_string();
            return self.iste("devam_al", json!({"konusma": k}), move |u, r| match r { Ok(v) => u.sohbetleri(vec![m(&v, "sohbet").into()], &ne, false), Err(h) => u.soyle(&h) });
        }
        if ne == "sabit" {
            return self.iste("duzenle", json!({"sohbetler": l, "sabit": !sabitli}), bitti);
        }
        if let Some(ad) = ne.strip_prefix("yeni:") {
            return self.iste("grup_yaz", json!({"ad": ad.trim()}), move |u, r| match r {
                Ok(g) => u.iste("duzenle", json!({"sohbetler": l, "grup": g["id"]}), bitti),
                Err(h) => u.soyle(&h),
            });
        }
        self.iste("duzenle", json!({"sohbetler": l, "grup": ne.strip_prefix(GRUP).unwrap_or("")}), bitti);
    }

    pub(super) fn isaretli_sabit(&self) -> bool {
        let d = self.d.borrow();
        !d.y.isaretli.is_empty() && d.sohbetler.iter().filter(|s| d.y.isaretli.contains(m(s, "id"))).all(|s| s["sabit"] == true)
    }

    /// Ayar ekranını doldurur: açık yöneticiden ya da yenisi için baştan.
    fn yonetim_doldur(self: &Rc<Self>, duzenle: bool) {
        let Some(p) = self.p.upgrade() else { return };
        {
            let mut d = self.d.borrow_mut();
            let y = if duzenle { d.bul(&d.y.yonetici).map(|y| y["yonetim"].clone()) } else { None }.unwrap_or_else(|| json!({"cevap": "basit", "tur_siniri": 100}));
            // Silinmiş sohbet ya da klasör geri yollanırsa motor kabul etmez
            let kume = |k: &str, var: &dyn Fn(&str) -> bool| dizi(&y[k]).iter().filter_map(Value::as_str).filter(|x| var(x)).map(String::from).collect::<HashSet<_>>();
            let (uyeler, gruplar) = (kume("uyeler", &|x| d.bul(x).is_some()), kume("gruplar", &|x| d.grup_adi(x).is_some()));
            (d.y.uyeler, d.y.gruplar, d.y.cevap, d.y.yeni, d.y.duzenliyor) = (uyeler, gruplar, m(&y, "cevap").into(), y["yeni"] == true, duzenle);
            p.set_yonetim_kural(m(&y, "kural").into());
            p.set_yonetim_tur(match y["tur_siniri"].as_u64() { Some(0) => String::new(), n => n.unwrap_or(100).to_string() }.into());
        }
        self.yonetim_ciz();
    }

    fn yonetim_ayari(&self) -> Value {
        let d = self.d.borrow();
        let (kural, tur) = self.p.upgrade().map(|p| (p.get_yonetim_kural(), p.get_yonetim_tur())).unwrap_or_default();
        let l = |k: &HashSet<String>| { let mut l: Vec<&String> = k.iter().collect(); l.sort(); json!(l) };
        json!({"uyeler": l(&d.y.uyeler), "gruplar": l(&d.y.gruplar), "cevap": d.y.cevap, "kural": kural.as_str(), "yeni": d.y.yeni, "tur_siniri": tur.trim().parse::<u64>().unwrap_or(0)})
    }

    /// Yeni yöneticiyi kurar, ardından ilk mesajı `sonra` ile yollatır.
    pub(super) fn yonetici_kur(self: &Rc<Self>, metin: &str, sonra: impl FnOnce(&Rc<Uygulama>, Result<String, String>) + 'static) {
        let mut v = self.yonetim_ayari();
        if v["uyeler"] == json!([]) && v["gruplar"] == json!([]) { return sonra(self, Err("Önce yöneteceği sohbetleri ya da bir klasörü seç.".into())) }
        for k in ["saglayici", "model", "efor", "izin"] { v[k] = self.d.borrow().secim[k].clone() }
        let ad = ozet(metin);
        v["ad"] = if ad.chars().count() > 40 { ad.chars().take(39).chain(['…']).collect() } else { ad }.into();
        self.iste("yonetim_yaz", v, |u, r| match r {
            Ok(v) => { u.uyarilari_soyle(&v); let id = m(&v["bilgi"], "id").to_string(); { let mut d = u.d.borrow_mut(); d.sohbetler.retain(|s| s["id"] != *id); d.sohbetler.insert(0, v["bilgi"].clone()) } sonra(u, Ok(id)) }
            Err(h) => sonra(u, Err(h)),
        });
    }

    /// Yönetim sekmesinde bir sohbet açılırken: yöneticiyse ortadaki ekran da ona geçer.
    pub(super) fn yonetim_acildi(self: &Rc<Self>, id: &str) {
        if self.d.borrow().sekme != 1 { return }
        let degisti = {
            let mut d = self.d.borrow_mut();
            let yonetici = id.is_empty() || d.bul(id).is_some_and(yonetici_mi);
            let degisti = yonetici && (d.y.yonetici != id || id.is_empty());
            if degisti { d.y.yonetici = id.into(); d.y.duzenliyor = false }
            degisti
        };
        if degisti && id.is_empty() { self.yonetim_doldur(false) }
        if degisti { self.uyeleri_oku() }
        self.yonetim_ciz();
    }

    /// Sekmeye ilk girişte en son yönetici açılır; seçilen yoksa kurma ekranı.
    pub(super) fn ilk_yonetici(&self) -> String {
        let d = self.d.borrow();
        d.sohbetler.iter().find(|s| d.sekmesi(s) == 1).map(|s| m(s, "id").to_string()).unwrap_or_default()
    }

    /// Listede gösterilecek son sözler ve bağlanmadan önce sorulmuş sorular.
    pub(super) fn uyeleri_oku(self: &Rc<Self>) {
        let l: Vec<String> = {
            let d = self.d.borrow();
            let mut l: Vec<&str> = if d.sekme == 1 { d.uyeleri().iter().map(|s| m(s, "id")).filter(|s| !d.y.soz.contains_key(*s)).collect() } else { Vec::new() };
            l.extend(d.sohbetler.iter().filter(|s| s["durum"] == "soruyor").map(|s| m(s, "id")));
            l.into_iter().map(String::from).collect::<HashSet<_>>().into_iter().collect()
        };
        for id in l {
            self.iste("oku", json!({"sohbet": id, "adet": 1}), move |u, r| if let Ok(v) = r {
                {
                    let mut d = u.d.borrow_mut();
                    let c = &v["canli"];
                    let son = if c.is_object() { bloklar::yapilan(dizi(&c["parcalar"])) } else { dizi(&v["kayitlar"]).last().map(son_sozu).unwrap_or_default() };
                    d.y.soz.insert(id.clone(), son);
                    d.y.sorular.retain(|s| s.0 != id);
                    for s in dizi(&c["sorular"]) { d.y.soru_ekle(&id, s) }
                }
                u.yonetim_ciz();
            });
        }
    }

    /// Hangi sohbetten olursa olsun gelen olay ortadaki ekrana işlenir.
    pub(super) fn yonetim_olayi(self: &Rc<Self>, id: &str, v: &Value) {
        {
            let mut d = self.d.borrow_mut();
            let y = &mut d.y;
            match m(v, "olay") {
                "soru" => y.soru_ekle(id, &v["soru"]),
                "soru_bitti" => { let k = format!("{id}{SAHIP}{}", m(v, "soru")); y.sorular.retain(|s| s.1["id"] != *k) }
                "basladi" => { y.soz.insert(id.into(), tr("Düşünüyor").into()); }
                "adim" => { let s = bloklar::yapilan(&[{ let mut a = v["adim"].clone(); a["kind"] = "tool".into(); a }]); if y.soz.get(id) == Some(&s) || s == tr("Düşünüyor") { return } y.soz.insert(id.into(), s); }
                "metin" => { if y.soz.get(id).is_some_and(|s| s == tr("Yazıyor")) { return } y.soz.insert(id.into(), tr("Yazıyor").into()); }
                "arka" if v["sayi"].as_u64() > Some(0) => { y.soz.insert(id.into(), tr("Arkada iş sürüyor").into()); }
                "bitti" => { y.sorular.retain(|s| s.0 != id); y.soz.insert(id.into(), son_sozu(&v["kayit"])); }
                "sohbet" => if y.dal.get(id).is_some_and(|_| v["bilgi"]["dal"]["sor"].is_null()) { y.dal.remove(id); },
                "gruplar" => {}
                _ => return,
            }
        }
        self.yonetim_ciz();
    }

    fn yonetim_blok(self: &Rc<Self>, ne: &str, id: &str) {
        let Some((sohbet, kalan)) = id.split_once(SAHIP) else { return };
        let yanitla = |mut v: Value| { v["sohbet"] = sohbet.into(); v["soru"] = kalan.into(); self.iste("yanitla", v, Uygulama::hata_goster) };
        match ne {
            "sohbet-ac" => self.ac(sohbet),
            "izin" | "hep" | "ret" => yanitla(json!({"karar": ne})),
            "secenek" => {
                let Some((anahtar, ad)) = id.rsplit_once(AYRAC) else { return };
                let Some((sid, alt)) = anahtar.split_once(AYRAC) else { return };
                let tek = {
                    let mut d = self.d.borrow_mut();
                    let y = &mut d.y;
                    let Some(s) = y.sorular.iter().find(|s| s.1["id"] == sid) else { return };
                    bloklar::isaretle(&s.1, alt, anahtar, ad, &mut y.gorunum);
                    bloklar::tek_secim(&s.1)
                };
                if tek { self.yonetim_blok("soru-gonder", sid) } else { self.yonetim_ciz() }
            }
            "soru-gonder" => {
                let c = { let d = self.d.borrow(); d.y.sorular.iter().find(|s| s.1["id"] == id).and_then(|s| bloklar::cevaplar(&s.1, &d.y.gorunum)) };
                match c { Some(c) => yanitla(json!({"karar": "izin", "cevaplar": c})), None => self.yonetim_ciz() }
            }
            "fark-ac" => { { let l = &mut self.d.borrow_mut().y.gorunum.acik; if !l.remove(sohbet) { l.insert(sohbet.into()); } } self.yonetim_ciz() }
            "birlestir" => {
                let commit = { let d = self.d.borrow(); d.bul(sohbet).map(|s| d.dal_hali(s).0).unwrap_or_default() };
                let s = sohbet.to_string();
                self.iste("dal_birlestir", json!({"sohbet": sohbet, "karar": "izin", "commit": commit}), move |u, r| match r {
                    Ok(_) => u.soyle("Ana dala alındı."),
                    Err(h) => {
                        u.soyle(&h);
                        // Dal sonradan değiştiyse yeni hâli gösterilir, kullanıcı ona bakıp yeniden basar
                        u.iste("dal_birlestir", json!({"sohbet": s, "karar": "bak"}), move |u, r| if let Ok(v) = r {
                            { let y = &mut u.d.borrow_mut().y; if y.dal.get(&s) != Some(&v) { y.dal.insert(s.clone(), v); } y.gorunum.acik.insert(s); }
                            u.yonetim_ciz();
                        });
                    }
                });
            }
            // "birlestirme|neden": yazılan neden kimliğin sonundadır
            "birlestirme" => self.iste("dal_birlestir", json!({"sohbet": sohbet, "karar": "ret", "mesaj": kalan}), |u, r| match r { Ok(_) => u.soyle("Ana dala alınmadı, nedenini yöneticiye ilettim."), Err(h) => u.soyle(&h) }),
            _ => {}
        }
    }

    pub(super) fn yonetim_ciz(&self) {
        let Some(p) = self.p.upgrade() else { return };
        let d = self.d.borrow();
        if d.sekme != 1 { return }
        p.set_yonetim_kuruyor(d.kuruyor());
        p.set_yonetim_duzenliyor(d.y.duzenliyor);
        p.set_yonetici(d.y.yonetici.as_str().into());
        if d.kuruyor() || d.y.duzenliyor {
            p.set_yonetim_cevabi(d.y.cevap.as_str().into());
            p.set_yonetim_yenisi(d.y.yeni);
            koy(p.get_yonetim_secimi(), d.secim_satirlari(), |l| p.set_yonetim_secimi(l));
        }
        let Some(yon) = d.bul(&d.y.yonetici) else { return };
        let ayar = &yon["yonetim"];
        p.set_yonetim_ad(m(yon, "ad").into());
        let kim = tr(match m(ayar, "cevap") { "bana" => "Soruları sen cevaplıyorsun.", "hepsi" => "Soruları yönetici cevaplıyor.", _ => "Basit soruları yönetici cevaplıyor." });
        let tur = match ayar["tur_siniri"].as_u64() { Some(0) => tr("Tur sınırı yok.").into(), n => trf!("Sen yazmadan en çok {} tur sürer.", n.unwrap_or(100)) };
        p.set_yonetim_durum(format!("{kim} {tur}").into());
        p.set_yonetim_neden(if let Some(t) = yon["kota_bekle"].as_u64() { trf!("Yöneticinin kotası doldu. {}", kota_sozu(t)) } else if ayar["acik"] == true { String::new() } else { match m(ayar, "neden") { "" => tr("Yönetim durdu. Yöneticiye yazınca sürer.").into(), n => cevir(n).into_owned() } }.into());

        let uyeler = d.uyeleri();
        let mut b = Vec::new();
        let sahip = |s: &Value, id: &str| slint::format!("{}{SAHIP}{id}", m(s, "id"));
        for s in uyeler.iter().filter(|s| s["dal"]["sor"].is_string()) {
            let degisen = d.dal_hali(s).1;
            let acik = d.y.gorunum.acik.contains(m(s, "id"));
            b.push(Blok { id: sahip(s, ""), ..yazi::blok("kimden", m(s, "ad")) });
            let ozeti = [m(&s["dal"], "sor").trim(), &degisen_ozeti(&degisen)].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join("\n");
            b.push(Blok { id: sahip(s, ""), sag: ozeti.into(), acik, ..yazi::blok("birlestir", trf!("Bu iş {} dalına alınsın mı?", m(&s["dal"], "ana"))) });
            if acik { b.push(yazi::blok("ayrinti", degisen)) }
        }
        for s in &uyeler {
            let l: Vec<&Value> = d.y.sorular.iter().filter(|x| s["id"] == *x.0).map(|x| &x.1).collect();
            if l.is_empty() { continue }
            b.push(Blok { id: sahip(s, ""), ..yazi::blok("kimden", m(s, "ad")) });
            for x in l { b.extend(soru(x, &d.y.gorunum)) }
        }
        koy(p.get_yonetim_bekleyen(), b, |l| p.set_yonetim_bekleyen(l));
        let l = uyeler.iter().map(|s| {
            let (canli, durum) = match m(s, "durum") { "calisiyor" => (true, "Çalışıyor"), "soruyor" => (true, "Soruyor"), "sirada" => (true, "Sırada"), _ if s["kota_bekle"].is_u64() => (false, "Kota doldu"), _ => (false, if d.y.soz.get(m(s, "id")).is_some_and(|x| x == tr("Durduruldu.")) { "Durdu" } else { "Boşta" }) };
            Uye { id: m(s, "id").into(), ad: m(s, "ad").into(), saglayici: m(s, "saglayici").into(), durum: tr(durum).into(), alt: if let Some(t) = s["kota_bekle"].as_u64() { kota_sozu(t) } else { d.y.sorular.iter().find(|x| s["id"] == *x.0).map_or_else(|| d.y.soz.get(m(s, "id")).cloned().unwrap_or_default(), |x| soru_ozeti(&x.1)) }.into(), canli }
        }).collect();
        koy(p.get_yonetim_uyeleri(), l, |l| p.set_yonetim_uyeleri(l));
    }
}

impl Yonetim {
    fn soru_ekle(&mut self, id: &str, s: &Value) {
        let mut s = s.clone();
        let k = format!("{id}{SAHIP}{}", m(&s, "id"));
        s["id"] = k.as_str().into();
        self.sorular.retain(|x| x.1["id"] != *k);
        self.sorular.push((id.into(), s));
    }
}

fn kota_sozu(t: u64) -> String { trf!("{} sularında kendiliğinden sürer.", crate::icarus::an_yazi(t)) }

fn soru_ozeti(s: &Value) -> String {
    ozet(if s["tur"] == "izin" { tr("İznini bekliyor") } else { dizi(&s["sorular"]).first().map_or("", |q| m(q, "soru")) })
}

fn son_sozu(k: &Value) -> String {
    match k["hata"].as_str() { Some(h) => ozet(&cevir(h)), None if k["tur"] == "yanit" => ozet(&bloklar::yanit_metni(k)), None => String::new() }
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn dal_ozeti_ve_soz() {
        assert_eq!(degisen_ozeti(" src/a.rs | 3 ++-\n b.txt    | 1 +\n 2 files changed, 3 insertions(+)"), "2 dosya değişti: a.rs, b.txt");
        assert_eq!((degisen_ozeti("").as_str(), ozet("\n## **Bitti** `x`\nikinci").as_str()), ("", "Bitti x"));
    }

    #[test]
    fn iki_sohbetin_ayni_numarali_sorusu_karismaz() {
        let mut y = Yonetim::default();
        for id in ["a", "b", "a"] { y.soru_ekle(id, &json!({"id": "r1", "tur": "soru"})) }
        assert_eq!(y.sorular.len(), 2);
        y.sorular.retain(|s| s.1["id"] != *format!("a{SAHIP}r1"));
        assert_eq!(y.sorular[0].0, "b");
    }

    #[test]
    fn sekmeler_ayrilir() {
        let d = Veri::default();
        assert_eq!([json!({}), json!({"yonetim": {}}), json!({"hafiza": true}), json!({"yonetim": {}, "arsiv": true})].map(|s| d.sekmesi(&s)), [0, 1, 2, 0]);
    }
}

#[test]
fn suruklenen_satirin_klasoru_bulunur() {
    let k = |grup: &str, baslik| Sohbet { grup: grup.into(), baslik, ..Default::default() };
    let l = [k("grup:a", true), k("grup:a", false), k("", true), k("", false)];
    // Son satırdan (sıra 3) yukarı: başlık 38, sohbet 34
    assert_eq!([10., -10., -39., -73., -200., 60.].map(|y| klasor_bul(&l, 3, y).to_string()), ["", "", "grup:a", "grup:a", "", ""]);
    assert_eq!(klasor_bul(&l, 1, 40.), "");
}
