//! Kopya noktaları: yapay zekâ çalışmadan önce ve sonra klasörün hâli ayrı bir gizli git deposunda saklanır.
//! Kullanıcının kendi `.git`ine dokunulmaz; klasör git kullanmasa da olur. `.gitignore`daki dosyalar korunmaz.
use crate::surec::{self, Kume};
use serde_json::{Value, json};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
    time::Duration,
};

const EN_BUYUK_DOSYA: u64 = 20 << 20;
const EN_COK_DOSYA: usize = 30_000;
const EN_COK_TOPLAM: u64 = 1 << 30;
const EN_AZ_BOS_YER: u64 = 2 << 30;
const SAKLANAN: usize = 200;
const YAMA_SINIRI: usize = 2 << 20;

pub struct Golge {
    git: PathBuf,
    dizin: PathBuf,
    agac: PathBuf,
}

/// Karşılaştırma için: gerçek yol, küçük harf.
pub fn yol_anahtari(k: &Path) -> PathBuf {
    PathBuf::from(fs::canonicalize(k).unwrap_or(k.into()).to_string_lossy().to_lowercase())
}

/// Biri ötekinin içindeyse iki iş aynı dosyaya yazabilir.
pub fn cakisir(a: &Path, b: &Path) -> bool {
    a.starts_with(b) || b.starts_with(a)
}

fn bos_yer(k: &Path) -> u64 {
    use windows::{Win32::Storage::FileSystem::GetDiskFreeSpaceExW, core::HSTRING};
    let mut n = 0;
    let _ = unsafe { GetDiskFreeSpaceExW(&HSTRING::from(k), Some(&mut n), None, None) };
    n
}

impl Golge {
    pub fn ac(ev: &Path, klasor: &Path) -> Result<Self, String> {
        let git = crate::saglayici::yolda("git.exe").ok_or("Git kurulu değil.")?;
        let anahtar = yol_anahtari(klasor);
        let kullanici = std::env::var_os("USERPROFILE").map(|k| yol_anahtari(Path::new(&k)));
        if anahtar.parent().is_none() || kullanici.is_some_and(|k| k.starts_with(&anahtar)) || yol_anahtari(ev).starts_with(&anahtar) {
            return Err("Klasör çok geniş, bir proje klasörü seç.".into());
        }
        // FNV-1a: ad sürümden sürüme değişmemeli, standart kitaplığın özeti bunu garanti etmez
        let ozet = anahtar.to_string_lossy().bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
        let g = Golge { git, dizin: ev.join("golge").join(format!("{ozet:016x}")), agac: klasor.into() };
        fs::create_dir_all(&g.dizin).map_err(|h| h.to_string())?;
        if bos_yer(&g.dizin) < EN_AZ_BOS_YER { return Err("Diskte yer az.".into()) }
        if !g.dizin.join("HEAD").is_file() {
            fs::write(g.dizin.join("bos"), "").map_err(|h| h.to_string())?;
            g.git(&["init", "-q"], String::new())?;
        }
        let bilgi = g.dizin.join("info");
        let _ = fs::create_dir_all(&bilgi);
        // Satır sonu ve süzgeç yok: dosya bayt bayt aynı geri gelsin. Bu dosya klasördeki .gitattributes'tan üstündür.
        fs::write(bilgi.join("attributes"), "* -text -filter -ident -working-tree-encoding\n").map_err(|h| h.to_string())?;
        fs::write(bilgi.join("exclude"), "node_modules/\ntarget/\n.venv/\nvenv/\n__pycache__/\n").map_err(|h| h.to_string())?;
        Ok(g)
    }

