//! Sohbet arayüzü: pencere ve efor şeridi. Motorla konuşan kısım `uygulama.rs`.
#![cfg_attr(not(any(test, feature = "deneme")), windows_subsystem = "windows")]

mod bloklar;
mod cizim;
mod dil;
mod guncelle;
mod icarus;
#[cfg(feature = "deneme")]
mod deneme;
mod motor;
mod resim;
mod sistem;
mod ust_bar;
mod uygulama;
mod yazi;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::{ComponentHandle, Model, Timer, TimerMode, VecModel};
use std::{cell::RefCell, rc::Rc, time::{Duration, Instant}};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        Graphics::Dwm::{DWMSBT_TRANSIENTWINDOW, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmExtendFrameIntoClientArea, DwmSetWindowAttribute},
        UI::{Controls::MARGINS, WindowsAndMessaging::*},
    },
    core::BOOL,
};

slint::include_modules!();

struct Durum {
    duzey: usize,
    durak: usize,
    yer: f32,
    hiz: f32,
    hareket: bool,
    /// Süren işin başlangıcı.
    is: Option<Instant>,
}

/// Efor şeridi: yerine giderken ekran hızında, iş sürerken saniyede 60. Kareler yalnız şerit yerine giderken ya da iş sürerken çizilir; boşta hiç.
pub struct Serit {
    p: slint::Weak<Pencere>,
    d: RefCell<Durum>,
    sayac: Timer,
    bloklar: Rc<VecModel<Blok>>,
}

impl Serit {
    pub fn ayarla(self: &Rc<Self>, durak: usize, duzey: usize, ad: &str) {
        let Some(p) = self.p.upgrade() else { return };
        p.set_efor(duzey as i32);
        // Efor ayarı olmayan modele geçiş de yeniden çizilir
        let ad_degisti = p.get_efor_ad().is_empty() != ad.is_empty();
        p.set_efor_ad(ad.into());
        let mut d = self.d.borrow_mut();
        if (d.durak, d.duzey) == (durak, duzey) && !ad_degisti { return }
        (d.durak, d.duzey) = (durak, duzey);
        drop(d);
        self.uyan();
    }

    pub fn is(self: &Rc<Self>, basladi: Option<Instant>) {
        if let Some(p) = self.p.upgrade() { p.set_calisiyor(basladi.is_some()) }
        if self.d.borrow().is == basladi { return }
        self.d.borrow_mut().is = basladi;
        self.uyan();
    }

    fn uyan(self: &Rc<Self>) {
        if let Some(p) = self.p.upgrade() { p.set_canlan(true) }
        if self.sayac.running() { return }
        if self.d.borrow().is.is_none() { return }
        let z = Rc::downgrade(self);
        let mut sira = 0;
        self.sayac.start(TimerMode::Repeated, Duration::from_millis(16), move || {
            let Some(s) = z.upgrade() else { return };
            let Some(p) = s.p.upgrade() else { return };
            let d = s.d.borrow();
            // Yerine giderken `kare` çizer. Pencere küçükken dalga durur, önde değilken (oyun, başka iş) saniyede 10'a iner
            sira = (sira + 1) % 6;
            let ciz = tutamac(&p).is_none_or(|h| unsafe { GetForegroundWindow() == h || sira == 0 && !IsIconic(h).as_bool() });
            if !p.get_canlan() && ciz { serit_ciz(&p, &d); }
            if let Some(basladi) = d.is {
                let sure = bloklar::sure(basladi.elapsed().as_millis() as u64);
                // Süre satırından sonra yalnız sıradaki mesajlar olabilir
                let yer = (0..s.bloklar.row_count()).rev().take(20).find(|i| s.bloklar.row_data(*i).is_some_and(|b| b.tur == "canli"));
                if let Some((i, b)) = yer.and_then(|i| Some((i, s.bloklar.row_data(i).filter(|b| b.sag != sure)?))) {
                    s.bloklar.set_row_data(i, Blok { sag: sure.into(), ..b });
                }
            } else {
                s.sayac.stop();
            }
        });
    }
}

impl Serit {
    fn kare(&self, saniye: f32) {
        let Some(p) = self.p.upgrade().filter(|p| p.get_canlan()) else { return };
        let mut d = self.d.borrow_mut();
        if ilerlet(&mut d, saniye) { p.set_canlan(false) }
        serit_ciz(&p, &d);
    }
}

fn tutamac(p: &Pencere) -> Option<HWND> {
    match p.window().window_handle().window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as _)),
        _ => None,
    }
}

fn gorunum(z: slint::Weak<Pencere>) {
    Timer::single_shot(Duration::from_millis(1), move || {
        let Some(p) = z.upgrade() else { return };
        let Some(h) = tutamac(&p) else { return gorunum(z) };
        unsafe {
            let koyu = BOOL(1);
            let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &raw const koyu as _, 4);
            let _ = DwmExtendFrameIntoClientArea(h, &MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 });
            let _ = DwmSetWindowAttribute(h, DWMWA_SYSTEMBACKDROP_TYPE, &DWMSBT_TRANSIENTWINDOW as *const _ as _, 4);
            ust_bar::kaldir(h);
        }
    });
}

