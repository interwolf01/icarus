//! OpenCode üzerinden bu bilgisayardaki modeller ve DeepSeek. Mesaj başına `opencode run --standalone` çağrılır.
use crate::saglayici::{Istek, yolda};
use serde_json::{Value, json};
use std::{io::{Read, Write}, net::TcpStream, os::windows::process::CommandExt, path::{Path, PathBuf}, process::{Command, Stdio}, time::Duration};

/// Yalnız okuma: tanınmayan araçlar dahil her şey kapalı, sayılanlar açık. Projenin kendi ayarı ve eklentisi de yüklenmez.
const OKU: &str = r#"{"permission":{"*":"deny","read":"allow","grep":"allow","glob":"allow","list":"allow","webfetch":"allow","websearch":"allow","external_directory":"allow"}}"#;
const PENCERESIZ: u32 = 0x0800_0000;

fn yolu() -> Option<PathBuf> {
    let npm = PathBuf::from(std::env::var_os("APPDATA")?).join(r"npm\node_modules\@opencode\cli\bin\opencode.exe");
    yolda("opencode.exe").or(npm.is_file().then_some(npm))
}

pub fn komut(i: &Istek) -> Result<Command, String> {
    // Model verilmezse OpenCode kendi varsayılanını, belki buluttakini seçer
    if i.model.is_empty() { return Err("OpenCode için önce menüden bir model seç.".into()) }
    let mut k = Command::new(yolu().ok_or("OpenCode bulunamadı.")?);
    // Ortak arka plan sunucusu işin dışında kalırdı: Durdur ona ulaşmaz
    k.args(["run", "--standalone", "--archived", "--format", "json", "--model", i.model]);
    if i.izin == "max" { k.arg("--auto"); } else { k.env("OPENCODE_CONFIG_CONTENT", OKU).env("OPENCODE_DISABLE_PROJECT_CONFIG", "1"); }
    if !i.oturum.is_empty() { k.args(["--session", i.oturum]); }
    if i.catal { k.arg("--fork"); }
    Ok(k)
}

pub fn model_komutu() -> Option<Command> {
    let mut k = Command::new(yolu()?);
    k.args(["models", "--standalone"]);
    Some(k)
}

fn ayar() -> Value {
    let y = |ad| std::env::var_os("USERPROFILE").map(|e| PathBuf::from(e).join(r".config\opencode").join(ad));
    y("opencode.json").and_then(|y| std::fs::read_to_string(y).ok()).and_then(|m| serde_json::from_str(m.trim_start_matches('\u{feff}')).ok()).unwrap_or(Value::Null)
}

/// Sağlayıcı bu bilgisayardaysa kapısı.
fn yerel_kapi(ayar: &Value, sag: &str) -> Option<u16> {
    let u = ayar["provider"][sag]["options"]["baseURL"].as_str()?.strip_prefix("http://")?;
    let (ev, kapi) = u.split('/').next()?.split_once(':')?;
    matches!(ev, "127.0.0.1" | "localhost").then(|| kapi.parse().ok()).flatten()
}

/// Bu bilgisayardaki modeller önce, sonra DeepSeek. OpenCode'un öteki bulut modelleri girmez.
pub fn modeller(cikti: &str) -> Value { sec(cikti, &ayar(), |kapi| al(kapi, "/v1/models")) }

fn sec(cikti: &str, ayar: &Value, sunucu: impl Fn(u16) -> Option<Value>) -> Value {
    let mut l: Vec<(bool, Value)> = Vec::new();
    for id in cikti.lines().map(str::trim) {
        let Some((sag, model)) = id.split_once('/') else { continue };
        let kapi = yerel_kapi(ayar, sag);
        let yerel = kapi.is_some() || sag == "ollama";
        if !yerel && !model.contains("deepseek") { continue }
        // Sunucu açıksa yalnız gerçekten sunduğu modeller
        if let Some(var) = kapi.and_then(&sunucu) && let Some(var) = var["data"].as_array() && !var.iter().any(|x| x["id"] == model) { continue }
        let ad = ayar["provider"][sag]["models"][model]["name"].as_str().map_or_else(|| okunur(model), String::from);
        l.push((!yerel, json!({"id": id, "ad": ad, "aciklama": if yerel { "bu bilgisayarda" } else { "bulutta" }, "eforlar": [], "varsayilan_efor": "", "varsayilan": false, "eski": false})));
    }
    l.sort_by_key(|x| x.0);
    l.into_iter().map(|x| x.1).collect::<Vec<_>>().into()
}

/// `deepseek-v4.1-flash-free` → `DeepSeek V4.1 Flash Free`
fn okunur(id: &str) -> String {
    id.split(['-', ':']).map(|p| if p == "deepseek" { "DeepSeek".into() } else { let mut h = p.chars(); h.next().map_or(String::new(), |c| c.to_uppercase().chain(h).collect()) }).collect::<Vec<String>>().join(" ")
}

