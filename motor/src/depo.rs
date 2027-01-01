//! Sohbetlerin diskteki hâli. Her sohbet bir klasör: `bilgi.json`, `kayit.jsonl`, uzun çıktılar için `cikti\`.
//! Süren yanıt `canli.json`da durur; motor çökerse açılışta kayda geçer.
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
};

pub struct Depo {
    pub ev: PathBuf,
}

/// Kimlikler dosya adı olur: dışarıdan gelen kimlikle klasörden çıkılamasın.
pub fn kimlik_mi(s: &str) -> bool {
    !s.is_empty() && s.len() < 40 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Yarıda kesilirse eski dosya sağlam kalır.
pub fn guvenli_yaz(yol: &Path, v: &Value) -> io::Result<()> {
    let gecici = yol.with_extension("yeni");
    let mut f = fs::File::create(&gecici)?;
    f.write_all(v.to_string().as_bytes())?;
    f.sync_data()?;
    fs::rename(gecici, yol)
}

pub fn json_oku(yol: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(yol).ok()?).ok()
}

impl Depo {
    pub fn klasor(&self, id: &str) -> PathBuf {
        self.ev.join("sohbetler").join(id)
    }

    pub fn hepsi(&self) -> Vec<Value> {
        let Ok(d) = fs::read_dir(self.ev.join("sohbetler")) else { return Vec::new() };
        d.flatten().filter_map(|k| json_oku(&k.path().join("bilgi.json"))).filter(|b| b["id"].as_str().is_some_and(kimlik_mi)).collect()
    }

    pub fn bilgi_yaz(&self, b: &Value) -> io::Result<()> {
        let k = self.klasor(b["id"].as_str().unwrap_or_default());
        fs::create_dir_all(&k)?;
        guvenli_yaz(&k.join("bilgi.json"), b)
    }

    pub fn ekle(&self, id: &str, v: &Value) -> io::Result<()> {
        let mut f = fs::OpenOptions::new().create(true).append(true).open(self.klasor(id).join("kayit.jsonl"))?;
        f.write_all(format!("{v}\n").as_bytes())
    }

    pub fn hepsini_ekle(&self, id: &str, l: &[Value]) -> io::Result<()> {
        let mut f = fs::OpenOptions::new().create(true).append(true).open(self.klasor(id).join("kayit.jsonl"))?;
        f.write_all(l.iter().map(|v| format!("{v}\n")).collect::<String>().as_bytes())
    }

    /// Son `n` kayıt ve öncesinde kaç kayıt kaldığı. `once` verilirse o sıradan öncekiler.
    pub fn oku(&self, id: &str, n: usize, once: Option<usize>) -> (Vec<Value>, usize) {
        let Ok(f) = fs::File::open(self.klasor(id).join("kayit.jsonl")) else { return Default::default() };
        // Yalnız istenen satırlar bellekte tutulur
        let mut son = std::collections::VecDeque::new();
        let mut sayi = 0;
        for s in io::BufReader::new(f).split(b'\n').map_while(Result::ok).take(once.unwrap_or(usize::MAX)) {
            sayi += 1;
            son.push_back(s);
            if son.len() > n { son.pop_front(); }
        }
        let bas = sayi - son.len();
        // Elektrik kesintisinde yarım kalmış satır atlanır
        (son.iter().filter_map(|s| serde_json::from_slice(s).ok()).collect(), bas)
    }

    pub fn canli_yaz(&self, id: &str, v: &Value) {
        let _ = guvenli_yaz(&self.klasor(id).join("canli.json"), v);
    }

    pub fn canli_sil(&self, id: &str) {
        let _ = fs::remove_file(self.klasor(id).join("canli.json"));
    }

    /// Motor kapanırken yarım kalmış yanıtları kayda geçirir.
    pub fn kurtar(&self, id: &str) {
        let yol = self.klasor(id).join("canli.json");
        if let Some(mut v) = json_oku(&yol) {
            v["hata"] = json!("Motor kapandığı için yarım kaldı.");
            for p in v["parcalar"].as_array_mut().into_iter().flatten().filter(|p| p["status"] == "running") {
                p["status"] = "error".into();
            }
            if self.ekle(id, &v).is_ok() { let _ = fs::remove_file(yol); }
        } else if self.oku(id, 1, None).0.first().is_some_and(|k| k["tur"] == "ben") {
            self.yanitsiz(id, "Motor kapandığı için yanıt alınamadı.");
        }
    }

    fn yanitsiz(&self, id: &str, neden: &str) {
        let _ = self.ekle(id, &json!({"tur": "yanit", "parcalar": [], "hata": neden}));
    }

    pub fn sira_yaz(&self, sira: Vec<Value>) {
        let _ = guvenli_yaz(&self.ev.join("sira.json"), &sira.into());
    }

    /// Motor kapanınca sırada kalanlar sohbete yazılır ama kendiliğinden çalıştırılmaz: saatler sonra izinsiz iş başlamasın.
    pub fn sirayi_kurtar(&self) {
        for i in json_oku(&self.ev.join("sira.json")).iter().filter_map(Value::as_array).flatten() {
            let id = i["sohbet"].as_str().unwrap_or_default();
            if !kimlik_mi(id) || !self.klasor(id).is_dir() { continue }
            if self.ekle(id, &json!({"tur": "ben", "metin": i["metin"]})).is_ok() {
                self.yanitsiz(id, "Sırası gelmeden motor kapandı, gönderilmedi.");
            }
        }
        let _ = fs::remove_file(self.ev.join("sira.json"));
    }

