//! Ekrana pencere açmadan deneme: `SOHBET_DENEME_ADIM` içindeki adımları sırayla uygular.
//! Adımlar `;` ile ayrılır: `ac|sohbet`, `blok|iş,tür`, `gonder|metin`, `araya|metin`, `sec|ne,id`, `ilk`, `dok`, `ek|dosya yolu`, `is|ad` (ana ekrandaki işi açar), `uzak|ad` (aşağı düğmesi görünüyor mu), `durdur`, `efor|sıra`, `bekle|ms`, `yaz|metin` (odaktaki kutuya), `tikla|x,y`, `ctrl|k`, `tekerlek|-300,900` (900: farenin yatay yeri), `cek|dosya.bmp`, `boy|en x boy`.
use crate::Pencere;
use slint::{ComponentHandle, platform::WindowEvent};
use std::{sync::mpsc, time::Duration};

thread_local! { static KARELER: std::cell::RefCell<Vec<std::time::Instant>> = const { std::cell::RefCell::new(Vec::new()) }; }

/// Çizilen her karede bir kez çağrılır (ölçüm ya da hareket sürerken).
pub fn kare() { KARELER.with(|k| k.borrow_mut().push(std::time::Instant::now())) }

pub fn baslat(z: slint::Weak<Pencere>) {
    let arayuzde = move |f: Box<dyn FnOnce(&Pencere) + Send>| { let _ = z.upgrade_in_event_loop(move |p| f(&p)); };
    let adimlar = std::env::var("SOHBET_DENEME_ADIM").unwrap_or_default();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1500));
        for adim in adimlar.split(';') {
            let (ne, id) = adim.split_once('|').unwrap_or((adim, ""));
            if ne == "bekle" {
                std::thread::sleep(Duration::from_millis(id.parse().unwrap_or(500)));
                continue;
            }
            let (ne, id) = (ne.to_string(), id.to_string());
            if ne == "cek" {
                // Animasyonlar ilk kareyle başlar: bir kare çizilip bitmesi beklenir
                arayuzde(Box::new(|p| drop(p.window().take_snapshot())));
                std::thread::sleep(Duration::from_millis(600));
            }
            let (bitti, bekle) = mpsc::channel();
            arayuzde(Box::new(move |p| {
                match ne.as_str() {
                    // "kare" beklemeden çeker: animasyonun ortası görülür
                    "cek" | "kare" => cek(p, &id),
                    "boy" => if let Some((e, b)) = id.split_once('x') {
                        p.window().set_size(slint::LogicalSize::new(e.parse().unwrap_or(1240.), b.parse().unwrap_or(820.)));
                    },
                    "tikla" => if let Some((x, y)) = id.split_once(',') {
                        let position = slint::LogicalPosition::new(x.parse().unwrap_or(0.), y.parse().unwrap_or(0.));
                        let button = slint::platform::PointerEventButton::Left;
                        for olay in [WindowEvent::PointerMoved { position }, WindowEvent::PointerPressed { position, button }, WindowEvent::PointerReleased { position, button }] {
                            p.window().dispatch_event(olay);
                        }
                    },
                    "sagtik" => if let Some((x, y)) = id.split_once(',') {
                        let (position, button) = (slint::LogicalPosition::new(x.parse().unwrap_or(0.), y.parse().unwrap_or(0.)), slint::platform::PointerEventButton::Right);
                        for olay in [WindowEvent::PointerMoved { position }, WindowEvent::PointerPressed { position, button }, WindowEvent::PointerReleased { position, button }] { p.window().dispatch_event(olay); }
                    },
                    // "surukle|x1,y1,x2,y2": basılı tutup sürükler
                    // "tut" bırakmadan sürükler, "birak|x,y" bırakır
                    "birak" => if let Some((x, y)) = id.split_once(',') {
                        p.window().dispatch_event(WindowEvent::PointerReleased { position: slint::LogicalPosition::new(x.parse().unwrap_or(0.), y.parse().unwrap_or(0.)), button: slint::platform::PointerEventButton::Left });
                    },
                    "surukle" | "tut" => if let [x, y, x2, y2] = id.split(',').filter_map(|s| s.parse().ok()).collect::<Vec<f32>>()[..] {
                        let (bas, son, button) = (slint::LogicalPosition::new(x, y), slint::LogicalPosition::new(x2, y2), slint::platform::PointerEventButton::Left);
                        for olay in [WindowEvent::PointerMoved { position: bas }, WindowEvent::PointerPressed { position: bas, button }, WindowEvent::PointerMoved { position: son }, WindowEvent::PointerReleased { position: son, button }].into_iter().take(if ne == "tut" { 3 } else { 4 }) {
                            p.window().dispatch_event(olay);
                        }
                    },
                    // "say|1" kareleri saymaya başlar, "say|ad" yazar
                    "say" => if id == "1" { KARELER.with(|k| k.borrow_mut().clear()); p.set_olcum(true) } else {
                        p.set_olcum(false);
                        KARELER.with(|k| {
                            let mut a: Vec<f32> = k.borrow().windows(2).map(|w| (w[1] - w[0]).as_secs_f32() * 1000.).collect();
                            a.sort_by(f32::total_cmp);
                            if a.is_empty() { println!("KARE {id}: yok") }
                            else { println!("KARE {id}: {} kare, ortalama {:.0} fps, ortanca {:.1} ms, en uzun {:.1} ms", a.len(), a.len() as f32 * 1000. / a.iter().sum::<f32>(), a[a.len() / 2], a[a.len() - 1]) }
                        });
                    },
                    // "olc|ad": 20 karenin ortalama ve en uzun süresi; "olc|ad,-60" her karede kaydırır
                    "olc" => {
                        let (ad, kay) = id.split_once(',').unwrap_or((&id, "0"));
                        let kay: f32 = kay.parse().unwrap_or(0.);
                        let sureler: Vec<f32> = (0..20).map(|_| {
                            if kay != 0. {
                                p.window().dispatch_event(WindowEvent::PointerScrolled { position: slint::LogicalPosition::new(500., 500.), delta_x: 0., delta_y: kay });
                            }
                            let t = std::time::Instant::now();
                            drop(p.window().take_snapshot());
                            t.elapsed().as_secs_f32() * 1000.
                        }).collect();
                        println!("OLCUM {ad}: ilk {:.1} ort {:.1} en uzun {:.1} ms", sureler[0], sureler[1..].iter().sum::<f32>() / 19., sureler[1..].iter().copied().fold(0., f32::max));
                    },
                    "ctrl" => for (basili, text) in [(true, slint::platform::Key::Control.into()), (true, slint::SharedString::from(id.as_str())), (false, id.as_str().into()), (false, slint::platform::Key::Control.into())] {
                        p.window().dispatch_event(if basili { WindowEvent::KeyPressed { text } } else { WindowEvent::KeyReleased { text } });
                    },
                    "tekerlek" => {
                        let (kay, x) = id.split_once(',').unwrap_or((&id, "500"));
                        p.window().dispatch_event(WindowEvent::PointerScrolled { position: slint::LogicalPosition::new(x.parse().unwrap_or(500.), 500.), delta_x: 0., delta_y: kay.parse().unwrap_or(-300.) });
                    }
                    "yaz" => for c in id.chars() {
                        let text: slint::SharedString = if c == '~' { "\n".into() } else { c.into() };
                        p.window().dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
                        p.window().dispatch_event(WindowEvent::KeyReleased { text });
                    },
                    "ac" => p.invoke_sohbet_ac(id.as_str().into()),
                    "durdur" => p.invoke_durdur(),
                    "blok" => if let Some((ne, k)) = id.split_once(',') {
                        // "blok|izin,izin": ilk "izin" bloğuna "izin" iste
                        let b = slint::Model::iter(&p.get_bloklar()).filter(|b| b.tur == k).last();
                        match b { Some(b) => p.invoke_blok(ne.into(), if b.tur == "degisen" && ne == "ac" { slint::format!("nokta{}", b.id) } else { b.id }), None => println!("blok yok: {k}") }
                    },
                    "gonder" => p.invoke_gonder(id.as_str().into(), false),
                    "araya" => p.invoke_gonder(id.as_str().into(), true),
                    "sec" => if let Some((ne, k)) = id.split_once(',') { p.invoke_sec(ne.into(), k.into()) },
                    "ad" => p.invoke_ad_ver(p.get_sohbet(), id.as_str().into()),
                    "ara" => p.invoke_sohbet_ara(id.as_str().into()),
                    "liste" => for s in slint::Model::iter(&p.get_sohbetler()) { println!("liste {id}: {} | {}{}{}", s.ad, s.sag, if s.grup.is_empty() || s.baslik { "" } else { " | klasörde" }, if s.sabit { " | sabit" } else { "" }.to_string() + if s.kapaniyor { " | kapanıyor" } else { "" }) },
                    "menu" => { p.set_menu("".into()); if !id.is_empty() { p.invoke_menu_doldur(id.as_str().into()); p.set_menu(id.as_str().into()) } }
                    // "koy|not ya da sohbet,klasör": klasör adıyla; "koy|ad,sil" ve "koy|ad,yok" olduğu gibi gider
                    "koy" => if let Some((a, k)) = id.split_once(',') {
                        let l: Vec<_> = slint::Model::iter(&p.get_sohbetler()).collect();
                        let hedef = l.iter().find(|s| s.baslik && s.ad == k).map_or(k.into(), |s| s.id.clone());
                        match l.iter().find(|s| !s.baslik && s.ad.starts_with(a)) { Some(s) => p.invoke_satir(s.id.clone(), hedef), None => println!("satır yok: {a}") }
                    },
                    "uzak" => println!("uzak {id}: {}", p.get_akis_uzak()),
                    "icarus" => p.invoke_sekme_ac(if id == "1" { 2 } else { 0 }),
                    "sayfa" => p.invoke_icarus_sayfa(id.as_str().into()),
                    "sekme" => p.invoke_sekme_ac(id.parse().unwrap_or(0)),
                    "sectir" => p.invoke_seciyor_degis(),
                    "secilenler" => p.invoke_secilenler(id.as_str().into()),
                    "yonsec" => match slint::Model::iter(&p.get_yonetim_secimi()).find(|s| s.ad.starts_with(id.as_str())) { Some(s) => p.invoke_yonetim_sec(s.id), None => println!("seçilecek yok: {id}") },
                    "yonetim" => {
                        println!("yonetim {id}: {} | {} | {}", p.get_yonetim_ad(), p.get_yonetim_durum(), p.get_yonetim_neden());
                        for u in slint::Model::iter(&p.get_yonetim_uyeleri()) { println!("uye {id}: {} | {} | {}", u.ad, u.durum, u.alt) }
                        for b in slint::Model::iter(&p.get_yonetim_bekleyen()) { println!("bekleyen {id}: {} | {} | {}", b.tur, b.metin, b.sag.replace('\n', "~")) }
                    }
                    "yonblok" => if let Some((ne, k)) = id.split_once(',') {
                        let (k, ek) = k.split_once(',').unwrap_or((k, ""));
                        match slint::Model::iter(&p.get_yonetim_bekleyen()).find(|b| b.tur == k) { Some(b) => p.invoke_yonetim_blok(ne.into(), slint::format!("{}{ek}", b.id)), None => println!("blok yok: {k}") }
                    },
                    "grup" => if let Some((ne, k)) = id.split_once(',') && let Some(s) = slint::Model::iter(&p.get_sohbetler()).find(|s| s.baslik && s.ad == k) { p.invoke_grup(ne.into(), s.id) },
                    "yonduzenle" => p.invoke_yonetim_duzenle(id == "1"),
                    "yonkaydet" => p.invoke_yonetim_kaydet(),
                    "yondurdur" => p.invoke_yonetim_durdur(),
                    "sinir" => p.invoke_is_siniri(id.parse().unwrap_or(0)),
                    "bildirim" => println!("bildirim {}", p.get_bildirim()),
                    "ek" => crate::uygulama::Uygulama::birakildi(vec![id.clone()]),
                    "is" => if let Some(k) = slint::Model::iter(&p.get_isler()).find(|k| k.metin.starts_with(id.as_str()) && !k.baslik) { p.invoke_is_ac(k.id) },
                    "isler" => for k in slint::Model::iter(&p.get_isler()) { println!("is {id}: {} | {}", k.metin, k.alt) },
                    "atla" => p.invoke_soru_atla(),
                    "kayit" => if let Some(k) = slint::Model::iter(&p.get_kayitlar()).find(|k| k.metin.starts_with(id.as_str()) && !k.baslik) { p.invoke_kayit_sec(k.id) },
                    "kayitlar" => for k in slint::Model::iter(&p.get_kayitlar()) { println!("kayit {id}: {}", k.metin) },
                    "bolum" => p.invoke_hafiza_bolum_sec(id.as_str().into()),
                    "tur" => p.invoke_hafiza_tur_sec(id.as_str().into()),
                    "proje" => p.invoke_hafiza_proje_sec(id.as_str().into()),
                    "hatirla" => p.invoke_hafiza_ekle(id.as_str().into()),
                    // "elle|duzenle,Kayıt başı": kayıt adıyla bulunur; "kaydet" için üçüncü parça yeni söz
                    "elle" => if let Some((ne, k)) = id.split_once(',') {
                        let (k, yeni) = k.split_once(',').unwrap_or((k, ""));
                        match slint::Model::iter(&p.get_kayitlar()).find(|x| !x.baslik && x.metin.starts_with(k)) {
                            Some(k) => match ne { "duzenle" => p.invoke_hafiza_duzenle(k.id), "arsivle" => p.invoke_hafiza_arsivle(k.id), "oku" => p.invoke_hafiza_oku(k.id), "bas" => p.invoke_hafiza_bas(k.id), _ => p.invoke_hafiza_kaydet(k.id, yeni.into()) },
                            None => println!("kayıt yok: {k}"),
                        }
                    },
                    "dil" => { p.invoke_dil_degis(); println!("dil {id}: {} | {} | {}", p.get_surum(), p.get_ipucu(), p.get_izin_ad()) }
                    "surum" => { println!("surum {id}: {} | {} | {}", p.get_surum(), p.get_surum_dugme(), p.get_surum_alt()); if id == "bas" { p.invoke_surum_bas() } }
                    "gerial" => p.invoke_hafiza_geri_al(),
                    "gerisoz" => println!("geri {id}: {}", p.get_hafiza_geri_soz()),
                    "okunan" => { println!("okunan {id}: {}", p.get_hafiza_okunan_ad()); for b in slint::Model::iter(&p.get_hafiza_okunan()) { println!("oku {id}: {} | {}", b.tur, b.metin) } }
                    "dokyazi" => for b in slint::Model::iter(&p.get_bloklar()) { println!("{} | {:?} | {}", b.tur, b.yazi, b.sag) },
                    "notlar" => p.invoke_not_goster(),
                    "kutu" => println!("kutu {id}: {} | {}", p.get_taslak(), slint::Model::iter(&p.get_ekler()).map(|e| e.ad.to_string()).collect::<Vec<_>>().join(",")),
                    "not" => println!("not {}", p.get_not_metni().replace('\n', "~")),
                    "sonra" => if let Some(s) = slint::Model::iter(&p.get_sohbetler()).find(|s| s.ad.starts_with(id.as_str()) && !s.baslik) { p.invoke_sonra(s.id) },
                    "satir" => if let Some(s) = slint::Model::iter(&p.get_sohbetler()).find(|s| s.ad.starts_with(id.as_str()) && !s.baslik) { p.invoke_sohbet_ac(s.id) },
                    "favori" => p.invoke_favori(id.as_str().into()),
                    "yonet" => { p.set_model_yonet(id == "1"); p.invoke_menu_doldur("model".into()) }
                    "gizle" => p.invoke_model_gizle(id.as_str().into()),
                    "aramodel" => p.invoke_model_ara(id.as_str().into()),
                    "secili" if !id.is_empty() => println!("secili {id}: {} | {}", p.get_model_id(), p.get_efor_ad()),
                    "secili" => println!("secili {} | {} | {}", p.get_model_id(), p.get_kullanim(), p.get_efor_ad()),
                    "secenekler" => for s in slint::Model::iter(&p.get_secenekler()) { println!("secenek {} | {} | {}", s.id, s.ad, s.sag) },
                    "ilk" => if let Some(s) = slint::Model::iter(&p.get_sohbetler()).find(|s| !s.baslik) { p.invoke_sohbet_ac(s.id) },
                    "dok" => for b in slint::Model::iter(&p.get_bloklar()) { println!("{} | {} | {}", b.tur, b.metin, b.sag) },
                    "efor" => p.invoke_efor_sec(id.parse().unwrap_or(0)),
                    _ => println!("bilinmeyen adım: {ne}"),
                }
                let _ = bitti.send(());
            }));
            let _ = bekle.recv();
        }
        let _ = slint::invoke_from_event_loop(|| drop(slint::quit_event_loop()));
    });
}

fn cek(p: &crate::Pencere, dosya: &str) {
    let r = match p.window().take_snapshot() { Ok(r) => r, Err(e) => return println!("görüntü alınamadı: {e}") };
    let (en, boy) = (r.width(), r.height());
    let mut b = b"BM".to_vec();
    b.extend([54 + en * boy * 4, 0, 54, 40, en].iter().flat_map(|x| x.to_le_bytes()));
    b.extend((-(boy as i32)).to_le_bytes());
    b.extend([1u8, 0, 32, 0]);
    b.extend([0u8; 24]);
    b.extend(r.as_slice().iter().flat_map(|x| [x.b, x.g, x.r, 255]));
    if let Err(e) = std::fs::write(dosya, b) { println!("{dosya}: {e}") }
}
