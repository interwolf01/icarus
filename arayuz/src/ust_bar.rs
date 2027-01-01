//! Windows'un başlık çubuğunu kaldırır: içerik en üste kadar uzanır, renk ve fotoğraf kesilmez.
//! Taşıma, kenardan boyutlandırma, çift tıklayınca büyütme ve yaslama Windows'un kendisinde kalır.

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;

/// `ui/sohbet.slint` ile aynı: üst şeridin boyu ve pencere düğmelerinin toplam eni
const YUKSEK: i32 = 34;
const DUGMELER: i32 = 138;
/// Kenar çubuğunun başlığındaki Sohbet/Yönetim/Icarus sekmesi: sol, sağ, üst. Taşıma şeridine taşar ama tıklanır
const SEKME: (i32, i32, i32) = (128, 240, 14);

/// İçerik alanındaki nokta (96 dpi ölçüsünde) pencerenin neresi sayılır
fn bolge(x: i32, y: i32, en: i32, buyuk: bool) -> u32 {
    if !buyuk && y < 5 {
        if x < 8 { HTTOPLEFT } else if x >= en - 8 { HTTOPRIGHT } else { HTTOP }
    } else if (SEKME.0..SEKME.1).contains(&x) && y >= SEKME.2 {
        HTCLIENT
    } else if y < YUKSEK && x < en - DUGMELER {
        HTCAPTION
    } else {
        HTCLIENT
    }
}

unsafe extern "system" fn isle(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        let dpi = GetDpiForWindow(h).max(96);
        match m {
            WM_NCCALCSIZE if w.0 != 0 => {
                let p = l.0 as *mut NCCALCSIZE_PARAMS;
                let ust = (*p).rgrc[0].top;
                let y = DefSubclassProc(h, m, w, l);
                // Büyütülmüş pencerenin kenarı ekranın dışına taşar
                let pay = if IsZoomed(h).as_bool() { GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi) } else { 0 };
                (*p).rgrc[0].top = ust + pay;
                y
            }
            // Odessa'daki gibi: Windows pencereyi hep önde sanır, başka pencereye geçince cam düz siyaha dönmez.
            // Önce asıl ileti gider; odak bilgisini winit ondan alır.
            WM_NCACTIVATE => {
                DefSubclassProc(h, m, w, l);
                DefWindowProcW(h, m, WPARAM(1), LPARAM(-1));
                LRESULT(1)
            }
            WM_NCHITTEST => {
                let y = DefSubclassProc(h, m, w, l);
                if y.0 != HTCLIENT as isize {
                    return y;
                }
                let mut n = POINT { x: l.0 as i16 as i32, y: (l.0 >> 16) as i16 as i32 };
                let mut r = Default::default();
                let _ = ScreenToClient(h, &mut n);
                let _ = GetClientRect(h, &mut r);
                let olcek = |v: i32| v * 96 / dpi as i32;
                LRESULT(bolge(olcek(n.x), olcek(n.y), olcek(r.right), IsZoomed(h).as_bool()) as isize)
            }
            WM_DROPFILES => { crate::uygulama::Uygulama::birakildi(crate::sistem::birakilan(w)); LRESULT(0) }
            crate::sistem::BILDIRIM => { crate::sistem::bildirim_iletisi(h, l); LRESULT(0) }
            WM_DESTROY => { crate::sistem::bildirim_sil(h); DefSubclassProc(h, m, w, l) }
            _ => DefSubclassProc(h, m, w, l),
        }
    }
}

pub fn kaldir(h: HWND) {
    unsafe {
        let _ = SetWindowSubclass(h, Some(isle), 1, 0);
        crate::sistem::birakmayi_ac(h);
        // Windows kendi düğmelerini saydam yüzeyin altından göstermesin
        SetWindowLongPtrW(h, GWL_STYLE, GetWindowLongPtrW(h, GWL_STYLE) & !(WS_SYSMENU.0 as isize));
        let _ = SetWindowPos(h, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serit_tasir_dugmeler_tiklanir() {
        let b = |x, y| bolge(x, y, 1000, false);
        assert_eq!([b(500, 20), b(500, 2), b(2, 2), b(999, 2)], [HTCAPTION, HTTOP, HTTOPLEFT, HTTOPRIGHT]);
        assert_eq!([b(950, 20), b(500, 40), b(200, 20)], [HTCLIENT; 3]);
        assert_eq!([b(100, 20), b(200, 10)], [HTCAPTION; 2]);
        assert_eq!(bolge(500, 2, 1000, true), HTCAPTION);
    }
}
