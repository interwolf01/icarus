//! Arayüzün dili: Icarus sekmesindeki "Dil" satırından seçilir, yeni kurulumda İngilizce. Sözlük `ceviri/en/LC_MESSAGES/sohbet-arayuz.po`;
//! Slint yazıları (`@tr`) da oradan gelir. Kullanıcının ve yapay zekânın sözleri çevrilmez.
use crate::motor::ev;
use std::{borrow::Cow, collections::HashMap, path::Path, sync::{LazyLock, atomic::{AtomicBool, Ordering::Relaxed}}};

const PO: &str = include_str!("../ceviri/en/LC_MESSAGES/sohbet-arayuz.po");

static INGILIZCE: AtomicBool = AtomicBool::new(false);

/// Seçilen dil; ilk açılışta İngilizce. Dil seçimi yokken (0.2.6 ve öncesi) kullanan Türkçesini korur.
/// İlk karar da yazılır: yoksa yeni kullanıcı ikinci açılışta eski sanılırdı.
pub fn baslat() {
    let dosya = ev().join("dil.txt");
    let kayitli = std::env::var("SOHBET_DIL").ok().or_else(|| std::fs::read_to_string(&dosya).ok());
    let ing = match kayitli.as_deref().map(str::trim) {
        Some("en") => true,
        Some("tr") => false,
        _ => {
            let ing = ilk_dil_ingilizce(&ev());
            let _ = std::fs::create_dir_all(ev()).and_then(|_| std::fs::write(&dosya, if ing { "en" } else { "tr" }));
            ing
        }
    };
    INGILIZCE.store(ing, Relaxed);
}

fn ilk_dil_ingilizce(ev: &Path) -> bool {
    !ev.join("ayarlar.json").is_file() && std::fs::read_dir(ev.join("sohbetler")).map_or(true, |mut d| d.next().is_none())
}

/// Öteki dile geçer ve hatırlar.
pub fn degistir() -> std::io::Result<()> {
    std::fs::write(ev().join("dil.txt"), if ingilizce() { "tr" } else { "en" })?;
    INGILIZCE.fetch_xor(true, Relaxed);
    Ok(())
}

/// Slint yazıları da aynı dile geçsin; pencere kurulduktan sonra çağrılır.
pub fn slint_dili() { slint::select_bundled_translation(if ingilizce() { "en" } else { "" }).expect("çeviri derlenmemiş") }

static SOZLUK: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| oku(PO));

/// İçinde değer olan kalıplar, en belirgini önce
static KALIPLAR: LazyLock<Vec<(&'static str, &'static str)>> = LazyLock::new(|| {
    let mut l: Vec<_> = SOZLUK.iter().filter(|(k, _)| k.contains("{}") && harf(k) >= 5).map(|(a, b)| (*a, *b)).collect();
    l.sort_by_key(|(k, _)| (std::cmp::Reverse(harf(k)), *k));
    l
});

fn harf(s: &str) -> usize { s.chars().filter(|c| c.is_alphabetic()).count() }

fn oku(po: &'static str) -> HashMap<&'static str, &'static str> {
    let ac = |s: &'static str| -> &'static str {
        let s = s.trim_end().trim_end_matches('"');
        if s.contains('\\') { Box::leak(s.replace("\\n", "\n").replace("\\\"", "\"").into_boxed_str()) } else { s }
    };
    let mut l = po.lines();
    let mut o = HashMap::new();
    while let Some(s) = l.next() {
        if let (Some(a), Some(b)) = (s.strip_prefix("msgid \""), s.starts_with("msgid \"").then(|| l.next()).flatten().and_then(|b| b.strip_prefix("msgstr \""))) { o.insert(ac(a), ac(b)); }
    }
    o.remove("");
    o
}

pub fn ingilizce() -> bool { INGILIZCE.load(Relaxed) }

/// Programın kendi yazısı.
pub fn tr(s: &str) -> &str {
    if ingilizce() { SOZLUK.get(s).copied().unwrap_or(s) } else { s }
}

/// `{}` yerlerine sırayla değerleri, `{tekil|çoğul}` yerine önündeki sayıya uyanı koyar.
pub fn doldur(kalip: &str, degerler: &[String]) -> String {
    let (mut o, mut kalan, mut sira, mut son) = (String::new(), kalip, degerler.iter(), "");
    while let Some((bas, (ic, devam))) = kalan.split_once('{').and_then(|(b, d)| Some((b, d.split_once('}')?))) {
        o.push_str(bas);
        match ic.split_once('|') {
            Some((tek, cok)) => o.push_str(if son == "1" { tek } else { cok }),
            None => { son = sira.next().map_or("", String::as_str); o.push_str(son) }
        }
        kalan = devam;
    }
    o + kalan
}