/// Sunucu kapalıysa yok; açık ama sayfa yoksa boş.
fn al(kapi: u16, yol: &str) -> Option<Value> {
    let mut s = TcpStream::connect_timeout(&([127, 0, 0, 1], kapi).into(), Duration::from_millis(700)).ok()?;
    let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
    s.write_all(format!("GET {yol} HTTP/1.0\r\nHost: 127.0.0.1\r\n\r\n").as_bytes()).ok()?;
    let mut y = Vec::new();
    let _ = s.read_to_end(&mut y);
    let n = y.windows(4).position(|p| p == b"\r\n\r\n").map_or(y.len(), |n| n + 4);
    Some(serde_json::from_slice(&y[n..]).unwrap_or(Value::Null))
}

/// Yerel modelden önce: sunucusu kapalıysa açar, ekran kartı doluysa yüklemez. Sunucu motorun çocuğu olur, işin bellek
/// sınırına girmez: 6 GB'lık işin içinden açılınca model belleğe sığmıyordu. Dönen: sunucu şimdi mi açıldı?
pub fn hazirla(model: &str, icarus: Option<&Path>) -> Result<bool, String> {
    let (sag, ad) = model.split_once('/').unwrap_or((model, ""));
    let Some(kapi) = yerel_kapi(&ayar(), sag) else { return Ok(false) };
    let calisan = al(kapi, "/running");
    if calisan.as_ref().is_some_and(|c| c["running"].as_array().is_some_and(|l| l.iter().any(|x| x["model"] == ad))) { return Ok(false) }
    if kart_yuku().is_some_and(|y| y >= 85) { return Err("Ekran kartı şu an meşgul, belki bir oyun açık. Kasmasın diye yerel modeli yüklemedim. Sonra dene ya da başka model seç.".into()) }
    if calisan.is_some() { return Ok(false) }
    // Sunucuyu açan betik Icarus'un ayarında yazılı
    let a: Value = icarus.and_then(|e| std::fs::read_to_string(e.join("icarus.config.json")).ok()).and_then(|m| serde_json::from_str(m.trim_start_matches('\u{feff}')).ok()).unwrap_or(Value::Null);
    let betik = a["localai"]["start"].as_str().ok_or("Yerel model sunucusu kapalı.")?;
    let mut k = Command::new("powershell.exe");
    k.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File", betik]).args(a["localai"]["start_args"].as_array().into_iter().flatten().filter_map(Value::as_str));
    let olmadi = |_| "Yerel model sunucusu başlatılamadı.".to_string();
    let mut c = k.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(PENCERESIZ).spawn().map_err(olmadi)?;
    for _ in 0..240 {
        if let Some(d) = c.try_wait().map_err(olmadi)? { return if d.success() { Ok(true) } else { Err("Yerel model sunucusu başlatılamadı.".into()) } }
        std::thread::sleep(Duration::from_millis(250));
    }
    let _ = c.kill();
    Err("Yerel model sunucusu bir dakikada açılmadı.".into())
}

fn kart_yuku() -> Option<u32> {
    let c = Command::new("nvidia-smi").args(["--query-gpu=utilization.gpu", "--format=csv,noheader,nounits"]).stdin(Stdio::null()).creation_flags(PENCERESIZ).output().ok()?;
    String::from_utf8_lossy(&c.stdout).lines().filter_map(|s| s.trim().parse().ok()).max()
}

/// Hata iletisinin kullanıcıya söylenecek hâli.
pub fn hata(e: &Value) -> String {
    let ileti = e["message"].as_str().or(e["data"]["message"].as_str()).unwrap_or("yanıt vermedi");
    match e["type"].as_str().unwrap_or_default() {
        "provider.free-limit" => "OpenCode'un ücretsiz kullanım sınırı doldu. Biraz sonra dene ya da başka model seç.".into(),
        _ if ileti.contains("exited prematurely") => "Yerel model açılamadı. Ekran kartı belleği yetmemiş olabilir.".into(),
        _ => format!("OpenCode: {ileti}"),
    }
}

#[test]
fn yalniz_yerel_ve_deepseek() {
    let a = json!({"provider": {"y": {"options": {"baseURL": "http://127.0.0.1:9494/v1"}, "models": {"hizli": {"name": "Hızlı"}}}, "uzak": {"options": {"baseURL": "https://x.com/v1"}}}});
    let c = "opencode/deepseek-v4.1-flash-free\nopencode/big-pickle\nollama/gemma3:12b\ny/hizli\ny/yok\nuzak/m\n";
    let ad = |v: Value| v.as_array().unwrap().iter().map(|x| format!("{} {}", x["ad"].as_str().unwrap(), x["aciklama"].as_str().unwrap())).collect::<Vec<_>>();
    assert_eq!(ad(sec(c, &a, |k| { assert_eq!(k, 9494); Some(json!({"data": [{"id": "hizli"}]})) })), ["Gemma3 12b bu bilgisayarda", "Hızlı bu bilgisayarda", "DeepSeek V4.1 Flash Free bulutta"]);
    assert_eq!(sec(c, &a, |_| None).as_array().unwrap().len(), 4);
}
