//! Kendini güncelleme: herkese açık sürüm deposundan (GitLab ve GitHub, hangisi yeniyse) imzalı paketi indirir. Pakette
//! arayüz, arka plan motoru ve Icarus'un hafıza motoru birlikte gelir. Açılmayan sürüm geri alınır; kayıtlara dokunulmaz.
//! Yayınlama `yayinla.ps1`.

use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Security::Cryptography::*;

/// `yayin` dalında yalnız imzalı paket, `surum.txt` ve kurulum notu durur; kaynak kod `main` dalındadır
const KAYNAKLAR: [&str; 2] = ["https://gitlab.com/interwolf/icarus/-/raw/yayin", "https://raw.githubusercontent.com/interwolf01/icarus/yayin"];
const UYGULAMA: &str = "icarus-sohbet";
const MOTOR: &str = "sohbet-motor.exe";
/// ECDSA P-256 açık anahtarı (X ve Y, 64 bayt); gizli eşi yalnız yayınlayan bilgisayarda
const ANAHTAR: &[u8; 64] = include_bytes!("../assets/guncelleme-anahtari.bin");
const EN_BUYUK: usize = 64 << 20;
const PENCERESIZ: u32 = 0x0800_0000;

/// Yalnız deneme derlemesinde dışarıdan değiştirilebilen değer
fn deneme(ad: &str) -> Option<String> { if cfg!(feature = "deneme") { std::env::var(ad).ok() } else { None } }
pub fn surum() -> String { deneme("SOHBET_SURUM").unwrap_or(env!("CARGO_PKG_VERSION").into()) }
fn anahtar() -> [u8; 64] { deneme("SOHBET_GUNCELLEME_ANAHTAR").and_then(|a| coz_onalti(&a)?.try_into().ok()).unwrap_or(*ANAHTAR) }

#[derive(Clone, PartialEq, Debug)]
pub enum Durum {
    /// Bu açılışta daha bakılmadı
    Bakilmadi,
    Bakiliyor,
    Bakilamadi(String),
    Guncel,
    Var(String),
    Iniyor,
    /// Yeni paket açıldı ve denendi: arayüz `yerlestir`, kapanış, `yeniden_baslat` sırasını yürütmeli
    Hazir,
    /// Kurulamadı, eski sürüm sürüyor
    Hata(String),
}
static DURUM: Mutex<Durum> = Mutex::new(Durum::Bakilmadi);

pub fn durum() -> Durum {
    DURUM.lock().map(|d| d.clone()).unwrap_or(Durum::Bakilmadi)
}
fn yaz(d: Durum) {
    if let Ok(mut k) = DURUM.lock() {
        *k = d;
    }
}
/// Süren iş yoksa `d` olur; aynı anda iki denetim ya da kurulum başlamaz
fn basla(d: Durum) -> bool {
    let Ok(mut k) = DURUM.lock() else { return false };
    let bos = !matches!(*k, Durum::Bakiliyor | Durum::Iniyor | Durum::Hazir);
    if bos {
        *k = d;
    }
    bos
}

#[derive(Debug, PartialEq, Clone)]
struct Surum {
    no: String,
    ozet: String,
    boy: usize,
}

