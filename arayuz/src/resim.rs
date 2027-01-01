//! Ekli resimlerin küçük görüntüsü. Windows'un kendi küçük resim üreticisi kullanılır: jpg, png, webp, heic ayrı çözücü istemez.
//! Yazılım çizicide yuvarlak kırpma olmadığı için köşeler burada, resmin saydamlığına işlenir.
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::path::Path;
use windows::{
    Win32::{
        Foundation::SIZE,
        Graphics::Gdi::{BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, GetObjectW, HBITMAP, ReleaseDC},
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
        UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_THUMBNAILONLY},
    },
    core::HSTRING,
};

pub type Goruntu = SharedPixelBuffer<Rgba8Pixel>;
/// Kare önizlemenin kenarı; `sohbet.slint` içindeki `ResimKare` ile aynı
const KARE: f32 = 72.;

pub fn resim_mi(yol: &str) -> bool {
    Path::new(yol).extension().and_then(|u| u.to_str()).is_some_and(|u| ["png", "jpg", "jpeg", "gif", "bmp", "webp", "tif", "tiff", "heic", "avif"].contains(&u.to_ascii_lowercase().as_str()))
}

/// (kare önizleme, konuşmadaki geniş hâli). Yavaş olabilir, arayüzün dışında çağrılır. Açılamayan resim `None`.
pub fn yukle(yol: &str, olcek: f32) -> Option<(Goruntu, Goruntu)> {
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
    let r = kucuk(yol);
    if com { unsafe { CoUninitialize() } }
    let (en, boy, p) = r?;
    let k = en.min(boy);
    let kenar = (KARE * olcek).round() as u32;
    let kare = kes(&p, en, [(en - k) / 2, (boy - k) / 2, k, k], kenar, kenar, 8. * olcek);
    let o = (260. * olcek / en as f32).min(180. * olcek / boy as f32).min(1.);
    let boyut = |n: u32| ((n as f32 * o).round() as u32).max(1);
    Some((kare, kes(&p, en, [0, 0, en, boy], boyut(en), boyut(boy), 8. * olcek)))
}

fn kucuk(yol: &str) -> Option<(u32, u32, Vec<[u8; 4]>)> {
    unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(yol.replace('/', "\\")), None).ok()?;
        let b = f.GetImage(SIZE { cx: 512, cy: 512 }, SIIGBF_THUMBNAILONLY).ok()?;
        let r = pikseller(b);
        let _ = DeleteObject(b.into());
        r
    }
}

fn pikseller(b: HBITMAP) -> Option<(u32, u32, Vec<[u8; 4]>)> {
    let mut m = BITMAP::default();
    if unsafe { GetObjectW(b.into(), size_of::<BITMAP>() as i32, Some(&raw mut m as _)) } == 0 || m.bmWidth <= 0 || m.bmHeight == 0 { return None }
    let (en, boy) = (m.bmWidth as u32, m.bmHeight.unsigned_abs());
    let mut p = vec![[0u8; 4]; (en * boy) as usize];
    let mut i = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: en as i32, biHeight: -(boy as i32), biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    let n = unsafe {
        let dc = GetDC(None);
        let n = GetDIBits(dc, b, 0, boy, Some(p.as_mut_ptr() as _), &mut i, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        n
    };
    if n == 0 { return None }
    // Saydamlığı hiç yazılmamış resim opaktır
    let opak = m.bmBitsPixel != 32 || p.iter().all(|x| x[3] == 0);
    for x in &mut p { *x = [x[2], x[1], x[0], if opak { 255 } else { x[3] }] }
    Some((en, boy, p))
}

/// `[x, y, en, boy]` parçasını alan ortalamasıyla boyutlandırır, köşelerini yuvarlar. Renkler saydamlıkla çarpılmıştır.
fn kes(p: &[[u8; 4]], satir: u32, [kx, ky, ken, kboy]: [u32; 4], en: u32, boy: u32, kose: f32) -> Goruntu {
    let mut g = Goruntu::new(en, boy);
    let kose = kose.min(en.min(boy) as f32 / 2.);
    let aralik = |i: u32, hedef: u32, kaynak: u32| { let a = i * kaynak / hedef; a..((i + 1) * kaynak).div_ceil(hedef).clamp(a + 1, kaynak) };
    let uzak = |i: u32, n: u32| { let c = i as f32 + 0.5; (kose - c).max(c - (n as f32 - kose)).max(0.) };
    for (i, h) in g.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = (i as u32 % en, i as u32 / en);
        let (mut t, mut n) = ([0u32; 4], 0);
        for sy in aralik(y, boy, kboy) { for sx in aralik(x, en, ken) {
            let k = p[((ky + sy) * satir + kx + sx) as usize];
            for (t, k) in t.iter_mut().zip(k) { *t += k as u32 }
            n += 1;
        } }
        let ortu = (kose + 0.5 - uzak(x, en).hypot(uzak(y, boy))).clamp(0., 1.);
        let [r, g, b, a] = t.map(|t| (t as f32 / n as f32 * ortu).round() as u8);
        *h = Rgba8Pixel { r, g, b, a };
    }
    g
}

#[test]
fn kesilen_resim_yuvarlanir() {
    // Sol yarısı kırmızı, sağ yarısı mavi
    let p: Vec<[u8; 4]> = (0..40 * 20).map(|i| if i % 40 < 20 { [255, 0, 0, 255] } else { [0, 0, 255, 255] }).collect();
    let g = kes(&p, 40, [10, 0, 20, 20], 10, 10, 3.);
    let (s, orta) = (g.as_slice(), 5 * 10);
    assert_eq!((g.width(), s[0].a, s[orta], s[orta + 9]), (10, 0, Rgba8Pixel { r: 255, g: 0, b: 0, a: 255 }, Rgba8Pixel { r: 0, g: 0, b: 255, a: 255 }));
    // Küçük resim büyütülünce de taşmaz
    assert_eq!(kes(&p, 40, [0, 0, 1, 1], 7, 7, 1.).as_slice()[24].r, 255);
    assert!(resim_mi(r"C:\a\b.PNG") && !resim_mi("a.pdf") && !resim_mi("png"));
}

#[test]
fn gercek_dosya_acilir() {
    let (kare, genis) = yukle(concat!(env!("CARGO_MANIFEST_DIR"), r"\simge\simge.png"), 1.25).unwrap();
    assert_eq!((kare.width(), kare.height()), (90, 90));
    assert!(genis.width() <= 325 && genis.height() <= 225 && kare.as_slice().iter().any(|p| p.a == 255));
    assert!(yukle(r"C:\yok.png", 1.).is_none());
}
