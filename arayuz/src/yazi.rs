//! Markdown'ı ekrandaki bloklara böler (Icarus'tan).
use crate::{Blok, Hucre};
use slint::{ModelRc, StyledText};

pub fn blok(tur: &str, metin: impl Into<slint::SharedString>) -> Blok {
    Blok { tur: tur.into(), metin: metin.into(), ..Default::default() }
}

fn zengin(tur: &str, isaret: &str, metin: &str) -> Blok {
    Blok {
        tur: tur.into(),
        sag: isaret.into(),
        // Desteklenmeyen biçim (html, resim) düz yazı olarak görünür
        yazi: StyledText::from_markdown(metin).unwrap_or_else(|_| StyledText::from_plain_text(metin)),
        ..Default::default()
    }
}

fn kod_blogu((dil, satirlar): (&str, Vec<&str>)) -> Blok {
    Blok { sag: dil.into(), ..blok("kod", satirlar.join("\n")) }
}

/// `1. ` ya da `12) ` ile başlıyorsa numarası ve kalanı.
fn numarali(s: &str) -> Option<(&str, &str)> {
    let n = s.bytes().take_while(u8::is_ascii_digit).count();
    (n > 0 && n < 4 && matches!(s.as_bytes().get(n), Some(b'.' | b')')) && s.as_bytes().get(n + 1) == Some(&b' ')).then(|| (&s[..n + 1], s[n + 2..].trim()))
}

/// Tablonun satırları. Sütun payı en uzun hücreye göre (karekökü: dar pencerede kısa sütun ezilmez); hepsi aynı payı taşıdığı için satırlar hizalı durur.
fn tablo(satirlar: &[&str]) -> Vec<Blok> {
    let ayrac = |s: &str| s.bytes().all(|b| b"|-: ".contains(&b));
    let hucreler: Vec<Vec<String>> = satirlar.iter().filter(|s| !ayrac(s)).map(|s| {
        let s = s.replace("\\|", "\u{1}");
        let s = s.strip_prefix('|').unwrap_or(&s);
        s.strip_suffix('|').unwrap_or(s).split('|').map(|h| h.trim().replace('\u{1}', "|")).collect()
    }).collect();
    let en = |i: usize| (hucreler.iter().filter_map(|s| s.get(i)).map(|h| h.chars().count()).max().unwrap_or(0).clamp(6, 40) as f32).sqrt();
    let sutun = hucreler.iter().map(Vec::len).max().unwrap_or(0);
    let toplam: f32 = (0..sutun).map(en).sum();
    let baslikli = satirlar.get(1).is_some_and(|s| ayrac(s));
    hucreler.iter().enumerate().map(|(n, s)| {
        let bas = n == 0 && baslikli;
        let h: Vec<Hucre> = (0..sutun).map(|i| {
            let h = s.get(i).map_or("", String::as_str);
            let h = if bas && !h.is_empty() && !h.contains("**") { format!("**{h}**") } else { h.into() };
            Hucre { yazi: zengin("", "", &h).yazi, oran: en(i) / toplam }
        }).collect();
        Blok { sag: if bas { "bas" } else { "" }.into(), hucreler: ModelRc::from(h.as_slice()), ..blok("tablo", "") }
    }).collect()
}

pub fn bloklar(metin: &str) -> Vec<Blok> {
    let mut hepsi = Vec::new();
    let mut paragraf: Vec<&str> = Vec::new();
    let mut kod: Option<(&str, Vec<&str>)> = None;
    let mut satirlar: Vec<&str> = Vec::new();
    let bitir = |p: &mut Vec<&str>, h: &mut Vec<Blok>| {
        if !p.is_empty() {
            h.push(zengin("p", "", &p.join("\n")));
            p.clear();
        }
    };
    for ham in metin.lines() {
        let s = ham.trim();
        if kod.is_none() && s.starts_with('|') {
            bitir(&mut paragraf, &mut hepsi);
            satirlar.push(s);
            continue;
        }
        hepsi.extend(tablo(&std::mem::take(&mut satirlar)));
        if let Some(dil) = s.strip_prefix("```") {
            match kod.take() {
                Some(k) => hepsi.push(kod_blogu(k)),
                None => {
                    bitir(&mut paragraf, &mut hepsi);
                    kod = Some((dil.split_whitespace().next().unwrap_or(""), Vec::new()));
                }
            }
            continue;
        }
        if let Some((_, k)) = &mut kod {
            k.push(ham);
            continue;
        }
        let diyez = s.bytes().take_while(|b| *b == b'#').count();
        let yeni = if (1..=6).contains(&diyez) && s.as_bytes().get(diyez) == Some(&b' ') {
            Some(blok("h", s[diyez..].trim().replace("**", "")))
        } else if s.len() > 2 && (s.bytes().all(|b| b == b'-') || s.bytes().all(|b| b == b'*')) {
            Some(blok("cizgi", ""))
        } else if let Some(k) = s.strip_prefix("- ").or_else(|| s.strip_prefix("* ")) {
            Some(zengin("li", "•", k))
        } else if let Some((n, k)) = numarali(s) {
            Some(zengin("li", n, k))
        } else {
            None
        };
        match yeni {
            Some(b) => {
                bitir(&mut paragraf, &mut hepsi);
                hepsi.push(b);
            }
            None if s.is_empty() => bitir(&mut paragraf, &mut hepsi),
            None => paragraf.push(s.strip_prefix("> ").unwrap_or(s)),
        }
    }
    bitir(&mut paragraf, &mut hepsi);
    hepsi.extend(tablo(&satirlar));
    if let Some(k) = kod {
        hepsi.push(kod_blogu(k)); // yanıt hâlâ akıyor
    }
    hepsi
}

#[cfg(test)]
mod testler {
    use super::*;

    fn turler(s: &str) -> Vec<String> {
        bloklar(s).iter().map(|b| b.tur.to_string()).collect()
    }

    #[test]
    fn markdown_bloklara_bolunur() {
        assert_eq!(turler("# Başlık\nbir\niki\n\n- a\n2. b\n```rs\nlet x;\n\n```\n---\n|a|b|\n|-|-|"), ["h", "p", "li", "li", "kod", "cizgi", "tablo"]);
        assert_eq!(bloklar("```\nyarım").last().unwrap().metin, "yarım");
        assert_eq!(turler("2026. yıl\n<b>x</b>\n**"), ["p"]);
        assert!(bloklar("").is_empty());
    }

    #[test]
    fn tablo_sutunlari_hizali() {
        use slint::Model;
        let b = bloklar("|Ad|Not|\n|:-|-|\n|a \\| b|\n|c|uzun bir not|\n```sh ek\nls\n```");
        assert_eq!(b.iter().map(|b| (b.tur.as_str(), b.sag.as_str(), b.hucreler.row_count())).collect::<Vec<_>>(), [("tablo", "bas", 2), ("tablo", "", 2), ("tablo", "", 2), ("kod", "sh", 0)]);
        let pay = |i: usize| b[i].hucreler.iter().map(|h| h.oran).collect::<Vec<_>>();
        assert_eq!((pay(0), pay(0).iter().sum::<f32>()), (pay(2), 1.));
        assert_eq!(b[1].hucreler.row_data(0).unwrap().yazi, StyledText::from_markdown("a | b").unwrap());
    }
}