fn sayi(s: &str) -> Option<[u32; 3]> {
    let l: Vec<u32> = s.split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    l.try_into().ok()
}
fn yeni_mi(no: &str) -> bool {
    matches!((sayi(no), sayi(&surum())), (Some(y), Some(s)) if y > s)
}
fn coz_onalti(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 || !s.is_ascii() {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}
fn sha256(b: &[u8]) -> Option<[u8; 32]> {
    let mut o = [0; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, b, &mut o) }.is_ok().then_some(o)
}
fn imza_dogru(metin: &[u8], imza: &[u8], anahtar: &[u8; 64]) -> bool {
    let Some(ozet) = sha256(metin) else { return false };
    let mut blob = Vec::with_capacity(72);
    blob.extend(BCRYPT_ECDSA_PUBLIC_P256_MAGIC.to_le_bytes());
    blob.extend(32u32.to_le_bytes());
    blob.extend(anahtar);
    unsafe {
        let mut k = BCRYPT_KEY_HANDLE::default();
        if BCryptImportKeyPair(BCRYPT_ECDSA_P256_ALG_HANDLE, None, BCRYPT_ECCPUBLIC_BLOB, &mut k, &blob, 0).is_err() {
            return false;
        }
        let ok = BCryptVerifySignature(k, None, &ozet, imza, BCRYPT_FLAGS(0)).is_ok();
        let _ = BCryptDestroyKey(k);
        ok
    }
}
/// `surum.txt`: ilk satır "uygulama sürüm sha256 boyut", ikinci satır o satırın imzası
fn surum_oku(m: &str, uygulama: &str, anahtar: &[u8; 64]) -> Option<Surum> {
    let mut l = m.lines();
    let (bilgi, imza) = (l.next()?, coz_onalti(l.next()?.trim())?);
    if !imza_dogru(bilgi.as_bytes(), &imza, anahtar) {
        return None;
    }
    let p: Vec<&str> = bilgi.split(' ').collect();
    let [ad, no, ozet, boy] = p[..] else { return None };
    let boy = boy.parse().ok().filter(|b| *b <= EN_BUYUK)?;
    (ad == uygulama && sayi(no).is_some()).then(|| Surum { no: no.into(), ozet: ozet.to_lowercase(), boy })
}
fn paket_dogru(s: &Surum, b: &[u8]) -> bool {
    b.len() == s.boy && sha256(b).is_some_and(|o| coz_onalti(&s.ozet).as_deref() == Some(&o[..]))
}