/// Değerli yazı: `trf!("{} dosya", n)`.
#[macro_export]
macro_rules! trf {
    ($k:literal $(, $a:expr)* $(,)?) => { $crate::dil::doldur($crate::dil::tr($k), &[$($a.to_string()),*]) };
}

/// Motordan hazır gelen yazı: önce aynısı, yoksa uyan kalıp. Sözlükte yoksa olduğu gibi kalır.
pub fn cevir(s: &str) -> Cow<'_, str> { if ingilizce() { bul(s) } else { s.into() } }

fn bul(s: &str) -> Cow<'_, str> {
    if let Some(c) = SOZLUK.get(s) { return (*c).into() }
    for (k, c) in KALIPLAR.iter() {
        if let Some(d) = ayir(k, s) { return doldur(c, &d.into_iter().map(|x| bul(x).into_owned()).collect::<Vec<_>>()).into() }
    }
    s.into()
}

/// `s` bu kalıpla yazıldıysa değerleri.
fn ayir<'a>(kalip: &str, s: &'a str) -> Option<Vec<&'a str>> {
    let mut p = kalip.split("{}");
    let mut kalan = s.strip_prefix(p.next()?)?;
    let p: Vec<&str> = p.collect();
    let (son, orta) = p.split_last()?;
    let mut o = Vec::new();
    for x in orta { let (d, k) = kalan.split_once(x)?; o.push(d); kalan = k }
    o.push(kalan.strip_suffix(son)?);
    Some(o)
}

#[cfg(test)]
mod testler {
    use super::*;

    /// Kaynakta çevrilen her yazının İngilizcesi olmalı.
    #[test]
    fn ceviri_eksiksiz() {
        let kok = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut eksik = Vec::new();
        let mut dosyalar: Vec<_> = std::fs::read_dir(kok.join("src")).unwrap().map(|e| e.unwrap().path()).filter(|y| !y.ends_with("dil.rs")).collect();
        dosyalar.push(kok.join("ui/sohbet.slint"));
        for y in dosyalar {
            let t = std::fs::read_to_string(&y).unwrap();
            for bas in ["tr(\"", "trf!(\""] {
                for p in t.split(bas).skip(1) {
                    let mut son = 0;
                    for (i, c) in p.char_indices() { if c == '"' && !p[..i].ends_with('\\') { son = i; break } }
                    let k = p[..son].replace("\\n", "\n").replace("\\\"", "\"");
                    if !SOZLUK.contains_key(k.as_str()) { eksik.push(k) }
                }
            }
        }
        assert!(eksik.is_empty(), "{eksik:#?}");
        for (a, b) in SOZLUK.iter() {
            assert_eq!(a.matches("{}").count(), b.matches("{}").count(), "{a}");
            assert!(!b.is_empty() && !b.contains(['ğ', 'ş', 'ı', 'İ', 'ç', 'ö', 'ü']), "{b}");
        }
    }

    #[test]
    fn yeni_kurulum_ingilizce_eski_turkce() {
        let ev = std::env::temp_dir().join(format!("sohbet-dil-{}", std::process::id()));
        assert!(ilk_dil_ingilizce(&ev));
        std::fs::create_dir_all(ev.join("sohbetler")).unwrap();
        assert!(ilk_dil_ingilizce(&ev));
        std::fs::create_dir(ev.join("sohbetler/a")).unwrap();
        assert!(!ilk_dil_ingilizce(&ev));
        std::fs::remove_dir_all(&ev).unwrap();
    }

    #[test]
    fn degerler_yerine_oturur() {
        assert_eq!((doldur("read {} {file|files}", &["1".into()]), doldur("read {} {file|files}", &["3".into()])), ("read 1 file".into(), "read 3 files".into()));
        assert_eq!(bul("Kopya noktası alınamadı. Diskte yer az."), "Could not create a restore point. Low disk space.");
        assert_eq!(bul("yanıtı bitti. Hata: Claude yanıt vermedi. Değişen dosya: 2. Son sözü:\nHazır."), "finished. Error: Claude did not answer. Files changed: 2. Last message:\nHazır.");
        assert_eq!((bul("Varsayılan (Opus 5.6)"), bul("usage limit")), ("Default (Opus 5.6)".into(), "usage limit".into()));
    }
}
