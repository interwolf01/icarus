"""README görsellerini uygulamanın İngilizce arayüzünün kendi çiziminden üretir: pencere açmaz, örnek veri kullanır, yapay zekâ çalıştırmaz. ffmpeg ister.
    cargo build && (cd arayuz && cargo build --features deneme) && python arayuz/tanitim.py
Animasyon karelerini sık almak için hızlı derleme verilebilir: ARAYUZ=<exe> (release, --features deneme).
"""
import importlib.util, json, os, shutil, subprocess, sys, tempfile, time
BURA = os.path.dirname(os.path.abspath(__file__))
_b = importlib.util.spec_from_file_location("arayuz_dene", os.path.join(BURA, "dene.py")); d = importlib.util.module_from_spec(_b); _b.loader.exec_module(d); d.EXE = os.environ.get("ARAYUZ", d.EXE)
CIKTI = os.path.join(os.path.dirname(BURA), "gorsel"); DK = 60_000
met = lambda t: {"kind": "text", "text": t}
ara = lambda i, t, c="": {"kind": "tool", "id": i, "title": t, "status": "done", "detail": c}
dos = lambda y, ek, sil, tur="degisti": {"yol": y, "tur": tur, "ek": ek, "sil": sil}

# ad, sağlayıcı, model, efor, kaç dakika önce, soru, yanıt parçaları, değişen dosyalar. Sayfa İngilizce olduğu için örnekler de İngilizce
SOHBETLER = [
    ("Dark theme", "claude", "opus", "high", 1, "Add a dark theme switch to Settings and keep the choice after a restart.",
     [met("I'll check where the settings are stored."), ara("t1", "Read src/settings.ts"), ara("t2", "Read src/theme.css"), ara("t3", "Edit src/settings.ts"), ara("t4", "Edit src/theme.css"), ara("t5", "$ npm test", "18 tests passed"),
      met("The dark theme is ready and **all 18 tests pass**.\n\n- The switch is under **Settings > Appearance**.\n- Your choice is saved in `settings.json`.\n- On first launch it follows the Windows theme.\n\n```ts\nconst dark = settings.theme ?? systemPrefersDark();\ndocument.body.classList.toggle(\"dark\", dark);\n```")],
     [dos("src/settings.ts", 24, 3), dos("src/theme.css", 41, 6), dos("test/theme.test.ts", 32, 0, "yeni")]),
    ("Sign-in bug", "codex", "gpt-a", "medium", 12, "Why does the session end after an hour?",
     [ara("t6", "Read src/session.ts"), ara("t7", "$ npm test -- session", "6 tests passed"), met("The refresh token expired early because of a **time zone difference**. Fixed, and the 6 session tests pass.")], [dos("src/session.ts", 5, 2)]),
    ("Release notes", "antigravity", "gemini-helium", "", 47, "Write the release notes for 1.4.", [met("The release notes are ready, grouped under three headings.")], []),
    ("Database backup", "claude", "sonnet", "medium", 130, "Move the backup to night time.", [met("The backup now runs every night at 03:00.")], []),
]
KAYITLAR = [("preference", "The user wants tests to run after every change.", 20), ("preference", "The user prefers short commit messages.", 22), ("fact", "The user works on Windows 11.", 24),
            ("project", "The user is building a to-do app with TypeScript.", 27), ("decision", "The user chose a JSON file for settings.", 29)]

NOTLAR = ["Before 1.4\n\nTry the dark theme on the old laptop.\nTake new screenshots.\nRestore from a backup once.", "Ideas\n\nRepeating tasks", "Meeting\n\nTuesday 14:00"]
# Başka programlardaki eski konuşmalar: ad, program, özet. Başlıkları motor Türkçe arar
ISLER = [("Login page layout", "claude", "**Login page layout**\n\nAçık kalanlar:\n- Pick one of the two button styles."), ("Search speed", "codex", "**Search speed**\n\nResults now load in 40 ms.\n\nYapılanlar:\n- Index added."), ("App icon", "claude", "**App icon**\n\nThe icon is exported in six sizes.\n\nYapılanlar:\n- Icon drawn.")]
# Özellik görselleri yakından: en, boy, sol, üst
KIRP = {"sohbet": "938:620:302:0", "modeller": "952:630:288:190", "limitler": "792:523:368:297", "yonetici": "938:620:0:0", "hafiza": "1240:820:0:0", "ana": "938:620:302:0", "notlar": "938:620:0:0"}


def modelleri_adla(ev):
    """Denemelerin Türkçe adlı örnek modeli bu görsellerde İngilizce görünür."""
    y = os.path.join(ev, "modeller.json"); v = open(y, encoding="utf-8").read().replace("Qwen4 H\\u0131zl\\u0131", "Qwen4 Fast"); open(y, "w", encoding="utf-8").write(v)


def kur(ev):
    an = int(time.time() * 1000); d.tohum(ev); modelleri_adla(ev); kl = os.path.join(ev, "To-do app"); os.mkdir(kl); idler = []
    for n, (ad, sag, model, efor, once, soru, parca, degisen) in enumerate(SOHBETLER):
        i = f"1a2d00000{n}0-{n}"; idler.append(i); k = os.path.join(ev, "sohbetler", i); os.makedirs(k); son = an - once * DK
        json.dump({"id": i, "ad": ad, "saglayici": sag, "model": model, "efor": efor, "izin": "auto", "klasor": kl, "eklentiler": False, "sabit": False, "arsiv": False, "acildi": son, "son": son}, open(os.path.join(k, "bilgi.json"), "w", encoding="utf-8"))
        with open(os.path.join(k, "kayit.jsonl"), "w", encoding="utf-8") as f:
            for v in ({"tur": "ben", "metin": soru, "ekler": [], "an": son}, {"tur": "yanit", "saglayici": sag, "model": model, "parcalar": parca, "sure_ms": 74000, "an": son, "degisen": {"nokta": "n" if degisen else None, "dosyalar": degisen, "atlanan": []}}):
                f.write(json.dumps(v, ensure_ascii=False) + "\n")
    os.mkdir(os.path.join(ev, "notlar"))
    for n, t in enumerate(NOTLAR):
        y = os.path.join(ev, "notlar", f"1a2d00001{n}0-{n}.md"); open(y, "w", encoding="utf-8", newline="\n").write(t); os.utime(y, (an / 1000 - n * 5400 - 60,) * 2)
    return idler


