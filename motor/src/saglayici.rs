//! Claude Code, Codex ve Antigravity: nasıl çağrılır, satır satır yazdıkları nasıl okunur.
//! Adımların alanları (`id title status detail parent agent`) Icarus'takiyle aynıdır, arayüz parçaları ortak kullanılır.
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    process::Command,
};

pub struct Istek<'a> {
    pub saglayici: &'a str,
    pub model: &'a str,
    /// Düşünme düzeyi; boşsa modelin varsayılanı
    pub efor: &'a str,
    pub izin: &'a str,
    pub klasor: &'a Path,
    /// Sürdürülecek kendi oturumu; boşsa yeni.
    pub oturum: &'a str,
    /// Oturumun aslına dokunma, kopyasından sürdür
    pub catal: bool,
    /// Codex'in ağır eklentileri (bilgisayar kontrolü, tarayıcı, belge). Kapalıyken ~1 GB daha az yer.
    pub eklentiler: bool,
    /// Mesaja eklenen dosyaların klasörü
    pub ekler: Option<&'a Path>,
    /// Ek Claude hesabının klasörü; yoksa terminaldeki hesap
    pub hesap: Option<&'a Path>,
}

#[derive(Debug, PartialEq)]
pub enum Olay {
    Oturum(String),
    Metin(String),
    Adim(Value),
    Kullanim(u64, u64),
    Hata(String),
    /// Yanıt tamam; süreç birazdan kapanır.
    Bitti,
    /// Tur bitti ama Claude'un arka planda bu kadar işi sürüyor, bitince kendisi yeni tur açar. None: yeni tur başladı
    Arka(Option<usize>),
    /// Programa geri yazılacak satır
    Yaz(String),
    /// Kullanıcıya sorulacak: arayüze giden hâli ve yanıtlarken gereken ham istek
    Soru(Value, Value),
    SoruBitti(String),
    /// Yöneticinin araç isteği: (istek kimliği, MCP iletisi)
    Arac(Value, Value),
    /// Bundan sonra araya mesaj sokulabilir; değer `araya_satiri`na geri verilir
    ArayaHazir(Value),
    ArayaAlindi(String),
    ArayaOlmadi(String),
    /// Sohbetin doluluğu: (dolu, sınır) token
    Doluluk(u64, u64),
    Kota(Value),
}

/// Programın oturumu gerçekten kaybolmuş mu? Ağ ya da kota hatası sayılmaz, yoksa sağlam oturum boşuna bırakılırdı.
pub fn oturum_kayip(cikti: &str) -> bool {
    let k = cikti.to_lowercase();
    k.contains("no conversation found") || k.contains("no rollout found") || k.contains("conversation \"") && k.contains("not found")
}

pub fn dogrula(i: &Istek) -> Result<(), String> {
    let uygun = |s: &str| !s.starts_with('-') && s.len() < 100 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._:/[]".contains(&b));
    if !uygun(i.model) || !uygun(i.oturum) { return Err("Model adı geçersiz.".into()) }
    if i.efor.len() > 20 || !i.efor.bytes().all(|b| b.is_ascii_lowercase()) { return Err("Efor düzeyi geçersiz.".into()) }
    if !matches!(i.izin, "oku" | "sor" | "auto" | "max") { return Err("İzin oku, sor, auto ya da max olmalı.".into()) }
    if !i.klasor.is_dir() { return Err(format!("Klasör bulunamadı: {}", i.klasor.display())) }
    match i.saglayici {
        "claude" | "codex" => Ok(()),
        // Antigravity'nin güvenilir bir salt okur kipi yok
        "antigravity" if i.izin == "oku" => Err("Gemini yalnız okuma kipinde çalışamıyor. İzni Auto ya da Max yap.".into()),
        // Kendi "sor" kipi denemede sormadan dosya yazdı
        "antigravity" if i.izin == "sor" => Err("Gemini'de her adımda sorma güvenilir çalışmıyor. İzni Auto ya da Max yap.".into()),
        "antigravity" => Ok(()),
        // `opencode run` soramıyor; --auto olmadan da komutları sormadan çalıştırdı (31.12.2026)
        "opencode" if !matches!(i.izin, "oku" | "max") => Err("OpenCode modelleri soramıyor. İzni Yalnız okur ya da Durmaz yap.".into()),
        "opencode" => Ok(()),
        #[cfg(debug_assertions)]
        "sahte" => Ok(()),
        s => Err(format!("Bilinmeyen sağlayıcı: {s}")),
    }
}

pub fn yolda(ad: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).map(|k| k.join(ad)).find(|y| y.is_file())
}

fn claude_yolu() -> Option<PathBuf> {
    // npm'in claude.cmd'si cmd.exe üzerinden geçer; asıl programı doğrudan çalıştır
    let npm = PathBuf::from(std::env::var_os("APPDATA")?).join(r"npm\node_modules\@anthropic-ai\claude-code\bin\claude.exe");
    yolda("claude.exe").or(npm.is_file().then_some(npm))
}

/// Hesabı yalnız klasör belirler: Sohbet, Claude'un içinden açılırsa onun hesap değişkenleri işe geçmesin.
fn claude_komutu(hesap: Option<&Path>) -> Option<Command> {
    let mut k = Command::new(claude_yolu()?);
    for (ad, _) in std::env::vars_os() {
        let a = ad.to_string_lossy().to_uppercase();
        if (a.starts_with("CLAUDE") || a.starts_with("ANTHROPIC")) && a != "CLAUDE_CODE_GIT_BASH_PATH" { k.env_remove(&ad); }
    }
    if let Some(h) = hesap { k.env("CLAUDE_CONFIG_DIR", h); }
    Some(k)
}

/// Tarayıcıda giriş sayfası açar ve onayı bekler.
pub fn giris_komutu(saglayici: &str, hesap: Option<&Path>) -> Option<Command> {
    let (mut k, a): (_, &[&str]) = match saglayici {
        "claude" => (claude_komutu(hesap)?, &["auth", "login", "--claudeai"]),
        "codex" => (Command::new(codex_yolu()?), &["login"]),
        "antigravity" => (Command::new(yolda("agy.exe")?), &["login"]),
        _ => return None,
    };
    k.args(a);
    Some(k)
}

/// Terminaldeki hesapta giriş yapılmış mı; üç program da sonucu çıkış koduyla söyler. Çalıştırılamadıysa yok.
pub fn giris_yapilmis(saglayici: &str) -> Option<bool> {
    use std::os::windows::process::CommandExt;
    let (mut k, a): (_, &[&str]) = match saglayici {
        "claude" => (claude_komutu(None)?, &["auth", "status"]),
        "codex" => (Command::new(codex_yolu()?), &["login", "status"]),
        "antigravity" => (Command::new(yolda("agy.exe")?), &["login", "--status"]),
        _ => return None,
    };
    k.args(a).stdin(std::process::Stdio::null()).creation_flags(0x0800_0000).output().ok().map(|c| c.status.success())
}

/// Kotayı iş çalıştırmadan soran komut; kota harcamaz.
pub fn kota_komutu(saglayici: &str, hesap: Option<&Path>) -> Option<(Command, String)> {
    if saglayici == "codex" {
        let (k, _) = model_komutu("codex")?;
        let g = [json!({"id": 1, "method": "initialize", "params": {"clientInfo": {"name": "sohbet", "version": env!("CARGO_PKG_VERSION")}}}), json!({"method": "initialized"}), json!({"id": 2, "method": "account/rateLimits/read"})];
        return Some((k, g.iter().map(|v| format!("{v}\n")).collect()));
    }
    let mut k = claude_komutu(hesap)?;
    k.args(CLAUDE_BILGI);
    Some((k, ["initialize", "get_usage"].iter().map(|i| json!({"type": "control_request", "request_id": i, "request": {"subtype": i}}).to_string() + "\n").collect()))
}

pub fn kota_satiri(satir: &str) -> bool {
    serde_json::from_str::<Value>(satir).is_ok_and(|v| v["response"]["request_id"] == "get_usage" || v["id"] == 2)
}

