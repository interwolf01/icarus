"""Uygulama içi güncellemeyi baştan sona dener: sahte yayın klasörü, geçici imza anahtarı, geçici uygulama ve geçici hafıza.
    (cd ../motor && cargo build) && cargo build --features deneme && python guncelleme_dene.py
Gerçek uygulamaya, gerçek hafızaya ve internete dokunmaz.
"""
import hashlib, json, os, shutil, socket, subprocess, sys, tempfile, time, urllib.request, zipfile
from concurrent.futures import ThreadPoolExecutor

BURA = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(BURA, "..", "motor"))
import dene as m
# Hata ayıklama bilgisi atılmış kopyalar: gerçek paket kadar küçük (güncelleyici 64 MB üstünü kabul etmez)
EKRAN, MOTOR = (os.path.join(BURA, "target", "dene", "guncelle-" + a) for a in ("ekran.exe", "motor.exe"))
HAFIZA = os.path.join(os.environ["USERPROFILE"], "Documents", "SecondBrain")
BOZUK = os.path.join(os.environ["SystemRoot"], "System32", "where.exe")  # parametresiz hata koduyla kapanır
IMZALA = """$k=[Security.Cryptography.ECDsa]::Create([Security.Cryptography.ECCurve+NamedCurves]::nistP256);$q=$k.ExportParameters($false).Q
[Convert]::ToHexString([byte[]]($q.X+$q.Y));[Convert]::ToHexString($k.SignData([Text.Encoding]::UTF8.GetBytes($env:BILGI),[Security.Cryptography.HashAlgorithmName]::SHA256))"""
oku = lambda *y: open(os.path.join(*y), "rb").read()


def yaz(veri, *y):
    os.makedirs(os.path.dirname(os.path.join(*y)), exist_ok=True)
    open(os.path.join(*y), "wb").write(veri if isinstance(veri, bytes) else veri.encode())


def cevap(kapi):
    try: return urllib.request.urlopen(f"http://127.0.0.1:{kapi}/api/status", timeout=3).status == 200
    except OSError: return False


