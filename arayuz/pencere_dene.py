"""Gerçek pencereyi kısa süre açar: dosya ve klasör seçme penceresi, dosya bırakma, bildirim. Sahte yapay zekâ, geçici klasör; pano kullanılmaz.
    python pencere_dene.py <arayüz exe>     (motor: MOTOR)
"""
import ctypes as C, importlib.util, os, shutil, struct, subprocess, sys, tempfile, time
from ctypes import wintypes as W

# motor/dene.py ile aynı adı taşıdığı için yoluyla yüklenir
_b = importlib.util.spec_from_file_location("arayuz_dene", os.path.join(os.path.dirname(os.path.abspath(__file__)), "dene.py"))
d = importlib.util.module_from_spec(_b); sys.path.pop(0); _b.loader.exec_module(d)

U, G, K, S = (C.WinDLL(x, use_last_error=True) for x in ("user32", "gdi32", "kernel32", "shell32"))
U.SetProcessDpiAwarenessContext(C.c_void_p(-4))
P = C.c_void_p
for f, r, a in [(U.PostMessageW, W.BOOL, [P, W.UINT, P, P]), (U.SendMessageW, P, [P, W.UINT, P, P]), (U.GetDC, P, [P]), (U.PrintWindow, W.BOOL, [P, P, W.UINT]), (U.ReleaseDC, C.c_int, [P, P]),
                (U.GetClientRect, W.BOOL, [P, P]), (U.GetDpiForWindow, W.UINT, [P]), (U.SetWindowPos, W.BOOL, [P, P] + [C.c_int] * 4 + [W.UINT]), (U.ShowWindow, W.BOOL, [P, C.c_int]),
                (G.CreateCompatibleDC, P, [P]), (G.CreateCompatibleBitmap, P, [P, C.c_int, C.c_int]), (G.SelectObject, P, [P, P]), (G.GetDIBits, C.c_int, [P, P, W.UINT, W.UINT, P, P, W.UINT]),
                (K.GlobalAlloc, P, [W.UINT, C.c_size_t]), (K.GlobalLock, P, [P]), (K.GlobalUnlock, W.BOOL, [P]), (S.Shell_NotifyIconGetRect, C.c_long, [P, P])]:
    f.restype, f.argtypes = r, a


def pencereler(pid, ust=None):
    l = []
    @C.WINFUNCTYPE(W.BOOL, P, P)
    def gez(h, _):
        p = W.DWORD(); U.GetWindowThreadProcessId(P(h), C.byref(p)); s = C.create_unicode_buffer(99); U.GetClassNameW(P(h), s, 99)
        if p.value == pid and U.IsWindowVisible(P(h)): l.append((h, s.value))
        return True
    U.EnumChildWindows(P(ust), gez, None) if ust else U.EnumWindows(gez, None)
    return l


def bekle(f, sure=10):
    son = time.time() + sure
    while time.time() < son:
        if (r := f()): return r
        time.sleep(.2)


def cek(h, yol):
    r = W.RECT(); U.GetClientRect(P(h), C.byref(r)); en, boy = r.right, r.bottom
    dc = U.GetDC(None); m = G.CreateCompatibleDC(dc); b = G.CreateCompatibleBitmap(dc, en, boy); G.SelectObject(m, b); U.PrintWindow(P(h), m, 3)
    bas = struct.pack("<IiiHHIIiiII", 40, en, -boy, 1, 32, 0, en * boy * 4, 0, 0, 0, 0); v = C.create_string_buffer(en * boy * 4)
    G.GetDIBits(m, b, 0, boy, v, C.create_string_buffer(bas, 1064), 0); U.ReleaseDC(None, dc)
    open(yol, "wb").write(b"BM" + struct.pack("<IHHI", 54 + len(v), 0, 0, 54) + bas + v.raw)


def tikla(h, x, y):
    o = U.GetDpiForWindow(P(h)) / 96; k = int(y * o) << 16 | int(x * o)
    for i, w in ((0x200, 0), (0x201, 1), (0x202, 0)): U.PostMessageW(P(h), i, w, k); time.sleep(.15)


