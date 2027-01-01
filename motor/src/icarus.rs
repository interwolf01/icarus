//! Icarus'ta "Devam edilecekler"e ayrılmış konuşmalar. Yalnız bu bilgisayardaki Icarus'a sorulur; kapalıysa liste boştur.
use crate::saglayici::iso_ms;
use serde_json::{Value, json};
use std::{io::{Read, Write}, net::TcpStream, os::windows::process::CommandExt, path::{Path, PathBuf}, process::Command, sync::Mutex, time::{Duration, Instant}};

/// Denemede gerçek Icarus'a dokunulmaz: `ICARUS_HOME` ayrıca verilmelidir.
pub fn ev() -> Option<PathBuf> {
    match std::env::var_os("ICARUS_HOME").filter(|e| !e.is_empty()) {
        Some(e) => Some(e.into()),
        None if std::env::var_os("SOHBET_DENEME").is_some() => None,
        None => Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join(r"Documents\SecondBrain")),
    }
}

/// Hafıza motoru kapalıysa zamanlanmış görevini, o yoksa kendisini başlatır, açılmasını bekler. Açılmıyorsa dakikada birden çok denenmez.
fn uyandir(kapi: u16) {
    static SON: Mutex<Option<Instant>> = Mutex::new(None);
    if std::env::var_os("ICARUS_HOME").is_some_and(|e| !e.is_empty()) || std::env::var_os("SOHBET_DENEME").is_some() { return }
    let mut son = SON.lock().unwrap_or_else(|z| z.into_inner());
    let acik = || TcpStream::connect_timeout(&([127, 0, 0, 1], kapi).into(), Duration::from_millis(500)).is_ok();
    if son.is_some_and(|s| s.elapsed().as_secs() < 60) || acik() { return }
    *son = Some(Instant::now());
    let gorev = Command::new("schtasks").args(["/run", "/tn", "Icarus Motoru"]).creation_flags(0x0800_0000).output().is_ok_and(|c| c.status.success());
    // Görev kurulmamışsa doğrudan açılır
    if !gorev && !ev().is_some_and(|e| Command::new("pythonw.exe").args(["-m", "icarus", "serve"]).current_dir(e).creation_flags(0x0800_0000).spawn().is_ok()) { return }
    for _ in 0..30 { if acik() { return } std::thread::sleep(Duration::from_millis(500)) }
}

pub fn iste(yol: &str, govde: Option<Value>) -> Result<Value, String> {
    let ev = ev().ok_or("Icarus yok.")?;
    let ayar = std::fs::read_to_string(ev.join("icarus.config.json")).unwrap_or_default();
    if !ev.join(r"icarus\__init__.py").exists() && ayar.is_empty() { return Err("Hafıza (Icarus) kurulu değil. Uygulamanın klasöründeki ICARUS-KUR.md dosyasını bir sohbete ekle, \"bunu kur\" de.".into()) }
    let kapi = serde_json::from_str::<Value>(ayar.trim_start_matches('\u{feff}')).ok().and_then(|v| v["web"]["port"].as_u64()).unwrap_or(8765) as u16;
    let mut istek = format!("{} {yol} HTTP/1.0\r\nHost: 127.0.0.1\r\n", if govde.is_some() { "POST" } else { "GET" });
    if let Some(g) = govde.map(|g| g.to_string()) {
        let jeton = std::fs::read_to_string(ev.join(r"data\web-token")).unwrap_or_default();
        istek += &format!("X-Icarus-Token: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{g}", jeton.trim(), g.len());
    } else { istek += "\r\n" }
    let mut yanit = Vec::new();
    let oku = |y: &mut Vec<u8>| -> std::io::Result<()> {
        let baglan = || TcpStream::connect_timeout(&([127, 0, 0, 1], kapi).into(), Duration::from_secs(2));
        let mut s = baglan().or_else(|_| { uyandir(kapi); baglan() })?;
        // Kayıt değişince Icarus arama dizinini de yeniler
        s.set_read_timeout(Some(Duration::from_secs(if istek.starts_with("POST") { 60 } else { 8 })))?;
        s.write_all(istek.as_bytes())?;
        s.read_to_end(y).map(drop)
    };
    oku(&mut yanit).map_err(|_| "Icarus yanıt vermiyor.")?;
    let n = yanit.windows(4).position(|p| p == b"\r\n\r\n").ok_or("Icarus yanıt vermiyor.")?;
    if yanit.split(|b| *b == b' ').nth(1) != Some(b"200") { return Err("Icarus isteği kabul etmedi.".into()) }
    serde_json::from_slice(&yanit[n + 4..]).map_err(|_| "Icarus'un yanıtı okunamadı.".into())
}

