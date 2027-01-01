"""Kurulu Icarus'u yeni derlemeyle değiştirir; sohbetler korunur.
    cargo build --release && (cd arayuz && cargo build --release) && python kur.py
    python kur.py --bekle    arkada bekler: pencere kapanınca kurar ve Icarus'u açar (günlük: target/kur.log)
Yeni motor önce verinin kopyasında denenir. Pencere açıkken ya da iş sürerken kurulmaz. Kurulumdan sonra bir sohbet
eksik ya da değişmişse eski sürüm geri gelir. Verinin kendi yedeğini motor alır: %LOCALAPPDATA%\\Sohbet\\yedek
"""
import ctypes, json, msvcrt, os, shutil, socket, subprocess, sys, tempfile, time

KOK = os.path.dirname(os.path.abspath(__file__))
HEDEF, VERI = os.path.join(KOK, "Sohbet"), os.path.join(os.environ["LOCALAPPDATA"], "Sohbet")
YENI = {"sohbet-motor.exe": os.path.join(KOK, "target", "release", "sohbet-motor.exe"), "Sohbet.exe": os.path.join(KOK, "arayuz", "target", "release", "sohbet-arayuz.exe")}


def baglan(ev):
    b = json.load(open(os.path.join(ev, "baglanti.json"), encoding="utf-8"))
    s = socket.create_connection(("127.0.0.1", b["port"]), 3); s.settimeout(20)
    s.sendall((json.dumps({"anahtar": b["anahtar"]}) + "\n").encode()); f = s.makefile(encoding="utf-8")
    def iste(is_, **k):
        s.sendall((json.dumps({"no": 1, "is": is_, **k}) + "\n").encode())
        for l in f:
            v = json.loads(l)
            if "olay" not in v: return v
        raise OSError("motor yanıt vermeden kapandı")
    return iste, b["pid"]


def baslat(exe, ev, **ek):
    bag = os.path.join(ev, "baglanti.json")
    if os.path.exists(bag): os.remove(bag)
    p = subprocess.Popen([exe], env={**os.environ, "SOHBET_EV": ev, **ek}, creationflags=0x08000000)
    for _ in range(300):
        try: return p, baglan(ev)[0]
        except (OSError, ValueError): time.sleep(.1)
    p.kill(); raise SystemExit("Yeni motor açılmadı.")


def kayitlar(ev):
    k = os.path.join(ev, "sohbetler")
    oku = lambda i: open(y, "rb").read() if os.path.exists(y := os.path.join(k, i, "kayit.jsonl")) else b""
    return {i: oku(i) for i in os.listdir(k)} if os.path.isdir(k) else {}


def denetle(iste, ev, once):
    """Her sohbet listede, açılıyor ve eski kaydı aynen duruyor mu? Motor yarım yanıtın sonuna not ekleyebilir."""
    liste, simdi = {b["id"] for b in iste("listele")["sonuc"]}, kayitlar(ev)
    for i, eski in once.items():
        if i not in liste or not simdi.get(i, b"").startswith(eski) or "hata" in iste("oku", sohbet=i): return f"{i} sohbeti eksik ya da bozuk"


class Mesgul(SystemExit):
    """Şimdi kurulamaz ama sonra kurulabilir: pencere açık ya da iş sürüyor."""


def pencere_acik():
    """Çalışan exe yazmaya açılamaz."""
    try: open(os.path.join(HEDEF, "Sohbet.exe"), "r+b").close()
    except PermissionError: return True
    except FileNotFoundError: pass
    return False


def dene():
    for y in YENI.values(): assert os.path.exists(y), f"Derlenmemiş: {y}"
    # 1) Kopyada dene
    ev = tempfile.mkdtemp(prefix="sohbet-kur-"); p = None
    try:
        for a in os.listdir(VERI):
            y = os.path.join(VERI, a)
            if a in ("sohbetler", "notlar"): shutil.copytree(y, os.path.join(ev, a))
            elif a.endswith(".json") and a != "baglanti.json": shutil.copy2(y, ev)
        once = kayitlar(ev); p, iste = baslat(YENI["sohbet-motor.exe"], ev, SOHBET_DENEME="1")
        if h := denetle(iste, ev, once): sys.exit(f"Yeni sürüm kopyada sınıfta kaldı, kurulmadı: {h}")
        print(f"kopyada denendi: {len(once)} sohbet sağlam")
    finally:
        if p: p.kill(); p.wait()
        shutil.rmtree(ev, ignore_errors=True)