/// Windows'la gelen curl: ek paket istemez, sertifikayı denetler
fn indir(adres: &str, en_cok: usize) -> Result<Vec<u8>, String> {
    if let Some(y) = adres.strip_prefix("dene:") { return std::fs::read(y).map_err(|e| e.to_string()) }
    let mut c = Command::new(sistem("curl.exe"))
        // -q: kullanıcının curl ayarı karışmasın. 30 sn boyunca saniyede 1 KB'ın altına düşerse bırakır
        .args(["-q", "-sfL", "--proto", "=https", "--connect-timeout", "20", "-y", "30", "-Y", "1000", "--", adres])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(PENCERESIZ)
        .spawn()
        .map_err(|e| format!("curl açılamadı: {e}"))?;
    let mut v = Vec::new();
    let okundu = c.stdout.take().map(|o| o.take(en_cok as u64 + 1).read_to_end(&mut v));
    let _ = (v.len() > en_cok).then(|| c.kill());
    let kod = c.wait().map_err(|e| e.to_string())?.code();
    match kod {
        Some(0) if v.len() <= en_cok && matches!(okundu, Some(Ok(_))) => Ok(v),
        Some(22) => Err("Sürüm dosyası alınamadı".into()),
        k => Err(format!("Güncelleme sunucusuna ulaşılamadı ({})", k.unwrap_or(-1))),
    }
}
fn sistem(ad: &str) -> PathBuf { PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32").join(ad) }

/// Yayındaki en yeni sürüm ve kaynağı. Biri kapalıysa ötekine bakılır; imzası tutmayan yok sayılır.
fn en_yeni() -> Result<(Surum, String), String> {
    let kaynaklar: Vec<String> = deneme("SOHBET_GUNCELLEME_KAYNAK").map_or(KAYNAKLAR.map(String::from).to_vec(), |k| k.split('|').map(|k| format!("dene:{k}")).collect());
    let (mut iyi, mut hata): (Option<(Surum, String)>, _) = (None, String::from("Sürüm dosyası alınamadı"));
    for k in kaynaklar {
        match indir(&format!("{k}/{UYGULAMA}/surum.txt"), 4096).and_then(|b| surum_oku(&String::from_utf8_lossy(&b), UYGULAMA, &anahtar()).ok_or("Sürüm bilgisinin imzası geçersiz".into())) {
            Ok(s) => if iyi.as_ref().is_none_or(|(e, _)| sayi(&s.no) > sayi(&e.no)) { iyi = Some((s, k)) },
            Err(h) => hata = h,
        }
    }
    iyi.ok_or(hata)
}
/// `None`: yeni sürüm yok
fn bak() -> Result<Option<(Surum, String)>, String> { en_yeni().map(|s| yeni_mi(&s.0.no).then_some(s)) }

/// Açılışta bir kez bakar; sonrası yalnız `denetle` ile
pub fn baslat(haber: fn()) {
    denetle(haber);
    std::thread::spawn(|| {
        // İlk 15 sn'de önceki sürüm geri dönmek için dosyasını bekletir
        std::thread::sleep(Duration::from_secs(30));
        for e in exeler().into_iter().flatten() { let _ = std::fs::remove_file(ek(&e, "eski")); }
    });
}

/// Kullanıcı "Denetle"ye bastı ya da uygulama yeni açıldı. Her durum değişiminde `haber` çağrılır
pub fn denetle(haber: fn()) {
    if !basla(Durum::Bakiliyor) {
        return;
    }
    haber();
    std::thread::spawn(move || {
        yaz(match bak() {
            Ok(Some(s)) => Durum::Var(s.0.no),
            Ok(None) => Durum::Guncel,
            Err(e) => Durum::Bakilamadi(e),
        });
        haber();
    });
}

/// Kullanıcı "Güncelle"ye bastı: indirir, doğrular, yerine koyar
pub fn kur(haber: fn()) {
    if !basla(Durum::Iniyor) {
        return;
    }
    haber();
    std::thread::spawn(move || {
        let is = || -> Result<bool, String> {
            let Some((s, kaynak)) = bak()? else { return Ok(false) };
            let b = indir(&format!("{kaynak}/{UYGULAMA}/{UYGULAMA}-{}.zip", s.no), s.boy)?;
            if !paket_dogru(&s, &b) { return Err("İnen dosya bozuk".into()) }
            let k = paket_klasoru().ok_or("Uygulama klasörü bulunamadı")?;
            ac(&b, &k)?;
            motoru_dene(&k.join(MOTOR))?;
            Ok(true)
        };
        yaz(match is() {
            Ok(true) => Durum::Hazir,
            Ok(false) => Durum::Guncel,
            Err(e) => Durum::Hata(e),
        });
        haber();
    });
}

fn ek(exe: &Path, uzanti: &str) -> PathBuf {
    let mut y = exe.as_os_str().to_owned();
    y.push(".");
    y.push(uzanti);
    y.into()
}
/// Bu programın ve yanındaki motorun yeri
fn exeler() -> Option<[PathBuf; 2]> { let e = std::env::current_exe().ok()?; Some([e.clone(), e.with_file_name(MOTOR)]) }
fn paket_klasoru() -> Option<PathBuf> { Some(std::env::current_exe().ok()?.with_file_name("guncelleme")) }

fn ac(b: &[u8], k: &Path) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(k);
    let yaz = || { std::fs::create_dir_all(k)?; std::fs::write(k.join("paket.zip"), b) };
    yaz().map_err(|e| format!("Paket yazılamadı: {e}"))?;
    // Windows'la gelen tar zip de açar
    let c = Command::new(sistem("tar.exe")).args(["-xf", "paket.zip"]).current_dir(k).creation_flags(PENCERESIZ).output();
    if !c.is_ok_and(|c| c.status.success()) || !["Sohbet.exe", MOTOR].iter().all(|a| k.join(a).is_file()) { return Err("Paket açılamadı".into()) }
    Ok(())
}