/// Bütün konuşmalar, en yeni önce: `{id, ad, son, saglayici, klasor, sonra, an, durum, alt}`. Şu an süren ve alt ajanlara ait olanlar girmez.
pub fn konusmalar() -> Result<Vec<Value>, String> {
    let l = iste("/api/sessions?limit=5000", None)?;
    Ok(l.as_array().into_iter().flatten().filter(|o| o["active"] != true && o["parent"].is_null() && o["id"].is_string() && !o["client"].as_str().unwrap_or_default().ends_with("-agent")).map(|o| {
        let ozet = o["summary"].as_str().unwrap_or_default();
        let (durum, acik) = is_durumu(ozet);
        json!({"id": o["id"], "ad": ad(o["title"].as_str().unwrap_or_default()), "son": iso_ms(o["last_at"].as_str().unwrap_or_default()).unwrap_or(0), "saglayici": o["client"], "klasor": o["cwd"],
               "sonra": o["later"] == true, "an": o["last_at"], "durum": durum, "alt": if acik.is_empty() { ozet_basi(ozet) } else { acik }.chars().take(220).collect::<String>()})
    }).collect())
}

/// Resimle başlayan konuşmaların adında aracın işareti kalıyor.
fn ad(baslik: &str) -> String {
    let mut ad = baslik.to_string();
    while let Some((bas, son)) = ad.split_once("[Image #").and_then(|(b, s)| Some((b, s.split_once(']')?.1))) { ad = format!("{bas}{}", son.trim_start()) }
    match ad.trim() { "" => "Adsız konuşma".into(), a => a.into() }
}

/// Özetin başlık satırından sonraki ilk cümlesi.
fn ozet_basi(ozet: &str) -> String {
    if ozet.starts_with('<') { return String::new() } // araçların kendi iç özeti
    ozet.lines().map(str::trim).find(|s| !s.is_empty() && !s.starts_with("**") && !s.starts_with('#')).unwrap_or_default().into()
}

/// Özetin "Açık kalanlar" bölümünden işin durumu (0 seni bekliyor, 1 yarım, 2 bitti, 3 özetlenmedi) ve açık madde. Icarus penceresindeki `is_durumu` ile aynı kalmalı.
fn is_durumu(ozet: &str) -> (u8, String) {
    let bolum = |s: &str, ad: &str| s.trim().trim_matches(['*', '#', ' ']).starts_with(ad);
    let mut satirlar = ozet.lines();
    if !satirlar.any(|s| bolum(s, "Açık kalanlar")) { return (if ozet.lines().any(|s| bolum(s, "Yapılanlar")) { 2 } else { 3 }, String::new()) }
    let maddeler: Vec<String> = satirlar.map(str::trim).skip_while(|s| s.is_empty()).map_while(|s| s.strip_prefix("- ").or_else(|| s.strip_prefix("* ")))
        .map(|s| s.replace("**", "").replace('`', "")).filter(|s| !s.to_lowercase().starts_with("yok")).collect();
    let bekleyen = maddeler.iter().find(|s| { let s = s.to_lowercase(); ["onay", "karar ver", "kullanıcı"].iter().any(|k| s.contains(k)) });
    match (bekleyen, maddeler.first()) { (Some(s), _) => (0, s.clone()), (None, Some(s)) => (1, s.clone()), (None, None) => (2, String::new()) }
}

/// Konuşmanın sözleri, kayıt biçiminde. Art arda gelen asistan sözleri tek yanıt olur.
pub fn kayitlar(id: &str) -> Result<Vec<Value>, String> {
    Ok(kayda(&iste(&format!("/api/session?id={}", adres(id)), None)?))
}

