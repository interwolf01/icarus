//! Icarus sekmesinin Hafıza sayfası: kayıtlar, konular, eski konuşmalar ve okuma. `uygulama.rs`in parçasıdır.
use super::*;

/// Okurken bir seferde eklenen söz
const SOZ: usize = 40;

struct Okunan {
    ad: String,
    alt: String,
    /// Konu ise tek yazı, konuşma ise sözler; ekranda `bas..son` arası durur
    konu: String,
    sozler: Vec<Value>,
    bas: usize,
    son: usize,
}

#[derive(Default)]
pub(super) struct HafizaSayfasi {
    /// "" kayıtlar, "konu", "eski"
    bolum: String,
    pub(super) tur: String,
    pub(super) proje: String,
    duzenlenen: String,
    konular: Vec<Value>,
    /// Sözü geçen eski konuşmalar ve hangi arama için bulundukları
    bulunan: (String, Vec<Value>),
    okunan: Option<Okunan>,
    geri: Value,
    geri_sayac: Timer,
    ara_sayac: Timer,
}

impl HafizaSayfasi {
    /// Sayfanın başı: süzgeçsiz kayıtlar.
    pub(super) fn basa(&mut self) { (self.bolum, self.tur, self.proje, self.duzenlenen, self.okunan) = Default::default() }
}

/// `[[2026-12-28]] — 1` gibi iç kaynak işaretleri okurken görünmez.
fn isaretsiz(t: &str) -> String {
    let (mut o, mut kalan) = (String::new(), t);
    while let Some((once, sonra)) = kalan.split_once("([[") {
        o += once.trim_end_matches(' ');
        kalan = sonra.split_once(')').map_or("", |x| x.1);
    }
    o + kalan
}

fn duz(s: &str) -> String { s.split_whitespace().collect::<Vec<_>>().join(" ") }

impl Uygulama {
    pub(super) fn hafiza_kur(self: &Rc<Self>, p: &Pencere) {
        let f = |g: fn(&Rc<Uygulama>, SharedString)| { let u = self.clone(); move |x| g(&u, x) };
        p.on_hafiza_bolum_sec(f(|u, b| {
            { let mut d = u.d.borrow_mut(); (d.h.bolum, d.h.okunan, d.h.duzenlenen) = (b.to_string(), None, String::new()); d.secili_kayit.clear() }
            if b == "konu" { u.iste("konular", json!({}), |u, r| match r { Ok(v) => { u.d.borrow_mut().h.konular = dizi(&v).to_vec(); u.icarus_ciz() } Err(h) => u.soyle(&h) }) }
            u.icarus_ciz();
            u.eski_ara();
        }));
        p.on_hafiza_tur_sec(f(|u, t| { u.d.borrow_mut().h.tur = t.into(); u.icarus_ciz() }));
        p.on_hafiza_proje_sec(f(|u, s| { u.d.borrow_mut().h.proje = s.into(); u.icarus_ciz() }));
        p.on_hafiza_duzenle(f(|u, id| { u.d.borrow_mut().h.duzenlenen = id.into(); u.icarus_ciz() }));
        p.on_hafiza_ekle(f(|u, t| u.hafiza_yap(json!({"op": "add", "statement": t.as_str(), "kind": match u.d.borrow().h.tur.as_str() { "" => "fact", t => t }}))));
        p.on_hafiza_arsivle(f(|u, id| {
            // Icarus'un henüz sorduğu bilgi arşivlenmez, reddedilir
            let bekliyor = u.d.borrow().hafiza_sorular.iter().any(|k| k["id"] == id.as_str() && k["bekliyor"] == true);
            u.hafiza_yap(json!({"op": if bekliyor { "reject" } else { "archive" }, "id": id.as_str()}));
        }));
        p.on_hafiza_kaydet({ let u = self.clone(); move |id, t| {
            let ayni = { let d = u.d.borrow(); d.hafiza.iter().chain(&d.hafiza_sorular).any(|k| k["id"] == id.as_str() && m(k, "metin") == duz(&t)) };
            if ayni || t.trim().is_empty() { u.d.borrow_mut().h.duzenlenen.clear(); return u.icarus_ciz() }
            u.hafiza_yap(json!({"op": "edit", "id": id.as_str(), "statement": t.as_str()}));
        } });
        p.on_hafiza_geri_al({ let u = self.clone(); move || {
            let geri = std::mem::take(&mut u.d.borrow_mut().h.geri);
            if let Some(p) = u.p.upgrade() { p.set_hafiza_geri_soz("".into()) }
            if !geri.is_null() { u.iste("hafiza_al", json!({"geri": geri}), Uygulama::hata_goster) }
        } });
        p.on_hafiza_bas(f(|u, id| {
            let konu = u.d.borrow().h.bolum == "konu";
            if konu {
                let mut d = u.d.borrow_mut();
                let Some(k) = d.h.konular.iter().find(|k| k["title"] == id.as_str()) else { return };
                let o = Okunan { ad: m(k, "title").into(), alt: trf!("{} konuşmadan derlendi", k["sessions"]), konu: isaretsiz(m(k, "text")), sozler: Vec::new(), bas: 0, son: 0 };
                d.h.okunan = Some(o);
                drop(d);
                u.icarus_ciz();
            } else { u.eski_oku(&id, "") }
        }));
        p.on_hafiza_oku(f(|u, kayit| {
            let k = { let d = u.d.borrow(); d.hafiza.iter().chain(&d.hafiza_sorular).find(|k| k["id"] == kayit.as_str()).cloned() };
            if let Some(k) = k { u.eski_oku(m(&k, "konusma"), m(&k, "alinti")) }
        }));
        p.on_hafiza_okuma_kapat({ let u = self.clone(); move || { u.d.borrow_mut().h.okunan = None; u.icarus_ciz() } });
        p.on_hafiza_blok({ let u = self.clone(); move |ne, id| match ne.as_str() {
            "once" | "sonra" => {
                if let Some(o) = &mut u.d.borrow_mut().h.okunan { if ne == "once" { o.bas = o.bas.saturating_sub(SOZ) } else { o.son = (o.son + SOZ).min(o.sozler.len()) } }
                u.icarus_ciz();
            }
            _ => u.blok(&ne, &id),
        } });
    }