def dene(ad):
    t = tempfile.mkdtemp(prefix="sohbet-guncelle-dene-"); uyg, ev, haf, kay = (os.path.join(t, k) for k in ("uyg", "ev", "hafiza", "kaynak"))
    mo = icarus = None
    try:
        for k in (uyg, ev, kay, os.path.join(t, "bos")): os.makedirs(k)
        eski = {"Sohbet.exe": oku(EKRAN), "sohbet-motor.exe": oku(MOTOR)}
        yeni = {a: b + b"yeni" for a, b in eski.items()}
        if ad == "ekran-bozuk": yeni["Sohbet.exe"] = oku(BOZUK)
        if ad == "motor-bozuk": yeni["sohbet-motor.exe"] = oku(BOZUK)
        for a, b in eski.items(): yaz(b, uyg, a)
        # Hafıza: commit'li kod, sürümü düşürülmüş
        arsiv = os.path.join(t, "h.zip")
        subprocess.run(["git", "-C", HAFIZA, "archive", "--format=zip", "-o", arsiv, "HEAD", "icarus", "icarus_hook.py", "icarus_mcp.py"], check=True)
        with zipfile.ZipFile(arsiv) as z: z.extractall(haf); program = {a: z.read(a) for a in z.namelist() if not a.endswith("/")}
        yaz(b'__version__ = "0.0.1"\n', haf, "icarus", "__init__.py")
        with socket.socket() as s: s.bind(("127.0.0.1", 0)); kapi = s.getsockname()[1]
        ayar = json.dumps({"ingest_mode": "off", "embedding": {"enabled": False}, "topics": {"enabled": False}, "llm": {"autostart_ollama": False}, "web": {"port": kapi},
                           "codex_sessions": os.path.join(t, "bos"), "claude_projects": os.path.join(t, "bos")})
        yaz(ayar, haf, "icarus.config.json"); yaz("kayıt\n", haf, "daily", "a.md")
        zp = os.path.join(kay, "icarus-sohbet", "icarus-sohbet-9.0.0.zip"); os.makedirs(os.path.dirname(zp))
        with zipfile.ZipFile(zp, "w", zipfile.ZIP_DEFLATED, compresslevel=1) as z:
            for a, b in yeni.items(): z.writestr(a, b)
            z.writestr("ICARUS-KUR.md", "not")
            for a, b in program.items(): z.writestr("icarus-motoru/" + a, b)
        bilgi = f"icarus-sohbet 9.0.0 {hashlib.sha256(oku(zp)).hexdigest()} {os.path.getsize(zp)}"
        acik, imza = subprocess.run(["pwsh", "-NoProfile", "-Command", IMZALA], env={**os.environ, "BILGI": bilgi}, capture_output=True, text=True, check=True).stdout.split()
        yaz(f"{bilgi.replace('9.0.0', '9.0.1') if ad == 'imza' else bilgi}\n{imza}\n", kay, "icarus-sohbet", "surum.txt")
        ortam = {**os.environ, "SOHBET_EV": ev, "SOHBET_DENEME": "1", "ICARUS_HOOK_SKIP": "1", "ICARUS_HOME": haf, "SLINT_BACKEND": "headless", "SOHBET_SURUM": "0.1.0", "SOHBET_GUNCELLEME_ANAHTAR": acik,
                 # İlk kaynak kapalı: ikincisinden alınmalı
                 "SOHBET_GUNCELLEME_KAYNAK": os.path.join(t, "yok") + "|" + kay, "SOHBET_DENEME_ADIM": f"boy|1240x820;sekme|2;bekle|1500;surum|bas;bekle|2500;cek|{EKRAN[:-9]}{ad}-var.bmp;surum|bas;bekle|10000;surum|son;cek|{EKRAN[:-9]}{ad}-son.bmp;bekle|5000"}
        icarus = subprocess.Popen(["pythonw", "-m", "icarus", "serve"], cwd=haf, env=ortam)
        assert any(cevap(kapi) or time.sleep(.3) for _ in range(60)), "deneme hafızası açılmadı"
        if ad == "mesgul":
            m.EXE = os.path.join(uyg, "sohbet-motor.exe"); mo = m.Motor(ev, ICARUS_HOME=haf)
            mo.iste("gonder", metin="Start-Sleep 60;", saglayici="sahte", izin="max"); time.sleep(1.5)
        cikti = os.path.join(t, "cikti.txt")
        with open(cikti, "wb") as c: subprocess.Popen([os.path.join(uyg, "Sohbet.exe")], env=ortam, stdout=c, stderr=c)
        boylar = lambda f: {a: f(a) for a in yeni}
        # Yeni sürüm açılınca kaynak kalkar, yoksa deneme adımları onu da günceller
        tuttu = ad in ("iyi", "ekran-bozuk"); son = time.time() + 75; degisti = False
        while time.time() < son:
            time.sleep(.2)
            try: simdi = boylar(lambda a: os.path.getsize(os.path.join(uyg, a)))
            except OSError: continue
            if not degisti and simdi == boylar(lambda a: len(yeni[a])) and ad != "mesgul":
                degisti = True
                shutil.rmtree(kay, ignore_errors=True)
            if ad == "iyi" and degisti and oku(haf, "icarus", "__init__.py") == program["icarus/__init__.py"] and not os.path.exists(os.path.join(uyg, "guncelleme")): break
            if ad == "ekran-bozuk" and degisti and simdi == boylar(lambda a: len(eski[a])): break
            if not tuttu and b"surum son" in oku(cikti): break
        time.sleep(1); yazi = oku(cikti).decode("utf-8", "replace"); simdi = {a: oku(uyg, a) for a in yeni}; hata = []
        if simdi != (yeni if ad == "iyi" else eski): hata.append("programlar beklenen sürümde değil: " + str({d: next((n for n, k in (("eski", eski), ("yeni", yeni)) if oku(uyg, d) in k.values()), "?") for d in os.listdir(uyg) if os.path.isfile(os.path.join(uyg, d))}))
        if (oku(haf, "icarus", "__init__.py") == program["icarus/__init__.py"]) != (ad == "iyi"): hata.append("hafıza motoru beklenen sürümde değil")
        if oku(haf, "icarus.config.json").decode() != ayar or oku(haf, "daily", "a.md").decode() != "kayıt\n": hata.append("ayar ya da kayıt değişti")
        if not any(cevap(kapi) or time.sleep(.5) for _ in range(20)): hata.append("hafıza motoru yanıt vermiyor")
        if ad == "iyi" and icarus.poll() is None: hata.append("eski hafıza motoru kapanmadı")
        if ad == "iyi" and not os.listdir(os.path.join(haf, "rollback")): hata.append("hafıza yedeği yok")
        beklenen = {"motor-bozuk": "Yeni sürüm açılmadı", "imza": "imzası geçersiz", "mesgul": "Çalışan iş var", "iyi": "Yeni sürüm 9.0.0 | Güncelle", "ekran-bozuk": "Yeni sürüm 9.0.0 | Güncelle"}[ad]
        if beklenen not in yazi: hata.append(f"yazmadı: {beklenen}")
        return ad, hata, yazi[-1500:]
    except Exception as h: return ad, [repr(h)], ""
    finally:
        # Yalnız bu denemenin geçici klasöründen çalışanlar kapanır
        subprocess.run(["pwsh", "-NoProfile", "-Command", "Get-Process | ? { $_.Path -and $_.Path.StartsWith($env:YER, 'OrdinalIgnoreCase') } | Stop-Process -Force; (Get-NetTCPConnection -LocalPort $env:KAPI -State Listen -ea 0).OwningProcess | % { Stop-Process -Id $_ -Force }"],
                       env={**os.environ, "YER": os.path.realpath(t) + os.sep, "KAPI": str(locals().get("kapi", 1))}, capture_output=True)
        time.sleep(.5); shutil.rmtree(t, ignore_errors=True)


if __name__ == "__main__":
    adlar = sys.argv[1:] or ["iyi", "ekran-bozuk", "motor-bozuk", "imza", "mesgul"]
    os.makedirs(os.path.dirname(EKRAN), exist_ok=True)
    for a, b in ((os.path.join(BURA, "target", "debug", "sohbet-arayuz.exe"), EKRAN), (m.EXE, MOTOR)): subprocess.run(["strip", "-o", b, a], check=True)
    with ThreadPoolExecutor(3) as h: sonuc = list(h.map(dene, adlar))
    for ad, hata, yazi in sonuc: print(ad, "geçti" if not hata else f"KALDI {hata}\n{yazi}")
    sys.exit(any(s[1] for s in sonuc))