    fn git(&self, arg: &[&str], girdi: String) -> Result<Vec<u8>, String> {
        let mut k = Command::new(&self.git);
        for (ad, _) in std::env::vars_os().filter(|(a, _)| a.to_string_lossy().starts_with("GIT_")) { k.env_remove(ad); }
        k.current_dir(&self.agac).env("GIT_DIR", &self.dizin).env("GIT_WORK_TREE", &self.agac)
            .env("GIT_CONFIG_NOSYSTEM", "1").env("GIT_CONFIG_GLOBAL", self.dizin.join("bos")).env("GIT_LITERAL_PATHSPECS", "1")
            .args(["-c", "core.autocrlf=false", "-c", "core.longpaths=true", "-c", "core.fsmonitor=false", "-c", "core.quotepath=false", "-c", "gc.auto=0", "-c", "core.fsync=none"]).args(arg);
        let kume = Arc::new(Kume::yeni(2048).map_err(|h| h.to_string())?);
        let mut s = surec::baslat(k, girdi, kume.clone()).map_err(|h| h.to_string())?;
        s.girdi = None;
        let (bitti, bekle) = std::sync::mpsc::channel::<()>();
        std::thread::spawn(move || if bekle.recv_timeout(Duration::from_secs(60)) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) { kume.kapat() });
        let mut c = Vec::new();
        let okundu = s.cikis.read_to_end(&mut c);
        let durum = s.cocuk.wait();
        drop(bitti);
        let (hata, _) = s.bitir();
        match (okundu, durum) {
            (Ok(_), Ok(d)) if d.success() => Ok(c),
            _ => Err(format!("Kopya noktası alınamadı. {hata}").trim().into()),
        }
    }

    /// Dosyaları depoya yazar: (dizin satırları, okunamayanlar)
    fn yaz(&self, yollar: &[&str]) -> Result<(String, Vec<String>), String> {
        let dene = |p: &[&str]| {
            let o = self.git(&["hash-object", "-w", "--no-filters", "--stdin-paths"], p.join("\n") + "\n")?;
            let o = String::from_utf8_lossy(&o).into_owned();
            if o.lines().count() != p.len() { return Err("Kopya noktası alınamadı.".to_string()) }
            Ok(p.iter().zip(o.lines()).map(|(y, o)| format!("100644 {o}\t{y}\0")).collect())
        };
        if let Ok(s) = dene(yollar) { return Ok((s, Vec::new())) }
        // Kilitli dosya bütün kolu durdurur. Baştan denetlemek pahalı: her açılışı virüs taraması bekletiyor
        let (acik, kilitli): (Vec<&str>, Vec<&str>) = yollar.iter().partition(|y| fs::File::open(self.agac.join(y)).is_ok());
        let s = if acik.is_empty() { String::new() } else { dene(&acik)? };
        Ok((s, kilitli.into_iter().map(String::from).collect()))
    }

    /// Klasörün şu anki hâlini saklar: (ağaç, büyük olduğu ya da okunamadığı için atlananlar)
    pub fn al(&self, ad: &str) -> Result<(String, Vec<String>), String> {
        let liste = self.git(&["ls-files", "-z", "-o", "-m", "--exclude-standard"], String::new())?;
        let liste = String::from_utf8(liste).map_err(|_| "Klasörde okunamayan dosya adı var.")?;
        let (mut yollar, mut silinen, mut atlanan, mut toplam) = (Vec::new(), Vec::new(), Vec::new(), 0);
        for y in liste.split('\0').filter(|y| !y.is_empty()) {
            let tam = self.agac.join(y);
            match fs::symlink_metadata(&tam) {
                Err(_) => silinen.push(y),
                Ok(m) if m.is_file() && m.len() <= EN_BUYUK_DOSYA => { toplam += m.len(); yollar.push(y) }
                Ok(_) => atlanan.push(y.to_string()), // büyük, kilitli, bağlantı ya da içerideki başka git deposu
            }
        }
        if yollar.len() > EN_COK_DOSYA || toplam > EN_COK_TOPLAM { return Err("Klasör kopya noktası için çok büyük.".into()) }
        if yollar.len() + silinen.len() > 0 {
            let mut dizin: String = silinen.iter().map(|y| format!("0 {:040}\t{y}\0", 0)).collect();
            // Dosya başına süreyi virüs taraması belirliyor: 3000 dosya tek koldan 21, sekiz koldan 5 sn (ölçüldü)
            let boy = yollar.len().div_ceil(8).max(100);
            let sonuc: Vec<Result<(String, Vec<String>), String>> = std::thread::scope(|s| {
                let k: Vec<_> = yollar.chunks(boy).map(|p| s.spawn(|| self.yaz(p))).collect();
                k.into_iter().map(|k| k.join().unwrap_or_else(|_| Err("Kopya noktası alınamadı.".into()))).collect()
            });
            for r in sonuc {
                let (satirlar, kilitli) = r?;
                dizin += &satirlar;
                atlanan.extend(kilitli);
            }
            self.git(&["update-index", "--add", "--replace", "-z", "--index-info"], dizin)?;
            let _ = self.git(&["update-index", "-q", "--refresh"], String::new()); // sonraki nokta dosyaları yeniden okumasın
        }
        let agac = String::from_utf8_lossy(&self.git(&["write-tree"], String::new())?).trim().to_string();
        self.git(&["update-ref", &format!("refs/nokta/{ad}"), &agac], String::new())?;
        Ok((agac, atlanan))
    }

    pub fn agac(&self, ad: &str) -> Result<String, String> {
        self.git(&["rev-parse", "--verify", "-q", &format!("refs/nokta/{ad}")], String::new()).map(|c| String::from_utf8_lossy(&c).trim().into())
            .map_err(|_| "Bu kopya noktası artık yok.".into())
    }

    pub fn fark(&self, a: &str, b: &str) -> Result<Vec<Value>, String> {
        let c = self.git(&["diff-tree", "-r", "-z", "--no-renames", "--raw", "--numstat", a, b], String::new())?;
        Ok(fark_coz(&String::from_utf8_lossy(&c)))
    }

    pub fn yama(&self, a: &str, b: &str, yol: Option<&str>) -> Result<Value, String> {
        let mut arg = vec!["diff-tree", "-p", "-r", "--no-renames", "--no-ext-diff", "--no-textconv", a, b, "--"];
        arg.extend(yol);
        let mut c = self.git(&arg, String::new())?;
        let kesildi = c.len() > YAMA_SINIRI;
        c.truncate(YAMA_SINIRI);
        Ok(json!({"metin": String::from_utf8_lossy(&c), "kesildi": kesildi}))
    }

    /// Verilen dosyaları noktadaki hâline döndürür; noktada olmayanlar silinir.
    pub fn don(&self, a: &str, yollar: &[String]) -> Result<(), String> {
        self.git(&["restore", &format!("--source={a}"), "--worktree", "--pathspec-from-file=-", "--pathspec-file-nul"], yollar.join("\0") + "\0").map(drop)
    }

    /// Eski noktaları atar ki disk dolmasın.
    pub fn buda(&self) {
        let Ok(c) = self.git(&["for-each-ref", "--sort=refname", "--format=%(refname)", "refs/nokta"], String::new()) else { return };
        let c = String::from_utf8_lossy(&c);
        let r: Vec<&str> = c.lines().collect();
        if r.len() < SAKLANAN + 50 { return }
        let sil: String = r[..r.len() - SAKLANAN].iter().map(|r| format!("delete {r}\n")).collect();
        if self.git(&["update-ref", "--stdin"], sil).is_ok() { let _ = self.git(&["gc", "-q", "--prune=now"], String::new()); }
    }
}

