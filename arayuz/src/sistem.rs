//! Windows işleri: dosya ve klasör seçme, bırakma, panodan alma, bildirim, bağlantı açma.
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        Graphics::{Gdi::HBITMAP, GdiPlus::{GdipCreateBitmapFromHBITMAP, GdipDisposeImage, GdipSaveImageToFile, GdiplusShutdown, GdiplusStartup, GdiplusStartupInput, Ok as TAMAM}},
        System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize},
        System::{DataExchange::{COPYDATASTRUCT, CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard}, LibraryLoader::GetModuleHandleW, Ole::{CF_BITMAP, CF_HDROP, CF_UNICODETEXT, RevokeDragDrop}},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::{GUID, HSTRING, PCWSTR, w},
};

/// Bildirim simgesinin pencereye yolladığı ileti
pub const BILDIRIM: u32 = WM_APP + 1;

fn sor(sahip: isize, klasor: bool) -> windows::core::Result<Vec<String>> {
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        d.SetOptions(d.GetOptions()? | FOS_FORCEFILESYSTEM | if klasor { FOS_PICKFOLDERS } else { FOS_ALLOWMULTISELECT })?;
        d.Show(Some(HWND(sahip as _)))?;
        let r = d.GetResults()?;
        (0..r.GetCount()?).map(|i| {
            let y = r.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let s = y.to_string();
            CoTaskMemFree(Some(y.0 as _));
            Ok(s?)
        }).collect()
    }
}

/// Windows'un seçme penceresi. Ayrı iş parçacığında: arayüz bu sırada akmaya devam eder. Vazgeçilirse `sonra` çağrılmaz.
pub fn sec(sahip: HWND, klasor: bool, sonra: impl FnOnce(Vec<String>) + Send + 'static) {
    let sahip = sahip.0 as isize;
    std::thread::spawn(move || {
        if unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_err() { return }
        let r = sor(sahip, klasor);
        unsafe { CoUninitialize() };
        if let Ok(r) = r { sonra(r) }
    });
}

fn dosyalar(d: HDROP) -> Vec<String> {
    unsafe {
        (0..DragQueryFileW(d, u32::MAX, None)).map(|i| {
            let mut b = vec![0u16; DragQueryFileW(d, i, None) as usize + 1];
            let n = DragQueryFileW(d, i, Some(&mut b)) as usize;
            String::from_utf16_lossy(&b[..n])
        }).collect()
    }
}

/// winit'in bırakma alıcısı Slint'e haber vermiyor; yerine Windows'un eski ve basit iletisi kullanılır.
pub fn birakmayi_ac(h: HWND) {
    unsafe {
        let _ = RevokeDragDrop(h);
        DragAcceptFiles(h, true);
    }
}

pub fn birakilan(w: WPARAM) -> Vec<String> {
    let d = HDROP(w.0 as _);
    let l = dosyalar(d);
    unsafe { DragFinish(d) };
    l
}

fn png_yaz(b: HBITMAP, yol: &str) -> bool {
    const PNG: GUID = GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
    unsafe {
        let mut jeton = 0;
        if GdiplusStartup(&mut jeton, &GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() }, std::ptr::null_mut()) != TAMAM { return false }
        let mut r = std::ptr::null_mut();
        let tamam = GdipCreateBitmapFromHBITMAP(b, Default::default(), &mut r) == TAMAM && GdipSaveImageToFile(r as _, &HSTRING::from(yol), &PNG, std::ptr::null()) == TAMAM;
        if !r.is_null() { GdipDisposeImage(r as _); }
        GdiplusShutdown(jeton);
        tamam
    }
}

fn pano_adi() -> String {
    let an = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    std::env::temp_dir().join(format!("sohbet-pano-{an}.png")).to_string_lossy().into()
}

/// Panodaki dosyalar ya da resim. Panoda yazı varsa o yapıştırılsın diye boş döner.
pub fn panodan() -> Vec<String> {
    let var = |f: u16| unsafe { IsClipboardFormatAvailable(f as u32) }.is_ok();
    let (dosya, resim) = (var(CF_HDROP.0), var(CF_BITMAP.0) && !var(CF_UNICODETEXT.0));
    if !dosya && !resim || unsafe { OpenClipboard(None) }.is_err() { return Vec::new() }
    let l = unsafe {
        if dosya { GetClipboardData(CF_HDROP.0 as u32).map(|h| dosyalar(HDROP(h.0))).unwrap_or_default() }
        else {
            let yol = pano_adi();
            GetClipboardData(CF_BITMAP.0 as u32).ok().filter(|h| png_yaz(HBITMAP(h.0), &yol)).map(|_| vec![yol]).unwrap_or_default()
        }
    };
    let _ = unsafe { CloseClipboard() };
    l
}

/// Yalnız panodan kaydedilen geçici resmi siler, kullanıcının dosyasını değil.
pub fn pano_sil(yol: &str) {
    let y = std::path::Path::new(yol);
    // Yolların parça parça karşılaştırılması sondaki bölü işaretine takılmaz
    let bizim = y.parent() == Some(&std::env::temp_dir()) && y.file_name().and_then(|a| a.to_str()).is_some_and(|a| a.starts_with("sohbet-pano-"));
    if bizim { let _ = std::fs::remove_file(y); }
}