/// Yeni motor boş bir klasörde açılıyor mu? Açılmıyorsa hiçbir şey değişmez.
fn motoru_dene(exe: &Path) -> Result<(), String> {
    let ev = std::env::temp_dir().join(format!("sohbet-guncelleme-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&ev);
    let mut c = Command::new(exe).env("SOHBET_EV", &ev).env("SOHBET_DENEME", "1").creation_flags(PENCERESIZ).spawn().map_err(|e| format!("Yeni sürüm açılmadı: {e}"))?;
    let acildi = (0..75).any(|_| {
        std::thread::sleep(Duration::from_millis(200));
        ev.join("baglanti.json").is_file() || c.try_wait().is_ok_and(|k| k.is_some())
    }) && ev.join("baglanti.json").is_file();
    let _ = (c.kill(), c.wait(), std::fs::remove_dir_all(&ev));
    acildi.then_some(()).ok_or("Yeni sürüm açılmadı, eskisi duruyor".into())
}

/// Virüs tarayıcısı yeni dosyayı bir an tutabilir: kısa süre yeniden denenir.
fn tasi(a: &Path, b: &Path) -> std::io::Result<()> {
    for _ in 0..20 {
        if std::fs::rename(a, b).is_ok() { return Ok(()) }
        std::thread::sleep(Duration::from_millis(150));
    }
    std::fs::rename(a, b)
}

fn degistir(yeni: &Path, exe: &Path) -> std::io::Result<()> {
    let (ara, eski) = (ek(exe, "yeni"), ek(exe, "eski"));
    std::fs::copy(yeni, &ara)?;
    std::fs::OpenOptions::new().write(true).open(&ara)?.sync_all()?; // elektrik kesilirse yerinde yarım exe kalmasın
    // Çalışan exe silinemez ama adı değişebilir
    tasi(exe, &eski)?;
    tasi(&ara, exe).inspect_err(|_| { let _ = tasi(&eski, exe); })
}

/// İki programı da yenisiyle değiştirir; biri olmazsa ikisi de eski kalır.
pub fn yerlestir() -> Result<(), String> {
    let (Some([ekran, motor]), Some(k)) = (exeler(), paket_klasoru()) else { return Err("Uygulama klasörü bulunamadı".into()) };
    let is = || { degistir(&k.join(MOTOR), &motor)?; degistir(&k.join("Sohbet.exe"), &ekran).inspect_err(|_| geri_koy(&motor)) };
    is().map_err(|e| format!("Dosya değiştirilemedi: {e}"))?;
    let _ = std::fs::copy(k.join("ICARUS-KUR.md"), ekran.with_file_name("ICARUS-KUR.md"));
    Ok(())
}
fn geri_koy(exe: &Path) {
    // Yenisi o an çalışıyor olabilir: silinemez, adı değişir
    if !ek(exe, "eski").is_file() { return }
    let _ = tasi(exe, &ek(exe, "yeni"));
    let _ = tasi(&ek(exe, "eski"), exe);
}
/// Çalışan iş yüzünden geçilemedi: eski sürüm yerine döner.
pub fn vazgec(neden: String) {
    exeler().into_iter().flatten().for_each(|e| geri_koy(&e));
    yaz(Durum::Hata(neden));
}

/// Uygulama her şeyini bıraktıktan sonra, çıkmadan hemen önce çağrılır. Hafıza motoru, yeni sürüm tutunca güncellenir.
pub fn yeniden_baslat() {
    let Some([ekran, motor]) = exeler() else { return };
    let tuttu = baslat_ya_da_don(&ekran, &motor, Duration::from_secs(15));
    if let Some(k) = paket_klasoru() {
        if tuttu && let Some(ev) = icarus_evi() { hafizayi_guncelle(&k.join("icarus-motoru"), &ev, &icarus_yenile); }
        let _ = std::fs::remove_dir_all(k);
    }
}
// shortcut: yalnız ilk saniyelerdeki çökmeyi görür; donma ya da geç çökme için yeni sürümün "açıldım" demesi gerekir
fn baslat_ya_da_don(exe: &Path, motor: &Path, sure: Duration) -> bool {
    let bas = Instant::now();
    let tuttu = match Command::new(exe).spawn() {
        Ok(mut c) => loop {
            match c.try_wait() {
                Ok(Some(k)) => break k.success(),
                Ok(None) if bas.elapsed() < sure => std::thread::sleep(Duration::from_millis(200)),
                _ => break true,
            }
        },
        Err(_) => false,
    };
    if !tuttu {
        geri_koy(motor);
        geri_koy(exe);
        let _ = Command::new(exe).spawn();
    }
    tuttu
}

fn icarus_evi() -> Option<PathBuf> {
    match std::env::var_os("ICARUS_HOME").filter(|e| !e.is_empty()) {
        Some(e) => Some(e.into()),
        None if std::env::var_os("SOHBET_DENEME").is_some() => None,
        None => Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join(r"Documents\SecondBrain")),
    }
}

/// Hafıza motorunun sürümü: `icarus/__init__.py` içindeki `__version__`.
fn hafiza_surumu(ev: &Path) -> Option<[u32; 3]> {
    let t = std::fs::read_to_string(ev.join(r"icarus\__init__.py")).ok()?;
    sayi(t.lines().find_map(|s| s.strip_prefix("__version__ = \""))?.trim_end().trim_end_matches('"'))
}
pub fn hafiza_yazisi() -> Option<String> { hafiza_surumu(&icarus_evi()?).map(|[a, b, c]| format!("{a}.{b}.{c}")) }

/// Yalnız programın kendi dosyaları: ayar, kayıtlar ve notlar hiç geçmez.
fn hafiza_dosyalari(k: &Path) -> Vec<PathBuf> {
    let mut l: Vec<PathBuf> = std::fs::read_dir(k.join("icarus")).into_iter().flatten().flatten().filter(|e| e.path().is_file()).map(|e| Path::new("icarus").join(e.file_name())).collect();
    l.extend(["icarus_hook.py", "icarus_mcp.py"].map(PathBuf::from).into_iter().filter(|d| k.join(d).is_file()));
    l
}
fn aktar(nereden: &Path, nereye: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(nereye.join("icarus"))?;
    for d in hafiza_dosyalari(nereden) {
        let ara = ek(&nereye.join(&d), "yeni");
        std::fs::copy(nereden.join(&d), &ara)?;
        tasi(&ara, &nereye.join(&d))?;
    }
    Ok(())
}
/// Kurulu motor daha eskiyse program dosyalarını yeniler; `calistir` false dönerse eskisini geri koyar. Dönen: yenilendi mi
fn hafizayi_guncelle(paket: &Path, ev: &Path, calistir: &dyn Fn() -> bool) -> bool {
    let (Some(kurulu), Some(yeni)) = (hafiza_surumu(ev), hafiza_surumu(paket)) else { return false };
    if yeni <= kurulu { return false }
    let an = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |s| s.as_secs());
    let yedek = ev.join("rollback").join(format!("guncelleme-{an}"));
    if aktar(ev, &yedek).is_err() { return false }
    if aktar(paket, ev).is_ok() && calistir() { return true }
    let _ = aktar(&yedek, ev);
    calistir();
    false
}

