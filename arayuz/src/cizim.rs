//! Kor şeridi: yazı kutusunun alt kenarı. Efor arttıkça ısınır, yapay zekâ çalışırken içinden ısı dalgası geçer.
//! Slint'in yazılım çizicisinde parlama yok; küçük bir resim olarak burada çizilir ve yalnız o alan yenilenir.
use slint::{Color, Image, Rgba8Pixel, SharedPixelBuffer};

/// Resmin boyu ve şeridin orta çizgisinin üstünde kalan pay; `ui/sohbet.slint` ile aynı.
pub const BOY: f32 = 36.;
const UST: f32 = 10.;
/// Çizginin sol ucu, mikrofona değdiği yer ve son durağın yeri (sağdan).
const SOL: f32 = 14.;
const MIKROFON: f32 = 48.;
const SON_DURAK: f32 = 66.;
const YARIM: f32 = 2.;

/// 0: sönük demir, 1: akkor.
fn isi(t: f32) -> [f32; 3] {
    const R: [[f32; 3]; 5] = [[92., 66., 56.], [176., 52., 34.], [232., 84., 40.], [255., 158., 74.], [255., 236., 204.]];
    let t = t.clamp(0., 1.) * 3.999;
    let (i, f) = (t as usize, t.fract());
    std::array::from_fn(|k| R[i][k] + (R[i + 1][k] - R[i][k]) * f)
}

/// Düzey adının rengi; sönük düzeyde de okunur kalır.
pub fn yazi_rengi(t: f32) -> Color {
    let [r, g, b] = isi(0.42 + 0.5 * t);
    Color::from_rgb_u8(r as u8, g.max(120.) as u8, b.max(96.) as u8)
}

/// `durak`: düzey sayısı, 0 ise modelin eforu yok. `yer`: 0-1 arası efor. `tutamak`: yarıçapı. `dalga`: çalışıyorsa geçen saniye.
pub fn serit(en: u32, olcek: f32, durak: usize, yer: f32, tutamak: f32, dalga: Option<f32>) -> Image {
    let boy = (BOY * olcek).round() as u32;
    let mut t = SharedPixelBuffer::<Rgba8Pixel>::new(en, boy);
    let genis = en as f32 / olcek;
    let (uc, n) = (genis - MIKROFON, durak as f32);
    let durak_yeri = |i: f32| SOL + (genis - SON_DURAK - SOL) * (i + 1.) / n;
    let son = if durak > 0 { durak_yeri(yer * (n - 1.)) } else if dalga.is_some() { uc } else { SOL };
    // En üst düzeyde ısı mikrofona ulaşır
    let dolu_uc = if durak > 0 && yer > 0.995 { uc } else { son };
    let piksel = t.make_mut_slice();
    // Kenarı yumuşak daire/çizgi: uzaklık yarıçapın içindeyse 1
    let ortu = |uzak: f32, r: f32| ((r - uzak) * olcek + 0.5).clamp(0., 1.);
    let kat = |alt: [f32; 4], [r, g, b]: [f32; 3], a: f32| {
        let k = a + alt[3] * (1. - a);
        if k <= 0. { return alt }
        let f = |x: f32, y: f32| (x * a + y * alt[3] * (1. - a)) / k;
        [f(r, alt[0]), f(g, alt[1]), f(b, alt[2]), k]
    };
    // Her karede her piksel için hesaplanmasın
    let sonme: Vec<f32> = (0..boy).map(|sy| { let y = (sy as f32 + 0.5) / olcek - UST; if y < 0. { 0. } else { (-(y / 11.).powi(2)).exp() } }).collect();
    for sx in 0..en {
        let x = (sx as f32 + 0.5) / olcek;
        let u = ((x - SOL) / (dolu_uc - SOL).max(1.)).clamp(0., 1.);
        let vuru = dalga.map_or(0., |s| 0.34 * (u * 5. - s * 3.).cos().max(0.));
        let sicak = (0.1 + 0.9 * yer) * u.powf(1.3) + vuru;
        let dolu = x < dolu_uc && son > SOL;
        let renk = if dolu { isi(sicak) } else { [58., 51., 45.] };
        // Isının aşağı vuran parıltısı; tutamağa doğru güçlenir, ötesine biraz taşar
        let yakin = (-((x - son) / 26.).powi(2)).exp() * if durak > 0 { 1. } else { 0. };
        let parilti = if dolu && x > SOL { 0.05 + 0.30 * sicak * u } else { (0.05 + 0.30 * sicak) * yakin } + 0.24 * yer * yakin;
        let alt = isi(if dolu { sicak.max(yer * yakin) } else { yer });
        let en_yakin = if durak > 0 { durak_yeri(((x - SOL) / (genis - SON_DURAK - SOL) * n - 1.).round().clamp(0., n - 1.)) } else { -99. };
        for sy in 0..boy {
            let y = (sy as f32 + 0.5) / olcek - UST;
            let mut p = kat([0.; 4], alt, (parilti * sonme[sy as usize]).min(1.));
            if y.abs() < 12. {
                p = kat(p, renk, ortu((x - x.clamp(SOL, uc)).hypot(y), YARIM));
                // Duraklar: geçilen açık, gelecek sönük
                p = kat(p, if en_yakin < son { isi(sicak + 0.3) } else { [128., 116., 105.] }, ortu((x - en_yakin).hypot(y), 2.8));
                if tutamak > 0. {
                    let d = (x - son).hypot(y);
                    p = kat(p, [23., 21., 19.], ortu(d, tutamak + 2.5));
                    p = kat(p, isi(0.3 + 0.62 * yer), ortu(d, tutamak));
                    p = kat(p, [255., 244., 232.], ortu(d, tutamak * 0.42));
                }
            }
            let [r, g, b, a] = p;
            piksel[(sy * en + sx) as usize] = Rgba8Pixel { r: r as u8, g: g as u8, b: b as u8, a: (a * 255.) as u8 };
        }
    }
    Image::from_rgba8(t)
}

/// Şeritte basılan yerin düzeyi.
pub fn durak(x: f32, en: f32, sayi: usize) -> usize {
    let n = sayi as f32;
    ((x - SOL) / (en - SON_DURAK - SOL) * n - 1.).round().clamp(0., n - 1.) as usize
}

#[test]
fn durak_uclarda_kalir() {
    assert_eq!([-50., 114., 214., 314., 900.].map(|x| durak(x, 314. + SON_DURAK, 3)), [0, 0, 1, 2, 2]);
}

#[test]
fn eforsuz_model_cizilir() {
    // Ne taşar ne de tutamak gösterir
    for dalga in [None, Some(1.)] { serit(400, 1.25, 0, 0., 0., dalga); }
}