/// `--raw --numstat -z` çıktısı: önce bütün `:… M\0yol\0`, sonra bütün `ek\tsil\tyol\0`.
fn fark_coz(c: &str) -> Vec<Value> {
    let mut l: Vec<Value> = Vec::new();
    let mut p = c.split('\0');
    while let Some(s) = p.next() {
        if s.starts_with(':') {
            let tur = match s.chars().last() { Some('A') => "yeni", Some('D') => "silindi", _ => "degisti" };
            l.push(json!({"yol": p.next().unwrap_or(""), "tur": tur}));
        } else if let [ek, sil, yol] = s.splitn(3, '\t').collect::<Vec<_>>()[..] && let Some(x) = l.iter_mut().find(|x| x["yol"] == yol) {
            // "-" ikili dosya demektir
            (x["ek"], x["sil"]) = (ek.parse::<u64>().ok().into(), sil.parse::<u64>().ok().into());
        }
    }
    l
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn nokta_alinir_gosterilir_geri_donulur() {
        let kok = std::env::temp_dir().join(format!("sohbet-nokta-{}", std::process::id()));
        let k = kok.join("proje klasörü");
        fs::create_dir_all(k.join("alt")).unwrap();
        // Satır sonunu değiştirmeye çalışan ayar ve kullanıcının kendi git'i etkilenmemeli
        fs::write(k.join(".gitattributes"), "* text eol=lf\n").unwrap();
        fs::write(k.join("a.txt"), "bir\r\niki\r\n").unwrap();
        fs::write(k.join("alt/şç [1].txt"), "eski").unwrap();
        fs::write(k.join("sil.bin"), [0u8, 159, 1]).unwrap();
        let g = Golge::ac(&kok.join("ev"), &k).unwrap();
        let (once, _) = g.al("1-a").unwrap();
        fs::write(k.join("a.txt"), "bir\r\nüç\r\n").unwrap();
        fs::write(k.join("alt/şç [1].txt"), "yeni").unwrap();
        fs::write(k.join("fazla.txt"), "x\n").unwrap();
        fs::remove_file(k.join("sil.bin")).unwrap();
        let (sonra, _) = g.al("1-b").unwrap();
        let f = g.fark(&once, &sonra).unwrap();
        assert_eq!(f.len(), 4, "{f:?}");
        assert!(f.contains(&json!({"yol": "a.txt", "tur": "degisti", "ek": 1, "sil": 1})) && f.contains(&json!({"yol": "fazla.txt", "tur": "yeni", "ek": 1, "sil": 0})));
        assert!(g.yama(&once, &sonra, Some("a.txt")).unwrap()["metin"].as_str().unwrap().contains("+üç"));
        let yollar: Vec<String> = f.iter().map(|x| x["yol"].as_str().unwrap().into()).collect();
        g.don(&g.agac("1-a").unwrap(), &yollar).unwrap();
        assert_eq!(fs::read(k.join("a.txt")).unwrap(), b"bir\r\niki\r\n");
        assert_eq!(fs::read(k.join("alt/şç [1].txt")).unwrap(), b"eski");
        assert_eq!(fs::read(k.join("sil.bin")).unwrap(), [0u8, 159, 1]);
        assert!(!k.join("fazla.txt").exists() && !k.join(".git").exists());
        assert_eq!(g.al("2-a").unwrap().0, once);
        fs::remove_dir_all(kok).unwrap();
    }

    #[test]
    fn cok_dosyali_klasor_takilmaz() {
        let kok = std::env::temp_dir().join(format!("sohbet-cok-{}", std::process::id()));
        fs::create_dir_all(kok.join("p")).unwrap();
        for i in 0..900 { fs::write(kok.join(format!("p/d{i}.txt")), format!("{i}")).unwrap() }
        let g = Golge::ac(&kok.join("ev"), &kok.join("p")).unwrap();
        let (a, _) = g.al("1-a").unwrap();
        fs::write(kok.join("p/d5.txt"), "x").unwrap();
        // Başka programın kilitlediği dosya atlanır, ötekiler yine saklanır
        use std::os::windows::fs::OpenOptionsExt;
        let kilit = fs::OpenOptions::new().write(true).create(true).truncate(false).share_mode(0).open(kok.join("p/kilitli.db")).unwrap();
        let (b, atlanan) = g.al("1-b").unwrap();
        assert_eq!((g.fark(&a, &b).unwrap().len(), atlanan), (1, vec!["kilitli.db".to_string()]));
        drop(kilit);
        fs::remove_dir_all(kok).unwrap();
    }

    #[test]
    fn genis_klasor_reddedilir() {
        let ev = std::env::temp_dir().join("sohbet-yok");
        assert!(Golge::ac(&ev, Path::new("C:\\")).is_err() && Golge::ac(&ev, Path::new(&std::env::var("USERPROFILE").unwrap())).is_err());
        assert!(cakisir(Path::new("c:\\a\\b"), Path::new("c:\\a")) && !cakisir(Path::new("c:\\ab"), Path::new("c:\\a")));
    }
}