def calis(ev, adimlar):
    r = subprocess.run([d.EXE], env={**os.environ, "SOHBET_EV": ev, "SOHBET_DIL": "en", "SLINT_BACKEND": "headless", "SOHBET_DENEME_ADIM": "boy|1240x820;" + adimlar}, capture_output=True, text=True, encoding="utf-8", timeout=90)
    if r.returncode or "bilinmeyen" in r.stdout or "yok:" in r.stdout: sys.exit(f"Çizilemedi ({r.returncode})\n{r.stdout}\n{r.stderr[-1500:]}")


def ff(*a): subprocess.run(["ffmpeg", "-v", "error", "-y", *a], check=True)


def main():
    ev = tempfile.mkdtemp(prefix="sohbet-tanitim-"); g = tempfile.mkdtemp(prefix="sohbet-kare-"); os.makedirs(CIKTI, exist_ok=True); mo = None
    try:
        idler = kur(ev); ic = d.m.Icarus(ev)
        ic.kayit = [{**ic.kayit[0], "id": f"f-{n}", "kind": tur, "statement": soz, "project": "", "created_at": f"2026-12-{gun}T10:00:00Z", "updated_at": f"2026-12-{gun}T10:00:00Z"} for n, (tur, soz, gun) in enumerate(KAYITLAR)]; ic.sor = ["f-3"]; ic.l = [{**ic.l[0], "id": f"i-{n}", "title": a, "client": p, "summary": o, "later": False, "last_at": f"2026-12-{30 - n}T15:00:00Z"} for n, (a, p, o) in enumerate(ISLER)]
        mo = d.m.Motor(ev, ICARUS_HOME=ic.ev)
        mo.iste("ayar", favoriler=["claude|opus", "codex|gpt-a", "antigravity|gemini-helium"])
        mo.iste("yonetim_yaz", ad="Release 1.4", saglayici="claude", model="opus", efor="high", uyeler=idler[:3])
        c = g.replace("\\", "/")
        calis(ev, f"bekle|1200;sekme|0;satir|Dark;bekle|1200;cek|{c}/sohbet.bmp;menu|model;bekle|500;cek|{c}/modeller.bmp;menu|limit;bekle|500;cek|{c}/limitler.bmp;menu|;notlar|;bekle|500;satir|Before 1.4;bekle|700;cek|{c}/notlar.bmp;notlar|;bekle|400;"
                  f"sekme|1;bekle|600;satir|Release 1.4;bekle|900;cek|{c}/yonetici.bmp;sekme|2;bekle|900;cek|{c}/ana.bmp;sayfa|hafiza;bekle|900;cek|{c}/hafiza.bmp")
        # Gösterim: her geçişin son karesi durur, aradakilerin süresi dosyanın yazıldığı andan bulunur
        sira = []; film = []; dur = set()
        def kareler(n):
            for _ in range(n): sira.append(f"{c}/k{len(sira):03}.bmp"); film.append(f"kare|{sira[-1]};bekle|25")
        film.append("bekle|1200;sekme|0;satir|Sign-in;bekle|900")
        for adim, n in ((None, 1), ("satir|Dark", 9), (None, 1), ("menu|model", 8), ("menu|", 6), ("menu|limit", 8), ("menu|", 6), ("sekme|1", 9), ("sekme|2;sayfa|ana", 9), ("sayfa|hafiza", 9)):
            film.append(adim + ";" if adim else "bekle|50"); kareler(n); film.append("bekle|700"); kareler(1); dur.add(len(sira) - 1)
        calis(ev, ";".join(film).replace(";;", ";"))
        with open(os.path.join(g, "liste.txt"), "w") as f:
            for n, k in enumerate(sira):
                fark = os.path.getmtime(sira[n + 1]) - os.path.getmtime(k) if n + 1 < len(sira) else 9
                f.write(f"file '{k}'\nduration {1.4 if n in dur else max(.03, min(fark, .08)):.3f}\n")
            f.write(f"file '{sira[-1]}'\n")
        for ad, kirp in KIRP.items(): ff("-i", f"{g}/{ad}.bmp", "-vf", f"crop={kirp},scale=1200:-2:flags=lanczos,format=rgb24", "-frames:v", "1", os.path.join(CIKTI, ad + ".png"))
        ff("-f", "concat", "-safe", "0", "-i", f"{g}/liste.txt", "-filter_complex", "fps=20,scale=1000:-2:flags=lanczos,split[a][b];[a]palettegen=stats_mode=full[p];[b][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle", os.path.join(CIKTI, "gosterim.gif"))
        ff("-i", os.path.join(BURA, "simge", "simge.png"), "-vf", "scale=256:-1:flags=lanczos", "-frames:v", "1", os.path.join(CIKTI, "simge.png"))
        for a in sorted(os.listdir(CIKTI)): print(a, os.path.getsize(os.path.join(CIKTI, a)) // 1024, "KB")
    finally:
        if mo: mo.surec.kill(); mo.surec.wait()
        shutil.rmtree(ev, ignore_errors=True); shutil.rmtree(g, ignore_errors=True)


if __name__ == "__main__": main()
