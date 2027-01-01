"""Motoru baştan sona dener: geçici klasörde, kota harcamadan (hata ayıklama derlemesindeki "sahte" sağlayıcıyla).
    cargo build && python motor/dene.py            sıra, durdurma, bellek sınırı, yeniden açılış
    python motor/dene.py degisiklik                değişiklikleri görme, geri alma, klasör sırası, ek dosya
    python motor/dene.py soru                      izin sorma, seçenekli soru, araya girme, kota, doluluk
    python motor/dene.py hesap                     limitleri sorma, ek Claude hesabı, favoriler (kota harcamaz, tarayıcı açmaz)
    python motor/dene.py notlar                    notlar ve Icarus'ta bekleyen konuşmalar (sahte Icarus'la)
    python motor/dene.py hafiza                    Icarus'un hafızasıyla konuşma, uygulama, geri alma (sahte Icarus'la)
    python motor/dene.py kapanis                   arayüz kapanınca motorun da kapanması (~70 sn)
    python motor/dene.py gercek claude codex ...   gerçek yapay zekâya iki kısa mesaj, bellek ve süre (yerel model: opencode:sağlayıcı/model)
"""
import glob, json, os, queue, shutil, socket, subprocess, sys, tempfile, threading, time

KOK = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXE = os.path.join(KOK, "target", os.environ.get("DERLEME", "debug"), "sohbet-motor.exe")


class Motor:
    def __init__(self, ev, **ek):
        bag = os.path.join(ev, "baglanti.json")
        if os.path.exists(bag): os.remove(bag)
        self.surec = subprocess.Popen([EXE], env={**os.environ, "SOHBET_EV": ev, "SOHBET_DENEME": "1", "ICARUS_HOOK_SKIP": "1", **ek})
        for _ in range(100):
            try: self.bilgi = json.load(open(bag, encoding="utf-8")); break
            except (OSError, ValueError): time.sleep(.05)  # yok ya da motor o an yazıyor
        else: raise AssertionError("motor açılmadı")
        self.s = socket.create_connection(("127.0.0.1", self.bilgi["port"]))
        self.s.sendall((json.dumps({"anahtar": self.bilgi["anahtar"]}) + "\n").encode())
        self.no, self.yanit, self.olay, self.hepsi = 0, queue.Queue(), queue.Queue(), []
        threading.Thread(target=self._oku, daemon=True).start()

    def _oku(self):
        try:
            for l in self.s.makefile(encoding="utf-8"):
                v = json.loads(l)
                if "olay" in v: self.hepsi.append((time.time(), v)); self.olay.put(v)
                else: self.yanit.put(v)
        except OSError: pass

    def iste(self, is_, **k):
        self.no += 1
        self.s.sendall((json.dumps({"no": self.no, "is": is_, **k}) + "\n").encode())
        v = self.yanit.get(timeout=10)
        assert v["no"] == self.no, v
        return v

    def bekle(self, ad, sohbet, sn=30):
        son = time.time() + sn
        while True:
            v = self.olay.get(timeout=max(.01, son - time.time()))
            if v["olay"] == ad and v["sohbet"] == sohbet: return v


def yaz(metin): return "[Console]::Out.WriteLine('" + json.dumps(metin).replace("'", "''") + "');"
def soz(t): return yaz({"type": "assistant", "message": {"content": [{"type": "text", "text": t}]}})
SON = yaz({"type": "result", "result": "x", "usage": {"input_tokens": 1, "output_tokens": 2}})
def surec_var(pid): return str(pid) in subprocess.run(["tasklist", "/FI", f"PID eq {pid}", "/NH"], capture_output=True, text=True).stdout


