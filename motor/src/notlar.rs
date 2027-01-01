//! Kullanıcının notları: her biri `notlar\<kimlik>.md`. Yapay zekâya gönderilmez.
use crate::depo::kimlik_mi;
use serde_json::{Value, json};
use std::{fs, io::Write, path::{Path, PathBuf}, time::UNIX_EPOCH};

fn yol(ev: &Path, id: &str) -> Result<PathBuf, String> {
    if kimlik_mi(id) { Ok(ev.join("notlar").join(format!("{id}.md"))) } else { Err("Not bulunamadı.".into()) }
}

/// En son yazılan önce.
pub fn hepsi(ev: &Path) -> Result<Value, String> {
    let d = match fs::read_dir(ev.join("notlar")) {
        Ok(d) => d,
        Err(h) if h.kind() == std::io::ErrorKind::NotFound => return Ok(json!([])),
        Err(h) => return Err(format!("Notlar okunamadı: {h}")),
    };
    let mut l = Vec::new();
    for y in d.flatten().map(|d| d.path()).filter(|y| y.extension().is_some_and(|u| u == "md")) {
        let Some(id) = y.file_stem().and_then(|a| a.to_str()).filter(|a| kimlik_mi(a)) else { continue };
        let metin = fs::read(&y).map_err(|h| format!("Not okunamadı: {h}"))?;
        let son = y.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |s| s.as_millis() as u64);
        l.push(json!({"id": id, "metin": String::from_utf8_lossy(&metin), "son": son}));
    }
    l.sort_by_key(|n| std::cmp::Reverse(n["son"].as_u64()));
    Ok(l.into())
}

/// Yarıda kesilirse eski hâli sağlam kalır.
pub fn yaz(ev: &Path, id: &str, metin: &str) -> Result<Value, String> {
    let y = yol(ev, id)?;
    let gecici = y.with_extension("yeni");
    let yaz = || {
        fs::create_dir_all(ev.join("notlar"))?;
        let mut f = fs::File::create(&gecici)?;
        f.write_all(metin.as_bytes())?;
        f.sync_data()?;
        fs::rename(&gecici, &y)
    };
    yaz().map(|()| true.into()).map_err(|h| format!("Not kaydedilemedi: {h}"))
}

/// Dosya ve klasörleri tek seferde Geri Dönüşüm Kutusu'na yollar; denemede doğrudan siler. İlki gitmediyse false.
pub fn cope(yollar: &[PathBuf]) -> bool {
    use windows::{Win32::UI::Shell::{FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, SHFILEOPSTRUCTW, SHFileOperationW}, core::PCWSTR};
    if std::env::var_os("SOHBET_DENEME").is_some() {
        for y in yollar { let _ = if y.is_dir() { fs::remove_dir_all(y) } else { fs::remove_file(y) }; }
    } else {
        let ad: Vec<u16> = yollar.iter().flat_map(|y| y.to_string_lossy().encode_utf16().chain([0]).collect::<Vec<_>>()).chain([0]).collect();
        let mut i = SHFILEOPSTRUCTW { wFunc: FO_DELETE, pFrom: PCWSTR(ad.as_ptr()), fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT).0 as u16, ..Default::default() };
        unsafe { SHFileOperationW(&mut i) };
    }
    yollar.first().is_some_and(|y| !y.exists())
}

/// Geri Dönüşüm Kutusu'na gider.
pub fn sil(ev: &Path, id: &str) -> Result<Value, String> {
    let y = yol(ev, id)?;
    if !y.is_file() { return Err("Not bulunamadı.".into()) }
    if !cope(&[y]) { return Err("Not silinemedi.".into()) }
    Ok(true.into())
}

/// Geri Dönüşüm Kutusu'na küçük bir dosya bırakır: `cargo test cope_gider -- --ignored`
#[test]
#[ignore]
fn silinen_not_cope_gider() {
    let ev = std::env::temp_dir().join(format!("sohbet-not-{}", std::process::id()));
    yaz(&ev, "deneme-g1", "Sohbet denemesi").unwrap();
    sil(&ev, "deneme-g1").unwrap();
    assert_eq!(hepsi(&ev).unwrap(), json!([]));
    fs::remove_dir_all(ev).unwrap();
}

/// Sohbet silmedeki gibi birden çok klasör birlikte gider: `cargo test klasorler_cope -- --ignored`
#[test]
#[ignore]
fn klasorler_cope_gider() {
    let ev = std::env::temp_dir().join(format!("sohbet-cope-{}", std::process::id()));
    let l = ["bir ğ", "iki"].map(|a| ev.join(a));
    for k in &l { fs::create_dir_all(k).unwrap(); fs::write(k.join("a.txt"), "Sohbet denemesi").unwrap(); }
    assert!(cope(&l) && !l[1].exists() && !cope(&[]));
    fs::remove_dir_all(ev).unwrap();
}