/// `kota_komutu` çıktısı: pencereler ve Claude'da giriş yapılmış mı. Yanıt gelmediyse yok.
pub fn kota_oku(cikti: &str) -> Option<(Value, bool)> {
    let v: Vec<Value> = cikti.lines().filter_map(|s| serde_json::from_str(s).ok()).collect();
    if let Some(c) = v.iter().find(|v| v["id"] == 2) {
        return codex_kota(&c["result"]["rateLimits"]).into_iter().find_map(|o| if let Olay::Kota(k) = o { Some((k, true)) } else { None });
    }
    let yanit = |ad: &str| v.iter().map(|v| &v["response"]).find(|r| r["request_id"] == ad).map(|r| &r["response"]);
    let giris = yanit("initialize")?["account"]["tokenSource"] != "none";
    let r = yanit("get_usage").map_or(&Value::Null, |u| &u["rate_limits"]);
    let l: Vec<Value> = [("5 saat", "five_hour"), ("Hafta", "seven_day")].iter().filter_map(|(ad, p)| Some(json!({"ad": ad, "yuzde": r[p]["utilization"].as_f64()?.round() as u64, "sifirlanma": iso_ms(m(&r[p], "resets_at"))}))).collect();
    Some((l.into(), giris))
}

const CLAUDE_BILGI: [&str; 10] = ["-p", "--no-session-persistence", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--setting-sources", "", "--strict-mcp-config"];

/// Masaüstü uygulamasının içindeki codex.exe. WindowsApps listelenemediği için klasörü kayıt defteri söyler.
fn codex_yolu() -> Option<PathBuf> {
    yolda("codex.exe").or_else(|| {
        let k = windows_registry::CURRENT_USER.open(r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages").ok()?;
        let surum = |ad: &str| ad.split('_').nth(1).unwrap_or("").split('.').filter_map(|n| n.parse::<u64>().ok()).collect::<Vec<_>>();
        k.keys().ok()?.filter(|ad| ad.starts_with("OpenAI.Codex_")).filter_map(|ad| {
            let y = PathBuf::from(k.open(&ad).ok()?.get_string("PackageRootFolder").ok()?).join(r"app\resources\codex.exe");
            y.is_file().then(|| (surum(&ad), y))
        }).max().map(|(_, y)| y)
    })
}

/// Kullanıcı klasöründeki ayar dosyası; yoksa boş.
fn ev_dosyasi(ad: &str) -> Result<String, String> {
    let yol = PathBuf::from(std::env::var_os("USERPROFILE").ok_or("Kullanıcı klasörü bulunamadı.")?).join(ad);
    oku_ya_da_bos(&yol)
}

fn oku_ya_da_bos(yol: &Path) -> Result<String, String> {
    match std::fs::read_to_string(yol) {
        Err(h) if h.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        r => r.map_err(|h| format!("Ayar dosyası okunamadı ({}): {h}", yol.display())),
    }
}

fn yalniz_icarus(claude_json: &str) -> Result<String, String> {
    if claude_json.is_empty() { return Ok(r#"{"mcpServers":{}}"#.into()) }
    let v: Value = serde_json::from_str(claude_json).map_err(|_| "Claude ayar dosyası (.claude.json) okunamadı.")?;
    let s = v["mcpServers"].get("icarus").map(|i| json!({"icarus": i})).unwrap_or(json!({}));
    Ok(json!({"mcpServers": s}).to_string())
}

/// Güvenilir projeler kendi .codex/config.toml'larıyla eklenti açabilir. `projects={}` bunu kapatmıyor (denendi),
/// kayıtlı her yolun ayrıca güvensiz sayılması gerekiyor. Kayıtsız klasörü de Codex yazma izniyle açılınca
/// kendiliğinden güvenilir yapıyor, o yüzden işin klasörü hep eklenir.
fn guvensiz_projeler(metin: &str, klasor: &Path) -> Result<String, String> {
    let t: toml::Table = metin.parse().map_err(|_| "Codex ayar dosyası (config.toml) okunamadı.")?;
    let mut yollar: std::collections::BTreeSet<String> = t.get("projects").and_then(|p| p.as_table()).into_iter().flat_map(|p| p.keys().cloned()).collect();
    // Üst klasörlerdeki (git kökü dahil) .codex de okunur. Codex anahtarları küçük harfle tutar; kısayol klasörün asıl yeri de eklenir
    let asil = std::fs::canonicalize(klasor).map(|k| PathBuf::from(k.to_string_lossy().trim_start_matches(r"\\?\").to_string())).unwrap_or_default();
    yollar.extend([klasor, &asil].iter().flat_map(|k| k.ancestors()).filter(|k| !k.as_os_str().is_empty()).map(|k| k.to_string_lossy().to_lowercase()));
    // JSON kaçışları TOML dizgisinde de geçerlidir
    let l: Vec<String> = yollar.iter().map(|k| format!(r#"{}={{trust_level="untrusted"}}"#, Value::from(k.as_str()))).collect();
    Ok(format!("projects={{{}}}", l.join(",")))
}

/// config.toml içindeki MCP sunucularının adları. Kapatılamayacak bir ad varsa sessizce açık kalmasın diye hata verir.
fn mcp_adlari(metin: &str) -> Result<Vec<String>, String> {
    let t: toml::Table = metin.parse().map_err(|_| "Codex ayar dosyası (config.toml) okunamadı.")?;
    let adlar: Vec<String> = t.get("mcp_servers").and_then(|m| m.as_table()).map(|m| m.keys().cloned().collect()).unwrap_or_default();
    match adlar.iter().find(|ad| ad.is_empty() || !ad.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')) {
        Some(ad) => Err(format!("Codex eklentisi kapatılamıyor, adı uygun değil: {ad}")),
        None => Ok(adlar),
    }
}

pub fn komut(i: &Istek, metin: &str) -> Result<(Command, String), String> {
    let mut girdi = metin.to_string();
    let mut k;
    match i.saglayici {
        "claude" => {
            k = claude_komutu(i.hesap).ok_or("Claude Code kurulu değil.")?;
            girdi = claude_mesaji(metin);
            k.args(["-p", "--input-format", "stream-json", "--permission-prompt-tool", "stdio", "--replay-user-messages", "--output-format", "stream-json", "--verbose", "--include-partial-messages", "--permission-mode",
                    match i.izin { "max" => "bypassPermissions", "auto" => "auto", _ => "default" }]);
            if i.izin == "oku" { k.args(["--tools", "Read,Grep,Glob,WebSearch,WebFetch,AskUserQuestion"]); }
            if matches!(i.izin, "oku" | "sor") {
                // Klasörün kendi ayarları kanca, izin kuralı ve MCP ile sormadan komut çalıştırabilir: yalnız kullanıcınınkiler
                k.args(["--setting-sources", "user"]);
                // Belge ya da bilgisayar değiştiren bağlantılar da kapalı, yalnız hafıza açık
                k.args(["--strict-mcp-config", "--mcp-config", &yalniz_icarus(&ev_dosyasi(".claude.json")?)?]);
            } else if i.hesap.is_some() {
                k.args(["--mcp-config", &yalniz_icarus(&ev_dosyasi(".claude.json")?)?]); // ek hesabın kendi ayarında hafıza yok
            }
            if !i.model.is_empty() { k.args(["--model", i.model]); }
            if !i.efor.is_empty() { k.args(["--effort", i.efor]); }
            if !i.oturum.is_empty() { k.args(["--resume", i.oturum]); }
            if i.catal { k.arg("--fork-session"); }
            if let Some(e) = i.ekler { k.arg("--add-dir").arg(e); }
        }
        "codex" => {
            k = Command::new(codex_yolu().ok_or("Codex bulunamadı. ChatGPT/Codex uygulaması kurulu mu?")?);
            // Bilgisayar kontrolü gibi eklentiler okuma iznini aşar
            let ayar = match std::env::var_os("CODEX_HOME").filter(|e| !e.is_empty()) {
                Some(e) => oku_ya_da_bos(&PathBuf::from(e).join("config.toml"))?,
                None => ev_dosyasi(r".codex\config.toml")?,
            };
            if matches!(i.izin, "oku" | "sor") { k.args(["-c", &guvensiz_projeler(&ayar, i.klasor)?]); }
            if !i.eklentiler || i.izin == "oku" {
                k.args(["--disable", "plugins", "--disable", "apps"]);
                for ad in mcp_adlari(&ayar)?.iter().filter(|a| **a != "icarus") {
                    k.args(["-c", &format!("mcp_servers.{ad}.enabled=false")]);
                }
            }
            k.arg("app-server");
            let (korunak, onay) = match i.izin { "max" => ("danger-full-access", "never"), "auto" => ("workspace-write", "on-request"), "sor" => ("workspace-write", "untrusted"), _ => ("read-only", "never") };
            let mut p = json!({"cwd": i.klasor, "sandbox": korunak, "approvalPolicy": onay, "approvalsReviewer": if i.izin == "auto" { "auto_review" } else { "user" }});
            if !i.model.is_empty() { p["model"] = i.model.into() }
            let is = if i.oturum.is_empty() {
                if std::env::var_os("SOHBET_DENEME").is_some() { p["threadSource"] = "icarus".into() } // deneme sohbetleri hafızaya yazılmasın
                "thread/start"
            } else {
                p["threadId"] = i.oturum.into();
                p["excludeTurns"] = true.into();
                if i.catal { "thread/fork" } else { "thread/resume" }
            };
            girdi = [json!({"id": "tanis", "method": "initialize", "params": {"clientInfo": {"name": "sohbet", "version": env!("CARGO_PKG_VERSION")}, "capabilities": {"experimentalApi": true}}}),
                     json!({"method": "initialized"}), json!({"id": "kota", "method": "account/rateLimits/read"}), json!({"id": "oturum", "method": is, "params": p})]
                .iter().map(|v| format!("{v}\n")).collect();
        }
        "antigravity" => {
            k = Command::new(yolda("agy.exe").ok_or("Antigravity (agy) bulunamadı.")?);
            // --no-server olmadan komutlar ortak bir arka plan programında çalışır, Durdur onlara ulaşmaz
            let model = if i.model.is_empty() { "gemini-helium-medium" } else { i.model };
            // Efor bu programda model adının sonundadır
            let model = if i.efor.is_empty() { model.to_string() } else { format!("{}-{}", eforsuz(model).0, i.efor) };
            k.args(["--input-format", "stream-json", "--output-format", "stream-json", "--no-server", "--model", &model]);
            if i.izin == "max" { k.arg("--dangerously-skip-permissions"); } else { k.args(["--mode", "auto"]); }
            if !i.oturum.is_empty() { k.args(["--resume", i.oturum]); }
            if let Some(e) = i.ekler { k.arg("--add-dir").arg(e); }
            girdi = json!({"event": "user", "message": {"content": metin}}).to_string() + "\n";
        }
        "opencode" => k = crate::opencode::komut(i)?,
        // Kota harcamadan deneme: mesaj bir PowerShell komutudur, Claude'un biçiminde yazar
        #[cfg(debug_assertions)]
        "sahte" => { girdi.clear(); k = Command::new("powershell.exe"); k.args(["-NoProfile", "-InputFormat", "None", "-Command", metin.rsplit("Yeni mesaj:\n").next().unwrap()]); }
        s => return Err(format!("Bilinmeyen sağlayıcı: {s}")),
    }
    k.current_dir(i.klasor);
    Ok((k, girdi))
}

fn eforsuz(model: &str) -> (&str, &str) {
    model.rsplit_once('-').filter(|(_, e)| ["low", "medium", "high", "xhigh"].contains(e)).unwrap_or((model, ""))
}

/// Model listesini soran komut; kota harcamaz.
pub fn model_komutu(saglayici: &str) -> Option<(Command, String)> {
    Some(match saglayici {
        "claude" => {
            let mut k = claude_komutu(None)?;
            k.args(CLAUDE_BILGI);
            (k, json!({"type": "control_request", "request_id": "1", "request": {"subtype": "initialize"}}).to_string() + "\n")
        }
        "codex" => {
            let mut k = Command::new(codex_yolu()?);
            k.args(["--disable", "plugins", "--disable", "apps", "app-server"]);
            let g = [json!({"id": 1, "method": "initialize", "params": {"clientInfo": {"name": "sohbet", "version": env!("CARGO_PKG_VERSION")}}}), json!({"method": "initialized"}), json!({"id": 2, "method": "model/list", "params": {}})];
            (k, g.iter().map(|v| format!("{v}\n")).collect())
        }
        "antigravity" => {
            let mut k = Command::new(yolda("agy.exe")?);
            k.arg("models");
            (k, String::new())
        }
        "opencode" => (crate::opencode::model_komutu()?, String::new()),
        _ => return None,
    })
}

/// `model_komutu` çıktısının bu satırında liste var mı?
pub fn model_satiri(satir: &str) -> bool {
    serde_json::from_str::<Value>(satir).is_ok_and(|v| v["type"] == "control_response" || v["id"] == 2)
}

/// [{id, ad, aciklama, eforlar, varsayilan_efor, varsayilan, eski}]
pub fn modeller(saglayici: &str, cikti: &str) -> Value {
    if saglayici == "opencode" { return crate::opencode::modeller(cikti) }
    if saglayici == "antigravity" {
        let mut l: Vec<Value> = Vec::new();
        for (id, ad) in cikti.lines().filter_map(|s| s.trim().split_once('\t')) {
            let (kok, efor) = eforsuz(id);
            let n = l.iter().position(|x| x["id"] == kok).unwrap_or_else(|| {
                let ad = if efor.is_empty() { ad } else { ad.rsplit_once(" (").map_or(ad, |x| x.0) };
                l.push(json!({"id": kok, "ad": ad, "aciklama": "", "eforlar": [], "varsayilan_efor": efor, "varsayilan": kok == "gemini-helium", "eski": false}));
                l.len() - 1
            });
            if efor == "medium" { l[n]["varsayilan_efor"] = efor.into() }
            if let Some(e) = l[n]["eforlar"].as_array_mut().filter(|_| !efor.is_empty()) {
                e.push(efor.into());
                e.sort_by_key(|x| ["low", "medium", "high", "xhigh"].iter().position(|y| x == y));
            }
        }
        return l.into();
    }
    let Some(v) = cikti.lines().filter(|s| model_satiri(s)).find_map(|s| serde_json::from_str::<Value>(s).ok()) else { return json!([]) };
    let dizi = |v: &Value| v.as_array().cloned().unwrap_or_default();
    if saglayici == "codex" {
        return dizi(&v["result"]["data"]).iter().filter(|x| x["hidden"] != true).map(|x| json!({"id": x["model"], "ad": x["displayName"], "aciklama": x["description"], "varsayilan_efor": x["defaultReasoningEffort"], "varsayilan": x["isDefault"], "eski": false,
            "eforlar": dizi(&x["supportedReasoningEfforts"]).iter().map(|e| e["reasoningEffort"].clone()).collect::<Vec<_>>()})).collect::<Vec<_>>().into();
    }
    dizi(&v["response"]["response"]["models"]).iter().map(|x| {
        let varsayilan = x["value"] == "default";
        // Sürüm numarası bazı sürümlerde yalnız açıklamanın başında: "Opus 5.6 · For complex work"
        let surumlu = m(x, "description").split_once(" · ").map_or("", |a| a.0);
        let ad = if varsayilan { if surumlu.is_empty() { "Varsayılan".into() } else { format!("Varsayılan ({surumlu})") } }
            else if surumlu.starts_with(m(x, "displayName")) { surumlu.into() } else { m(x, "displayName").to_string() };
        json!({"id": if varsayilan { "" } else { m(x, "value") }, "ad": ad, "aciklama": x["description"], "eforlar": dizi(&x["supportedEffortLevels"]),
               "varsayilan_efor": "", "varsayilan": varsayilan, "eski": x["overflow"] == true})
    }).collect::<Vec<_>>().into()
}

/// `2027-01-03T11:52:01Z` → 1970'ten beri ms
pub fn iso_ms(s: &str) -> Option<u64> {
    let n: Vec<u64> = s.trim().strip_suffix('Z').or(s.trim().strip_suffix("+00:00"))?.split(['-', 'T', ':']).map(|x| x.split('.').next()?.parse().ok()).collect::<Option<_>>()?;
    let [y, a, g, sa, dk, sn] = n[..] else { return None };
    // Yıl marttan başlatılınca artık gün sona düşer
    let (y, a) = if a > 2 { (y, a - 3) } else { (y.checked_sub(1)?, a + 9) };
    let gun = (y * 365 + y / 4 - y / 100 + y / 400 + (a * 153 + 2) / 5 + g).checked_sub(719_469)?;
    Some((gun * 86400 + sa * 3600 + dk * 60 + sn) * 1000)
}

fn claude_mesaji(metin: &str) -> String {
    json!({"type": "user", "message": {"role": "user", "content": metin}}).to_string() + "\n"
}

/// Çalışan yanıta sokulacak mesaj; o program desteklemiyorsa yok.
pub fn araya_satiri(saglayici: &str, hazir: &Value, metin: &str) -> Option<String> {
    match saglayici {
        "claude" | "sahte" => Some(claude_mesaji(metin)),
        "codex" => Some(json!({"id": format!("araya:{metin}"), "method": "turn/steer", "params": {"threadId": hazir["thread"], "expectedTurnId": hazir["tur"], "input": [{"type": "text", "text": metin}]}}).to_string() + "\n"),
        _ => None,
    }
}

/// Kullanıcının kararı programın beklediği biçimde. `cevaplar`: {soru id: [seçilenler]}
pub fn yanit_satiri(saglayici: &str, ham: &Value, karar: &str, cevaplar: &Value, mesaj: &str) -> Result<String, String> {
    if !matches!(karar, "izin" | "hep" | "ret") { return Err("Karar izin, hep ya da ret olmalı.".into()) }
    let secilen = |id: &str| cevaplar[id].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>();
    let ret_nedeni = if mesaj.is_empty() { "Kullanıcı izin vermedi." } else { mesaj };
    if saglayici == "codex" {
        let p = &ham["params"];
        let r = match (m(ham, "method"), karar) {
            ("item/tool/requestUserInput", _) => {
                let c: serde_json::Map<String, Value> = p["questions"].as_array().into_iter().flatten().map(|q| (m(q, "id").into(), json!({"answers": if karar == "ret" { Vec::new() } else { secilen(m(q, "id")) }}))).collect();
                json!({"answers": c})
            }
            ("item/permissions/requestApproval", "ret") => json!({"permissions": {}}),
            ("item/permissions/requestApproval", _) => json!({"permissions": p["permissions"], "scope": if karar == "hep" { "session" } else { "turn" }}),
            ("mcpServer/elicitation/request", _) => json!({"action": if karar == "ret" { "decline" } else { "accept" }, "content": {}}),
            (_, "ret") => json!({"decision": "decline"}),
            (_, "hep") => json!({"decision": "acceptForSession"}),
            _ => json!({"decision": "accept"}),
        };
        return Ok(json!({"id": ham["id"], "result": r}).to_string() + "\n");
    }
    let g = &ham["request"]["input"];
    let r = if karar == "ret" { json!({"behavior": "deny", "message": ret_nedeni}) }
        else if ham["request"]["tool_name"] == "AskUserQuestion" {
            let mut g = g.clone();
            let c: serde_json::Map<String, Value> = g["questions"].as_array().into_iter().flatten().enumerate().map(|(n, q)| (m(q, "question").into(), secilen(&n.to_string()).join(", ").into())).collect();
            g["answers"] = c.into();
            json!({"behavior": "allow", "updatedInput": g})
        } else {
            let mut r = json!({"behavior": "allow", "updatedInput": g});
            if karar == "hep" {
                // Yalnız bu yanıt boyunca; kullanıcının kalıcı ayar dosyalarına yazılmasın
                let mut o = ham["request"]["permission_suggestions"].as_array().cloned().unwrap_or_default();
                o.iter_mut().for_each(|x| x["destination"] = "session".into());
                r["updatedPermissions"] = o.into();
            }
            r
        };
    Ok(claude_yaniti(ham, r))
}

fn claude_yaniti(ham: &Value, r: Value) -> String {
    json!({"type": "control_response", "response": {"subtype": "success", "request_id": ham["request_id"], "response": r}}).to_string() + "\n"
}

/// Onaylanacak isteğin tamamı: görünmeyen bir kısma izin verilmesin diye kısaltılmaz, alan atlanmaz.
fn alanlar(v: &Value, haric: &[&str]) -> String {
    let yaz = |x: &Value| x.as_str().map_or_else(|| x.to_string(), String::from);
    let l: Vec<(&String, String)> = v.as_object().into_iter().flatten().filter(|(k, x)| !x.is_null() && !haric.contains(&k.as_str())).map(|(k, x)| (k, yaz(x))).collect();
    match &l[..] {
        [(_, tek)] => tek.clone(),
        _ => l.iter().map(|(k, x)| format!("{k}: {x}")).collect::<Vec<_>>().join("\n"),
    }
}

fn degisen_baslik(i: &Value) -> String {
    format!("dosya değişikliği: {}", i["changes"].as_array().into_iter().flatten().map(|x| m(x, "path")).collect::<Vec<_>>().join(", "))
}

/// Her dosyanın yolu, ne yapılacağı, varsa taşınacağı yer ve farkı
fn degisen_tam(i: &Value) -> String {
    i["changes"].as_array().into_iter().flatten().map(|x| {
        let tur = match m(&x["kind"], "type") { "add" => "yeni", "delete" => "silinecek", "update" => "değişecek", t => t };
        let yer = x["kind"]["move_path"].as_str().map(|y| format!(" → {y}")).unwrap_or_default();
        format!("{}{yer} ({tur})\n{}", m(x, "path"), m(x, "diff"))
    }).collect::<Vec<_>>().join("\n")
}

/// Kullanılan yüzde ve sıfırlanma (1970'ten beri ms)
fn pencere(ad: &str, yuzde: Option<f64>, saniye: &Value) -> Option<Value> {
    Some(json!({"ad": ad, "yuzde": yuzde?.round() as u64, "sifirlanma": saniye.as_u64().map(|s| s * 1000)}))
}

/// `agy usage` satırları: ad, pencere, kalan yüzde, sıfırlanma (sekmeyle ayrık)
pub fn agy_kota(c: &str) -> Value {
    c.lines().filter_map(|s| {
        let [grup, ad, kalan, bitis, ..] = s.split('\t').collect::<Vec<_>>()[..] else { return None };
        let kalan: u64 = kalan.trim().strip_suffix('%')?.parse().ok()?;
        let ad = if ad.contains("Five") { "5 saat" } else { "Hafta" };
        Some(json!({"ad": if grup.starts_with("Gemini") { ad.to_string() } else { format!("Claude/GPT {ad}") }, "yuzde": 100u64.saturating_sub(kalan), "sifirlanma": iso_ms(bitis)}))
    }).collect::<Vec<_>>().into()
}

fn m<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}

fn kisalt(s: &str, n: usize) -> String {
    s.trim().chars().take(n).collect()
}

/// `pwsh.exe -Command "git status"` → `git status`
fn sade_komut(s: &str) -> &str {
    let kucuk = s.to_ascii_lowercase();
    let kabuk = ["pwsh", "powershell", "bash", "cmd"].iter().any(|k| kucuk.split(' ').next().is_some_and(|i| i.contains(k)) || kucuk.starts_with('"') && kucuk.split('"').nth(1).is_some_and(|i| i.contains(k)));
    let ic = [" -command ", " -lc ", " -c ", " /c "].iter().filter_map(|a| kucuk.find(a).map(|i| i + a.len())).min();
    match ic { Some(i) if kabuk => s[i..].trim().trim_matches(['"', '\'']), _ => s }
}

#[derive(Default)]
pub struct Cozucu {
    /// Codex oturumu açılınca gönderilecek mesaj
    ilk: Value,
    izin: String,
    oturum: String,
    dolu: u64,
    /// Codex dosya değişiklikleri, (konuşma, adım) → (başlık, tam içerik): izin isteği yalnız bu numaraları verir
    degisiklikler: std::collections::HashMap<(String, String), (String, String)>,
    akti: bool,
    canli_akti: bool,
    son_adim: String,
    /// Claude'un arka planda süren iş sayısı
    arka: usize,
    bekliyor: bool,
    /// Claude bizim mesajımızı işlemeye başladı mı? Sürdürülen oturumda önce eski arka plan işinin bildirimi işlenebilir
    alindi: bool,
}

impl Cozucu {
    pub fn yeni(ilk: Value, izin: String) -> Self {
        Cozucu { ilk, izin, ..Default::default() }
    }

    pub fn isle(&mut self, saglayici: &str, v: &Value) -> Vec<Olay> {
        match saglayici {
            "codex" => self.codex(v),
            "antigravity" => self.antigravity(v),
            "opencode" => self.opencode(v),
            _ => self.claude(v),
        }
    }

    fn claude(&mut self, v: &Value) -> Vec<Olay> {
        let ic = v["parent_tool_use_id"].as_str(); // alt ajanın yaptığı
        let parcalar = || v["message"]["content"].as_array().into_iter().flatten();
        let mut o = Vec::new();
        match m(v, "type") {
            "system" if v["subtype"] == "init" => {
                if std::mem::take(&mut self.bekliyor) { o.push(Olay::Arka(None)) }
                o.extend([Olay::Oturum(m(v, "session_id").into()), Olay::ArayaHazir(Value::Null)]);
            }
            "system" if v["subtype"] == "background_tasks_changed" => {
                self.arka = v["tasks"].as_array().map_or(0, Vec::len);
                if self.bekliyor { o.push(Olay::Arka(Some(self.arka))) }
            }
            "rate_limit_event" => {
                let w = &v["rate_limit_info"]["unifiedWindows"];
                let l: Vec<Value> = [("5 saat", &w["five_hour"]), ("Hafta", &w["seven_day"])].iter().filter_map(|(ad, p)| pencere(ad, p["utilization"].as_f64().map(|y| y * 100.0), &p["resetsAt"])).collect();
                if !l.is_empty() { o.push(Olay::Kota(l.into())) }
            }
            "control_request" => {
                let r = &v["request"];
                if r["subtype"] == "mcp_message" && r["server_name"] == "yonetim" {
                    o.push(Olay::Arac(v["request_id"].clone(), r["message"].clone()));
                } else if r["subtype"] != "can_use_tool" {
                    o.push(Olay::Yaz(json!({"type": "control_response", "response": {"subtype": "error", "request_id": v["request_id"], "error": "desteklenmiyor"}}).to_string() + "\n"));
                } else if r["tool_name"] == "AskUserQuestion" {
                    let l: Vec<Value> = r["input"]["questions"].as_array().into_iter().flatten().enumerate().map(|(n, q)| json!({"id": n.to_string(), "soru": q["question"], "baslik": q["header"], "coklu": q["multiSelect"] == true,
                        "secenekler": q["options"].as_array().into_iter().flatten().map(|s| json!({"ad": s["label"], "aciklama": s["description"]})).collect::<Vec<_>>()})).collect();
                    o.push(Olay::Soru(json!({"id": v["request_id"], "tur": "soru", "sorular": l}), v.clone()));
                } else if self.izin == "oku" {
                    o.push(Olay::Yaz(claude_yaniti(v, json!({"behavior": "deny", "message": "Bu sohbet yalnız okuma izninde."}))));
                } else {
                    let baslik = kisalt(&format!("{} {}", m(r, "tool_name"), ["file_path", "description"].iter().map(|k| m(&r["input"], k)).find(|s| !s.is_empty()).unwrap_or("")), 300);
                    o.push(Olay::Soru(json!({"id": v["request_id"], "tur": "izin", "baslik": baslik, "ayrinti": alanlar(&r["input"], &[])}), v.clone()));
                }
            }
            "control_cancel_request" => o.push(Olay::SoruBitti(m(v, "request_id").into())),
            "user" if v["isReplay"] == true => {
                self.alindi = true;
                o.push(Olay::ArayaAlindi(m(&v["message"], "content").into()));
            }
            "stream_event" if ic.is_none() => {
                let e = &v["event"];
                if e["type"] == "message_start" && self.akti { o.push(Olay::Metin("\n\n".into())) }
                if e["delta"]["type"] == "text_delta" {
                    (self.akti, self.canli_akti) = (true, true);
                    o.push(Olay::Metin(m(&e["delta"], "text").into()));
                }
            }
            "assistant" => for b in parcalar() {
                if ic.is_none() {
                    let u = |k: &str| v["message"]["usage"][k].as_u64().unwrap_or(0);
                    self.dolu = u("input_tokens") + u("cache_read_input_tokens") + u("cache_creation_input_tokens") + u("output_tokens");
                }
                if b["type"] == "tool_use" {
                    let g = &b["input"];
                    let hedef = ["command", "file_path", "pattern", "url", "query", "description"].iter().map(|k| m(g, k)).find(|s| !s.is_empty()).unwrap_or("");
                    let mut a = json!({"id": b["id"], "title": kisalt(&format!("{} {hedef}", m(b, "name")), 300), "status": "running"});
                    if let Some(u) = ic { a["parent"] = u.into() }
                    if matches!(m(b, "name"), "Agent" | "Task") { a["agent"] = b["id"].clone() }
                    o.push(Olay::Adim(a));
                } else if b["type"] == "text" && ic.is_none() && !self.canli_akti {
                    self.akti = true;
                    o.push(Olay::Metin(m(b, "text").into()));
                }
            },
            "user" => for b in parcalar().filter(|b| b["type"] == "tool_result") {
                let c = &b["content"];
                let cikti = match c.as_array() {
                    Some(a) => a.iter().map(|x| m(x, "text")).collect::<Vec<_>>().join("\n"),
                    None => c.as_str().unwrap_or_default().into(),
                };
                o.push(Olay::Adim(json!({"id": b["tool_use_id"], "detail": cikti, "status": if b["is_error"] == true { "error" } else { "done" }})));
            },
            "result" => {
                let u = |k: &str| v["usage"][k].as_u64().unwrap_or(0);
                o.push(Olay::Kullanim(u("input_tokens") + u("cache_read_input_tokens") + u("cache_creation_input_tokens"), u("output_tokens")));
                let sinir = v["modelUsage"].as_object().into_iter().flatten().max_by_key(|(_, x)| x["cacheReadInputTokens"].as_u64()).and_then(|(_, x)| x["contextWindow"].as_u64());
                if let Some(s) = sinir && self.dolu > 0 { o.push(Olay::Doluluk(self.dolu, s)) }
                // Eski bir işin bildirimi için açılan tur: bizim yanıtımız daha gelmedi
                if !self.alindi && v["origin"]["kind"] == "task-notification" { return o }
                self.alindi = true;
                let son = m(v, "result");
                if v["is_error"] == true { o.push(Olay::Hata(if son.is_empty() { "Claude yanıt vermedi." } else { son }.into())) }
                else if !self.akti && !son.is_empty() { o.push(Olay::Metin(son.into())) }
                self.bekliyor = self.arka > 0 && v["is_error"] != true;
                o.push(if self.bekliyor { Olay::Arka(Some(self.arka)) } else { Olay::Bitti });
            }
            _ => {}
        }
        o
    }

    /// app-server iletileri: `method` + `id` bize soru, yalnız `method` olay, yalnız `id` bizim isteğimizin yanıtı.
    fn codex(&mut self, v: &Value) -> Vec<Olay> {
        let p = &v["params"];
        let yontem = m(v, "method");
        if yontem.is_empty() {
            let hata = v["error"]["message"].as_str();
            let id = m(v, "id");
            return match (id, hata) {
                ("oturum", None) => {
                    self.oturum = m(&v["result"]["thread"], "id").into();
                    self.ilk["threadId"] = self.oturum.as_str().into();
                    vec![Olay::Oturum(self.oturum.clone()), Olay::Yaz(json!({"id": "tur", "method": "turn/start", "params": self.ilk}).to_string() + "\n")]
                }
                ("tanis" | "oturum" | "tur", Some(h)) => vec![Olay::Hata(format!("Codex: {h}")), Olay::Bitti],
                ("kota", None) => codex_kota(&v["result"]["rateLimits"]),
                _ => id.strip_prefix("araya:").map(|t| if hata.is_some() { Olay::ArayaOlmadi(t.into()) } else { Olay::ArayaAlindi(t.into()) }).into_iter().collect(),
            };
        }
        if !v["id"].is_null() { return vec![self.codex_soru(v)] }
        if yontem == "serverRequest/resolved" { return vec![Olay::SoruBitti(p["requestId"].to_string())] }
        if yontem == "account/rateLimits/updated" { return codex_kota(&p["rateLimits"]) }
        // Alt ajan da izin isteyebilir: değişikliği aşağıdaki elemeden önce saklanır
        let i = &p["item"];
        if i["type"] == "fileChange" {
            let anahtar = (m(p, "threadId").to_string(), m(i, "id").to_string());
            if yontem == "item/completed" { self.degisiklikler.remove(&anahtar); } else { self.degisiklikler.insert(anahtar, (degisen_baslik(i), degisen_tam(i))); }
        }
        // Alt ajanların kendi konuşması karışmasın
        if p["threadId"] != self.oturum.as_str() { return Vec::new() }
        match yontem {
            "turn/started" => vec![Olay::ArayaHazir(json!({"thread": self.oturum, "tur": p["turn"]["id"]}))],
            "item/agentMessage/delta" => {
                let yeni = self.son_adim != m(p, "itemId");
                self.son_adim = m(p, "itemId").into();
                let bas = if yeni && std::mem::replace(&mut self.akti, true) { "\n\n" } else { "" };
                vec![Olay::Metin(format!("{bas}{}", m(p, "delta")))]
            }
            "thread/tokenUsage/updated" => {
                let u = &p["tokenUsage"];
                let son = |k: &str| u["last"][k].as_u64().unwrap_or(0);
                let mut o = vec![Olay::Kullanim(son("inputTokens"), son("outputTokens"))];
                if let Some(s) = u["modelContextWindow"].as_u64() { o.push(Olay::Doluluk(son("totalTokens"), s)) }
                o
            }
            "error" if p["willRetry"] != true => vec![Olay::Hata(format!("Codex: {}", m(&p["error"], "message")))],
            "turn/completed" => {
                let t = &p["turn"];
                let mut o = Vec::new();
                if t["status"] != "completed" { o.push(Olay::Hata(format!("Codex: {}", t["error"]["message"].as_str().unwrap_or("yanıt yarıda kesildi")))) }
                o.push(Olay::Bitti);
                o
            }
            "item/started" | "item/completed" => self.codex_adim(&p["item"], yontem == "item/completed"),
            _ => Vec::new(),
        }
    }

    fn codex_adim(&mut self, i: &Value, bitti: bool) -> Vec<Olay> {
        let durum = match m(i, "status") { "failed" | "declined" => "error", _ if bitti => "done", _ => "running" };
        let (baslik, ayrinti) = match m(i, "type") {
            // Akmadan gelen mesaj
            "agentMessage" if bitti && self.son_adim != m(i, "id") && !m(i, "text").is_empty() => {
                let bas = if std::mem::replace(&mut self.akti, true) { "\n\n" } else { "" };
                return vec![Olay::Metin(format!("{bas}{}", m(i, "text")))];
            }
            "commandExecution" => (format!("$ {}", sade_komut(m(i, "command"))), m(i, "aggregatedOutput").to_string()),
            "fileChange" => (degisen_baslik(i), degisen_tam(i)),
            "mcpToolCall" => (format!("{}.{}", m(i, "server"), m(i, "tool")), String::new()),
            "webSearch" => (format!("web: {}", m(i, "query")), String::new()),
            "imageView" => (format!("resim: {}", m(i, "path")), String::new()),
            "contextCompaction" => ("Sohbet özetlenip kısaltıldı".into(), String::new()),
            "collabAgentToolCall" if i["tool"] == "spawnAgent" => {
                let ajan = i["receiverThreadIds"][0].as_str().unwrap_or("-");
                return vec![Olay::Adim(json!({"id": i["id"], "title": "Alt ajan", "detail": m(i, "prompt"), "agent": ajan, "status": durum}))];
            }
            _ => return Vec::new(),
        };
        let hata = i["exitCode"].as_i64().is_some_and(|k| k != 0);
        vec![Olay::Adim(json!({"id": i["id"], "title": kisalt(&baslik, 300), "detail": ayrinti, "status": if hata { "error" } else { durum }}))]
    }

    fn codex_soru(&self, v: &Value) -> Olay {
        let p = &v["params"];
        let id = v["id"].to_string();
        let izin = |baslik: String, ayrinti: String| Olay::Soru(json!({"id": id, "tur": "izin", "baslik": kisalt(&baslik, 300), "ayrinti": ayrinti}), v.clone());
        const IC: &[&str] = &["threadId", "turnId", "itemId", "approvalId", "startedAtMs", "reason", "commandActions", "availableDecisions"];
        match m(v, "method") {
            "item/tool/requestUserInput" => {
                let l: Vec<Value> = p["questions"].as_array().into_iter().flatten().map(|q| json!({"id": q["id"], "soru": q["question"], "baslik": q["header"], "coklu": false,
                    "secenekler": q["options"].as_array().into_iter().flatten().map(|s| json!({"ad": s["label"], "aciklama": s["description"]})).collect::<Vec<_>>()})).collect();
                let mut g = json!({"id": id, "tur": "soru", "sorular": l});
                // Codex araç onayını da bu yolla sorar; yönetici onu cevaplayamaz
                if arac_onayi(p) { g["yalniz_kullanici"] = true.into() }
                Olay::Soru(g, v.clone())
            }
            t if !matches!(t, "item/commandExecution/requestApproval" | "item/fileChange/requestApproval" | "item/permissions/requestApproval" | "mcpServer/elicitation/request") =>
                Olay::Yaz(json!({"id": v["id"], "error": {"code": -32601, "message": "desteklenmiyor"}}).to_string() + "\n"),
            _ if self.izin == "oku" => Olay::Yaz(yanit_satiri("codex", v, "ret", &Value::Null, "").unwrap_or_default()),
            "item/commandExecution/requestApproval" => izin(m(p, "reason").into(), alanlar(p, IC)),
            "item/fileChange/requestApproval" => {
                let (baslik, fark) = self.degisiklikler.get(&(m(p, "threadId").into(), m(p, "itemId").into())).cloned()
                    .unwrap_or(("dosya değişikliği".into(), "DİKKAT: Codex neyi değiştireceğini bildirmedi, içerik bilinmiyor.".into()));
                izin(baslik, [m(p, "reason"), &alanlar(p, IC), &fark].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n"))
            }
            "item/permissions/requestApproval" => izin(format!("Ek izin: {}", m(p, "reason")), alanlar(p, IC)),
            _ => izin(format!("{} soruyor", m(p, "serverName")), alanlar(p, IC)),
        }
    }

    /// Parçalar bütün gelir, harf harf akmaz.
    fn opencode(&mut self, v: &Value) -> Vec<Olay> {
        let p = &v["part"];
        let mut o = Vec::new();
        if self.oturum.is_empty() && !m(v, "sessionID").is_empty() { self.oturum = m(v, "sessionID").into(); o.push(Olay::Oturum(self.oturum.clone())) }
        match m(v, "type") {
            "text" if !m(p, "text").trim().is_empty() => {
                let bas = if std::mem::replace(&mut self.akti, true) { "\n\n" } else { "" };
                o.push(Olay::Metin(format!("{bas}{}", m(p, "text"))));
            }
            "tool_use" => {
                let s = &p["state"];
                let ilk = || s["input"].as_object().into_iter().flatten().find_map(|(_, v)| v.as_str().filter(|v| !v.is_empty())).unwrap_or("");
                let baslik = match m(p, "tool") { "shell" | "bash" => format!("$ {}", m(&s["input"], "command")), a => format!("{} {}", kisalt(a, 40), ilk()) };
                let durum = match m(s, "status") { "completed" => "done", "error" => "error", _ => "running" };
                let cikti = if m(s, "output").is_empty() { m(s, "error") } else { m(s, "output") };
                o.push(Olay::Adim(json!({"id": m(p, "id"), "title": kisalt(&baslik, 300), "detail": cikti, "status": durum})));
            }
            "step_finish" => {
                let t = |k: &str| p["tokens"][k].as_u64().unwrap_or(0);
                o.push(Olay::Kullanim(t("input") + p["tokens"]["cache"]["read"].as_u64().unwrap_or(0), t("output") + t("reasoning")));
                if m(p, "reason") != "tool-calls" { o.push(Olay::Bitti) }
            }
            "error" => o.push(Olay::Hata(crate::opencode::hata(&v["error"]))),
            _ => {}
        }
        o
    }

    fn antigravity(&mut self, v: &Value) -> Vec<Olay> {
        let s = &v["step_update"];
        let no = s["step_index"].to_string();
        if v["event"] == "init" { return vec![Olay::Oturum(m(v, "conversation_id").into())] }
        if v["event"] == "result" {
            let r = &v["result"];
            let mut o = Vec::new();
            if r["status"] != "SUCCESS" { o.push(Olay::Hata(format!("Gemini: {}", if m(r, "error").is_empty() { "yanıt vermedi" } else { m(r, "error") }))) }
            else if !self.akti && !m(r, "response").is_empty() { o.push(Olay::Metin(m(r, "response").into())) }
            o.push(Olay::Bitti);
            return o;
        }
        match m(s, "step_type") {
            "agent_response" => {
                let u = |k: &str| s["usage"][k].as_u64().unwrap_or(0);
                let mut o = Vec::new();
                let (g, c) = (u("input_tokens") + u("cache_read_tokens"), u("output_tokens"));
                if g + c > 0 { o.push(Olay::Kullanim(g, c)) }
                if !m(s, "text_delta").is_empty() {
                    let bas = if self.akti && self.son_adim != no { "\n\n" } else { "" };
                    o.push(Olay::Metin(format!("{bas}{}", m(s, "text_delta"))));
                    (self.akti, self.son_adim) = (true, no);
                }
                o
            }
            "tool" => {
                let a = &s["tool_info"];
                let p = &a["parameters"];
                let baslik = match m(p, "CommandLine") {
                    "" => format!("{} {}", m(s, "tool_name"), p.as_object().into_iter().flatten().find_map(|(_, v)| v.as_str().filter(|v| !v.is_empty())).unwrap_or("")),
                    k => format!("$ {k}"),
                };
                let durum = match s["state"].as_str() { Some("DONE") => "done", Some("ACTIVE" | "PENDING") | None => "running", _ => "error" };
                vec![Olay::Adim(json!({"id": no, "title": kisalt(&baslik, 300), "detail": m(a, "output"), "status": durum}))]
            }
            _ => Vec::new(),
        }
    }
}

fn arac_onayi(p: &Value) -> bool {
    p["questions"].as_array().into_iter().flatten().any(|q| m(q, "id").starts_with("mcp_tool_call_approval"))
}

fn codex_kota(r: &Value) -> Vec<Olay> {
    let ad = |p: &Value| match p["windowDurationMins"].as_u64() { Some(300) => "5 saat".to_string(), Some(10080) => "Hafta".into(), Some(d) => format!("{} saat", d / 60), None => "Kota".into() };
    let l: Vec<Value> = ["primary", "secondary"].iter().filter_map(|k| pencere(&ad(&r[k]), r[k]["usedPercent"].as_f64(), &r[k]["resetsAt"])).collect();
    if l.is_empty() { Vec::new() } else { vec![Olay::Kota(l.into())] }
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn kota_is_calistirmadan_okunur() {
        let b = r#"{"type":"control_response","response":{"request_id":"initialize","response":{"account":{"subscriptionType":"Claude Pro"}}}}"#;
        let u = r#"{"type":"control_response","response":{"request_id":"get_usage","response":{"rate_limits":{"five_hour":{"utilization":6,"resets_at":"1970-01-02T00:00:00+00:00"},"seven_day":null}}}}"#;
        assert!(!kota_satiri(b) && kota_satiri(u));
        assert_eq!(kota_oku(&format!("{b}\n{u}")), Some((json!([{"ad": "5 saat", "yuzde": 6, "sifirlanma": 86_400_000}]), true)));
        assert_eq!(kota_oku(&b.replace(r#""subscriptionType":"Claude Pro""#, r#""tokenSource":"none""#)), Some((json!([]), false)));
        assert_eq!(kota_oku(r#"{"id":2,"result":{"rateLimits":{"primary":{"usedPercent":15,"windowDurationMins":300,"resetsAt":10}}}}"#).unwrap().0[0]["yuzde"], 15);
        assert_eq!(kota_oku(""), None);
    }

    #[test]
    fn claude_akisi() {
        let mut c = Cozucu::default();
        let mut hepsi = Vec::new();
        for v in [json!({"type": "system", "subtype": "init", "session_id": "s1"}),
                  json!({"type": "stream_event", "event": {"type": "message_start"}}),
                  json!({"type": "stream_event", "event": {"type": "content_block_delta", "delta": {"type": "text_delta", "text": "Mer"}}}),
                  json!({"type": "stream_event", "parent_tool_use_id": "x", "event": {"type": "content_block_delta", "delta": {"type": "text_delta", "text": "gizli"}}}),
                  json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "Mer"}, {"type": "tool_use", "id": "t1", "name": "Read", "input": {"file_path": "a.rs"}}]}}),
                  json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "t1", "content": [{"type": "text", "text": "içerik"}]}]}}),
                  json!({"type": "result", "result": "Mer", "usage": {"input_tokens": 2, "cache_read_input_tokens": 3, "output_tokens": 1}})] {
            hepsi.extend(c.isle("claude", &v));
        }
        assert_eq!(hepsi, [Olay::Oturum("s1".into()), Olay::ArayaHazir(Value::Null), Olay::Metin("Mer".into()), Olay::Adim(json!({"id": "t1", "title": "Read a.rs", "status": "running"})),
                           Olay::Adim(json!({"id": "t1", "detail": "içerik", "status": "done"})), Olay::Kullanim(5, 1), Olay::Bitti]);
    }

    #[test]
    fn claude_arka_plan_isi() {
        let sonuc = |kim: &str| json!({"type": "result", "result": "", "origin": {"kind": kim}});
        let isler = |n: usize| json!({"type": "system", "subtype": "background_tasks_changed", "tasks": vec![json!({}); n]});
        let init = json!({"type": "system", "subtype": "init", "session_id": "s"});
        let durum = |c: &mut Cozucu, v: &Value| c.isle("claude", v).into_iter().filter(|o| matches!(o, Olay::Bitti | Olay::Arka(_))).collect::<Vec<_>>();
        let mut c = Cozucu::default();
        // Yarım kalmış eski işin bildirimi yanıt sayılmaz
        assert_eq!(durum(&mut c, &sonuc("task-notification")), []);
        durum(&mut c, &json!({"type": "user", "isReplay": true, "message": {"content": "x"}}));
        // İş sürerken biten tur son değildir; bildirimle açılan tur bitince biter
        durum(&mut c, &isler(1));
        assert_eq!(durum(&mut c, &sonuc("human")), [Olay::Arka(Some(1))]);
        assert_eq!(durum(&mut c, &isler(0)), [Olay::Arka(Some(0))]);
        assert_eq!(durum(&mut c, &init), [Olay::Arka(None)]);
        assert_eq!(durum(&mut c, &sonuc("task-notification")), [Olay::Bitti]);
    }

    #[test]
    fn opencode_akisi() {
        let mut c = Cozucu::yeni(Value::Null, "max".into());
        let mut i = |v: Value| c.isle("opencode", &v);
        assert_eq!(i(json!({"type": "step_start", "sessionID": "ses_1", "part": {}})), [Olay::Oturum("ses_1".into())]);
        assert_eq!(i(json!({"type": "tool_use", "sessionID": "ses_1", "part": {"id": "c1", "tool": "shell", "state": {"status": "completed", "input": {"command": "dir"}, "output": "a"}}})), [Olay::Adim(json!({"id": "c1", "title": "$ dir", "detail": "a", "status": "done"}))]);
        assert_eq!(i(json!({"type": "step_finish", "sessionID": "ses_1", "part": {"reason": "tool-calls", "tokens": {"input": 5, "output": 2, "reasoning": 1, "cache": {"read": 3}}}})), [Olay::Kullanim(8, 3)]);
        assert_eq!(i(json!({"type": "text", "sessionID": "ses_1", "part": {"text": "tamam"}})), [Olay::Metin("tamam".into())]);
        assert!(i(json!({"type": "step_finish", "part": {"reason": "stop", "tokens": {}}})).contains(&Olay::Bitti));
        assert!(matches!(&i(json!({"type": "error", "error": {"type": "provider.free-limit", "message": "x"}}))[..], [Olay::Hata(h)] if h.contains("ücretsiz")));
    }

    #[test]
    fn codex_ve_antigravity_akisi() {
        let mut c = Cozucu { ilk: json!({"input": []}), izin: "sor".into(), ..Default::default() };
        let o = c.isle("codex", &json!({"id": "oturum", "result": {"thread": {"id": "T"}}}));
        assert!(o[0] == Olay::Oturum("T".into()) && matches!(&o[1], Olay::Yaz(s) if s.contains(r#""threadId":"T""#)));
        let mut olay = |yontem: &str, p: Value| c.isle("codex", &json!({"method": yontem, "params": p}));
        let komut = |cikis: Value| json!({"threadId": "T", "item": {"id": "1", "type": "commandExecution", "command": "\"C:\\pwsh.exe\" -Command 'git status'", "aggregatedOutput": "temiz", "exitCode": cikis}});
        assert_eq!(olay("item/completed", komut(json!(1))), [Olay::Adim(json!({"id": "1", "title": "$ git status", "detail": "temiz", "status": "error"}))]);
        assert_eq!(sade_komut("cargo test -c x"), "cargo test -c x");
        let parca = |id: &str, t: &str| json!({"threadId": t, "itemId": id, "delta": "a"});
        assert_eq!(olay("item/agentMessage/delta", parca("x", "T")), [Olay::Metin("a".into())]);
        assert_eq!(olay("item/agentMessage/delta", parca("y", "T")), [Olay::Metin("\n\na".into())]);
        assert!(olay("item/agentMessage/delta", parca("z", "alt ajan")).is_empty());
        assert!(olay("item/completed", json!({"threadId": "T", "item": {"id": "y", "type": "agentMessage", "text": "a"}})).is_empty());
        assert_eq!(olay("account/rateLimits/updated", json!({"rateLimits": {"primary": {"usedPercent": 19, "windowDurationMins": 300, "resetsAt": 5}}})), [Olay::Kota(json!([{"ad": "5 saat", "yuzde": 19, "sifirlanma": 5000}]))]);
        let soru = json!({"id": 0, "method": "item/commandExecution/requestApproval", "params": {"command": "rm x", "reason": "neden"}});
        assert_eq!(c.isle("codex", &soru), [Olay::Soru(json!({"id": "0", "tur": "izin", "baslik": "neden", "ayrinti": "rm x"}), soru.clone())]);
        // Onay sorusunda hiçbir şey gizli kalmaz: alt ajanın değişikliği, taşıma yeri, bağlantının parametreleri
        let ayrinti = |o: &[Olay]| match &o[0] { Olay::Soru(g, _) => g["ayrinti"].as_str().unwrap().to_string(), _ => panic!("soru değil") };
        assert!(c.isle("codex", &json!({"method": "item/started", "params": {"threadId": "alt", "item": {"id": "1", "type": "fileChange", "changes": [{"path": "a.rs", "kind": {"type": "update", "move_path": "b.rs"}, "diff": "+x"}]}}})).is_empty());
        let dosya = |t: &str| json!({"id": 1, "method": "item/fileChange/requestApproval", "params": {"threadId": t, "itemId": "1"}});
        assert_eq!(ayrinti(&c.isle("codex", &dosya("alt"))), "a.rs → b.rs (değişecek)\n+x");
        assert!(ayrinti(&c.isle("codex", &dosya("T"))).contains("bilinmiyor"));
        assert!(ayrinti(&c.isle("codex", &json!({"id": 2, "method": "mcpServer/elicitation/request", "params": {"serverName": "s", "message": "m", "_meta": {"yol": "gizli.txt"}}}))).contains("gizli.txt"));
        c.izin = "oku".into();
        assert!(matches!(&c.isle("codex", &soru)[0], Olay::Yaz(s) if s.contains("decline")));
        let mut c = Cozucu::default();
        let o = c.isle("antigravity", &json!({"event": "step", "step_update": {"step_index": 2, "step_type": "tool", "tool_name": "view_file", "tool_info": {"parameters": {"Path": "a.rs"}}, "state": "ACTIVE"}}));
        assert_eq!(o, [Olay::Adim(json!({"id": "2", "title": "view_file a.rs", "detail": "", "status": "running"}))]);
        assert_eq!(c.isle("antigravity", &json!({"event": "result", "result": {"status": "SUCCESS", "response": "tamam"}})), [Olay::Metin("tamam".into()), Olay::Bitti]);
    }

    #[test]
    fn sorular_yanitlanir() {
        let ham = json!({"type": "control_request", "request_id": "r", "request": {"subtype": "can_use_tool", "tool_name": "AskUserQuestion", "input": {"questions": [{"question": "Renk?", "options": [{"label": "Mavi"}]}]}}});
        let mut c = Cozucu::default();
        assert!(matches!(&c.isle("claude", &ham)[0], Olay::Soru(g, _) if g["tur"] == "soru" && g["sorular"][0]["secenekler"][0]["ad"] == "Mavi"));
        let y: Value = serde_json::from_str(&yanit_satiri("claude", &ham, "izin", &json!({"0": ["Mavi"]}), "").unwrap()).unwrap();
        assert_eq!(y["response"]["response"]["updatedInput"]["answers"]["Renk?"], "Mavi");
        let yaz = json!({"type": "control_request", "request_id": "r", "request": {"subtype": "can_use_tool", "tool_name": "Write", "input": {"file_path": "a"}, "permission_suggestions": [{"type": "setMode", "destination": "localSettings"}]}});
        let gizli = json!({"type": "control_request", "request_id": "r", "request": {"subtype": "can_use_tool", "tool_name": "Bash", "input": {"command": "x".repeat(9000) + "SON", "dangerouslyDisableSandbox": true}}});
        assert!(matches!(&c.isle("claude", &gizli)[0], Olay::Soru(g, _) if ["SON", "dangerouslyDisableSandbox: true"].iter().all(|s| g["ayrinti"].as_str().unwrap().contains(s))));
        let y = yanit_satiri("claude", &yaz, "hep", &Value::Null, "").unwrap();
        assert!(y.contains(r#""destination":"session""#) && !y.contains("localSettings"));
        assert!(yanit_satiri("claude", &yaz, "belki", &Value::Null, "").is_err());
        c.izin = "oku".into();
        assert!(matches!(&c.isle("claude", &yaz)[0], Olay::Yaz(s) if s.contains("deny")));
        assert_eq!(agy_kota("Gemini Models\tWeekly Limit Remaining\t94%\t2027-01-03T11:52:01Z\nGemini Models\tFive Hour Limit Remaining\t101%\t")[0]["yuzde"], 6);
    }

    #[test]
    fn model_listesi_okunur() {
        assert_eq!((iso_ms("1970-01-02T00:00:01Z"), iso_ms("2024-02-29T00:00:00Z"), iso_ms("yarın")), (Some(86_401_000), Some(1_709_164_800_000), None));
        let l = modeller("antigravity", "Fetching available models...\nx-1-xhigh\tX (XHigh)\nx-1-low\tX (Low)\nx-1-medium\tX (Medium)\nduz\tDüz\n");
        assert_eq!((&l[0]["id"], &l[0]["ad"], &l[0]["eforlar"], &l[0]["varsayilan_efor"]), (&json!("x-1"), &json!("X"), &json!(["low", "medium", "xhigh"]), &json!("medium")));
        assert_eq!((&l[1]["id"], &l[1]["eforlar"]), (&json!("duz"), &json!([])));
        let l = modeller("codex", r#"{"id":2,"result":{"data":[{"model":"g","displayName":"G","isDefault":true,"hidden":false,"defaultReasoningEffort":"low","supportedReasoningEfforts":[{"reasoningEffort":"low"}]}]}}"#);
        assert_eq!((&l[0]["id"], &l[0]["eforlar"]), (&json!("g"), &json!(["low"])));
        let l = modeller("claude", r#"{"type":"control_response","response":{"response":{"models":[{"value":"default"},{"value":"opus","displayName":"Opus","description":"Opus 5.6 · x","supportedEffortLevels":["low"]},{"value":"h","displayName":"Haiku","description":"Hızlı"}]}}}"#);
        assert_eq!((&l[0]["id"], &l[1]["ad"], &l[1]["eforlar"], &l[2]["ad"]), (&json!(""), &json!("Opus 5.6"), &json!(["low"]), &json!("Haiku")));
    }

    #[test]
    fn eski_konusma_kopyadan_surer() {
        let i = |saglayici, catal| Istek { saglayici, model: "", efor: "", izin: "auto", klasor: Path::new(r"C:\"), oturum: "abc", catal, eklentiler: false, ekler: None, hesap: None };
        for catal in [false, true] {
            if let Ok((k, _)) = komut(&i("claude", catal), "x") { assert_eq!(k.get_args().any(|a| a == "--fork-session"), catal) }
            if let Ok((_, g)) = komut(&i("codex", catal), "x") { assert_eq!((g.contains("thread/fork"), g.contains("thread/resume")), (catal, !catal)) }
        }
    }

    #[test]
    fn yalniz_kayip_oturum_birakilir() {
        for h in ["No conversation found with session ID: 1", "Error: thread/resume failed: no rollout found for thread id 1", "error: conversation \"1\" not found"] { assert!(oturum_kayip(h)) }
        for h in ["You've hit your usage limit", "API Error: 529 overloaded", "model not found", ""] { assert!(!oturum_kayip(h)) }
    }

    #[test]
    fn girdiler_denetlenir() {
        let k = std::env::temp_dir();
        let i = |model: &'static str, izin: &'static str, saglayici: &'static str| dogrula(&Istek { saglayici, model, efor: "", izin, klasor: &k, oturum: "", catal: false, eklentiler: false, ekler: None, hesap: None }).is_ok();
        assert!(i("claude-opus-5-6[1m]", "max", "claude") && i("", "oku", "codex"));
        assert!(!i("--dangerously", "oku", "claude") && !i("a b", "oku", "claude") && !i("", "hepsi", "claude") && !i("", "oku", "antigravity") && !i("", "oku", "yok"));
        let adlar = mcp_adlari("[mcp_servers.a-b]\nx=1\n[mcp_servers.a-b.env]\n[mcp_servers.\"tirnak\"]\n[ mcp_servers . icarus ]\n[features]").unwrap();
        assert!(adlar.len() == 3 && ["a-b", "tirnak", "icarus"].iter().all(|a| adlar.iter().any(|b| b == a)));
        assert_eq!(guvensiz_projeler("[projects.'C:\\a']\ntrust_level='trusted'", Path::new("D:\\Yeni")).unwrap(), r#"projects={"C:\\a"={trust_level="untrusted"},"d:\\"={trust_level="untrusted"},"d:\\yeni"={trust_level="untrusted"}}"#);
        assert_eq!(yalniz_icarus(r#"{"mcpServers":{"icarus":{"command":"p"},"b":{}}}"#).unwrap(), r#"{"mcpServers":{"icarus":{"command":"p"}}}"#);
        assert!(mcp_adlari("[mcp_servers.\"a.b\"]").is_err() && mcp_adlari("bozuk [").is_err());
    }
}