    fn hafiza_yap(self: &Rc<Self>, islem: Value) {
        let ekleme = islem["op"] == "add";
        self.iste("hafiza_yap", json!({"islem": islem}), move |u, r| match r {
            Ok(v) => {
                let soz = tr(match m(&v, "op") { "add" => "Aklımda", "edit" => "Düzelttim", "reject" => "Kaydetmedim", _ => "Eskiye ayırdım" });
                { let mut d = u.d.borrow_mut(); d.h.geri = v["geri"].clone(); d.h.duzenlenen.clear() }
                let Some(p) = u.p.upgrade() else { return };
                if ekleme { p.set_hafiza_yeni("".into()) }
                p.set_hafiza_geri_var(true);
                p.set_hafiza_geri_soz(slint::format!("{soz}: {}", icarus::ozne_at(m(&v, "metin"))));
                let z = u.p.clone();
                u.d.borrow().h.geri_sayac.start(TimerMode::SingleShot, Duration::from_secs(15), move || if let Some(p) = z.upgrade() { p.set_hafiza_geri_soz("".into()) });
                u.icarus_ciz();
            }
            Err(h) => if let Some(p) = u.p.upgrade() {
                // Kutu bu sayfada olmayabilir: söz listenin altında durur
                u.d.borrow_mut().h.geri = Value::Null;
                p.set_hafiza_geri_var(false);
                p.set_hafiza_geri_soz(h.into());
                let z = u.p.clone();
                u.d.borrow().h.geri_sayac.start(TimerMode::SingleShot, Duration::from_secs(8), move || if let Some(p) = z.upgrade() { p.set_hafiza_geri_soz("".into()) });
            },
        });
    }

    /// Konuşmayı okumak için açar; `soz` verilirse o sözün geçtiği yerden başlar.
    fn eski_oku(self: &Rc<Self>, id: &str, soz: &str) {
        let (ad, alt, soz) = {
            let d = self.d.borrow();
            let k = d.isler.iter().chain(&d.h.bulunan.1).find(|k| k["id"] == id);
            (k.map_or(tr("Eski konuşma"), |k| icarus::ad(m(k, "ad"))).to_string(), k.map_or(String::new(), |k| icarus::kisa(m(k, "an"))), duz(soz).to_lowercase())
        };
        self.iste("eski_oku", json!({"konusma": id}), move |u, r| match r {
            Ok(v) => {
                let sozler = dizi(&v).to_vec();
                let gecer = |k: &Value| k["tur"] == "ben" && duz(m(k, "metin")).to_lowercase().contains(&soz);
                let bas = if soz.is_empty() { 0 } else { sozler.iter().position(gecer).unwrap_or(0) };
                let son = (bas + SOZ).min(sozler.len());
                u.d.borrow_mut().h.okunan = Some(Okunan { ad, alt, konu: String::new(), sozler, bas, son });
                u.icarus_ciz();
            }
            Err(h) => u.soyle(&h),
        });
    }

    /// Kenar çubuğundaki arama değişti: yazma durunca eski konuşmaların içinde de aranır.
    pub(super) fn eski_ara(self: &Rc<Self>) {
        let d = self.d.borrow();
        d.h.ara_sayac.stop();
        if d.h.bolum != "eski" || d.aranan.chars().count() < 3 || d.h.bulunan.0 == d.aranan { return }
        let (z, ara) = (Rc::downgrade(self), d.aranan.clone());
        d.h.ara_sayac.start(TimerMode::SingleShot, Duration::from_millis(450), move || {
            let (Some(u), a) = (z.upgrade(), ara.clone()) else { return };
            u.iste("eski_ara", json!({"ara": ara}), move |u, r| {
                if u.d.borrow().aranan != a { return }
                match r { Ok(v) => { u.d.borrow_mut().h.bulunan = (a, dizi(&v).to_vec()); u.icarus_ciz() } Err(h) => u.soyle(&h) }
            });
        });
    }