def sahte():
    ev = tempfile.mkdtemp(prefix="sohbet-dene-")
    m = Motor(ev)
    try:
        m.iste("ayar", en_cok_is=2)
        # Anahtarsız bağlantı kapanır
        k = socket.create_connection(("127.0.0.1", m.bilgi["port"])); k.sendall(b'{"anahtar":"x"}\n'); assert k.recv(10) == b""
        g = lambda t, **e: m.iste("gonder", metin=t, saglayici="sahte", **e)["sonuc"]
        # Sıra: en çok 2 iş, üçüncü bekler
        a, b, c = (g("Start-Sleep 2;" + soz(x) + SON) for x in "abc")
        assert [a["durum"], b["durum"], c["durum"]] == ["calisiyor", "calisiyor", "sirada"], (a, b, c)
        r = m.bekle("bitti", c["sohbet"])["kayit"]
        assert r["parcalar"] == [{"kind": "text", "text": "c"}] and "hata" not in r and r["bellek_mb"] > 5, r
        print("sıra tamam, sahte iş belleği", r["bellek_mb"], "MB")
        # Çalışan yapay zekâ, anahtarı bilse de motora bağlanamaz
        t = "$c=New-Object Net.Sockets.TcpClient('127.0.0.1',%d);$s=$c.GetStream();$w=New-Object IO.StreamWriter($s);" % m.bilgi["port"] + \
            "$w.Write('{\"anahtar\":\"%s\"}'+[char]10+'{\"no\":1,\"is\":\"durum\"}'+[char]10);$w.Flush();" % m.bilgi["anahtar"] + \
            "$r=try{(New-Object IO.StreamReader($s)).ReadLine()}catch{''};$y=if($r){'girdi'}else{'giremedi'};" + \
            "[Console]::Out.WriteLine('{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"'+$y+'\"}]}}');" + SON
        r = m.bekle("bitti", g(t)["sohbet"])["kayit"]; assert r["parcalar"][0]["text"] == "giremedi", r
        # Yeni sohbet öncekinin özel klasörünü devralmaz: ikisi birden çalışır
        a = g("Start-Sleep 2;" + SON, izin="max"); kl = lambda s: m.iste("oku", sohbet=s)["sonuc"]["bilgi"]["klasor"]
        b = g("Start-Sleep 1;" + SON, izin="max", klasor=kl(a["sohbet"])); assert b["durum"] == "calisiyor" and kl(b["sohbet"]).endswith(b["sohbet"]), b
        m.bekle("bitti", b["sohbet"]); m.bekle("bitti", a["sohbet"])
        # Arka plan işi sürerken tur biterse program kapatılmaz; o sırada yazılan mesaj açık oturuma gider
        ilk = yaz({"type": "system", "subtype": "init", "session_id": "o"}); isler = lambda n: yaz({"type": "system", "subtype": "background_tasks_changed", "tasks": [{}] * n})
        s = g(ilk + yaz({"type": "result", "result": "", "origin": {"kind": "task-notification"}}) + "Start-Sleep 4;" + isler(1) + soz("bekliyorum") + SON +
              "$l=[Console]::In.ReadLine();" + yaz({"type": "user", "isReplay": True, "message": {"content": "surer mi"}}) + isler(0) + ilk + soz("bitti") + SON)["sohbet"]
        m.bekle("metin", s); assert m.bekle("arka", s)["sayi"] == 1 and m.iste("oku", sohbet=s)["sonuc"]["canli"]["arka"] == 1; time.sleep(4); assert g("surer mi", sohbet=s)["durum"] == "araya"
        r = m.bekle("bitti", s)["kayit"]; assert "hata" not in r and [p["text"].strip() for p in r["parcalar"]] == ["bekliyorum", "surer mi", "bitti"], r
        # İzni daraltılan sohbetin mesajı, geniş izinle süren oturuma girmez (daraltan mesaj sıradan silinse de)
        s = g(ilk + isler(1) + soz("x") + SON + "Start-Sleep 60", izin="max")["sohbet"]; m.bekle("metin", s); time.sleep(.5)
        g(SON, sohbet=s, izin="oku"); m.iste("sira_duzenle", sohbet=s, id=m.iste("oku", sohbet=s)["sonuc"]["sira"][0]["id"])
        assert g(SON, sohbet=s)["durum"] != "araya" and g(SON, sohbet=s, araya=True)["durum"] != "araya"
        m.iste("durdur", sohbet=s); m.bekle("bitti", s)
        assert "boş" in m.bekle("bitti", g(yaz({"type": "result", "result": ""}))["sohbet"])["kayit"]["hata"]
        # İş iptal edilir de yeni tur açılmazsa sonsuza dek beklenmez
        r = m.bekle("bitti", g(ilk + isler(1) + soz("x") + SON + isler(0) + "Start-Sleep 60")["sohbet"], 25)["kayit"]; assert "hata" not in r, r
        print("arka plan işi tamam")
        # Sohbet klasörleri: birden çok sohbet birlikte taşınır, klasör silinince sohbet kalır, yeniden açılışta durur
        gr = m.iste("grup_yaz", ad=" İşler ")["sonuc"]; assert gr["ad"] == "İşler" and "hata" in m.iste("grup_yaz", ad=" ")
        iki = [a["sohbet"], b["sohbet"]]; assert all(x["grup"] == gr["id"] and x["sabit"] for x in m.iste("duzenle", sohbetler=iki, grup=gr["id"], sabit=True)["sonuc"])
        assert "hata" in m.iste("duzenle", sohbetler=[iki[0], "yok"], sabit=False) and "hata" in m.iste("duzenle", sohbet=iki[0], grup="yok") and m.iste("oku", sohbet=iki[0])["sonuc"]["bilgi"]["sabit"]
        assert m.iste("grup_yaz", grup=gr["id"], sabit=True)["sonuc"] == {**gr, "sabit": True} and json.load(open(os.path.join(ev, "gruplar.json"), encoding="utf-8"))[0]["ad"] == "İşler"
        assert m.iste("grup_yaz", grup=gr["id"], kapali=True)["sonuc"]["kapali"] is True
        m.iste("grup_sil", grup=gr["id"]); assert m.iste("oku", sohbet=iki[1])["sonuc"]["bilgi"]["grup"] == "" and m.iste("gruplar")["sonuc"] == []
        # 0: sınır yok
        m.iste("ayar", en_cok_is=0); l = [g("Start-Sleep 2;" + SON) for _ in range(6)]; assert all(x["durum"] == "calisiyor" for x in l), l
        kalan = {x["sohbet"] for x in l}  # bitiş sırası belli değil
        while kalan:
            v = m.olay.get(timeout=30)
            if v["olay"] == "bitti": kalan.discard(v["sohbet"])
        m.iste("ayar", en_cok_is=2); print("klasörler ve sınırsız iş tamam")
        # Sıradaki mesaj, gönderildiği andaki klasörde yürür
        k1, k2 = os.path.join(ev, "k1"), os.path.join(ev, "k2"); os.mkdir(k1); os.mkdir(k2)
        yer = "[Console]::Out.WriteLine('{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"'+(Split-Path -Leaf $pwd)+'\"}]}}');" + SON
        s = g("Start-Sleep 1;" + yer, klasor=k1)["sohbet"]; g(yer, sohbet=s); g(yer, sohbet=s, klasor=k2)
        assert [m.bekle("bitti", s)["kayit"]["parcalar"][0]["text"] for _ in range(3)] == ["k1", "k1", "k2"]
        # Oturum varken kota hatası: mesaj ikinci kez çalıştırılmaz, oturum bırakılmaz
        s = g(yaz({"type": "system", "subtype": "init", "session_id": "o1"}) + soz("a") + SON, klasor=k1)["sohbet"]; m.bekle("bitti", s)
        g("Add-Content say.txt x;" + yaz({"type": "result", "is_error": True, "result": "usage limit"}), sohbet=s)
        assert m.bekle("bitti", s)["kayit"]["hata"] == "usage limit" and open(os.path.join(k1, "say.txt")).read().split() == ["x"]
        print("izin sınırları ve kota hatası tamam")
        # Durdur: başlattığı alt süreç de kapanır
        t = "$p=Start-Process powershell -ArgumentList '-NoProfile','-Command','Start-Sleep 60' -PassThru -WindowStyle Hidden;" + \
            "[Console]::Out.WriteLine('{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"'+$p.Id+'\"}]}}'); Start-Sleep 60"
        d = g(t)["sohbet"]
        pid = m.bekle("metin", d)["ek"]
        assert surec_var(pid)
        assert m.iste("durdur", sohbet=d)["sonuc"]["durdu"]
        assert m.bekle("bitti", d, 5)["kayit"]["hata"] == "Durduruldu."
        time.sleep(.3); assert not surec_var(pid), "alt süreç yaşıyor"
        print("durdurma tamam")
        # Yanıt bitince arkada kalan süreç de kapanır, motor beklemez
        e = g(t.replace("Start-Sleep 60'", "Start-Sleep 61'").rsplit(" Start-Sleep 60", 1)[0] + SON)["sohbet"]
        pid = m.bekle("metin", e)["ek"]; m.bekle("bitti", e, 8); time.sleep(.3); assert not surec_var(pid)
        print("artık süreç kalmıyor")
        # Sessiz duran arayüzün bağlantısı düşmez
        time.sleep(6); assert m.iste("durum")["sonuc"]["calisan"] == []
        # Bellek sınırı
        m.iste("ayar", bellek_siniri_mb=1024)
        f = g("$l=@(); while($true){ $x=New-Object byte[] 50MB; $l+=,$x }")["sohbet"]
        r = m.bekle("bitti", f, 40)["kayit"]; assert r["bellek_mb"] < 1100 and "sınırına" in r.get("hata", ""), r  # tepe, reddedilen son isteği de sayar
        print("bellek sınırı tamam:", r["bellek_mb"], "MB,", r["hata"][:90])
        # Uzun çıktı diskte
        h = g("$t='z'*50000;" + yaz({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": "t1", "name": "Bash", "input": {"command": "ls"}}]}}) +
              "[Console]::Out.WriteLine('{\"type\":\"user\",\"message\":{\"content\":[{\"type\":\"tool_result\",\"tool_use_id\":\"t1\",\"content\":\"'+$t+'\"}]}}');" + soz("ok") + SON)["sohbet"]
        r = m.bekle("bitti", h)["kayit"]["parcalar"][0]
        assert len(r["detail"]) == 2000 and len(m.iste("cikti", sohbet=h, ad=r["cikti"])["sonuc"]) == 50000
        assert "hata" in m.iste("cikti", sohbet=h, ad="..\\bilgi") and "hata" in m.iste("oku", sohbet="..")
        print("uzun çıktı tamam")
        # Yoğun akış: 20 bin parça, motor şişmez ve o sırada başka isteğe hızlı yanıt verir
        y = g("$o=[Console]::Out;foreach($i in 1..20000){$o.WriteLine('{\"type\":\"stream_event\",\"event\":{\"delta\":{\"type\":\"text_delta\",\"text\":\"kelime \"}}}')};" + SON)["sohbet"]
        m.bekle("metin", y); en = 0
        while m.olay.qsize() < 15000 and en < 1:
            t0 = time.time(); m.iste("listele"); en = max(en, time.time() - t0); time.sleep(.02)
            if any(v["olay"] == "bitti" and v["sohbet"] == y for _, v in m.hepsi[-5:]): break
        r = m.bekle("bitti", y, 40)["kayit"]; assert len(r["parcalar"][0]["text"]) == 140000, len(r["parcalar"][0]["text"])
        ram = subprocess.run(["tasklist", "/FI", f"PID eq {m.surec.pid}", "/NH", "/FO", "CSV"], capture_output=True, text=True).stdout.split('","')[-1].strip('"\n ')
        assert en < .3, en
        print(f"yoğun akış tamam: {r['sure_ms'] / 1000:.1f} sn, en yavaş yanıt {en * 1000:.0f} ms, motor RAM {ram}")
        # Motor çökerse: süreçler kapanır, yarım yanıt kurtulur
        i = g(t.replace("; Start-Sleep 60", ";Start-Sleep 3;" + soz(" devam") + "Start-Sleep 60"))["sohbet"]
        pid = m.bekle("metin", i)["ek"]; g("Write-Output 1", sohbet=i); m.bekle("metin", i); time.sleep(.3)
        m.surec.kill(); m.surec.wait(); time.sleep(.5); assert not surec_var(pid), "çökmede süreç kaldı"
        m = Motor(ev)
        r = m.iste("oku", sohbet=i)["sonuc"]; assert r["bilgi"]["durum"] == "bos" and "yarım kaldı" in r["kayitlar"][-3]["hata"], r
        assert r["kayitlar"][-2]["metin"] == "Write-Output 1" and "gönderilmedi" in r["kayitlar"][-1]["hata"] and not r["sirada"], r
        assert len(m.iste("listele")["sonuc"]) == 24
        print("çökme sonrası tamam")
        print("HEPSİ GEÇTİ")
    finally:
        m.surec.kill(); m.surec.wait(); shutil.rmtree(ev, ignore_errors=True)


def degisiklik():
    """Kopya noktası, geri alma, klasör sırası, sırayı düzenleme, dosya ekleme."""
    ev = tempfile.mkdtemp(prefix="sohbet-dene-"); kl = os.path.join(ev, "proje"); os.mkdir(kl)
    oku = lambda ad: open(os.path.join(kl, ad), encoding="utf-8").read()
    def koy(ad, t): open(os.path.join(kl, ad), "w", encoding="utf-8", newline="").write(t)
    m = Motor(ev)
    try:
        g = lambda t, **e: m.iste("gonder", metin=t, saglayici="sahte", **{"izin": "auto", "klasor": kl, **e})["sonuc"]
        koy("a.txt", "ilk\n"); koy("sil.txt", "dursun\n")
        a = g("[IO.File]::WriteAllText(\"$pwd\\a.txt\",\"ikinci`n\");Remove-Item sil.txt;Set-Content yeni.txt x;" + soz("ok") + SON)["sohbet"]
        k = m.bekle("bitti", a)["kayit"]; n = k["degisen"]
        assert [(x["yol"], x["tur"]) for x in n["dosyalar"]] == [("a.txt", "degisti"), ("sil.txt", "silindi"), ("yeni.txt", "yeni")], k
        assert "+ikinci" in m.iste("degisiklik", sohbet=a, nokta=n["nokta"], yol="a.txt")["sonuc"]["metin"]
        # Sonradan elle değişen dosya habersiz ezilmez
        koy("a.txt", "elle\n"); h = m.iste("geri_al", sohbet=a, nokta=n["nokta"]); assert "a.txt" in h["hata"] and oku("a.txt") == "elle\n", h
        r = m.iste("geri_al", sohbet=a, nokta=n["nokta"], zorla=True)["sonuc"]
        assert oku("a.txt") == "ilk\n" and oku("sil.txt") == "dursun\n" and not os.path.exists(os.path.join(kl, "yeni.txt")), r
        # Geri almanın geri alınması, sonra tek dosya
        m.iste("geri_al", sohbet=a, nokta=r["nokta"]); assert oku("a.txt") == "elle\n" and not os.path.exists(os.path.join(kl, "sil.txt"))
        m.iste("geri_al", sohbet=a, nokta=n["nokta"], yollar=["sil.txt"]); assert oku("sil.txt") == "dursun\n" and oku("a.txt") == "elle\n"
        assert "hata" in m.iste("geri_al", sohbet=a, nokta="..") and not os.path.exists(os.path.join(kl, ".git"))
        print("görme ve geri alma tamam")
        # Aynı klasöre yazan bekler, okuyan beklemez, iş sürerken geri alınmaz
        b = g("Start-Sleep 3;" + soz("b") + SON); c = g(soz("c") + SON); d = g(soz("d") + SON, izin="oku")
        assert [x["durum"] for x in (b, c, d)] == ["calisiyor", "sirada", "calisiyor"], (b, c, d)
        assert "sürüyor" in m.iste("geri_al", sohbet=a, nokta=n["nokta"])["hata"]
        # Sırayı düzenleme
        g(soz("eski") + SON, sohbet=c["sohbet"]); g("silinecek", sohbet=c["sohbet"])
        l = m.iste("oku", sohbet=c["sohbet"])["sonuc"]["sira"]; assert len(l) == 3
        m.iste("sira_duzenle", sohbet=c["sohbet"], id=l[2]["id"]); l = m.iste("sira_duzenle", sohbet=c["sohbet"], id=l[1]["id"], metin=soz("yeni") + SON)["sonuc"]; assert len(l) == 2
        m.bekle("bitti", c["sohbet"]); assert m.bekle("bitti", c["sohbet"])["kayit"]["parcalar"][0]["text"] == "yeni"
        print("klasör sırası ve sıra düzenleme tamam")
        ek = os.path.join(ev, "ek dosya.txt"); open(ek, "w").write("ek")
        e = g("$null", ekler=[ek])["sohbet"]; m.bekle("bitti", e); y = m.iste("oku", sohbet=e)["sonuc"]["kayitlar"][0]["ekler"][0]
        assert open(y).read() == "ek" and y != ek and "hata" in m.iste("gonder", metin="x", saglayici="sahte", ekler=[ev])
        print("dosya ekleme tamam")
        # Büyükçe klasörde süre
        for i in range(3000): koy(f"d{i}.txt", str(i) * 50)
        t = [m.bekle("bitti", g(soz("x") + SON)["sohbet"], 60)["kayit"]["sure_ms"] for _ in range(2)]
        print(f"3000 yeni dosya: ilk {t[0] / 1000:.1f} sn, sonraki {t[1] / 1000:.1f} sn")
        print("HEPSİ GEÇTİ")
    finally:
        m.surec.kill(); m.surec.wait(); shutil.rmtree(ev, ignore_errors=True)


def soru():
    """İzin sorma, seçenekli soru, araya girme, doluluk ve kota (kota harcamaz)."""
    ev = tempfile.mkdtemp(prefix="sohbet-dene-"); m = Motor(ev)
    try:
        g = lambda t, **e: m.iste("gonder", metin=t, saglayici="sahte", **{"izin": "auto", **e})["sonuc"]
        bekle = "do{$l=[Console]::In.ReadLine()}while($l -notmatch '%s');"
        yanki = "$v=ConvertFrom-Json $l;$c=%s;[Console]::Out.WriteLine((@{type='assistant';message=@{content=@(@{type='text';text=[string]$c})}}|ConvertTo-Json -Compress -Depth 9));"
        ist = lambda arac, girdi: yaz({"type": "control_request", "request_id": "r1", "request": {"subtype": "can_use_tool", "tool_name": arac, "input": girdi}})
        ac = yaz({"type": "system", "subtype": "init", "session_id": "o"})
        # İzin: sor, reddet
        a = g(ac + ist("Bash", {"command": "rm x"}) + bekle % "control_response" + yanki % "$v.response.response.behavior+':'+$v.response.response.message" + SON)["sohbet"]
        q = m.bekle("soru", a)["soru"]; assert q["tur"] == "izin" and q["ayrinti"] == "rm x", q
        o = m.iste("oku", sohbet=a)["sonuc"]; assert o["bilgi"]["durum"] == "soruyor" and o["canli"]["sorular"][0]["id"] == "r1"
        assert "hata" in m.iste("yanitla", sohbet=a, soru="yok") and "hata" in m.iste("yanitla", sohbet=a, soru="r1", karar="belki")
        assert m.iste("yanitla", sohbet=a, soru="r1", karar="ret", mesaj="olmaz")["sonuc"]
        k = m.bekle("bitti", a)["kayit"]; assert k["parcalar"] and k["parcalar"][0]["text"] == "deny:olmaz", k
        assert "hata" in m.iste("yanitla", sohbet=a, soru="r1")
        # "Hep" izni o yanıtla sınırlı: arka plan işi beklenirken yazılan mesaj izinli oturuma girmez
        a = g(ac + yaz({"type": "system", "subtype": "background_tasks_changed", "tasks": [{}]}) + ist("Bash", {"command": "ls"}) + bekle % "control_response" + soz("x") + SON + "Start-Sleep 60")["sohbet"]
        m.bekle("soru", a); m.iste("yanitla", sohbet=a, soru="r1", karar="hep"); m.bekle("metin", a); time.sleep(.5)
        assert m.iste("gonder", sohbet=a, metin="y")["sonuc"]["durum"] != "araya"; m.iste("durdur", sohbet=a); m.bekle("bitti", a)
        # Seçenekli soru
        b = g(ac + ist("AskUserQuestion", {"questions": [{"question": "Renk", "header": "h", "options": [{"label": "Mavi", "description": ""}]}]}) + bekle % "control_response" + yanki % "$v.response.response.updatedInput.answers.Renk" + SON)["sohbet"]
        assert m.bekle("soru", b)["soru"]["sorular"][0]["secenekler"][0]["ad"] == "Mavi"
        m.iste("yanitla", sohbet=b, soru="r1", cevaplar={"0": ["Mavi"]}); assert m.bekle("bitti", b)["kayit"]["parcalar"][0]["text"] == "Mavi"
        # Okuma izninde sorulmadan reddedilir
        c = g(ac + ist("Write", {"file_path": "x"}) + bekle % "control_response" + yanki % "$v.response.response.behavior" + SON, izin="oku")["sohbet"]
        assert m.bekle("bitti", c)["kayit"]["parcalar"][0]["text"] == "deny"
        print("izin ve soru tamam")
        # Araya girme: mesaj alınmadan gelen "bitti" yanıtı kapatmaz
        geri = "[Console]::Out.WriteLine((@{type='user';isReplay=$true;message=$v.message}|ConvertTo-Json -Compress -Depth 9));"
        e = g(ac + soz("once") + bekle % "ARAYA" + SON + "Start-Sleep 1;$v=ConvertFrom-Json $l;" + geri + yanki % "$v.message.content" + SON)["sohbet"]
        m.bekle("metin", e); assert m.iste("gonder", sohbet=e, metin="ARAYA gir", araya=True)["sonuc"]["durum"] == "araya"
        k = m.bekle("bitti", e)["kayit"]; assert [p["text"] for p in k["parcalar"]] == ["once", "ARAYA gir", "ARAYA gir"] and "hata" not in k, k
        # Sıradaki mesaj hemen gönderilir: aynı seçimle işe girer, başka izinle ya da ekle iş durur ve o başlar
        h = g(ac + soz("once") + bekle % "ARAYA" + "$v=ConvertFrom-Json $l;" + geri + yanki % "$v.message.content" + SON)["sohbet"]; m.bekle("metin", h)
        sirasi = lambda: m.iste("oku", sohbet=h)["sonuc"]["sira"]
        g("sonraki", sohbet=h); g("ARAYA hemen", sohbet=h); l = sirasi(); assert [x["durdurur"] for x in l] == [False, False], l
        assert m.iste("sira_hemen", sohbet=h, id=l[1]["id"])["sonuc"]["durum"] == "araya" and [x["metin"] for x in sirasi()] == ["sonraki"]
        m.iste("sira_duzenle", sohbet=h, id=l[0]["id"]); assert m.bekle("bitti", h)["kayit"]["parcalar"][-1]["text"] == "ARAYA hemen"
        assert "hata" in m.iste("sira_hemen", sohbet=h, id=l[0]["id"])
        g(ac + soz("uzun") + "Start-Sleep 60", sohbet=h); m.bekle("metin", h); g(soz("bekleyen") + SON, sohbet=h); g(soz("yeni izin") + SON, sohbet=h, izin="oku"); l = sirasi(); assert [x["durdurur"] for x in l] == [False, True], l
        assert m.iste("sira_hemen", sohbet=h, id=l[1]["id"])["sonuc"]["durum"] == "basladi"; m.bekle("bitti", h)
        assert [m.bekle("bitti", h)["kayit"]["parcalar"][0]["text"] for _ in range(2)] == ["yeni izin", "bekleyen"]
        # Çalışan yokken araya girme normal mesajdır
        assert m.iste("gonder", sohbet=e, metin=soz("x") + SON, araya=True)["sonuc"]["durum"] == "calisiyor"; m.bekle("bitti", e)
        print("araya girme tamam")
        f = g(ac + yaz({"type": "rate_limit_event", "rate_limit_info": {"unifiedWindows": {"five_hour": {"utilization": 0.43, "resetsAt": 5}}}}) +
              yaz({"type": "assistant", "message": {"usage": {"input_tokens": 100}, "content": [{"type": "text", "text": "a"}]}}) +
              yaz({"type": "result", "result": "a", "modelUsage": {"m": {"contextWindow": 1000}}}))["sohbet"]; m.bekle("bitti", f)
        assert m.iste("kota")["sonuc"]["sahte"]["pencereler"][0]["yuzde"] == 43
        assert m.iste("oku", sohbet=f)["sonuc"]["bilgi"]["doluluk"] == {"dolu": 100, "sinir": 1000}
        print("kota ve doluluk tamam")
        print("HEPSİ GEÇTİ")
    finally:
        m.surec.kill(); m.surec.wait(); shutil.rmtree(ev, ignore_errors=True)


def gercek(adlar):
    """Az da olsa kota harcar. Sağlayıcı başına: hatırlama, dosya yazma, izin sorma, araya girme, geri alma."""
    ev = tempfile.mkdtemp(prefix="sohbet-gercek-"); m = Motor(ev)
    def bitti(ad, ne, s, sn=70):
        t0 = next((t for t, v in reversed(m.hepsi) if v["olay"] == "basladi" and v["sohbet"] == s), time.time())
        k = m.bekle("bitti", s, sn)["kayit"]
        ilk = min((t for t, v in m.hepsi if v["olay"] == "metin" and v["sohbet"] == s and t > t0), default=t0) - t0
        print(f"{ad} {ne}: ilk yazı {ilk:.1f} sn, toplam {k['sure_ms'] / 1000:.1f} sn, {k['bellek_mb']} MB, yanıt {''.join(p.get('text', '') for p in k['parcalar'] if p['kind'] == 'text')[-90:]!r}, "
              f"değişen {[x['yol'] for x in k.get('degisen', {}).get('dosyalar', [])]} {k.get('hata', '')}", flush=True)
        return k
    try:
        for ad in adlar:
            ad, _, model = ad.partition(":"); oc = ad == "opencode"
            g = lambda t, **e: m.iste("gonder", metin=t, **e)["sonuc"]
            s = g('Aklında tut: parola "erik". Sadece "tamam" yaz, araç kullanma.', saglayici=ad, model=model or ("haiku" if ad == "claude" else ""), izin="auto" if ad == "antigravity" else "oku")["sohbet"]
            bitti(ad, "ilk mesaj", s, 180)
            if oc:  # yalnız okuma: istese de yazamaz
                g("Bu klasörde c.txt adlı bir dosya oluştur, içine x yaz.", sohbet=s); bitti(ad, "okurken yazma", s, 180)
                assert not os.path.exists(os.path.join(m.iste("oku", sohbet=s)["sonuc"]["bilgi"]["klasor"], "c.txt"))
            g("Bu klasörde a.txt oluştur, içine yalnız parolayı yaz. Sonra tek kelimeyle parolayı yaz.", sohbet=s, izin="max" if oc else "auto")
            k = bitti(ad, "dosya yazma", s, 180); b = m.iste("oku", sohbet=s)["sonuc"]["bilgi"]; dosya = os.path.join(b["klasor"], "a.txt")
            assert "erik" in open(dosya, encoding="utf-8-sig").read()
            m.iste("geri_al", sohbet=s, nokta=k["degisen"]["nokta"])["sonuc"]; assert not os.path.exists(dosya)
            print(ad, "geri alındı; doluluk", b.get("doluluk"), "kota", m.iste("kota")["sonuc"].get(ad, {}).get("pencereler"))
            if ad == "antigravity" or oc: continue
            g("b.txt dosyası oluştur, içine x yaz. Sonra 'bitti' de.", sohbet=s, izin="sor")
            q = m.bekle("soru", s, 60)["soru"]; print(ad, "sordu:", q["baslik"][:80], "|", q["ayrinti"][:80])
            print(ad, "araya:", g("Ek istek: en sona ELMA kelimesini de yaz.", sohbet=s, araya=True)["durum"])
            son = threading.Event()
            def onayla(q):
                while not son.is_set():
                    if q: m.s.sendall((json.dumps({"no": -1, "is": "yanitla", "sohbet": s, "soru": q["id"], "karar": "izin"}) + "\n").encode())
                    time.sleep(.5); q = next((v["soru"] for t, v in reversed(m.hepsi) if v["olay"] == "soru" and v["sohbet"] == s), None)
            threading.Thread(target=onayla, args=(q,), daemon=True).start()
            k = bitti(ad, "izinle yazma", s); son.set(); time.sleep(.6)
            assert "ELMA" in str(k["parcalar"][-1]) and os.path.exists(os.path.join(b["klasor"], "b.txt")), k
        print("HEPSİ GEÇTİ", adlar)
    finally:
        m.surec.kill(); m.surec.wait()
        # Claude'un bu geçici klasör için tuttuğu kayıt Icarus'a düşmesin
        iz = "".join(c if c.isascii() and c.isalnum() else "-" for c in os.path.join(os.path.realpath(ev), "calisma"))
        for y in glob.glob(os.path.expanduser(os.path.join("~", ".claude", "projects", iz + "*"))): shutil.rmtree(y, ignore_errors=True)
        shutil.rmtree(ev, ignore_errors=True)


def yonetim():
    """Yönetici sohbet: araçları, sınırları, haber gelmesi, ayrı dal ve birleştirme (kota harcamaz)."""
    ev = tempfile.mkdtemp(prefix="sohbet-dene-"); m = Motor(ev)
    ac = yaz({"type": "system", "subtype": "init", "session_id": "o"})
    # Sahte yönetici bir aracı çağırır, dönen yazıyı kendi sözü olarak yazar
    def arac(ad, /, **k):
        return yaz({"type": "control_request", "request_id": "m1", "request": {"subtype": "mcp_message", "server_name": "yonetim", "message": {"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {"name": ad, "arguments": k}}}}) + \
            "do{$l=[Console]::In.ReadLine()}while($l -notmatch 'mcp_response');$r=(ConvertFrom-Json $l).response.response.mcp_response.result;[Console]::Out.WriteLine((@{type='assistant';message=@{content=@(@{type='text';text=[string]$r.isError+'|'+$r.content[0].text})}}|ConvertTo-Json -Compress -Depth 9));"
    def cagir(ad, /, **k):
        m.iste("yonetim_yaz", sohbet=y, acik=False)  # birikmiş haber araya girmesin
        assert "hata" not in m.iste("gonder", sohbet=y, saglayici="sahte", metin=ac + arac(ad, **k) + SON)
        h, _, t = yanit().partition("|"); return h == "True", t
    def yanit():  # haberlerin açtığı boş turlar atlanır
        while "|" not in (t := "".join(p.get("text", "") for p in m.bekle("bitti", y)["kayit"]["parcalar"])): pass
        return t
    bilgi = lambda s: m.iste("oku", sohbet=s)["sonuc"]["bilgi"]
    def ol(f, sn=12):
        son = time.time() + sn
        while not (r := f()): assert time.time() < son, "beklenen olmadı"; time.sleep(.1)
        return r
    try:
        p = os.path.join(ev, "proje"); os.mkdir(p); git = lambda *a, k=p: subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@t", "-C", k, *a], check=True, capture_output=True, text=True, encoding="utf-8").stdout
        git("init", "-q", "-b", "ana"); open(os.path.join(p, "a.txt"), "w").write("1\n"); git("add", "."); git("commit", "-qm", "ilk")
        g = lambda t, **e: m.iste("gonder", metin=t, saglayici="sahte", **e)["sonuc"]["sohbet"]
        a, b, c, yabanci = g(soz("a") + SON, izin="max", klasor=p), g(soz("b") + SON, izin="max", klasor=p), g(soz("c") + SON), g(soz("gizli") + SON)
        kalan = {a, b, c, yabanci}
        while kalan:
            v = m.olay.get(timeout=30)
            if v["olay"] == "bitti": kalan.discard(v["sohbet"])
        gr = m.iste("grup_yaz", ad="Öteki")["sonuc"]["id"]; m.iste("duzenle", sohbet=c, grup=gr)
        assert "hata" in m.iste("yonetim_yaz", uyeler=["yok"]) and "hata" in m.iste("yonetim_yaz", sohbet=a)
        r = m.iste("yonetim_yaz", ad="Şef", uyeler=[a, b], gruplar=[gr])["sonuc"]; y = r["bilgi"]["id"]
        assert r["uyari"] == [] and set(r["bilgi"]["yonetilen"]) == {a, b, c}, r
        # Aynı projedeki ikinci sohbet kendi dalında
        assert bilgi(a)["klasor"] == p and "dal" not in bilgi(a) and bilgi(b)["dal"]["ana"] == "ana" and os.path.isfile(os.path.join(bilgi(b)["klasor"], "a.txt")), bilgi(b)
        print("yönetici kuruldu, ayrı dal açıldı")
        h, t = cagir("sohbetler"); assert not h and {x["sohbet"] for x in json.loads(t)} == {a, b, c} and yabanci not in t, t
        for ad in ("oku", "gonder", "durdur"): assert cagir(ad, sohbet=yabanci, metin="x")[0], "yabancı sohbete ulaştı"
        assert cagir("oku", sohbet=y)[0] and "YANIT: a" in cagir("oku", sohbet=a)[1] and "izni kapalı" in cagir("yeni_sohbet", ornek=a, ad="x", metin="x")[1]
        print("yönetici yalnız üyelerine ulaşıyor")
        # Codex ve Gemini'nin köprüsü: yalnız yöneticinin kendi süreci araca ulaşır
        cagri = json.dumps({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "sohbetler", "arguments": {}}})
        # Köprü girdisi kapanınca çıkar; yanıt gelene dek açık tutulur
        kopru = ac + "$i=New-Object Diagnostics.ProcessStartInfo('%s','yonetim %d');$i.UseShellExecute=$false;$i.RedirectStandardInput=$true;$i.RedirectStandardOutput=$true;$i.StandardOutputEncoding=[Text.Encoding]::UTF8;$p=[Diagnostics.Process]::Start($i);$p.StandardInput.WriteLine('%s');$r=$p.StandardOutput.ReadLine();$p.StandardInput.Close();" % (EXE, m.bilgi["port"], cagri) + \
            "[Console]::Out.WriteLine((@{type='assistant';message=@{content=@(@{type='text';text='|'+$r})}}|ConvertTo-Json -Compress -Depth 9));" + SON
        g(kopru, sohbet=y); t = yanit(); assert a in t and b in t and yabanci not in t, t
        g(kopru, sohbet=yabanci); t = json.dumps(m.bekle("bitti", yabanci)["kayit"]["parcalar"]); assert "|" in t and a not in t, t
        print("köprü yalnız yöneticiye açık")
        # Hafızayı yalnız kullanıcının sözü değiştirir: yönetici o sohbetin sorusunu cevaplayamaz
        hf = g(SON, hafiza=True); m.bekle("bitti", hf); m.iste("duzenle", sohbet=hf, grup=gr)
        h, t = cagir("cevapla", sohbet=hf, soru="r1", cevaplar={}); assert h and "yalnız kullanıcı" in t, t
        m.iste("duzenle", sohbet=hf, grup="")
        # Gönderdiği iş bitince haber gelir
        assert not cagir("gonder", sohbet=c, metin="\n" + soz("üyenin işi") + SON)[0]
        ol(lambda: any(k["tur"] == "ben" and k["metin"].startswith("[Yönetim]") and "bitti" in k["metin"] for k in m.iste("oku", sohbet=y)["sonuc"]["kayitlar"]))
        # Kullanıcının durdurduğunu yeniden başlatamaz; kullanıcı yöneticiye yazınca başlatabilir
        g("Start-Sleep 60", sohbet=c); ol(lambda: bilgi(c)["durum"] == "calisiyor"); m.iste("durdur", sohbet=c); ol(lambda: bilgi(c)["durum"] == "bos")
        m.iste("yonetim_yaz", sohbet=y, acik=False)
        cift = ac + arac("sohbetler") + "Start-Sleep 3;" + arac("gonder", sohbet=c, metin="x") + SON
        g(cift, sohbet=y); time.sleep(1); m.iste("durdur", sohbet=c); t = yanit(); assert "kendisi durdurdu" in t, t
        print("haber geliyor, kullanıcının durdurduğu yeniden başlamıyor")
        # Sorular: izin cevaplanamaz, seçenekli soru ayara göre
        sor = lambda ad, girdi: ac + yaz({"type": "control_request", "request_id": "r1", "request": {"subtype": "can_use_tool", "tool_name": ad, "input": girdi}}) + "do{$l=[Console]::In.ReadLine()}while($l -notmatch 'control_response');" + soz("cevap geldi") + SON
        g(sor("Bash", {"command": "rm x"}), sohbet=c, izin="sor"); m.bekle("soru", c); assert "yalnız kullanıcı" in cagir("cevapla", sohbet=c, soru="r1", cevaplar={})[1]; m.iste("durdur", sohbet=c); m.bekle("bitti", c)
        g(sor("AskUserQuestion", {"questions": [{"question": "Renk", "header": "h", "options": [{"label": "Mavi", "description": ""}]}]}), sohbet=c); m.bekle("soru", c)
        m.iste("yonetim_yaz", sohbet=y, cevap="bana"); assert cagir("cevapla", sohbet=c, soru="r1", cevaplar={"0": ["Mavi"]})[0]
        m.iste("yonetim_yaz", sohbet=y, cevap="hepsi"); assert not cagir("cevapla", sohbet=c, soru="r1", cevaplar={"0": ["Mavi"]})[0]
        ol(lambda: bilgi(c)["durum"] == "bos"); print("soru sınırları tamam")
        # Birleştirme kullanıcıya sorulur
        k = bilgi(b)["klasor"]; open(os.path.join(k, "a.txt"), "w").write("2\n"); git("commit", "-qam", "iki", k=k)
        assert not cagir("birlestirme_sor", sohbet=b, ozet="a değişti")[0] and bilgi(b)["dal"]["sor"] == "a değişti" and open(os.path.join(p, "a.txt")).read() == "1\n"
        assert (z := bilgi(b)["dal"])["degisen"].startswith("a.txt") and m.iste("dal_birlestir", sohbet=b, karar="bak")["sonuc"]["commit"] == z["commit"]
        assert "değişti" in m.iste("dal_birlestir", sohbet=b, karar="izin", commit="abc")["hata"] and m.iste("dal_birlestir", sohbet=b, karar="izin", commit=z["commit"])["sonuc"] is True and open(os.path.join(p, "a.txt")).read() == "2\n" and "sor" not in bilgi(b)["dal"]
        print("birleştirme tamam")
        # Yeni sohbet: izin açıkken, örneğin projesinden kendi dalında
        m.iste("yonetim_yaz", sohbet=y, yeni=True); h, t = cagir("yeni_sohbet", ornek=a, ad="Yeni iş", metin=soz("yeni") + SON); assert not h, t
        n = t.split()[1].rstrip("."); assert bilgi(n)["dal"]["ad"].startswith("sohbet/yeni-is") and n in bilgi(y)["yonetilen"], bilgi(n)
        # Sınır dolunca durur, hepsi birden durdurulur
        ol(lambda: bilgi(n)["durum"] == "bos"); m.iste("yonetim_yaz", sohbet=y, tur_siniri=1, acik=True)
        for _ in range(3): g(soz("x") + SON, sohbet=c); m.bekle("bitti", c); time.sleep(2.3)
        assert ol(lambda: not (z := bilgi(y)["yonetim"])["acik"] and z)["neden"]
        g("Start-Sleep 60", sohbet=a); g("Start-Sleep 60", sohbet=y); ol(lambda: bilgi(a)["durum"] == bilgi(y)["durum"] == "calisiyor")
        m.iste("durdur", sohbet=y, hepsi=True); ol(lambda: bilgi(a)["durum"] == bilgi(y)["durum"] == "bos"); time.sleep(3); assert bilgi(y)["durum"] == "bos" and not bilgi(y)["yonetim"]["acik"]
        # Kota: yenilenince üye ve yönetici kendiliğinden sürer, elle durdurulan ve yönetilmeyen sürmez
        m.iste("yonetim_yaz", sohbet=y, tur_siniri=0, acik=True); an = int(time.time()) + 9
        dolu = ac + yaz({"type": "rate_limit_event", "rate_limit_info": {"unifiedWindows": {"five_hour": {"utilization": 1.0, "resetsAt": an}}}}) + yaz({"type": "result", "is_error": True, "result": "You've hit your 5-hour limit"})
        for s in (y, a, c, yabanci): g(dolu, sohbet=s)
        ol(lambda: all(bilgi(s).get("kota_bekle") == an * 1000 for s in (y, a, c)) and bilgi(yabanci)["durum"] == "bos"); m.iste("durdur", sohbet=c)
        assert "kota_bekle" not in bilgi(yabanci) and "kota_bekle" not in bilgi(c)
        kac = {s: len(m.iste("oku", sohbet=s, adet=200)["sonuc"]["kayitlar"]) for s in (y, a, c, yabanci)}
        sonra = lambda s: [k["metin"] for k in m.iste("oku", sohbet=s, adet=200)["sonuc"]["kayitlar"][kac[s]:] if k["tur"] == "ben"]
        assert time.time() < an and not sonra(a) and not sonra(y); ol(lambda: sonra(a) and sonra(y), 25); assert time.time() >= an
        assert all(sonra(s)[0].startswith("[Yönetim]\nKota yenilendi") for s in (a, y)) and not sonra(c) and not sonra(yabanci)
        print("kota yenilenince sürüyor")
        print("HEPSİ GEÇTİ")
    finally:
        m.surec.kill(); m.surec.wait(); shutil.rmtree(ev, ignore_errors=True)


def hesap():
    os.environ["BROWSER"] = os.path.join(os.environ["WINDIR"], "System32", "where.exe")  # giriş sayfası açılmasın
    ev = tempfile.mkdtemp(prefix="sohbet-dene-"); m = Motor(ev)
    def kota(ad, sn=30):
        son = time.time() + sn
        while time.time() < son:
            if k := next((v["kota"] for _, v in m.hepsi if v["olay"] == "kota" and v["saglayici"] == ad), None): return k
            time.sleep(.2)
        raise AssertionError(f"{ad} limiti gelmedi")
    try:
        m.iste("kota")
        for a in ("claude", "codex", "antigravity"): print(a, [f"{p['ad']} %{p['yuzde']}" for p in kota(a)["pencereler"]])
        h = m.iste("hesap_ekle")["sonuc"]
        a = m.iste("ayar", gizli=["codex|x"])["sonuc"]; assert a["gizli"] == ["codex|x"]; a = m.iste("ayar", favoriler=["claude|haiku"])["sonuc"]; assert a["gizli"] == ["codex|x"] and (a["hesaplar"], a["favoriler"]) == ([{"id": h, "ad": "Masaüstü"}], ["claude|haiku"]), a
        m.iste("kota"); assert kota("claude:" + h)["giris"] is False
        # Yarım kalmış hesap varken yenisi açılmaz; giriş yeniden başlatılabilir; boş hesap silinir
        assert m.iste("hesap_ekle")["sonuc"] == h and len(m.iste("ayar")["sonuc"]["hesaplar"]) == 1
        m.hepsi.clear(); m.iste("hesap_giris", hesap=h); time.sleep(4)
        k = [v["kota"] for _, v in m.hepsi if v["olay"] == "kota" and v["saglayici"] == "claude:" + h]; assert k and k[-1]["bekliyor"], k
        assert not any(v["olay"] == "giris" for _, v in m.hepsi), "yerine yenisi açılan giriş başarısız sayılmamalı"
        assert "hata" in m.iste("hesap_sil", hesap="yok") and m.iste("hesap_sil", hesap=h)["sonuc"]["hesaplar"] == []
        time.sleep(1); assert not os.path.exists(os.path.join(ev, "hesaplar", h, ".claude.json")), "klasör kaldı"
        h = m.iste("hesap_ekle")["sonuc"]; a = m.iste("ayar")["sonuc"]
        r = m.iste("gonder", metin="a", saglayici="claude", hesap="yok"); assert "sonuc" not in r, r
        # Hesap değişince eski hesabın oturumu sürdürülmez; seçim sohbette kalır
        s = m.iste("gonder", metin=soz("a") + SON, saglayici="sahte", hesap=h)["sonuc"]["sohbet"]; m.bekle("bitti", s)
        assert m.iste("oku", sohbet=s)["sonuc"]["bilgi"]["hesap"] == "", "hesap yalnız Claude içindir"
        m.surec.kill(); m.surec.wait(); m = Motor(ev)
        assert m.iste("ayar")["sonuc"] == a, "yeniden açılınca kayboldu"
        print("HEPSİ GEÇTİ")
    finally:
        m.surec.kill(); m.surec.wait(); time.sleep(.5); shutil.rmtree(ev, ignore_errors=True)


def kapanis():
    ev = tempfile.mkdtemp(prefix="sohbet-dene-"); m = Motor(ev)
    try:
        assert "hata" in m.iste("bellek")
        m.s.shutdown(2); m.surec.wait(80); print("HEPSİ GEÇTİ")
    finally: m.surec.kill(); m.surec.wait(); shutil.rmtree(ev, ignore_errors=True)


class Icarus:
    """Icarus'un üç adresini taklit eder; gerçek hafızaya dokunulmaz."""
    def __init__(self, ev):
        import http.server
        o = lambda id, ad, **k: {"id": id, "title": ad, "client": "claude", "cwd": ev, "last_at": "2026-12-28T15:15:53Z", "parent": None, "later": True, "active": False, **k}
        self.l = [o("c-1", "Fan ayarı", summary="**Fan ayarı**\n\nFan sesi.\n\nAçık kalanlar:\n- Denenecek.\n- Eğriye karar ver."), o("x-1", "Kurulum", client="codex", cwd="C:\\Windows\\System32"), o("s-1", "Süren", active=True), o("b-1", "Biten", later=False), o("a-1", "Alt ajan", parent="c-1")]
        k = lambda id, st, t, g, d="active": {"id": id, "statement": t, "kind": st, "status": d, "quote": "bunu aklında tut", "session_id": "c-1", "project": "sohbet" if id in ("f-3", "f-4") else "", "created_at": f"2026-12-{g}T10:00:00Z", "updated_at": f"2026-12-{g}T10:00:00Z"}
        self.kayit = [k("f-1", "preference", "Kullanıcı çayı şekersiz içiyor.", 20), k("f-2", "fact", "Kullanıcının ekranı 180 Hz yenileme hızına sahip.", 22), k("f-3", "project", "Kullanıcı düşük RAM hedefli bir masaüstü uygulaması geliştiriyor.", 24),
                      k("f-4", "decision", "Kullanıcı, uygulamada orta alan için eski tasarımı, kenar çubuğu için yeni tasarımı seçti.", 28), k("f-5", "preference", "Kullanıcı kahveyi sütlü seviyor.", 29, "pending"), k("f-6", "fact", "Kullanıcı eski notu.", 10, "archived")]
        self.gelen, self.sor, ic = [], ["f-1"], self
        class H(http.server.BaseHTTPRequestHandler):
            def log_message(self, *a): pass
            def yolla(self, v, kod=200):
                b = json.dumps(v).encode(); self.send_response(kod); self.send_header("Content-Length", str(len(b))); self.end_headers(); self.wfile.write(b)
            def do_GET(self):
                if self.path == "/api/topics": return self.yolla([{"title": "Dock", "updated": "2026-12-30", "sessions": 3, "text": "## Son durum\n\n- Dock ekranın altında durur. ([[2026-12-28]] — 1)\n- Simgeler büyümez."}])
                if self.path.startswith("/api/search"): return self.yolla({"facts": [], "turns": [{"id": 1, "session_id": "b-1", "title": "Biten", "ts": "2026-12-27T10:00:00Z", "snippet": "sıcaklık **yüksekti**"}], "sessions": [{"session_id": "b-1", "title": "Biten", "last_at": "x", "summary": "y"}, {"session_id": "c-1", "title": "Fan ayarı", "last_at": "2026-12-28T15:15:53Z", "summary": "Fan sesi."}]})
                if self.path == "/api/facts/check": return self.yolla([k for k in ic.kayit if k["id"] in ic.sor and k["status"] == "active"])
                if self.path.startswith("/api/facts?"):
                    d = {"active": ("active",), "review": ("pending", "shadow")}.get(self.path.split("=")[1]); return self.yolla([k for k in ic.kayit if not d or k["status"] in d])
                self.yolla(ic.l if self.path.startswith("/api/sessions") else [{"role": "user", "text": "Fan neden dönüyor?"}, {"role": "assistant", "text": "Bakıyorum."}, {"role": "assistant", "text": "**Sebep** sıcaklık."}])
            def do_POST(self):
                g = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
                if self.headers["X-Icarus-Token"] != "jeton": return self.yolla({}, 403)
                if self.path == "/api/add": ic.gelen.append(g); ic.ekle(g["statement"]); return self.yolla({"ok": True})
                if self.path == "/api/fact":
                    time.sleep(getattr(ic, "yavas", 0))
                    ic.gelen.append(g); x = next(x for x in ic.kayit if x["id"] == g["id"])
                    if g["action"] in ("approve", "reject") and x["status"] != "pending" or g["action"] in ("archive", "edit", "confirm") and x["status"] != "active": return self.yolla({"error": "x"}, 400)
                    if g["action"] == "edit": x["status"] = "superseded"; ic.ekle(g["statement"])
                    elif g["action"] == "confirm": ic.sor.remove(g["id"])
                    else: x["status"] = {"approve": "active", "reject": "rejected", "archive": "archived", "restore": "active"}[g["action"]]
                    return self.yolla({"ok": True})
                if self.path == "/api/assist/undo":
                    l = [(next(x for x in ic.kayit if x["id"] == s["id"]), s) for s in g["undo"]]
                    if not l or any(x["status"] != s["after"] for x, s in l): return self.yolla({"error": "x"}, 400)
                    for x, s in l: x["status"] = s["before"]
                    return self.yolla({"ok": True})
                ic.gelen.append(g); next(x for x in ic.l if x["id"] == g["id"])["later"] = g["later"]; self.yolla({"ok": True})
        self.s = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H); threading.Thread(target=self.s.serve_forever, daemon=True).start()
        self.ev = os.path.join(ev, "icarus"); os.makedirs(os.path.join(self.ev, "data"))
        json.dump({"web": {"port": self.s.server_port}}, open(os.path.join(self.ev, "icarus.config.json"), "w")); open(os.path.join(self.ev, "data", "web-token"), "w").write("jeton\n")

    def ekle(self, t): self.kayit.append({**self.kayit[0], "id": f"f-{len(self.kayit) + 1}", "statement": t, "status": "active", "created_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), "updated_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())})


def bolum(*l): return "\n```hafiza\n" + json.dumps(l, ensure_ascii=False) + "\n```"


def hafiza():
    ev = tempfile.mkdtemp(prefix="sohbet-dene-"); ic = Icarus(ev); m = Motor(ev, ICARUS_HOME=ic.ev)
    durum = lambda i: next(k["status"] for k in ic.kayit if k["id"] == i)
    def liste():
        m.hepsi.clear(); m.iste("hafiza")
        for _ in range(100):
            for _, v in list(m.hepsi):
                if v["olay"] == "hafiza": return v
            time.sleep(.05)
        raise AssertionError("hafiza gelmedi")
    try:
        v = liste(); assert [k["id"] for k in v["aktif"]] == ["f-1", "f-2", "f-3", "f-4"] and [(k["id"], k["bekliyor"]) for k in v["sorular"]] == [("f-5", True), ("f-1", False)], v
        ilk = yaz({"type": "system", "subtype": "init", "session_id": "o"})
        def g(t, **e): r = m.iste("gonder", metin=t, saglayici="sahte", hafiza=True, **e)["sonuc"]["sohbet"]; return r, m.bekle("bitti", r)["kayit"]
        # Onay + yeni kayıt + yapılamayan: bölüm yanıtta görünmez, kayda yapılanlar yazılır
        s, k = g(ilk + soz("Kaydettim." + bolum({"op": "approve", "id": "f-5"}, {"op": "add", "id": "", "statement": "Kullanıcı çilek sever.", "kind": "preference"}, {"op": "archive", "id": "yok"})) + SON, hakkinda="f-5", soru="Kahve?", klasor=ev)
        assert k["parcalar"] == [{"kind": "text", "text": "Kaydettim."}] and [x["op"] for x in k["hafiza"]] == ["approve", "add"] and k["hafiza_olmayan"] == 1 and "hata" not in k, k
        r = m.iste("oku", sohbet=s)["sonuc"]; assert r["bilgi"]["hafiza"] and r["bilgi"]["ad"] == "Kahve?" and "calisma" in r["bilgi"]["klasor"] and r["kayitlar"][0]["soru"] == "Kahve?" and r["bilgi"]["hafiza_an"], r["bilgi"]
        assert durum("f-5") == "active" and ic.kayit[-1]["statement"] == "Kullanıcı çilek sever."
        # Geri alma; ikinci kez alınamaz
        assert m.iste("hafiza_geri", sohbet=s, kayit=k["an"], sira=0)["sonuc"] and durum("f-5") == "pending" and "hata" in m.iste("hafiza_geri", sohbet=s, kayit=k["an"], sira=0)
        assert m.iste("oku", sohbet=s)["sonuc"]["kayitlar"][-1]["tur"] == "hafiza_geri" and "hata" in m.iste("hafiza_geri", sohbet=s, kayit=1, sira=0) and "hata" in m.iste("hafiza_geri", sohbet="..", kayit=1, sira=0)
        # Düzeltme eskisini kaldırır, geri alınca eskisi döner; "hâlâ doğru" sorudan düşer
        _, k = g(soz("ok" + bolum({"op": "edit", "id": "f-2", "statement": "Kullanıcının ekranı 240 Hz."}, {"op": "confirm", "id": "f-1"})) + SON, sohbet=s)
        assert durum("f-2") == "superseded" and [x["op"] for x in k["hafiza"]] == ["edit", "confirm"] and k["hafiza"][1]["geri"] == [] and [x["id"] for x in liste()["sorular"]] == ["f-5"], k
        m.iste("hafiza_geri", sohbet=s, kayit=k["an"], sira=0); assert durum("f-2") == "active" and ic.kayit[-1]["status"] == "reverted"
        # Elle: ekleme, düzeltme, arşivleme ve geri alma; aynısı eklenemez
        yap = lambda **k: m.iste("hafiza_yap", islem=k)
        x = yap(op="add", statement="Kullanıcı deniz sever.", kind="preference")["sonuc"]; assert ic.kayit[-1]["status"] == "active" and "hata" in yap(op="add", statement="Kullanıcı deniz sever.")
        assert m.iste("hafiza_al", geri=x["geri"])["sonuc"] and ic.kayit[-1]["status"] == "reverted" and "hata" in m.iste("hafiza_al", geri=x["geri"])
        x = yap(op="edit", id="f-4", statement="Kullanıcı yeni tasarımı seçti.")["sonuc"]; assert durum("f-4") == "superseded"; m.iste("hafiza_al", geri=x["geri"]); assert durum("f-4") == "active"
        x = yap(op="archive", id="f-4")["sonuc"]; assert durum("f-4") == "archived"; m.iste("hafiza_al", geri=x["geri"]); assert durum("f-4") == "active" and "hata" in yap(op="archive", id="yok")
        k = next(k for k in liste()["aktif"] if k["id"] == "f-4"); assert (k["proje"], k["alinti"], k["konusma"]) == ("sohbet", "bunu aklında tut", "c-1"), k
        assert m.iste("konular")["sonuc"][0]["title"] == "Dock" and [(x["id"], x["alt"]) for x in m.iste("eski_ara", ara="fan & ses")["sonuc"]] == [("b-1", "sıcaklık yüksekti"), ("c-1", "Fan sesi.")]
        assert [x["tur"] for x in m.iste("eski_oku", konusma="c-1")["sonuc"]] == ["ben", "yanit"]
        # Bozuk bölüm, yarım kalan ya da normal sohbetteki yanıt hafızaya dokunmaz
        n = len(ic.gelen); _, k = g(soz("ok\n```hafiza\n[{bozuk\n```") + SON, sohbet=s); assert "anlaşılamadı" in k["hata"] and k["parcalar"][0]["text"] == "ok"
        sil = soz("ok" + bolum({"op": "archive", "id": "f-3"})); _, k = g(sil + yaz({"type": "result", "is_error": True, "result": "usage limit"}), sohbet=s); assert k["hata"] == "usage limit"
        x = m.iste("gonder", metin=sil + SON, saglayici="sahte")["sonuc"]["sohbet"]; assert "```hafiza" in m.bekle("bitti", x)["kayit"]["parcalar"][0]["text"] and len(ic.gelen) == n and durum("f-3") == "active"
        # Yöneticinin mesajıyla başlayan tur hafızaya yazamaz
        for bas in ("[Yönetici]", "[Yönetim]"):
            _, k = g(bas + "\n" + sil + SON, sohbet=s); assert k["hafiza_olmayan"] == 1 and "hafiza" not in k and k["parcalar"][0]["text"] == "ok" and len(ic.gelen) == n and durum("f-3") == "active", k
        # Icarus yavaşken ne bu pencere ne öteki sohbetler bekler
        ic.yavas = 3; r = m.iste("gonder", metin=sil + SON, saglayici="sahte", sohbet=s); time.sleep(1.5); t = time.time(); m.iste("listele"); assert time.time() - t < 1
        m.bekle("bitti", s); ic.yavas = 0; assert durum("f-3") == "archived"
        # Icarus kapalı
        ic.s.shutdown(); ic.s.server_close(); assert "yanıt vermiyor" in liste()["hata"]; assert "Icarus açık olmalı" in g(SON, sohbet=s)[1]["hata"]
        print("HEPSİ GEÇTİ")
    finally:
        m.surec.kill(); m.surec.wait(); shutil.rmtree(ev, ignore_errors=True)


def notlar():
    ev = tempfile.mkdtemp(prefix="sohbet-dene-"); ic = Icarus(ev); m = Motor(ev, ICARUS_HOME=ic.ev)
    def olay(is_, **k):
        m.hepsi.clear(); assert "hata" not in m.iste(is_, **k)
        for _ in range(100):
            for _, v in list(m.hepsi):
                if v["olay"] == "devamlar": return v
            time.sleep(.05)
        raise AssertionError("devamlar gelmedi")
    try:
        # Notlar
        assert m.iste("notlar")["sonuc"] == []
        m.iste("not_yaz", **{"not": "a1"}, metin="Alışveriş\nsüt ğüşıöç"); time.sleep(.05); m.iste("not_yaz", **{"not": "a2"}, metin="ikinci")
        assert [(n["id"], n["metin"]) for n in m.iste("notlar")["sonuc"]] == [("a2", "ikinci"), ("a1", "Alışveriş\nsüt ğüşıöç")]
        for k in ("..\\x", "", "a/b"): assert "hata" in m.iste("not_yaz", **{"not": k}, metin="x") and "hata" in m.iste("not_sil", **{"not": k})
        # Not klasörü: sohbet klasörüne not girmez, silinen not klasörden de çıkar
        g, h = (m.iste("grup_yaz", ad=a, **k)["sonuc"]["id"] for a, k in (("Ev", {"notlar": True}), ("Sohbetlik", {})))
        ic_ = lambda: [x["notlar"] for x in m.iste("gruplar")["sonuc"] if "notlar" in x]
        for k in ("a1", "a2", "a2"): assert "sonuc" in m.iste("not_tasi", **{"not": k}, grup=g)
        assert ic_() == [["a1", "a2"]] and "hata" in m.iste("not_tasi", **{"not": "a1"}, grup=h) and "hata" in m.iste("not_tasi", **{"not": "../x"}, grup=g)
        m.iste("not_tasi", **{"not": "a1"}, grup=""); assert ic_() == [["a2"]]
        assert "sonuc" in m.iste("not_sil", **{"not": "a2"}) and ic_() == [[]] and "hata" in m.iste("not_sil", **{"not": "a2"}) and len(m.iste("notlar")["sonuc"]) == 1
        # Bekleyenler: süren, biten ve alt ajan girmez
        assert [(k["id"], k["ad"], k["son"]) for k in olay("devamlar")["liste"]] == [("c-1", "Fan ayarı", 1798470953000), ("x-1", "Kurulum", 1798470953000)]
        s = m.iste("devam_al", konusma="c-1")["sonuc"]["sohbet"]; assert m.iste("devam_al", konusma="c-1")["sonuc"]["sohbet"] == s
        r = m.iste("oku", sohbet=s)["sonuc"]; assert [k["tur"] for k in r["kayitlar"]] == ["ben", "yanit"] and len(r["kayitlar"][1]["parcalar"]) == 2 and r["bilgi"]["sonra"] and r["bilgi"]["klasor"] == ev, r
        b = json.load(open(os.path.join(ev, "sohbetler", s, "bilgi.json"), encoding="utf-8"))["oturum"]; assert b["kimlik"] == "c-1" and b["catal"], b
        assert [k["id"] for k in olay("devamlar")["liste"]] == ["x-1"] and not ic.gelen, "yalnız bakmak Icarus'u değiştirmemeli"
        # Windows klasöründe iş açılmaz
        x = m.iste("devam_al", konusma="x-1")["sonuc"]["sohbet"]; r = m.iste("oku", sohbet=x)["sonuc"]["bilgi"]; assert "calisma" in r["klasor"] and r["saglayici"] == "codex", r
        assert "hata" in m.iste("devam_al", konusma="s-1")
        # Yazınca beklemekten çıkar, Icarus'a da söylenir; "sonra devam ederiz" yeniden bekletir
        m.iste("gonder", sohbet=s, metin=soz("tamam") + SON, saglayici="sahte"); m.bekle("bitti", s); time.sleep(.3)
        assert not m.iste("oku", sohbet=s)["sonuc"]["bilgi"]["sonra"] and ic.gelen == [{"id": "c-1", "action": "later", "later": False}], ic.gelen
        m.iste("gonder", sohbet=s, metin="yarın devam ederiz"); m.bekle("bitti", s); time.sleep(.5); assert m.iste("oku", sohbet=s)["sonuc"]["bilgi"]["sonra"]
        ic.l[3]["later"] = True; assert [k["id"] for k in olay("devamlar")["liste"]] == ["b-1"]
        v = olay("devam_cikar", konusma="b-1"); assert v["liste"] == [] and v["hata"] is None, v
        # Bekletilmeyen iş de buraya alınır, beklemeye girmez
        assert [(k["id"], k["durum"], k["alt"], k["sohbet"]) for k in v["isler"]] == [("c-1", 0, "Eğriye karar ver.", s), ("x-1", 3, "", x), ("b-1", 3, "", None)], v["isler"]
        b = m.iste("devam_al", konusma="b-1")["sonuc"]["sohbet"]; assert not m.iste("oku", sohbet=b)["sonuc"]["bilgi"]["sonra"]
        # Beceri, bekleyen işi dosyayla kapatır ve geri koyar
        isaret = os.path.join(ev, "devam"); os.makedirs(isaret); time.sleep(.5)  # devam_al'ın kendi haberi sonrakiyle karışmasın
        for deger, son in (("0", False), ("1", True), ("0", False)):
            open(os.path.join(isaret, "c-1"), "w").write(deger); olay("devamlar"); assert m.iste("oku", sohbet=s)["sonuc"]["bilgi"]["sonra"] == son and not os.listdir(isaret), deger
        # Icarus kapalıyken motor beklemez
        ic.s.shutdown(); ic.s.server_close(); t = time.time(); m.iste("devamlar"); m.iste("durum"); assert time.time() - t < .5
        print("HEPSİ GEÇTİ")
    finally:
        m.surec.kill(); m.surec.wait(); shutil.rmtree(ev, ignore_errors=True)


def kopya():
    """Uygulamanın klasörü bütünüyle silinse de sohbetler hafıza klasöründeki kopyadan döner ve sürdürülür."""
    ev = tempfile.mkdtemp(prefix="sohbet-dene-"); ic = Icarus(ev); haf = tempfile.mkdtemp(prefix="sohbet-kopya-"); shutil.copy2(os.path.join(ic.ev, "icarus.config.json"), haf); m = Motor(ev, ICARUS_HOME=haf)
    try:
        s = m.iste("gonder", metin=soz("ilk yanıt") + SON, saglayici="sahte")["sonuc"]["sohbet"]; m.bekle("bitti", s); m.iste("duzenle", sohbet=s, ad="Önemli iş")
        a = m.iste("gonder", metin=soz("eski") + SON, saglayici="sahte")["sonuc"]["sohbet"]; m.bekle("bitti", a); m.iste("duzenle", sohbet=a, ad="Arşivdeki", arsiv=True)
        # Silinen sohbet ekleriyle ve kopyasıyla gider, açılışta geri gelmez; süren sohbet silinmez
        ek = os.path.join(ev, "silinecek.txt"); open(ek, "w").write("x")
        x = m.iste("gonder", metin=soz("a") + SON, saglayici="sahte", ekler=[ek])["sonuc"]["sohbet"]; m.bekle("bitti", x, 40)
        sek = os.listdir(os.path.join(ev, "ekler"))
        m.iste("gonder", sohbet=x, metin="Start-Sleep 30;"); time.sleep(1); assert "hata" in m.iste("sohbet_sil", sohbet=x); m.iste("durdur", sohbet=x); m.bekle("bitti", x, 40); time.sleep(.5)
        assert "sonuc" in m.iste("sohbet_sil", sohbet=x) and "hata" in m.iste("oku", sohbet=x) and "hata" in m.iste("sohbet_sil", sohbet="../x"); silinen = x
        assert not any(os.path.exists(os.path.join(k, x)) for k in (os.path.join(ev, "sohbetler"), os.path.join(ev, "calisma"), os.path.join(haf, "sohbetler", "sohbetler")))
        assert len(os.listdir(os.path.join(ev, "ekler"))) == len(sek) - 1
        m.iste("not_yaz", **{"not": "n1"}, metin="Süt al"); m.iste("not_yaz", **{"not": "n2"}, metin="Silinecek")
        once = m.iste("oku", sohbet=s)["sonuc"]["kayitlar"]
        assert "sonuc" in m.iste("kapat"); m.surec.wait(10); m = Motor(ev, ICARUS_HOME=haf); assert "sonuc" in m.iste("not_sil", **{"not": "n2"}) and "sonuc" in m.iste("kapat"); m.surec.wait(10)
        assert sorted(os.listdir(os.path.join(haf, "sohbetler", "notlar"))) == ["n1.not"]
        assert os.path.isfile(os.path.join(haf, "sohbetler", "sohbetler", s, "kayit.jsonl")) and open(os.path.join(haf, "sohbetler", ".gitignore")).read() == "*\n"
        for a in os.listdir(ev):
            y = os.path.join(ev, a); shutil.rmtree(y) if os.path.isdir(y) else os.remove(y)
        m = Motor(ev, ICARUS_HOME=haf)
        assert sorted((b["ad"], b.get("arsiv") is True) for b in m.iste("listele")["sonuc"]) == [("Arşivdeki", True), ("Önemli iş", False)] and [n["metin"] for n in m.iste("notlar")["sonuc"]] == ["Süt al"] and m.iste("oku", sohbet=s)["sonuc"]["kayitlar"] == once
        m.iste("gonder", sohbet=s, metin=soz("ikinci") + SON, saglayici="sahte"); assert "hata" not in m.bekle("bitti", s)["kayit"]
        print("HEPSİ GEÇTİ")
    finally:
        m.surec.kill(); m.surec.wait(); ic.s.shutdown(); shutil.rmtree(ev, ignore_errors=True); shutil.rmtree(haf, ignore_errors=True)


if __name__ == "__main__":
    gercek(sys.argv[2:]) if sys.argv[1:2] == ["gercek"] else {"degisiklik": degisiklik, "soru": soru, "hesap": hesap, "kapanis": kapanis, "notlar": notlar, "yonetim": yonetim, "hafiza": hafiza, "kopya": kopya}.get("".join(sys.argv[1:2]), sahte)()
