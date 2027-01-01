//! Icarus sekmesinin sözleri: soru, selam, tarih ve kayıt grupları (Icarus penceresinden). Buradaki her şey saf işlevdir.
use crate::{Kayit, bloklar::m, dil::{ingilizce, tr}, trf};
use serde_json::Value;
use windows::Win32::{Foundation::SYSTEMTIME, System::{SystemInformation::GetLocalTime, Time::SystemTimeToTzSpecificLocalTime}};

/// Kayıtlar ekranda "Kullanıcı" öznesi olmadan yazılır.
pub fn ozne_at(s: &str) -> String {
    let s = s.replace('`', "");
    let kalan = ["Kullanıcı, ", "Kullanıcının ", "Kullanıcı ", "The user's ", "The user "].iter().find_map(|o| s.strip_prefix(o)).unwrap_or(&s);
    let mut h = kalan.chars();
    match h.next() {
        Some('i') if !ingilizce() => format!("İ{}", h.as_str()),
        Some(c) => c.to_uppercase().chain(h).collect(),
        None => s,
    }
}

/// Sorunun Icarus'un ağzından yazılışı.
pub fn soru_metni(k: &Value) -> String {
    let ne = ozne_at(m(k, "metin"));
    let ne = ne.trim_end_matches('.');
    if k["bekliyor"] == true { trf!("“{}” diye not almak istiyorum. Doğru anlamış mıyım?", ne) }
    else if ne.contains(":\\") { trf!("“{}” diye biliyorum. Hâlâ doğru mu, yoksa o klasör taşındı mı?", ne) }
    else { trf!("“{}” diye biliyorum ama epeydir lafı geçmedi. Hâlâ doğru mu?", ne) }
}

/// Konuşmanın adı; kullanıcınınsa olduğu gibi.
pub fn ad(s: &str) -> &str { if s == "Adsız konuşma" { tr("Adsız konuşma") } else { s } }

pub fn selam() -> &'static str {
    tr(match unsafe { GetLocalTime() }.wHour { 5..12 => "Günaydın", 12..18 => "İyi günler", 18..23 => "İyi akşamlar", _ => "İyi geceler" })
}

/// "31.12", İngilizcede "Dec 31".
pub fn gun_ay(gun: u16, ay: u16) -> String {
    const AY: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    match AY.get((ay as usize).wrapping_sub(1)) { Some(a) if ingilizce() => format!("{a} {gun}"), _ => format!("{gun:02}.{ay:02}") }
}

/// 1970'ten beri milisaniye → bugünse "02:21", değilse "31.12 02:21".
pub fn an_yazi(ms: u64) -> String {
    let n = ms * 10_000 + 116_444_736_000_000_000;
    let f = windows::Win32::Foundation::FILETIME { dwLowDateTime: n as u32, dwHighDateTime: (n >> 32) as u32 };
    let (mut utc, mut t, b) = (SYSTEMTIME::default(), SYSTEMTIME::default(), unsafe { GetLocalTime() });
    unsafe { let _ = windows::Win32::System::Time::FileTimeToSystemTime(&f, &mut utc); let _ = SystemTimeToTzSpecificLocalTime(None, &utc, &mut t); }
    let gun = if (t.wMonth, t.wDay) == (b.wMonth, b.wDay) { String::new() } else { gun_ay(t.wDay, t.wMonth) + " " };
    format!("{gun}{:02}:{:02}", t.wHour, t.wMinute)
}

/// Bugünse saat, değilse gün. Icarus UTC yazar.
pub fn kisa(ts: &str) -> String {
    let s: Vec<u16> = ts.get(..19).unwrap_or_default().split(['-', 'T', ':', ' ']).filter_map(|p| p.parse().ok()).collect();
    let [y, a, g, sa, dk, sn] = s[..] else { return String::new() };
    let utc = SYSTEMTIME { wYear: y, wMonth: a, wDay: g, wHour: sa, wMinute: dk, wSecond: sn, ..Default::default() };
    let (mut t, b) = (SYSTEMTIME::default(), unsafe { GetLocalTime() });
    if unsafe { SystemTimeToTzSpecificLocalTime(None, &utc, &mut t) }.is_err() { return String::new() }
    if (t.wYear, t.wMonth, t.wDay) == (b.wYear, b.wMonth, b.wDay) { format!("{:02}:{:02}", t.wHour, t.wMinute) } else { gun_ay(t.wDay, t.wMonth) }
}

pub fn satir(k: &Value) -> Kayit {
    Kayit { id: m(k, "id").into(), metin: ozne_at(m(k, "metin")).into(), sag: kisa(m(k, "acildi")).into(), tam: m(k, "metin").into(), alinti: m(k, "alinti").into(), konusma: m(k, "konusma").into(), proje: m(k, "proje").into(), ..Default::default() }
}