    pub(super) fn aranan_degisti(self: &Rc<Self>) { self.d.borrow_mut().h.okunan = None; self.eski_ara() }

    pub(super) fn hafiza_ciz(&self, p: &Pencere) {
        let d = self.d.borrow();
        let h = &d.h;
        p.set_hafiza_bolum(h.bolum.as_str().into());
        p.set_hafiza_tur(h.tur.as_str().into());
        p.set_hafiza_proje(h.proje.as_str().into());
        p.set_hafiza_duzenlenen(h.duzenlenen.as_str().into());
        let mut projeler: Vec<SharedString> = d.hafiza.iter().map(|k| m(k, "proje")).filter(|s| !s.is_empty()).collect::<HashSet<_>>().into_iter().map(Into::into).collect();
        projeler.sort();
        if !projeler.iter().eq(p.get_hafiza_projeler().iter().collect::<Vec<_>>().iter()) { p.set_hafiza_projeler(ModelRc::new(VecModel::from(projeler))) }
        let gecer = |k: &Value, l: &[&str]| d.aranan.is_empty() || l.iter().any(|a| m(k, a).to_lowercase().contains(&d.aranan));
        let baslik = |ad: &str| Kayit { metin: ad.into(), baslik: true, ..Default::default() };
        let l: Vec<Kayit> = match h.bolum.as_str() {
            "konu" => h.konular.iter().filter(|k| gecer(k, &["title", "text"])).map(|k| {
                let t = isaretsiz(m(k, "text"));
                let ilk = t.lines().find_map(|s| s.trim().strip_prefix("- ")).unwrap_or_default().replace("**", "").replace('`', "");
                let gun: Vec<&str> = m(k, "updated").split('-').collect();
                Kayit { id: m(k, "title").into(), metin: m(k, "title").into(), alt: ilk.into(), sag: if let [_, a, g] = gun[..] { icarus::gun_ay(g.parse().unwrap_or(0), a.parse().unwrap_or(0)).into() } else { "".into() }, ..Default::default() }
            }).collect(),
            "eski" => {
                let satir = |k: &Value| Kayit { id: m(k, "id").into(), metin: m(k, "ad").into(), alt: m(k, "alt").into(), sag: icarus::kisa(m(k, "an")).into(), ..Default::default() };
                let adinda: Vec<Kayit> = d.isler.iter().filter(|k| gecer(k, &["ad", "alt"])).map(satir).collect();
                if d.aranan.is_empty() { adinda } else {
                    let icinde: Vec<Kayit> = h.bulunan.1.iter().filter(|k| h.bulunan.0 == d.aranan && !adinda.iter().any(|a| a.id == m(k, "id"))).map(satir).collect();
                    let grup = |ad: &str, l: Vec<Kayit>| (!l.is_empty()).then(|| baslik(&format!("{}  {}", tr(ad), l.len()))).into_iter().chain(l);
                    grup("Adında ya da özetinde geçenler", adinda).chain(grup("Konuşma içinde geçenler", icinde)).collect()
                }
            }
            _ => {
                let mut l = icarus::gruplar(&d.hafiza, &d.hafiza_sorular, &d.aranan, &h.tur, &h.proje);
                for k in l.iter_mut().filter(|k| !k.konusma.is_empty()) {
                    k.konusma_ad = d.isler.iter().find(|i| i["id"] == k.konusma.as_str()).map_or(tr("Konuşmayı oku"), |i| icarus::ad(m(i, "ad"))).into();
                }
                l
            }
        };
        if !p.get_kayitlar().iter().eq(l.iter().cloned()) { p.set_kayitlar(ModelRc::new(VecModel::from(l))) }
        let Some(o) = &h.okunan else { p.set_hafiza_okunan_ad("".into()); return p.set_hafiza_okunan(ModelRc::default()) };
        let mut b = if o.konu.is_empty() { Vec::new() } else { yazi::bloklar(&o.konu) };
        if o.bas > 0 { b.push(yazi::blok("once", "")) }
        // Süre ve "Kopyala" satırı açık sohbete aittir, burada olmaz
        for (i, k) in o.sozler[o.bas..o.son].iter().enumerate() { b.extend(bloklar::kayit(k, i, &Acik::default()).into_iter().filter(|b| b.tur != "alt")) }
        if o.son < o.sozler.len() { b.push(yazi::blok("sonra", "")) }
        if b.is_empty() { b.push(yazi::blok("not", tr("Bu konuşmanın sözleri saklanmamış."))) }
        p.set_hafiza_okunan_alt(o.alt.as_str().into());
        p.set_hafiza_okunan(ModelRc::new(VecModel::from(b)));
        p.set_hafiza_okunan_ad(o.ad.as_str().into());
    }
}

#[test]
fn kaynak_isaretleri_gizlenir() {
    assert_eq!(isaretsiz("- a. ([[2026-12-28]] — 1)\n- b ([[x]]; [[y]])."), "- a.\n- b.");
    assert_eq!(isaretsiz("a (b) [c]"), "a (b) [c]");
}