pub fn onde(h: HWND) -> bool { unsafe { GetForegroundWindow() == h && !IsIconic(h).as_bool() } }

fn simge(h: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 1, ..Default::default() }
}

/// Notch'un beklediği kayıt; Notch'taki `bekliyor.rs` ile aynı kalmalı
fn notch_kaydi(h: isize, saglayici: &str, sohbet: &str, izin: bool) -> String {
    // Ek hesabın adı `claude:<hesap>` olur
    let ad = saglayici.split(':').next().unwrap_or("");
    let sohbet: String = sohbet.chars().take(80).collect();
    serde_json::json!({"ad": ad, "proje": sohbet, "neden": if izin { "izin istiyor" } else { "soru soruyor" }, "pencere": h}).to_string()
}

/// Bekleyen soruyu çentikte gösterir. Notch kapalıysa ya da bildirimi istemiyorsa `false`: Windows bildirimi çıkar.
pub fn notchta_goster(h: HWND, saglayici: &str, sohbet: &str, izin: bool) -> bool {
    let k = notch_kaydi(h.0 as isize, saglayici, sohbet, izin);
    let c = COPYDATASTRUCT { dwData: 0x4E42_454B, cbData: k.len() as u32, lpData: k.as_ptr() as *mut _ };
    let mut aldi = 0usize;
    unsafe {
        let Ok(n) = FindWindowW(w!("Ada"), w!("Notch")) else { return false };
        SendMessageTimeoutW(n, WM_COPYDATA, WPARAM(0), LPARAM(&raw const c as isize), SMTO_ABORTIFHUNG, 300, Some(&mut aldi));
    }
    aldi == 1
}

/// Pencere öndeyse sessiz kalır. Simge, bildirim kapanınca kalkar.
pub fn bildir(h: HWND, baslik: &str, metin: &str) {
    fn koy(s: &str, k: &mut [u16]) {
        let son = k.len() - 1;
        for (y, c) in k[..son].iter_mut().zip(s.encode_utf16()) { *y = c }
    }
    unsafe {
        if onde(h) { return }
        let mut n = simge(h);
        n.uFlags = NIF_ICON | NIF_MESSAGE | NIF_INFO;
        n.uCallbackMessage = BILDIRIM;
        n.hIcon = LoadIconW(GetModuleHandleW(None).ok().map(Into::into), PCWSTR(1 as _)).or_else(|_| LoadIconW(None, IDI_APPLICATION)).unwrap_or_default();
        koy(baslik, &mut n.szInfoTitle);
        koy(metin, &mut n.szInfo);
        if !Shell_NotifyIconW(NIM_ADD, &n).as_bool() { let _ = Shell_NotifyIconW(NIM_MODIFY, &n); }
        let _ = FlashWindowEx(&FLASHWINFO { cbSize: size_of::<FLASHWINFO>() as u32, hwnd: h, dwFlags: FLASHW_TRAY | FLASHW_TIMERNOFG, uCount: 3, dwTimeout: 0 });
    }
}

/// `ust_bar`ın yakaladığı bildirim iletisi: tıklanınca pencere öne gelir.
pub fn bildirim_iletisi(h: HWND, l: LPARAM) {
    const KAPANDI: [u32; 3] = [NIN_BALLOONHIDE, NIN_BALLOONTIMEOUT, NIN_BALLOONUSERCLICK];
    let ne = l.0 as u32;
    if !KAPANDI.contains(&ne) { return }
    {
        if ne == NIN_BALLOONUSERCLICK {
            one_getir(h);
        }
        bildirim_sil(h);
    }
}

pub fn one_getir(h: HWND) {
    unsafe {
        if IsIconic(h).as_bool() { let _ = ShowWindow(h, SW_RESTORE); }
        let _ = SetForegroundWindow(h);
    }
}

pub fn bildirim_sil(h: HWND) {
    let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &simge(h)) };
}

/// Yapay zekânın yazdığı bağlantı: yalnız web adresi açılır, dosya ya da program değil.
pub fn baglanti_ac(adres: &str) {
    if adres.starts_with("https://") || adres.starts_with("http://") {
        unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(adres), None, None, SW_SHOWNORMAL) };
    }
}

#[test]
fn pano_resmi_png_olur_ve_silinir() {
    let b = unsafe { windows::Win32::Graphics::Gdi::CreateBitmap(4, 3, 1, 32, Some([0x7fu8; 48].as_ptr() as _)) };
    let yol = pano_adi();
    assert!(png_yaz(b, &yol) && std::fs::read(&yol).unwrap().starts_with(b"\x89PNG"));
    let baska = std::env::temp_dir().join("sohbet-baska.png");
    std::fs::write(&baska, "x").unwrap();
    pano_sil(&yol);
    pano_sil(baska.to_str().unwrap());
    assert!(!std::path::Path::new(&yol).exists() && baska.exists());
    std::fs::remove_file(baska).unwrap();
}

#[cfg(test)]
mod testler {
    #[test]
    fn notch_kaydi_dogru() {
        let v: serde_json::Value = serde_json::from_str(&super::notch_kaydi(42, "claude:is", "Fatura \"düzeni\"", false)).unwrap();
        assert_eq!(v, serde_json::json!({"ad": "claude", "proje": "Fatura \"düzeni\"", "neden": "soru soruyor", "pencere": 42}));
    }
}
