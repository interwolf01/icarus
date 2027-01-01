//! Motorla bağlantı (`PROTOKOL.md`). Kapalıysa motoru başlatır, koparsa yeniden bağlanır.
use crate::trf;
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpStream,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

pub struct Motor(Arc<Mutex<Option<TcpStream>>>);

pub fn ev() -> PathBuf {
    std::env::var_os("SOHBET_EV").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Sohbet"))
}

fn baglan() -> Option<TcpStream> {
    let b: Value = serde_json::from_slice(&std::fs::read(ev().join("baglanti.json")).ok()?).ok()?;
    let mut s = TcpStream::connect_timeout(&([127, 0, 0, 1], b["port"].as_u64()? as u16).into(), Duration::from_secs(2)).ok()?;
    s.set_nodelay(true).ok()?;
    s.write_all(format!("{}\n", json!({"anahtar": b["anahtar"]})).as_bytes()).ok()?;
    Some(s)
}

fn calistir() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|h| h.to_string())?.with_file_name("sohbet-motor.exe");
    const PENCERESIZ: u32 = 0x0800_0000;
    Command::new(&exe).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(PENCERESIZ).spawn()
        .map(drop).map_err(|h| trf!("Motor başlatılamadı ({}): {}", exe.display(), h))
}

impl Motor {
    /// `al`, gelenleri en çok 30 ms'de bir toplu alır. Bağlantı olayları: `baglandi`, `koptu`, `motor_yok`.
    pub fn baslat(al: impl Fn(Vec<Value>) + Send + 'static) -> Self {
        let yaz = Arc::new(Mutex::new(None));
        let (yolla, kuyruk) = mpsc::channel::<Value>();
        std::thread::spawn(move || while let Ok(ilk) = kuyruk.recv() {
            std::thread::sleep(Duration::from_millis(30));
            al(std::iter::once(ilk).chain(kuyruk.try_iter()).collect());
        });
        let y = yaz.clone();
        std::thread::spawn(move || loop {
            let Some(s) = baglan() else {
                if let Err(h) = calistir() { let _ = yolla.send(json!({"olay": "motor_yok", "hata": h})); std::thread::sleep(Duration::from_secs(5)); }
                // Yeni motorun dosyasını yazması beklenir
                for _ in 0..20 { std::thread::sleep(Duration::from_millis(100)); if baglan().is_some() { break } }
                continue;
            };
            let Ok(k) = s.try_clone() else { continue };
            *y.lock().unwrap() = Some(k);
            let _ = yolla.send(json!({"olay": "baglandi"}));
            for l in BufReader::new(s).lines().map_while(Result::ok) {
                if let Ok(v) = serde_json::from_str(&l) && yolla.send(v).is_err() { return }
            }
            *y.lock().unwrap() = None;
            let _ = yolla.send(json!({"olay": "koptu"}));
            std::thread::sleep(Duration::from_millis(500));
        });
        Motor(yaz)
    }

    /// Son yazılanlar motora ulaşmadan süreç ölmesin: yazma ucu kapanır, motor hepsini işleyip bağlantıyı bitirince (en çok 2 sn) döner.
    pub fn kapat(&self) {
        if let Some(s) = self.0.lock().unwrap().as_ref() { let _ = s.shutdown(std::net::Shutdown::Write); }
        for _ in 0..200 {
            if self.0.lock().unwrap().is_none() { return }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    pub fn yolla(&self, v: &Value) -> bool {
        self.0.lock().unwrap().as_mut().is_some_and(|s| s.write_all(format!("{v}\n").as_bytes()).is_ok())
    }
}