/// Ana ekrandaki "Kaldığın işler": seni bekleyenler önde, durumu alt satırda yazar. Kısayken son 12 işin ilk 3'ü.
pub fn isler(l: &[Value], hepsi: bool) -> Vec<Kayit> {
    const DURUM: [&str; 4] = ["Seni bekliyor", "Yarım kaldı", "Bitti", "Henüz özetlenmedi"];
    let durum = |k: &Value| k["durum"].as_u64().map_or(3, |d| d.min(3)) as usize;
    let mut l: Vec<&Value> = l.iter().take(if hepsi { l.len() } else { 12 }).collect();
    l.sort_by_key(|k| durum(k));
    if !hepsi { l.truncate(3) }
    l.into_iter().map(|k| {
        let (d, alt) = (tr(DURUM[durum(k)]), m(k, "alt"));
        Kayit { id: m(k, "id").into(), metin: ad(m(k, "ad")).into(), alt: if alt.is_empty() { d.into() } else { slint::format!("{d}: {alt}") }, sag: kisa(m(k, "an")).into(), ..Default::default() }
    }).collect()
}

/// Hafıza sayfası: önce sorular, sonra türüne göre kayıtlar. `tur` ve `proje` boşsa hepsi.
pub fn gruplar(aktif: &[Value], sorular: &[Value], aranan: &str, secili_tur: &str, proje: &str) -> Vec<Kayit> {
    let uyan = |k: &&Value| (aranan.is_empty() || m(k, "metin").to_lowercase().contains(aranan)) && (secili_tur.is_empty() || m(k, "tur") == secili_tur) && (proje.is_empty() || m(k, "proje") == proje);
    let tur = |k: &Value| match m(k, "tur") { "preference" => 1, "instruction" => 2, "fact" => 3, "project" => 4, "decision" => 5, _ => 6 };
    let sorulan = |k: &Value| sorular.iter().any(|s| s["id"] == k["id"]);
    ["Sorularım", "Tercihlerin", "Kuralların", "Senin hakkında", "Projelerin", "Kararların", "Diğer"].iter().enumerate().flat_map(|(i, ad)| {
        let l: Vec<Kayit> = if i == 0 { sorular.iter().filter(uyan).map(satir).collect() } else { aktif.iter().filter(uyan).filter(|k| tur(k) == i && !sorulan(k)).map(satir).collect() };
        (!l.is_empty()).then(|| Kayit { metin: slint::format!("{}  {}", tr(ad), l.len()), baslik: true, ..Default::default() }).into_iter().chain(l)
    }).collect()
}

#[test]
fn isler_durumuna_gore_siralanir() {
    let l: Vec<Value> = (0..14).map(|i| serde_json::json!({"id": i.to_string(), "ad": format!("iş {i}"), "alt": if i == 0 { "" } else { "x" }, "durum": if i == 1 { 0 } else { 2 }})).collect();
    let k = isler(&l, false);
    assert_eq!((k.len(), k[0].metin.as_str(), k[0].alt.as_str(), k[1].metin.as_str(), k[1].alt.as_str()), (3, "iş 1", "Seni bekliyor: x", "iş 0", "Bitti"));
    assert_eq!(isler(&l, true).len(), 14);
}

#[test]
fn kayitlar_gruplanir() {
    use serde_json::json;
    let k = |id: &str, tur: &str, metin: &str| json!({"id": id, "tur": tur, "metin": metin, "bekliyor": id == "s"});
    let (a, s) = ([k("1", "fact", "Kullanıcı ince bir laptop kullanıyor."), k("2", "preference", "Kullanıcı çay sever."), k("3", "fact", "x")], [k("s", "fact", "Kullanıcı kahve sever."), k("3", "fact", "x")]);
    let l = |ara| gruplar(&a, &s, ara, "", "").iter().map(|k| k.metin.to_string()).collect::<Vec<_>>();
    assert_eq!(l(""), ["Sorularım  2", "Kahve sever.", "X", "Tercihlerin  1", "Çay sever.", "Senin hakkında  1", "İnce bir laptop kullanıyor."]);
    assert_eq!(l("sever"), ["Sorularım  1", "Kahve sever.", "Tercihlerin  1", "Çay sever."]);
    assert_eq!((gruplar(&a, &s, "", "preference", "").len(), gruplar(&a, &s, "", "", "yok").len()), (2, 0));
    assert_eq!((soru_metni(&s[0]), ozne_at("Kullanıcıya sorulmalı.")), ("“Kahve sever” diye not almak istiyorum. Doğru anlamış mıyım?".into(), "Kullanıcıya sorulmalı.".into()));
    assert_eq!(kisa("bozuk"), "");
}