fn adres(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() || b == b'-' { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }

/// Sözü geçen konuşmalar, en yakını önce: `[{id, ad, alt, an}]`. `alt` bulunan yerin sözü.
pub fn ara(s: &str) -> Result<Value, String> {
    let v = iste(&format!("/api/search?q={}", adres(s)), None)?;
    let mut l: Vec<Value> = Vec::new();
    for (k, soz, an) in v["turns"].as_array().into_iter().flatten().map(|k| (k, "snippet", "ts")).chain(v["sessions"].as_array().into_iter().flatten().map(|k| (k, "summary", "last_at"))) {
        if l.iter().any(|x| x["id"] == k["session_id"]) { continue }
        let alt = k[soz].as_str().unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ").replace("**", "");
        l.push(json!({"id": k["session_id"], "ad": ad(k["title"].as_str().unwrap_or_default()), "alt": alt, "an": k[an]}));
    }
    Ok(l.into())
}

fn kayda(sozler: &Value) -> Vec<Value> {
    let mut l: Vec<Value> = Vec::new();
    for s in sozler.as_array().into_iter().flatten() {
        let Some(t) = s["text"].as_str().filter(|t| !t.trim().is_empty()) else { continue };
        if s["role"] == "user" { l.push(json!({"tur": "ben", "metin": t})); continue }
        let parca = json!({"kind": "text", "text": t});
        match l.last_mut().filter(|k| k["tur"] == "yanit").and_then(|k| k["parcalar"].as_array_mut()) {
            Some(p) => p.push(parca),
            None => l.push(json!({"tur": "yanit", "parcalar": [parca]})),
        }
    }
    // Son sözü yanıtsız kalmış kayıt, motor açılırken "yarım kaldı" sayılmasın
    if l.last().is_some_and(|k| k["tur"] == "ben") { l.push(json!({"tur": "yanit", "parcalar": []})) }
    l
}

/// Yeniden ele alındı ya da listeden çıkarıldı: Icarus da bekletmesin.
pub fn birak(id: &str) -> Result<(), String> {
    iste("/api/session", Some(json!({"id": id, "action": "later", "later": false}))).map(drop)
}

/// Windows, kullanıcı klasörü ya da sürücü kökü proje değildir: orada iş açılmaz.
pub fn proje(k: &str) -> Option<&str> {
    let y = Path::new(k);
    let ayni = |d: &str| std::env::var(d).is_ok_and(|e| Path::new(&e.to_lowercase()) == Path::new(&k.to_lowercase()));
    let windows = std::env::var("SystemRoot").is_ok_and(|w| Path::new(&k.to_lowercase()).starts_with(w.to_lowercase()));
    (y.is_absolute() && y.parent().is_some() && !windows && !ayni("USERPROFILE") && y.is_dir()).then_some(k)
}

/// Son sözü "sonra devam ederiz", "devam etmek üzere arşivle" gibi olan sohbet beklemeye alınır (Icarus'un `put_aside` kuralı).
pub fn sonraya(metin: &str) -> bool {
    if metin.chars().count() > 200 || metin.contains('?') { return false }
    let duz: String = metin.to_lowercase().chars().filter(|c| *c != '\u{307}').map(|c| match c { 'ş' => 's', 'ı' => 'i', 'ğ' => 'g', 'ü' => 'u', 'ö' => 'o', 'ç' => 'c', c => c }).collect();
    let k: Vec<&str> = duz.split(|c: char| !c.is_alphanumeric()).filter(|k| !k.is_empty()).collect();
    k.iter().any(|k| ["arsiv", "sonra", "yarin", "aksam", "sabah", "haftaya"].iter().any(|b| k.starts_with(b)))
        && k.windows(2).any(|c| c[0] == "devam" && (c[1].starts_with("ed") || c[1].starts_with("et")))
}

#[test]
fn isin_durumu_ozetten_okunur() {
    assert_eq!(is_durumu("Kararlar:\n- a\nAçık kalanlar:\n- Test edilecek.\n- Silmeye karar verilmesi."), (0, "Silmeye karar verilmesi.".into()));
    assert_eq!(is_durumu("**Açık kalanlar:**\n\n- `x` denenecek."), (1, "x denenecek.".into()));
    assert_eq!([is_durumu("Yapılanlar:\n- b\nAçık kalanlar:\n- Yok.").0, is_durumu("Yapılanlar:\n- b").0, is_durumu("").0], [2, 2, 3]);
    assert_eq!((ozet_basi("**Ad**\n\nİlk cümle.\n- b"), ozet_basi("<x>")), ("İlk cümle.".into(), String::new()));
    assert_eq!((ad("[Image #1] [Image #2] simgeyi düzelt"), ad(" ")), ("simgeyi düzelt".into(), "Adsız konuşma".into()));
}

#[test]
fn icarus_bilgisi_cevrilir() {
    let k = kayda(&json!([{"role": "user", "text": "a"}, {"role": "assistant", "text": "b"}, {"role": "assistant", "text": " "}, {"role": "assistant", "text": "c"}, {"role": "user", "text": "d"}]));
    assert_eq!(k.len(), 4);
    assert_eq!(k[1]["parcalar"].as_array().unwrap().len(), 2);
    for m in ["Bu sohbeti sonra devam etmek üzere ARŞİVLE", "yarın devam ederiz"] { assert!(sonraya(m), "{m}") }
    for m in ["devam et", "sonra devam edelim mi?", "sonra bakarız", &format!("sonra devam ederiz {}", "a".repeat(200))] { assert!(!sonraya(m), "{m}") }
    assert_eq!((proje(r"C:\Windows\System32"), proje(r"C:\"), proje("yok"), proje(&std::env::var("USERPROFILE").unwrap())), (None, None, None, None));
    assert!(proje(env!("CARGO_MANIFEST_DIR")).is_some());
}