/// Çalışan hafıza motorunu kapatıp yenisini açar. Kapıyı tutan süreç yalnız `icarus serve` ise kapatılır.
fn icarus_yenile() -> bool {
    let kapi = icarus_evi().and_then(|e| std::fs::read_to_string(e.join("icarus.config.json")).ok()).and_then(|m| serde_json::from_str::<serde_json::Value>(m.trim_start_matches('\u{feff}')).ok()).and_then(|v| v["web"]["port"].as_u64()).unwrap_or(8765) as u16;
    // Başka yerdeki hafızada (deneme) bu bilgisayarın görevine dokunulmaz
    let gorev = |ne: &str| std::env::var_os("ICARUS_HOME").is_none() && Command::new("schtasks.exe").args([ne, "/tn", "Icarus Motoru"]).creation_flags(PENCERESIZ).output().is_ok_and(|c| c.status.success());
    let acik = || std::net::TcpStream::connect_timeout(&([127, 0, 0, 1], kapi).into(), Duration::from_millis(400)).is_ok();
    // Yönetici olarak açılmış motoru ancak görevi kapatabilir
    let gorevli = gorev("/end");
    let betik = format!("(Get-NetTCPConnection -LocalPort {kapi} -State Listen -ea 0).OwningProcess | select -Unique | %{{ $s=Get-CimInstance Win32_Process -Filter \"ProcessId=$_\"; if($s.Name -like 'python*' -and $s.CommandLine -match '-m icarus serve'){{Stop-Process -Id $_ -Force}} }}");
    std::thread::sleep(Duration::from_millis(800));
    let _ = Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", &betik]).creation_flags(PENCERESIZ).status();
    if !(0..20).any(|_| { std::thread::sleep(Duration::from_millis(250)); !acik() }) { return false }
    if !(gorevli && gorev("/run")) {
        let Some(ev) = icarus_evi() else { return false };
        if Command::new("pythonw.exe").args(["-m", "icarus", "serve"]).current_dir(ev).creation_flags(PENCERESIZ).spawn().is_err() { return false }
    }
    (0..60).any(|_| { std::thread::sleep(Duration::from_millis(500)); acik() })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Yalnız bu test için üretilmiş, gizli eşi atılmış anahtar
    const DENEME_ANAHTAR: &str = "72A49E4848AC945E075D8BB89790753A6C0CE6F9B7B35D2D500127D9C42111990B3F3A1F7AF4FF8E2EDBE756510D408D8F4B0D7AB1F91480726292F2118A959A";
    const DENEME: &str = "odessa 99.0.0 6f5c0407cf31982dcd8e43311ef6b7f4600158f06b6fe44edbf7184945b1f954 4\nE2E1FF9AAB4FB4895FCDCAA404E4EA5F522E44DFF55359E5F0CBC9A2D381A622E3CD9B9EF80F6B20054B15DDD6E5604E753785E80311A55D6CE113A52CC00B88\n";

    #[test]
    fn imza_ve_surum() {
        let a: [u8; 64] = coz_onalti(DENEME_ANAHTAR).unwrap().try_into().unwrap();
        let s = surum_oku(DENEME, "odessa", &a).unwrap();
        assert_eq!((s.no.as_str(), s.boy), ("99.0.0", 4));
        assert!(paket_dogru(&s, b"yeni") && !paket_dogru(&s, b"yenI") && !paket_dogru(&s, b"yeni2"));
        assert!(surum_oku(&DENEME.replace("99.0.0", "99.0.1"), "odessa", &a).is_none(), "değiştirilmiş bilgi kabul edilmemeli");
        assert!(surum_oku(DENEME, "odessa", ANAHTAR).is_none(), "başka anahtarın imzası kabul edilmemeli");
        assert!(surum_oku(DENEME, "baska", &a).is_none(), "başka uygulamanın sürümü kabul edilmemeli");
        assert!(surum_oku("", "odessa", &a).is_none() && surum_oku("odessa 99.0.0 aa 4\nzz", "odessa", &a).is_none() && coz_onalti("ığ").is_none());
        assert!(yeni_mi("99.0.0") && !yeni_mi(&surum()) && !yeni_mi("0.0.9") && !yeni_mi("99.0"));
    }

    fn klasor(ad: &str) -> PathBuf {
        let k = std::env::temp_dir().join(format!("{UYGULAMA}-test-{ad}"));
        let _ = std::fs::remove_dir_all(&k);
        std::fs::create_dir_all(&k).unwrap();
        k
    }

    #[test]
    fn degisir_ve_acilmazsa_doner() {
        let k = klasor("exe");
        let (exe, motor, yeni) = (k.join("a.exe"), k.join("m.exe"), k.join("y.exe"));
        let oku = |y: &Path| std::fs::read(y).unwrap();
        // hostname 0 ile, parametresiz where hata koduyla kapanır
        let (iyi, kotu) = (oku(&sistem("hostname.exe")), oku(&sistem("where.exe")));
        let koy = |b: &[u8]| { std::fs::write(&yeni, b).unwrap(); degistir(&yeni, &exe).unwrap(); degistir(&yeni, &motor).unwrap() };
        std::fs::write(&exe, &iyi).unwrap();
        std::fs::write(&motor, &iyi).unwrap();
        koy(&kotu);
        assert!(oku(&exe) == kotu && oku(&motor) == kotu);
        assert!(!baslat_ya_da_don(&exe, &motor, Duration::from_secs(15)));
        assert!(oku(&exe) == iyi && oku(&motor) == iyi, "ikisi de eski sürüme dönmeli");
        std::thread::sleep(Duration::from_secs(1));
        koy(b"exe degil");
        assert!(!baslat_ya_da_don(&exe, &motor, Duration::from_secs(15)) && oku(&exe) == iyi && oku(&motor) == iyi);
        std::thread::sleep(Duration::from_secs(1));
        koy(&iyi);
        assert!(baslat_ya_da_don(&exe, &motor, Duration::from_secs(15)));
    }

    #[test]
    fn hafiza_motoru_guncellenir_kayitlara_dokunulmaz() {
        let (ev, paket) = (klasor("ev"), klasor("paket"));
        let yaz = |k: &Path, d: &str, t: &str| { let y = k.join(d); std::fs::create_dir_all(y.parent().unwrap()).unwrap(); std::fs::write(y, t).unwrap() };
        let oku = |d: &str| std::fs::read_to_string(ev.join(d)).unwrap();
        for (k, s) in [(&ev, "3.2.0"), (&paket, "3.10.0")] { yaz(k, "icarus/__init__.py", &format!("__version__ = \"{s}\"\n")); yaz(k, "icarus/a.py", s); yaz(k, "icarus_hook.py", s) }
        yaz(&ev, "icarus.config.json", "benim");
        yaz(&ev, "memory/events/x.jsonl", "kayıt");
        yaz(&paket, "icarus.config.json", "yabancı");
        assert!(!hafizayi_guncelle(&paket, &ev, &|| false), "açılmayan motor geri alınmalı");
        assert_eq!((oku("icarus/a.py"), hafiza_surumu(&ev)), ("3.2.0".into(), Some([3, 2, 0])));
        assert!(hafizayi_guncelle(&paket, &ev, &|| true));
        assert_eq!((oku("icarus/a.py"), oku("icarus_hook.py"), oku("icarus.config.json"), oku("memory/events/x.jsonl")), ("3.10.0".into(), "3.10.0".into(), "benim".into(), "kayıt".into()));
        assert!(!hafizayi_guncelle(&paket, &ev, &|| panic!()), "aynı sürüm yeniden kurulmaz");
    }

    /// `yayinla.ps1` yüklemeden önce çalıştırır: arkadaşlardaki sürüm bu dosyaları kabul edecek mi
    #[test]
    #[ignore]
    fn yayin_dogrula() {
        let k = PathBuf::from(std::env::var("YAYIN_KLASORU").unwrap());
        let s = surum_oku(&std::fs::read_to_string(k.join("surum.txt")).unwrap(), UYGULAMA, ANAHTAR).expect("imza geçersiz");
        assert_eq!(s.no, surum());
        assert!(paket_dogru(&s, &std::fs::read(k.join(format!("{UYGULAMA}-{}.zip", s.no))).unwrap()));
    }

    /// Gerçek yayın: kurulu uygulamanın indireceği paket kabul ediliyor mu
    #[test]
    #[ignore]
    fn yayindan_iner() {
        let (s, k) = en_yeni().unwrap();
        assert!(paket_dogru(&s, &indir(&format!("{k}/{UYGULAMA}/{UYGULAMA}-{}.zip", s.no), s.boy).unwrap()));
    }

    /// Süren denetim ya da kurulum varken ikincisi başlamaz
    #[test]
    fn tek_is_surer() {
        assert!(basla(Durum::Bakiliyor) && !basla(Durum::Iniyor));
        yaz(Durum::Var("99.0.0".into()));
        assert!(basla(Durum::Iniyor) && !basla(Durum::Bakiliyor));
        yaz(Durum::Bakilmadi);
    }
}