def kur():
    # 2) Çalışanı düzgün kapat
    if pencere_acik(): raise Mesgul("Icarus penceresi açık, kurulmadı. Pencereyi kapatıp yeniden çalıştır.")
    try: iste, pid = baglan(VERI)
    except (OSError, ValueError): pass  # motor kapalı
    else:
        if "hata" in (r := iste("kapat")): raise Mesgul(f"Kurulmadı: {r['hata']}")
        for _ in range(50):
            if str(pid).encode() not in subprocess.run(["tasklist", "/FI", f"PID eq {pid}", "/NH"], capture_output=True, creationflags=0x08000000).stdout: break
            time.sleep(.2)
        else: sys.exit("Motor kapanmadı, kurulmadı.")
    # 3) Eskiyi sakla, değiştir, gerçek veride denetle
    once, yedek = kayitlar(VERI), os.path.join(KOK, "target", "onceki-surum", time.strftime("%Y%m%d-%H%M%S"))
    os.makedirs(yedek); os.makedirs(HEDEF, exist_ok=True)
    for ad in YENI:
        if os.path.exists(y := os.path.join(HEDEF, ad)): shutil.copy2(y, yedek)
    p = None
    try:
        for ad, y in YENI.items(): shutil.copy2(y, os.path.join(HEDEF, ad))
        p, iste = baslat(os.path.join(HEDEF, "sohbet-motor.exe"), VERI)
        h = denetle(iste, VERI, once)
    except (Exception, SystemExit) as e: h = str(e) or type(e).__name__
    if h:
        if p: p.kill(); p.wait()
        for ad in os.listdir(yedek): shutil.copy2(os.path.join(yedek, ad), HEDEF)
        sys.exit(f"Olmadı, eski sürüm geri kondu: {h}")
    print(f"kuruldu: {len(once)} sohbet yerinde. Eski sürüm: {yedek}")


def bekle():
    """Pencere kapanıp süren iş bitince kurar, sonra Icarus'u açar. Kurulmazsa da açar: kullanıcı eski sürümle kalır."""
    kilit = open(os.path.join(KOK, "target", "kur.kilit"), "w")
    try: msvcrt.locking(kilit.fileno(), msvcrt.LK_NBLCK, 1)
    except OSError: return  # zaten bekleyen var
    sys.stdout = sys.stderr = open(os.path.join(KOK, "target", "kur.log"), "a", encoding="utf-8", buffering=1)
    print(time.strftime("%Y-%m-%d %H:%M"), "bekliyor")
    son, hata = time.time() + 24 * 3600, None
    while time.time() < son:
        time.sleep(1)
        if pencere_acik(): continue
        try: kur()
        except Mesgul: time.sleep(2); continue
        except (Exception, SystemExit) as e: hata = str(e) or type(e).__name__
        print(hata or "bitti")
        os.startfile(os.path.join(HEDEF, "Sohbet.exe"))
        if hata: ctypes.windll.user32.MessageBoxW(None, f"Yeni sürüm kurulamadı, eskisi açılıyor.\n\n{hata}", "Icarus", 0x30)
        return
    print("24 saat içinde kapanmadı, vazgeçildi")


def main():
    if "--bekliyor" in sys.argv: return bekle()
    dene()
    if "--dene" in sys.argv: return
    if "--bekle" not in sys.argv: return kur()
    # Icarus'un içinden başlatılan süreç motorla birlikte kapanır; WMI ile açılan onun çocuğu olmaz
    komut = f'"{os.path.join(os.path.dirname(sys.executable), "pythonw.exe")}" "{os.path.abspath(__file__)}" --bekliyor'
    r = subprocess.run(["powershell", "-NoProfile", "-Command", "(Invoke-CimMethod Win32_Process Create -Arguments @{CommandLine=$env:KOMUT}).ReturnValue"], env={**os.environ, "KOMUT": komut}, capture_output=True, text=True)
    if r.stdout.strip() != "0": sys.exit(f"Arkada başlatılamadı: {r.stdout}{r.stderr}")
    print("bekliyor: Icarus penceresi kapanınca kurulup açılacak")


if __name__ == "__main__": main()