fn pencere(p: &Pencere, ne: &str) {
    let Some(h) = tutamac(p) else { return };
    unsafe {
        match ne {
            "kucult" => { let _ = ShowWindow(h, SW_MINIMIZE); }
            "buyut" => { let _ = ShowWindow(h, if IsZoomed(h).as_bool() { SW_RESTORE } else { SW_MAXIMIZE }); }
            _ => { let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)); }
        }
    }
}

/// Windows'taki "Animasyon efektleri" ayarı.
fn hareket_acik() -> bool {
    let mut acik = BOOL(1);
    let _ = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&raw mut acik as _), Default::default()) };
    acik.as_bool()
}

fn serit_ciz(p: &Pencere, d: &Durum) {
    let o = p.window().scale_factor();
    let en = (p.get_serit_en() * o).round() as u32;
    if en > (100. * o) as u32 {
        let dalga = d.is.filter(|_| d.hareket).map(|b| b.elapsed().as_secs_f32());
        // Efor adı boşsa modelin efor ayarı yoktur
        let (durak, tutamak) = if p.get_efor_ad().is_empty() { (0, 0.) } else { (d.durak, if p.get_efor_ustunde() { 8. } else { 6.5 }) };
        p.set_serit(cizim::serit(en, o, durak, d.yer, tutamak, dalga));
        p.set_efor_renk(cizim::yazi_rengi(d.yer));
    }
}

/// Yayı geçen süre kadar ilerletir; şerit yerine oturunca true. Kare hızından bağımsızdır.
fn ilerlet(d: &mut Durum, saniye: f32) -> bool {
    let hedef = d.duzey as f32 / (d.durak - 1).max(1) as f32;
    for _ in 0..(saniye * 1000.).ceil() as u32 {
        d.hiz += ((hedef - d.yer) * 420. - d.hiz * 30.) * 0.001;
        d.yer += d.hiz * 0.001;
    }
    let vardi = !d.hareket || (hedef - d.yer).abs() < 0.001 && d.hiz.abs() < 0.02;
    if vardi { (d.yer, d.hiz) = (hedef, 0.); }
    vardi
}

fn main() -> Result<(), slint::PlatformError> {
    let p = Pencere::new()?;
    dil::baslat();
    dil::slint_dili();
    let z = p.as_weak();
    let hareket = hareket_acik();
    p.global::<Tema>().set_hareket(hareket);
    let bloklar = Rc::new(VecModel::<Blok>::default());
    p.set_bloklar(bloklar.clone().into());
    let serit = Rc::new(Serit { p: z.clone(), d: RefCell::new(Durum { duzey: 0, durak: 1, yer: 0., hiz: 0., hareket, is: None }), sayac: Timer::default(), bloklar: bloklar.clone() });
    p.on_kare({ let s = serit.clone(); move |t| {
        #[cfg(feature = "deneme")]
        deneme::kare();
        s.kare(t)
    } });
    p.on_efor_sec(|i| uygulama::Uygulama::efor_sec(i.max(0) as usize));
    p.on_efor_yer({ let (z, s) = (z.clone(), serit.clone()); move |x| if let Some(p) = z.upgrade() {
        let i = cizim::durak(x, p.get_serit_en(), s.d.borrow().durak);
        uygulama::Uygulama::efor_sec(i);
    } });
    p.on_pencere({ let z = z.clone(); move |ne| if let Some(p) = z.upgrade() { pencere(&p, &ne) } });
    let olcu = Rc::new(Timer::default());
    p.on_olcu_degisti({ let (z, s) = (z.clone(), serit.clone()); move || {
        let (z, s) = (z.clone(), s.clone());
        olcu.start(TimerMode::SingleShot, Duration::from_millis(16), move || if let Some(p) = z.upgrade() {
            p.set_buyuk(tutamac(&p).is_some_and(|h| unsafe { IsZoomed(h).as_bool() }));
            serit_ciz(&p, &s.d.borrow());
        });
    } });
    uygulama::Uygulama::kur(&p, serit, bloklar);

    #[cfg(feature = "deneme")]
    deneme::baslat(z.clone());
    #[cfg(not(feature = "deneme"))]
    gorunum(z);
    let r = p.run();
    uygulama::Uygulama::kapanis();
    if guncelle::durum() == guncelle::Durum::Hazir { guncelle::yeniden_baslat() }
    r
}

#[test]
fn serit_hedefe_varip_durur() {
    let mut d = Durum { duzey: 2, durak: 5, yer: 1., hiz: 0., hareket: true, is: None };
    // 60 ve 180 Hz'de aynı sürede oturur, hedefi en çok biraz aşar
    let mut sure = |hz: f32| {
        (d.yer, d.hiz) = (1., 0.);
        let mut dip = 1f32;
        let k = (0..999).position(|_| { let v = ilerlet(&mut d, 1. / hz); dip = dip.min(d.yer); v }).unwrap();
        assert!(d.yer == 0.5 && dip > 0.46);
        k as f32 / hz
    };
    let (a, b) = (sure(60.), sure(180.));
    assert!(a < 0.6 && (a - b).abs() < 0.06, "{a} {b}");
}
