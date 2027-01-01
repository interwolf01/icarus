"""Gerçek pencerede animasyonların kare hızını ve boşta/işte işlemci payını ölçer (ekranda ~20 sn pencere görünür).
    cargo build --release --features deneme --target-dir target/olc --config profile.release.lto=false --config profile.release.codegen-units=16
    python akicilik.py [en x boy]
"""
import importlib.util, os, shutil, subprocess, sys, tempfile, time
BURA = os.path.dirname(os.path.abspath(__file__))
_b = importlib.util.spec_from_file_location("arayuz_dene", os.path.join(BURA, "dene.py")); d = importlib.util.module_from_spec(_b); _b.loader.exec_module(d)
EXE = os.path.join(BURA, "target", "olc", "release", "sohbet-arayuz.exe")
ev = tempfile.mkdtemp(prefix="sohbet-arayuz-"); d.tohum(ev); mo = d.m.Motor(ev)
AKIS = d.AC + "Start-Sleep 6;" + "".join(d.soz(f"{i}. satır: yanıt akarken sayfanın zıplamadan kayması gerekiyor.\n\n") + "Start-Sleep -Milliseconds 90;" for i in range(45)) + "Start-Sleep 5;" + d.SON
say = lambda ad, is_, ms=450: f"say|1;{is_};bekle|{ms};say|{ad};bekle|250;"
try:
    s = mo.iste("gonder", metin=d.soz(d.METIN * 6) + d.SON, saglayici="sahte", izin="oku")["sonuc"]["sohbet"]; mo.bekle("bitti", s, 30)
    adim = f"boy|{(sys.argv[1:] or ['1240x820'])[0]};bekle|1500;" + say("menü açılışı", "menu|model") + say("menü kapanışı", "menu|") + say("limit paneli", "menu|limit") + "menu|;sec|model,claude|opus;bekle|900;" + \
        say("efor şeridi", "efor|4") + say("sohbete geçiş", "ilk|") + "bekle|2500;"
    p = subprocess.Popen([EXE], env={**{k: v for k, v in os.environ.items() if k != "SLINT_BACKEND"}, "SOHBET_EV": ev, "SOHBET_DENEME_ADIM": adim + "bekle|3500;" + say("yanıt akarken", "bekle|1", 2500) + "bekle|3000"}, stdout=subprocess.PIPE, text=True, encoding="utf-8")
    islemci = lambda: float(subprocess.run(["powershell", "-NoProfile", "-Command", f"(Get-Process -Id {p.pid}).CPU.ToString([cultureinfo]::InvariantCulture)"], capture_output=True, text=True).stdout or 0)
    def pay(ad, sn):
        a, t = islemci(), time.time(); time.sleep(sn); b = islemci(); print(f"İŞLEMCİ {ad}: tek çekirdeğin %{(b - a) / (time.time() - t) * 100:.1f}'i")
    time.sleep(8.3); pay("boşta", 1.5)
    mo.iste("gonder", metin=AKIS, sohbet=s); time.sleep(1); pay("iş sürerken (dalga)", 3)
    print(p.communicate(timeout=45)[0])
finally:
    p.poll() is None and p.kill(); mo.surec.kill(); mo.surec.wait(); shutil.rmtree(ev, ignore_errors=True)