def sec(pid, yol):
    """Açılan Windows seçme penceresine yolu yazıp onaylar; pencere açılıp kapandıysa True."""
    bul = lambda: next((h for h, s in pencereler(pid) if s == "#32770"), None)
    w = bekle(bul)
    if not w: return False
    time.sleep(1.2)
    kutu = [h for h, s in pencereler(pid, w) if s == "Edit"]
    U.SendMessageW(P(kutu[-1]), 0xC, None, C.cast(C.c_wchar_p(yol), P)); U.PostMessageW(P(w), 0x111, 1, None)
    if bekle(lambda: not bul(), 4): return True
    U.PostMessageW(P(w), 0x10, None, None); return False


def birak(h, yol):
    v = struct.pack("<IiiII", 20, 5, 5, 0, 1) + (yol + "\0\0").encode("utf-16le")
    g = K.GlobalAlloc(0x2042, len(v)); C.memmove(K.GlobalLock(g), v, len(v)); K.GlobalUnlock(g); U.PostMessageW(P(h), 0x233, g, None)


ev = tempfile.mkdtemp(prefix="sohbet-arayuz-"); klasor = os.path.join(ev, "Dock"); os.mkdir(klasor)
for a in ("secilen.txt", "birakilan.txt"): open(os.path.join(ev, a), "w").write(a)
mo = d.m.Motor(ev); p = None; sonuc = {}
try:
    s = mo.iste("gonder", metin=d.AC + d.soz("x") + d.SON, saglayici="sahte", izin="oku", klasor=klasor)["sonuc"]["sohbet"]; mo.bekle("bitti", s, 20)
    p = subprocess.Popen([os.path.abspath(sys.argv[1])], env={**os.environ, "SOHBET_EV": ev})
    h = bekle(lambda: next((h for h, _ in pencereler(p.pid)), None)); time.sleep(2)
    o = U.GetDpiForWindow(P(h)) / 96; U.SetWindowPos(P(h), None, 0, 0, int(1240 * o), int(820 * o), 0x16); time.sleep(1)
    r = W.RECT(); U.GetClientRect(P(h), C.byref(r)); print("ölçek", o, "pencere", r.right / o, r.bottom / o)
    c = os.path.join(d.CIKTI, "pencere")
    tikla(h, 486, 444); sonuc["dosya seçme"] = sec(p.pid, os.path.join(ev, "secilen.txt"))
    birak(h, os.path.join(ev, "birakilan.txt")); time.sleep(1); cek(h, c + ".bmp")
    U.ShowWindow(P(h), int(os.environ.get("KUCULT", 6))); time.sleep(.5); print("küçükken önde sayılıyor mu", U.GetForegroundWindow() == h)
    kimlik = C.create_string_buffer(struct.pack("<IxxxxQIxxxx16x", 40, h, 1), 40)
    var = lambda: S.Shell_NotifyIconGetRect(kimlik, C.byref(W.RECT())) == 0
    once = var(); mo.iste("gonder", metin=d.soz("bitti") + d.SON, sohbet=s); mo.bekle("bitti", s, 15); t = time.time(); iz = []
    while time.time() - t < 9:
        if not iz or iz[-1][1] != var(): iz.append((round(time.time() - t, 2), var()))
        time.sleep(.01)
    print("simge izi", once, iz); sonuc["bildirim"] = not once and any(b for _, b in iz)
    time.sleep(1); U.ShowWindow(P(h), 4); time.sleep(.5)
    U.PostMessageW(P(h), 0x10, None, None); sonuc["kapanış"] = p.wait(8) == 0
    sonuc["simge kalmadı"] = not var()
finally:
    if p and p.poll() is None: p.kill()
    mo.surec.kill(); mo.surec.wait(); shutil.rmtree(ev, ignore_errors=True)
for a, b in sonuc.items(): print(a, "geçti" if b else "KALDI")
sys.exit(not all(sonuc.values()))