    /// Program değiştiyse sohbetlerin, notların ve ayarların kopyası `yedek\<tarih>` içine alınır; son 5 kopya kalır.
    pub fn yedekle(&self, exe: &Path) -> io::Result<()> {
        let b = fs::metadata(exe)?;
        let damga = format!("{} {}", b.len(), b.modified()?.duration_since(std::time::UNIX_EPOCH).map_or(0, |s| s.as_millis()));
        let kok = self.ev.join("yedek");
        if fs::read_to_string(kok.join("surum.txt")).is_ok_and(|s| s == damga) { return Ok(()) }
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        let ad = format!("{}-{:02}-{:02} {:02}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond);
        // Yarıda kesilen kopya tam sanılmasın
        let gecici = kok.join("yarim");
        if gecici.exists() { fs::remove_dir_all(&gecici)? }
        fs::create_dir_all(&gecici)?;
        for k in fs::read_dir(&self.ev)?.flatten() {
            let a = k.file_name();
            if a == "sohbetler" || a == "notlar" || Path::new(&a).extension().is_some_and(|u| u == "json") && a != "baglanti.json" { kopyala(&k.path(), &gecici.join(a))? }
        }
        fs::rename(&gecici, kok.join(&ad))?;
        fs::write(kok.join("surum.txt"), damga)?;
        let mut l: Vec<PathBuf> = fs::read_dir(&kok)?.flatten().map(|k| k.path()).filter(|y| y.join("sohbetler").is_dir()).collect();
        l.sort();
        for y in l.iter().rev().skip(5) { fs::remove_dir_all(y)? }
        Ok(())
    }

    pub fn cikti_yaz(&self, id: &str, ad: &str, metin: &str) -> io::Result<()> {
        let k = self.klasor(id).join("cikti");
        fs::create_dir_all(&k)?;
        fs::write(k.join(ad).with_extension("txt"), metin)
    }

    pub fn cikti(&self, id: &str, ad: &str) -> io::Result<String> {
        fs::read_to_string(self.klasor(id).join("cikti").join(ad).with_extension("txt"))
    }
}

fn kopyala(kaynak: &Path, hedef: &Path) -> io::Result<()> {
    if !kaynak.is_dir() { return fs::copy(kaynak, hedef).map(drop) }
    fs::create_dir_all(hedef)?;
    for k in fs::read_dir(kaynak)? {
        let k = k?;
        kopyala(&k.path(), &hedef.join(k.file_name()))?;
    }
    Ok(())
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn yeni_surum_once_yedek_alir() {
        let ev = std::env::temp_dir().join(format!("sohbet-yedek-{}", std::process::id()));
        let (d, exe) = (Depo { ev: ev.clone() }, ev.join("p.exe"));
        d.bilgi_yaz(&json!({"id": "a1", "ad": "Deneme"})).unwrap();
        d.ekle("a1", &json!({"i": 1})).unwrap();
        let yedekler = || { let mut l: Vec<_> = fs::read_dir(ev.join("yedek")).unwrap().flatten().map(|k| k.path()).filter(|y| y.is_dir()).collect(); l.sort(); l };
        for n in 0..5 { fs::create_dir_all(ev.join(format!("yedek/2020-01-0{n}/sohbetler"))).unwrap() }
        fs::write(&exe, "1").unwrap();
        d.yedekle(&exe).unwrap();
        d.yedekle(&exe).unwrap(); // aynı sürüm yeniden kopyalamaz
        let l = yedekler();
        assert!(l.len() == 5 && l[0].ends_with("2020-01-01"), "{l:?}");
        assert_eq!(fs::read(l[4].join("sohbetler/a1/kayit.jsonl")).unwrap(), fs::read(d.klasor("a1").join("kayit.jsonl")).unwrap());
        fs::remove_dir_all(ev).unwrap();
    }

    #[test]
    fn kayit_sayfali_okunur_ve_yarim_yanit_kurtulur() {
        let ev = std::env::temp_dir().join(format!("sohbet-test-{}", std::process::id()));
        let d = Depo { ev: ev.clone() };
        d.bilgi_yaz(&json!({"id": "a1", "ad": "Deneme"})).unwrap();
        for i in 0..5 { d.ekle("a1", &json!({"i": i})).unwrap() }
        let say = |(v, bas): (Vec<Value>, usize)| (v.iter().map(|x| x["i"].as_i64().unwrap()).collect::<Vec<_>>(), bas);
        assert_eq!(say(d.oku("a1", 2, None)), (vec![3, 4], 3));
        assert_eq!(say(d.oku("a1", 2, Some(3))), (vec![1, 2], 1));
        d.canli_yaz("a1", &json!({"parcalar": [{"status": "running"}]}));
        d.kurtar("a1");
        let (son, _) = d.oku("a1", 1, None);
        assert_eq!(son[0]["parcalar"][0]["status"], "error");
        assert!(!d.klasor("a1").join("canli.json").exists() && d.hepsi().len() == 1);
        assert!(!kimlik_mi("..") && !kimlik_mi("a\\b") && !kimlik_mi("") && kimlik_mi("19af-1"));
        fs::remove_dir_all(ev).unwrap();
    }
}
