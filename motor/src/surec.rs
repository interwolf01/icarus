//! Gizli çalışan bir yapay zekâ ve onun açtığı bütün süreçler tek bir Windows işinde (job) toplanır:
//! birlikte sınırlanır, birlikte ölçülür, birlikte kapanır. Motor çökerse Windows hepsini kapatır.
use std::{
    io::{self, Read, Write},
    os::windows::{io::AsRawHandle, process::CommandExt},
    process::{Child, ChildStdout, Command, Stdio},
    sync::{Arc, mpsc},
    thread::JoinHandle,
};
use windows::{Win32::{Foundation::{CloseHandle, HANDLE}, NetworkManagement::IpHelper::*, System::{JobObjects::*, Threading::*}}, core::BOOL};

pub struct Kume(HANDLE);
// Tutamaç yalnız iş parçacıkları arasında güvenli çağrılara verilir
unsafe impl Send for Kume {}
unsafe impl Sync for Kume {}

impl Kume {
    pub fn yeni(sinir_mb: usize) -> windows::core::Result<Self> { Self::kur(sinir_mb, Default::default()) }

    fn kur(sinir_mb: usize, ek: JOB_OBJECT_LIMIT) -> windows::core::Result<Self> {
        unsafe {
            let k = Kume(CreateJobObjectW(None, None)?);
            let mut b = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            b.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_JOB_MEMORY | ek;
            b.JobMemoryLimit = sinir_mb << 20;
            SetInformationJobObject(k.0, JobObjectExtendedLimitInformation, &raw const b as _, size_of_val(&b) as u32)?;
            Ok(k)
        }
    }

    /// Sınır ve kapatma yalnız ilk sürece: giriş komutunun açtığı tarayıcı kullanıcınındır, komutla birlikte kapanmamalı.
    pub fn cocuklari_serbest(sinir_mb: usize) -> windows::core::Result<Self> {
        Self::kur(sinir_mb, JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK)
    }

    pub fn kapat(&self) {
        unsafe { let _ = TerminateJobObject(self.0, 1); }
    }

    /// Bilinemiyorsa yok.
    pub fn icinde_mi(&self, pid: u32) -> Option<bool> {
        unsafe {
            let Ok(s) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return None };
            let mut b = BOOL(1);
            let r = IsProcessInJob(s, Some(self.0), &mut b);
            let _ = CloseHandle(s);
            r.is_ok().then(|| b.as_bool())
        }
    }

    /// Süreçlerin birlikte ayırdığı en yüksek bellek (MB).
    pub fn tepe_mb(&self) -> usize {
        let mut b = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        let r = unsafe { QueryInformationJobObject(Some(self.0), JobObjectExtendedLimitInformation, &raw mut b as _, size_of_val(&b) as u32, None) };
        if r.is_ok() { b.PeakJobMemoryUsed >> 20 } else { 0 }
    }
}

impl Drop for Kume {
    fn drop(&mut self) {
        unsafe { let _ = CloseHandle(self.0); }
    }
}

/// 127.0.0.1 bağlantısının öbür ucundaki süreç.
pub fn karsi_pid(karsi_port: u16, bizim_port: u16) -> Option<u32> {
    let mut boy = 0;
    unsafe {
        GetExtendedTcpTable(None, &mut boy, false, 2, TCP_TABLE_OWNER_PID_CONNECTIONS, 0);
        boy += 4096; // arada açılan bağlantılara yer
        let mut b = vec![0u32; boy as usize / 4 + 1];
        if GetExtendedTcpTable(Some(b.as_mut_ptr() as _), &mut boy, false, 2, TCP_TABLE_OWNER_PID_CONNECTIONS, 0) != 0 { return None }
        let satirlar = std::slice::from_raw_parts(b.as_ptr().add(1) as *const MIB_TCPROW_OWNER_PID, b[0] as usize);
        let port = |p: u32| u16::from_be(p as u16);
        satirlar.iter().find(|s| port(s.dwLocalPort) == karsi_port && port(s.dwRemotePort) == bizim_port).map(|s| s.dwOwningPid)
    }
}

pub struct Surec {
    pub cocuk: Child,
    pub kume: Arc<Kume>,
    pub cikis: ChildStdout,
    /// Bırakılınca programın girdisi kapanır, o da işini bitirip çıkar
    pub girdi: Option<mpsc::Sender<String>>,
    hata: JoinHandle<String>,
}

const PENCERESIZ: u32 = 0x0800_0000;

pub fn baslat(mut komut: Command, girdi: String, kume: Arc<Kume>) -> io::Result<Surec> {
    let mut cocuk = komut.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(PENCERESIZ).spawn()?;
    if let Err(h) = unsafe { AssignProcessToJobObject(kume.0, HANDLE(cocuk.as_raw_handle())) } {
        let _ = cocuk.kill(); // sınırsız ve durdurulamaz çalışmasın
        let _ = cocuk.wait();
        return Err(io::Error::other(h));
    }
    let (mut g, cikis, mut h) = (cocuk.stdin.take().unwrap(), cocuk.stdout.take().unwrap(), cocuk.stderr.take().unwrap());
    // Uzun girdi boruyu doldurunca çıktının okunması beklemesin
    let (yolla, al) = mpsc::channel::<String>();
    let _ = yolla.send(girdi);
    std::thread::spawn(move || for s in al { if g.write_all(s.as_bytes()).and_then(|()| g.flush()).is_err() { break } });
    let hata = std::thread::spawn(move || {
        let (mut son, mut b) = (Vec::new(), [0; 4096]);
        while let Ok(n @ 1..) = h.read(&mut b) {
            son.extend_from_slice(&b[..n]);
            let fazla = son.len().saturating_sub(2000);
            son.drain(..fazla);
        }
        String::from_utf8_lossy(&son).trim().to_string()
    });
    Ok(Surec { cocuk, kume, cikis, girdi: Some(yolla), hata })
}

impl Surec {
    /// Geride kalanları kapatır; hata çıktısının sonunu ve belleğin tepesini verir.
    pub fn bitir(mut self) -> (String, usize) {
        let tepe = self.kume.tepe_mb();
        self.kume.kapat();
        let _ = self.cocuk.wait();
        drop((self.cikis, self.girdi));
        (self.hata.join().unwrap_or_default(), tepe)
    }
}
